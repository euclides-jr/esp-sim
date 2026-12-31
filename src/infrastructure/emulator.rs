use super::clock::ClockHold;
use super::{controls::Controls, coprocessor::Coprocessor, dsi, lcd, parts::Parts, protocol::*};
use crate::application::{Pace, SimulationEvent, Simulator};
use std::{
    io::{self, BufRead},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStderr, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime},
};

/// How far ahead of the last heartbeat to schedule an input, so that it is not late.
const INPUT_DELAY_NS: u64 = 20_000_000;
/// How long a reset takes while the clock is held. The last heartbeat is then at most 1 ms old.
const HELD_RESET_NS: u64 = 2_000_000;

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
pub(super) fn die_with_parent(command: &mut Command) {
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

/// The oldest esp-emu with everything used here.
const MIN_VERSION: [u32; 3] = [1, 7, 0];

fn check_version() -> io::Result<()> {
    let needed = MIN_VERSION.map(|number| number.to_string()).join(".");
    let output = Command::new("esp-emu")
        .arg("--version")
        .output()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => io::Error::other(format!(
                "esp-emu is not on PATH; install version {needed} or newer"
            )),
            _ => io::Error::other(format!("Could not run esp-emu: {error}")),
        })?;
    let output = String::from_utf8_lossy(&output.stdout);
    match version(&output) {
        Some(found) if found >= MIN_VERSION => Ok(()),
        found => {
            let found = found.map_or("an unknown version".into(), |found| {
                found.map(|number| number.to_string()).join(".")
            });
            Err(io::Error::other(format!(
                "esp-emu {needed} or newer is needed; found {found}"
            )))
        }
    }
}
/// The version in what `esp-emu --version` prints, without a suffix such as `-rc2`.
fn version(output: &str) -> Option<[u32; 3]> {
    let version = output
        .lines()
        .find_map(|line| line.strip_prefix("esp-emu "))?;
    let mut numbers = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|number| number.parse().ok());
    Some([numbers.next()??, numbers.next()??, numbers.next()??])
}

/// What esp-emu announces in its log once it is ready.
struct Announced {
    /// The co-simulation address, or esp-emu's last words if it exits before that.
    cosim: mpsc::Receiver<Result<SocketAddr, String>>,
    control: mpsc::Receiver<SocketAddr>,
}
/// The last error in the log if esp-emu is exiting.
fn last_words(
    cosim: &mpsc::Receiver<Result<SocketAddr, String>>,
    otherwise: impl std::fmt::Display,
) -> String {
    match cosim.recv_timeout(Duration::from_secs(1)) {
        Ok(Err(line)) => line,
        _ => otherwise.to_string(),
    }
}
/// Reads esp-emu's log to its end, so that it never blocks on a full pipe.
fn follow_log(stderr: ChildStderr, events: async_channel::Sender<SimulationEvent>) -> Announced {
    let (tx, cosim) = mpsc::channel();
    let (control_tx, control) = mpsc::channel();
    thread::spawn(move || {
        let mut last = String::from("it gave no reason");
        for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(address) = address_after(&line, "tcp: listening on ") {
                let _ = tx.send(Ok(address));
            }
            if let Some(address) = address_after(&line, "control channel listening on ") {
                let _ = control_tx.send(address);
            }
            if let Some(warning) = unplayed_rate(&line) {
                let _ = events.send_blocking(SimulationEvent::serial(warning));
            }
            if ["Error", "error:", "[ERROR"]
                .iter()
                .any(|start| line.starts_with(start))
                || line.contains("panicked")
            {
                last = line;
            }
        }
        let _ = tx.send(Err(last));
    });
    Announced { cosim, control }
}
/// A warning if this says that a speaker has moved to another sample rate, whose sound
/// esp-emu leaves out.
fn unplayed_rate(line: &str) -> Option<String> {
    let (_, change) = line.split_once("its sound moved from ")?;
    let (rates, _) = change.split_once(" Hz")?;
    let (old, new) = rates.split_once(" to ")?;
    Some(format!(
        "Sound at {new} Hz is not played: esp-emu keeps to the first rate, {old} Hz"
    ))
}
fn address_after(line: &str, announcement: &str) -> Option<SocketAddr> {
    let (_, address) = line.split_once(announcement)?;
    address.trim().parse().ok()
}

