use super::{lcd::Lcd, protocol::*};
use crate::application::{SimulationEvent, Simulator};
use std::{
    io,
    net::TcpStream,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};
#[derive(Default)]
pub struct EspEmulator {
    sensor_readings: Arc<Mutex<std::collections::HashMap<String, crate::domain::sht31::Reading>>>,
    button_pins: std::collections::HashMap<String, u8>,
    pressed_buttons: std::collections::HashSet<String>,
    gpio: Arc<Mutex<Option<TcpStream>>>,
    clock: Arc<AtomicU64>,
    process: Option<Child>,
}
impl Simulator for EspEmulator {
    fn start(
        &mut self,
        firmware: &std::path::Path,
        wiring: crate::domain::Wiring,
    ) -> io::Result<async_channel::Receiver<SimulationEvent>> {
        if !firmware.is_file() {
            return Err(io::Error::other("Firmware image not found"));
        }
        let mut child = match Command::new("esp-emu")
            .args(["--chip", "esp32c6", "--cosim-tcp", "127.0.0.1:5590"])
            .arg("--firmware")
            .arg(firmware)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => return Err(e),
        };
        self.gpio = Arc::new(Mutex::new(None));
        self.clock = Arc::new(AtomicU64::new(0));
        self.button_pins = wiring.buttons.iter().cloned().collect();
        self.pressed_buttons.clear();
        let stdout = child.stdout.take().unwrap();
        self.process = Some(child);
        let (tx, rx) = async_channel::unbounded::<SimulationEvent>();
        let logs = tx.clone();
        thread::spawn(move || {
            use std::io::BufRead;
            for line in io::BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if logs.send_blocking(SimulationEvent::serial(line)).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let readings = self.sensor_readings.clone();
        let gpio = self.gpio.clone();
        let clock = self.clock.clone();
        thread::spawn(move || {
            let mut stream = None;
            for _ in 0..60 {
                if let Ok(s) = TcpStream::connect("127.0.0.1:5590") {
                    stream = Some(s);
                    break;
                }
                thread::sleep(Duration::from_millis(50))
            }
            let Some(mut s) = stream else {
                let _ = tx.send_blocking(SimulationEvent::serial(
                    "Co-simulation connection failed".into(),
                ));
                return;
            };
            let _ = s.set_nodelay(true);
            let initial_levels = match register(&mut s, &wiring) {
                Ok(levels) => levels,
                Err(error) => {
                    let _ = tx.send_blocking(SimulationEvent::serial(format!(
                        "Co-simulation failed: {error}"
                    )));
                    return;
                }
            };
            for (id, pin) in &wiring.leds {
                let _ = tx.send_blocking(SimulationEvent::led(
                    id.clone(),
                    initial_levels & (1u64 << pin) != 0,
                ));
            }
            *gpio.lock().unwrap() = s.try_clone().ok();
            let mut sensor = crate::domain::sht31::Sht31::default();
            let mut display = crate::domain::ssd1306::Ssd1306::default();
            let mut lcds: Vec<_> = wiring
                .lcds
                .iter()
                .map(|route| Lcd::new(route.clone(), initial_levels))
                .collect();
            while let Ok((topic, payload)) = read_frame(&mut s) {
                if let Some(request) = nested(&payload, 7) {
                    if let Some(transaction) = nested(request, 2) {
                        let read_len = scalar(transaction, 4).unwrap_or(0) as usize;
                        let write = nested(transaction, 3).unwrap_or(&[]);
                        let addr = scalar(transaction, 2).unwrap_or(0);
                        let (ack, data) = if addr == 0x3c && !wiring.displays.is_empty() {
                            display.write(write);
                            let _ = tx.send_blocking(SimulationEvent::display(
                                wiring.displays[0].id.clone(),
                                display.frame(),
                            ));
                            (true, vec![0; read_len.min(4096)])
                        } else if addr == 0x44 && !wiring.sensors.is_empty() {
                            let value = readings
                                .lock()
                                .unwrap()
                                .get(&wiring.sensors[0].id)
                                .copied()
                                .unwrap_or_default();
                            sensor.transfer(write, read_len, value)
                        } else {
                            (false, vec![])
                        };
                        let id = scalar(request, 1).unwrap_or(0);
                        if bus_reply(&mut s, Bus::I2c, id, ack, &data).is_err() {
                            return;
                        }
                    }
                    if let Some(transfer) = nested(request, 3) {
                        for lcd in &mut lcds {
                            lcd.transfer(transfer);
                        }
                        // Writes need no answer. The panel has no MISO wire, so a read
                        // is answered as an undriven line.
                        if scalar(transfer, 4).unwrap_or(0) != 0 {
                            let id = scalar(request, 1).unwrap_or(0);
                            if bus_reply(&mut s, Bus::Spi, id, false, &[]).is_err() {
                                return;
                            }
                        }
                    }
                }
                if topic == "SIM/CLOCK" {
                    clock.store(scalar(&payload, 1).unwrap_or(0), Ordering::Relaxed);
                }
                if let Some(gpio) = nested(&payload, 3) {
                    let pin = scalar(gpio, 1).unwrap_or(0) as u8;
                    let on = scalar(gpio, 2).unwrap_or(0) != 0;
                    for lcd in &mut lcds {
                        lcd.pin_changed(pin, on);
                    }
                    for (id, led_pin) in &wiring.leds {
                        if *led_pin == pin
                            && tx
                                .send_blocking(SimulationEvent::led(id.clone(), on))
                                .is_err()
                        {
                            return;
                        }
                    }
                }
                // Clock messages keep arriving while the bus is idle, so the last
                // write of a picture is always shown.
                for (id, frame) in lcds.iter_mut().filter_map(Lcd::poll_frame) {
                    if tx
                        .send_blocking(SimulationEvent::display(id, frame))
                        .is_err()
                    {
                        return;
                    }
                }
            }
        });
        Ok(rx)
    }
    fn set_sensor(&mut self, id: &str, reading: crate::domain::sht31::Reading) -> io::Result<()> {
        if !reading.temperature.is_finite() || !reading.humidity.is_finite() {
            return Err(io::Error::other("Invalid sensor reading"));
        }
        self.sensor_readings
            .lock()
            .unwrap()
            .insert(id.into(), reading);
        Ok(())
    }
    fn is_running(&self) -> bool {
        self.process.is_some()
    }
    fn set_button(&mut self, id: &str, pressed: bool) -> io::Result<()> {
        let pin = *self
            .button_pins
            .get(id)
            .ok_or_else(|| io::Error::other("Button is not wired to GPIO and GND"))?;
        let held = pressed
            || self
                .pressed_buttons
                .iter()
                .any(|other| other != id && self.button_pins.get(other) == Some(&pin));
        let mut socket = self.gpio.lock().unwrap();
        if let Some(s) = socket.as_mut() {
            let mut drive = vec![];
            fld(1, pin as u64, &mut drive);
            fld(2, (!held) as u64, &mut drive);
            let mut msg = vec![];
            fld(
                1,
                self.clock
                    .load(Ordering::Relaxed)
                    .saturating_add(20_000_000),
                &mut msg,
            );
            bytes(6, &drive, &mut msg);
            send(s, &msg)?;
            if pressed {
                self.pressed_buttons.insert(id.into());
            } else {
                self.pressed_buttons.remove(id);
            }
        } else {
            return Err(io::Error::other("Start simulation before using the button"));
        }
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        *self.gpio.lock().unwrap() = None;
    }
}
impl Drop for EspEmulator {
    fn drop(&mut self) {
        self.stop();
    }
}
