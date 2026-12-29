//! End-to-end check of chip reset, of two simulations running at the same time, and of
//! cleanup after a killed app, using the bundled C6 firmware and the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{SimulationEvent, Simulator};
use infrastructure::emulator::EspEmulator;
use std::time::{Duration, Instant};

const BOOTED: &str = "C6_DEMO_READY";

struct Session {
    emulator: EspEmulator,
    events: async_channel::Receiver<SimulationEvent>,
    serial: Vec<String>,
}
impl Session {
    fn start(firmware: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut emulator = EspEmulator::default();
        let events = emulator.start(firmware, domain::Layout::default().wiring()?)?;
        Ok(Self {
            emulator,
            events,
            serial: vec![],
        })
    }
    fn count(&mut self, text: &str) -> usize {
        while let Ok(event) = self.events.try_recv() {
            self.serial.push(event.serial);
        }
        self.serial.iter().filter(|l| l.contains(text)).count()
    }
    fn wait(&mut self, text: &str, times: usize) -> Result<(), String> {
        let start = Instant::now();
        while self.count(text) < times {
            if start.elapsed() > Duration::from_secs(6) {
                return Err(format!("no {text} number {times}; log: {:#?}", self.serial));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}
fn check(ok: bool, failure: &str) -> Result<(), String> {
    ok.then_some(()).ok_or_else(|| failure.into())
}
/// How many esp-emu processes run this firmware file.
fn emulators(firmware: &std::path::Path) -> usize {
    let firmware = firmware.to_string_lossy();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|process| std::fs::read(process.path().join("cmdline")).ok())
        .map(|line| String::from_utf8_lossy(&line).into_owned())
        .filter(|line| line.starts_with("esp-emu\0") && line.contains(&*firmware))
        .count()
}
/// Runs this probe again as an app holding a simulation open, and kills it.
fn check_killed_app(firmware: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = std::process::Command::new(std::env::current_exe()?)
        .arg(firmware)
        .spawn()?;
    // Long enough for the simulation to be connected and running.
    std::thread::sleep(Duration::from_secs(1));
    let started = emulators(firmware);
    app.kill()?;
    app.wait()?;
    std::thread::sleep(Duration::from_millis(500));
    check(started == 1, "the second app did not start one simulation")?;
    check(
        emulators(firmware) == 0,
        "a killed app left esp-emu running",
    )?;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(firmware) = std::env::args_os().nth(1) {
        let _session = Session::start(firmware.as_ref())?;
        std::thread::sleep(Duration::from_secs(30));
        return Ok(());
    }
    let built = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/c6-gpio-demo/target/c6-gpio-demo.bin");
    // A copy, so that the check can change it.
    let firmware = std::env::temp_dir().join(format!("lifecycle-{}.bin", std::process::id()));
    std::fs::copy(built, &firmware)?;
    let result = run(&firmware).and_then(|()| check_killed_app(&firmware));
    std::fs::remove_file(&firmware)?;
    result?;
    println!("Lifecycle verified: parallel simulations, reset, rebuilt firmware, killed app");
    Ok(())
}
fn run(firmware: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    check(
        !EspEmulator::default().reset(),
        "reset without a simulation claimed to work",
    )?;
    let mut first = Session::start(firmware)?;
    let mut second = Session::start(firmware)?;
    first.wait(BOOTED, 1)?;
    second.wait(BOOTED, 1)?;

    first.emulator.set_button("button", true)?;
    first.wait("BUTTON:pressed", 1)?;
    for boots in 2..=3 {
        check(first.emulator.reset(), "reset refused")?;
        first.wait(BOOTED, boots)?;
        // Held across the reset, so the new boot finds it pressed.
        first.wait("BUTTON:pressed", boots)?;
    }
    first.emulator.set_button("button", false)?;
    first.wait("BUTTON:released", 1)?;
    check(
        second.count(BOOTED) == 1 && second.count("BUTTON") == 0,
        "one simulation affected the other",
    )?;

    std::fs::File::open(firmware)?.set_modified(std::time::SystemTime::now())?;
    check(!first.emulator.reset(), "reset would run outdated firmware")?;
    first.emulator.stop();
    second.emulator.stop();
    check(!first.emulator.reset(), "reset after stop claimed to work")?;
    Ok(())
}
