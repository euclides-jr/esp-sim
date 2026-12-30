use super::{
    lcd::Lcd,
    parts::{Controls, Parts},
    protocol::*,
};
use crate::application::{SimulationEvent, Simulator};
use std::{
    io::{self, BufRead},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStderr, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::SystemTime,
};

/// How far ahead of the last heartbeat to schedule an input, so that it is not late.
const INPUT_DELAY_NS: u64 = 20_000_000;

struct Led {
    id: String,
    pin: u8,
    light: crate::domain::light::Light,
    shown: Option<f32>,
}
impl Led {
    /// The LED's brightness, if it changed since the last call.
    fn poll(&mut self) -> Option<(String, f32)> {
        let brightness = self.light.brightness();
        (self.shown.replace(brightness) != Some(brightness)).then(|| (self.id.clone(), brightness))
    }
}

/// The firmware file as it was when the emulator read it into flash.
struct LoadedFirmware {
    path: PathBuf,
    modified: Option<SystemTime>,
}
impl LoadedFirmware {
    fn new(path: &Path) -> Self {
        Self {
            path: path.into(),
            modified: modified(path),
        }
    }
    fn is_current(&self) -> bool {
        self.modified.is_some() && self.modified == modified(&self.path)
    }
}
fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|file| file.modified()).ok()
}

/// Has the kernel kill the child when this process ends in a way that skips `Drop`, such
/// as a crash or a signal. It is tied to the thread that spawns the child, so start
/// simulations from one that lives as long as the app.
#[cfg(target_os = "linux")]
fn die_with_parent(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let parent = std::process::id();
    // SAFETY: runs between fork and exec, where only async-signal-safe calls are allowed.
    // prctl and getppid are plain system calls, and neither error path allocates.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(io::Error::last_os_error());
            }
            // The parent may have died before the request was in place.
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

/// What esp-emu announces in its log once it is ready.
struct Announced {
    /// The co-simulation address, or esp-emu's last words if it exits before that.
    cosim: mpsc::Receiver<Result<SocketAddr, String>>,
    control: mpsc::Receiver<SocketAddr>,
}
/// Reads esp-emu's log to its end, so that it never blocks on a full pipe.
fn follow_log(stderr: ChildStderr) -> Announced {
    let (tx, cosim) = mpsc::channel();
    let (control_tx, control) = mpsc::channel();
    thread::spawn(move || {
        let mut last = String::from("esp-emu exited");
        for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(address) = address_after(&line, "tcp: listening on ") {
                let _ = tx.send(Ok(address));
            }
            if let Some(address) = address_after(&line, "control channel listening on ") {
                let _ = control_tx.send(address);
            }
            if !line.trim().is_empty() {
                last = line;
            }
        }
        let _ = tx.send(Err(last));
    });
    Announced { cosim, control }
}
fn address_after(line: &str, announcement: &str) -> Option<SocketAddr> {
    let (_, address) = line.split_once(announcement)?;
    address.trim().parse().ok()
}