/// Connects the circuit to the chip. Returns the connection of everything but the color displays,
/// and the level of every pin.
fn join(
    address: SocketAddr,
    wiring: &crate::domain::Wiring,
    events: &async_channel::Sender<SimulationEvent>,
) -> io::Result<(TcpStream, u64)> {
    for route in &wiring.lcds {
        lcd::attach(address, route, events.clone())?;
    }
    if let Some(route) = &wiring.dsi {
        dsi::attach(address, route, events.clone())?;
    }
    let pins = |parts: &[(String, u8)]| parts.iter().map(|(_, pin)| *pin).collect::<Vec<_>>();
    let mut claims = vec![
        Claim::gpio(pins(&wiring.buttons), [], pins(&wiring.leds)),
        Claim::en(),
    ];
    let displays = wiring.displays.iter();
    claims.extend(displays.map(|oled| Claim::i2c(oled.address, oled.scl, oled.sda)));
    let mut stream = connect(address)?;
    let levels = register(&mut stream, "esp-sim", &claims)?;
    Ok((stream, levels))
}

#[derive(Default)]
pub struct EspEmulator {
    sensor_readings: std::collections::HashMap<String, crate::domain::reading::Reading>,
    button_pins: std::collections::HashMap<String, u8>,
    pressed_buttons: std::collections::HashSet<String>,
    gpio: Arc<Mutex<Option<TcpStream>>>,
    clock: Arc<AtomicU64>,
    knob_positions: std::collections::HashMap<String, u8>,
    controls: Option<Controls>,
    /// What runs now.
    wiring: crate::domain::Wiring,
    events: Option<async_channel::WeakSender<SimulationEvent>>,
    clock_hold: Option<ClockHold>,
    /// Where the modules of the parts that esp-emu runs are.
    part_modules: PathBuf,
    process: Option<Child>,
    /// The chip next to it that has the Wi-Fi, on a board with one.
    coprocessor: Option<Coprocessor>,
    /// Whether the computer plays the speakers.
    sound: Arc<AtomicBool>,
    firmware: Option<LoadedFirmware>,
}
impl EspEmulator {
    pub fn new(part_modules: PathBuf) -> Self {
        let mut emulator = Self::default();
        emulator.part_modules = part_modules;
        emulator
    }
    /// Sets the parts as the user left them.
    fn set_parts(&self) {
        if let Some(controls) = &self.controls {
            for (id, percent) in &self.knob_positions {
                controls.turn(id, *percent);
            }
            for (id, reading) in &self.sensor_readings {
                controls.sense(id, *reading);
            }
        }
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
        check_version()?;
        let mut command = Command::new("esp-emu");
        command
            // Its names for chips are Espressif's, in lower case and without the hyphen.
            .arg("--chip")
            .arg(wiring.board.chip().replace('-', "").to_lowercase())
            .args(["--cosim-tcp", "127.0.0.1:0"])
            // The chosen port is only announced in the log, at this level.
            .env("RUST_LOG", "info")
            .arg("--firmware")
            .arg(firmware)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if wiring.board.logs_over_usb() {
            command.args(["--console", "usb-jtag"]);
        }
        let parts = Parts::new(&self.part_modules, &wiring)?;
        let board = parts.add_to(&mut command)?;
        #[cfg(target_os = "linux")]
        let recordings = match &parts.speakers[..] {
            [] => None,
            speakers => Some(super::sound::Recordings::new(speakers, &mut command)?),
        };
        #[cfg(target_os = "linux")]
        die_with_parent(&mut command);
        let (tx, rx) = async_channel::unbounded::<SimulationEvent>();
        self.coprocessor = match wiring.board.wifi_reset() {
            Some(pin) => Some(Coprocessor::start(
                &self.part_modules,
                pin,
                &mut command,
                tx.clone(),
            )?),
            None => None,
        };
        let mut child = command.spawn()?;
        self.gpio = Arc::new(Mutex::new(None));
        self.clock = Arc::new(AtomicU64::new(0));
        self.button_pins = wiring.buttons.iter().cloned().collect();
        self.pressed_buttons.clear();
        self.firmware = Some(LoadedFirmware::new(firmware));
        let stdout = child.stdout.take().unwrap();
        let Announced { cosim, control } = follow_log(child.stderr.take().unwrap(), tx.clone());
        self.process = Some(child);
        #[cfg(target_os = "linux")]
        if let Some(recordings) = recordings {
            let failures = tx.clone();
            recordings.play(&self.sound, move |failure| {
                let _ = failures.send_blocking(SimulationEvent::serial(failure));
            });
        }
        let logs = tx.clone();
        self.controls = Some(parts.control(board, control, tx.clone()));
        self.set_parts();
        self.events = Some(tx.downgrade());
        self.wiring = wiring.clone();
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
        let gpio = self.gpio.clone();
        let clock = self.clock.clone();
        thread::spawn(move || {
            let connection = cosim
                .recv()
                .unwrap_or_else(|closed| Err(closed.to_string()))
                .and_then(|address| join(address, &wiring, &tx).map_err(|e| last_words(&cosim, e)));
            let (mut s, initial_levels) = match connection {
                Ok(joined) => joined,
                Err(error) => {
                    let reason = format!("Could not start the simulation: {error}");
                    let _ = tx.send_blocking(SimulationEvent::ended(reason));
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
            let mut oleds: Vec<_> = wiring
                .displays
                .iter()
                .map(|route| (route, crate::domain::ssd1306::Ssd1306::default()))
                .collect();
            while let Ok((topic, payload)) = read_frame(&mut s) {
                if let Some(request) = nested(&payload, 7) {
                    if let Some(transaction) = nested(request, 2) {
                        let read_len = scalar(transaction, 4).unwrap_or(0) as usize;
                        let write = nested(transaction, 3).unwrap_or(&[]);
                        let addr = scalar(transaction, 2).unwrap_or(0);
                        let oled = oleds
                            .iter_mut()
                            .find(|(route, _)| u64::from(route.address) == addr);
                        let (ack, data) = if let Some((route, display)) = oled {
                            display.write(write);
                            let _ = tx.send_blocking(SimulationEvent::display(
                                route.id.clone(),
                                display.frame(),
                            ));
                            (true, vec![0; read_len.min(4096)])
                        } else {
                            (false, vec![])
                        };
                        let id = scalar(request, 1).unwrap_or(0);
                        if bus_reply(&mut s, Bus::I2c, id, ack, &data).is_err() {
                            break;
                        }
                    }
                }
                // Time starts over at a chip reset.
                if topic == "SIM/CLOCK" || topic == "SIM/RESET" {
                    clock.store(scalar(&payload, 1).unwrap_or(0), Ordering::Relaxed);
                }
                if let Some(reset) = nested(&payload, 9) {
                    let levels = scalar(reset, 1).unwrap_or(0);
                    for led in &mut leds {
                        led.light.set_level(levels & (1u64 << led.pin) != 0);
                    }
                }
                if let Some(pwm) = nested(&payload, 12) {
                    let pin = scalar(pwm, 1).unwrap_or(0) as u8;
                    let period = scalar(pwm, 2).unwrap_or(0);
                    let high = scalar(pwm, 3).unwrap_or(0);
                    for led in leds.iter_mut().filter(|led| led.pin == pin) {
                        led.light.set_pwm(period, high);
                    }
                }
                if let Some(gpio) = nested(&payload, 3) {
                    let pin = scalar(gpio, 1).unwrap_or(0) as u8;
                    let on = scalar(gpio, 2).unwrap_or(0) != 0;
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
            }
            // Nobody listens any more if the user stopped it.
            let last_words = last_words(&cosim, "connection lost");
            let reason = format!("esp-emu stopped unexpectedly: {last_words}");
            let _ = tx.send_blocking(SimulationEvent::ended(reason));
        });
        Ok(rx)
    }
    fn set_sensor(&mut self, id: &str, reading: crate::domain::reading::Reading) -> io::Result<()> {
        if !reading.temperature.is_finite() || !reading.humidity.is_finite() {
            return Err(io::Error::other("Invalid sensor reading"));
        }
        self.sensor_readings.insert(id.into(), reading);
        if let Some(controls) = &self.controls {
            controls.sense(id, reading);
        }
        Ok(())
    }
    fn set_knob(&mut self, id: &str, percent: u8) {
        let percent = percent.min(100);
        self.knob_positions.insert(id.into(), percent);
        if let Some(controls) = &self.controls {
            controls.turn(id, percent);
        }
    }
    fn operate(&mut self, id: &str, action: crate::domain::module::Action) -> io::Result<()> {
        match &self.controls {
            Some(controls) if controls.operate(id, action) => Ok(()),
            Some(_) => Err(io::Error::other(format!("{id} is not fully wired"))),
            None => Err(io::Error::other(format!(
                "Start simulation before using {id}"
            ))),
        }
    }
    fn set_sound(&mut self, on: bool) {
        self.sound.store(on, Ordering::Relaxed);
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
                if self.clock_hold.is_some() {
                    0
                } else {
                    self.clock.load(Ordering::Relaxed) + INPUT_DELAY_NS
                },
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
    fn set_pace(&mut self, pace: Pace) -> io::Result<()> {
        let address = self.gpio.lock().unwrap().as_ref().map(TcpStream::peer_addr);
        let (Some(address), Some(events)) = (address, &self.events) else {
            return Err(io::Error::other("The simulation is not running"));
        };
        if pace == Pace::Normal {
            self.clock_hold = None;
        } else if let Some(hold) = &self.clock_hold {
            hold.set_pace(pace);
        } else {
            self.clock_hold = Some(ClockHold::new(address?, pace, events.clone()));
        }
        Ok(())
    }
    fn step(&mut self) {
        if let Some(hold) = &self.clock_hold {
            hold.step();
        }
    }
    fn rewire(&mut self, wiring: crate::domain::Wiring) -> bool {
        // These are on the co-simulation connection, which is set up once.
        let fixed = |wiring: &crate::domain::Wiring| crate::domain::Wiring {
            knobs: vec![],
            sensors: vec![],
            adcs: vec![],
            switches: vec![],
            codecs: vec![],
            modules: vec![],
            touches: vec![],
            ..wiring.clone()
        };
        if wiring == self.wiring {
            return true;
        }
        let (Some(controls), Ok(parts)) =
            (&mut self.controls, Parts::new(&self.part_modules, &wiring))
        else {
            return false;
        };
        if fixed(&wiring) != fixed(&self.wiring) || !parts.replace(controls) {
            return false;
        }
        self.wiring = wiring;
        self.set_parts();
        true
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
        let held_low = if self.clock_hold.is_some() {
            HELD_RESET_NS
        } else {
            INPUT_DELAY_NS
        };
        let release = self.clock.load(Ordering::Relaxed) + held_low;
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
        self.coprocessor = None;
        *self.gpio.lock().unwrap() = None;
        self.controls = None;
        self.clock_hold = None;
        self.events = None;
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
    fn warns_of_sound_that_is_left_out() {
        let line = "[WARN  cosim::part_sound] --part-wav amp: /dev/fd/4: its sound moved from 16000 to 48000 Hz, and the file keeps 16000 Hz; left out (said once)";
        assert_eq!(
            unplayed_rate(line).unwrap(),
            "Sound at 48000 Hz is not played: esp-emu keeps to the first rate, 16000 Hz"
        );
        assert_eq!(unplayed_rate("[INFO  cli::run] Starting emulation"), None);
    }
    #[test]
    fn reads_the_version_below_the_banner() {
        let banner = "   ESP32 series emulator · v1.7.0\n\nesp-emu 1.10.2-rc2\n";
        assert_eq!(version(banner), Some([1, 10, 2]));
        assert!([1, 10, 2] > MIN_VERSION);
        assert_eq!(version("esp-emu unknown"), None);
    }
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