#[derive(Default)]
pub struct EspEmulator {
    sensor_readings: Arc<Mutex<std::collections::HashMap<String, crate::domain::sht31::Reading>>>,
    button_pins: std::collections::HashMap<String, u8>,
    pressed_buttons: std::collections::HashSet<String>,
    gpio: Arc<Mutex<Option<TcpStream>>>,
    clock: Arc<AtomicU64>,
    knob_positions: std::collections::HashMap<String, u8>,
    controls: Option<Controls>,
    /// Where the modules of the parts that esp-emu runs are.
    part_modules: PathBuf,
    process: Option<Child>,
    firmware: Option<LoadedFirmware>,
}
impl EspEmulator {
    pub fn new(part_modules: PathBuf) -> Self {
        let mut emulator = Self::default();
        emulator.part_modules = part_modules;
        emulator
    }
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
        let mut command = Command::new("esp-emu");
        command
            .args(["--chip", "esp32c6", "--cosim-tcp", "127.0.0.1:0"])
            // The chosen port is only announced in the log, at this level.
            .env("RUST_LOG", "info")
            .arg("--firmware")
            .arg(firmware)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let parts = Parts::new(&self.part_modules, &wiring)?;
        if let Some(parts) = &parts {
            parts.add_to(&mut command);
        }
        #[cfg(target_os = "linux")]
        die_with_parent(&mut command);
        let mut child = command.spawn()?;
        self.gpio = Arc::new(Mutex::new(None));
        self.clock = Arc::new(AtomicU64::new(0));
        self.button_pins = wiring.buttons.iter().cloned().collect();
        self.pressed_buttons.clear();
        self.firmware = Some(LoadedFirmware::new(firmware));
        let stdout = child.stdout.take().unwrap();
        let announced = follow_log(child.stderr.take().unwrap());
        self.process = Some(child);
        let (tx, rx) = async_channel::unbounded::<SimulationEvent>();
        let logs = tx.clone();
        self.controls = parts.map(|parts| parts.control(announced.control, tx.clone()));
        if let Some(controls) = &self.controls {
            for (id, percent) in &self.knob_positions {
                controls.turn(id, *percent);
            }
        }
        thread::spawn(move || {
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
            let connection = announced
                .cosim
                .recv()
                .unwrap_or_else(|closed| Err(closed.to_string()))
                .and_then(|address| TcpStream::connect(address).map_err(|e| e.to_string()));
            let mut s = match connection {
                Ok(s) => s,
                Err(error) => {
                    let _ = tx.send_blocking(SimulationEvent::serial(format!(
                        "Co-simulation connection failed: {error}"
                    )));
                    return;
                }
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
            let mut leds: Vec<_> = wiring
                .leds
                .iter()
                .map(|(id, pin)| Led {
                    id: id.clone(),
                    pin: *pin,
                    light: crate::domain::light::Light::new(initial_levels & (1u64 << pin) != 0),
                    shown: None,
                })
                .collect();
            *gpio.lock().unwrap() = s.try_clone().ok();
            let _ = tx.send_blocking(SimulationEvent::started());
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
                // Time starts over at a chip reset.
                if topic == "SIM/CLOCK" || topic == "SIM/RESET" {
                    clock.store(scalar(&payload, 1).unwrap_or(0), Ordering::Relaxed);
                }
                if let Some(reset) = nested(&payload, 9) {
                    let levels = scalar(reset, 1).unwrap_or(0);
                    for lcd in &mut lcds {
                        lcd.chip_reset(levels);
                    }
                    for led in &mut leds {
                        led.light.set_level(levels & (1u64 << led.pin) != 0);
                    }
                }
                if let Some(pwm) = nested(&payload, 12) {
                    let pin = scalar(pwm, 1).unwrap_or(0) as u8;
                    let period = scalar(pwm, 2).unwrap_or(0);
                    let high = scalar(pwm, 3).unwrap_or(0);
                    for lcd in &mut lcds {
                        lcd.pwm_changed(pin, period, high);
                    }
                    for led in leds.iter_mut().filter(|led| led.pin == pin) {
                        led.light.set_pwm(period, high);
                    }
                }
                if let Some(gpio) = nested(&payload, 3) {
                    let pin = scalar(gpio, 1).unwrap_or(0) as u8;
                    let on = scalar(gpio, 2).unwrap_or(0) != 0;
                    for lcd in &mut lcds {
                        lcd.pin_changed(pin, on);
                    }
                    for led in leds.iter_mut().filter(|led| led.pin == pin) {
                        led.light.set_level(on);
                    }
                }
                for (id, brightness) in leds.iter_mut().filter_map(Led::poll) {
                    if tx
                        .send_blocking(SimulationEvent::led(id, brightness))
                        .is_err()
                    {
                        return;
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
    fn set_knob(&mut self, id: &str, percent: u8) {
        let percent = percent.min(100);
        self.knob_positions.insert(id.into(), percent);
        if let Some(controls) = &self.controls {
            controls.turn(id, percent);
        }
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
                    .saturating_add(INPUT_DELAY_NS),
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
    fn reset(&mut self) -> bool {
        let exited = !matches!(self.process.as_mut().map(Child::try_wait), Some(Ok(None)));
        // A reset keeps what is in flash, so rebuilt firmware needs a new emulator.
        let rebuilt = !self
            .firmware
            .as_ref()
            .is_some_and(LoadedFirmware::is_current);
        if exited || rebuilt {
            return false;
        }
        let release = self.clock.load(Ordering::Relaxed) + INPUT_DELAY_NS;
        let mut socket = self.gpio.lock().unwrap();
        socket.as_mut().is_some_and(|s| {
            drive_en(s, 0, false)
                .and_then(|()| drive_en(s, release, true))
                .is_ok()
        })
    }
    fn stop(&mut self) {
        if let Some(mut child) = self.process.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        *self.gpio.lock().unwrap() = None;
        self.controls = None;
    }
}
impl Drop for EspEmulator {
    fn drop(&mut self) {
        self.stop();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_port_in_the_log() {
        let line = "[INFO  cosim] tcp: listening on 127.0.0.1:38007";
        assert_eq!(
            address_after(line, "tcp: listening on "),
            Some(SocketAddr::from(([127, 0, 0, 1], 38007)))
        );
        let control = "[INFO  cli::run] control channel listening on 127.0.0.1:34345";
        assert_eq!(address_after(control, "tcp: listening on "), None);
    }
}
