//! End-to-end check of chip reset, of two simulations running at the same time, of cleanup
//! after a killed app, and of what is reported when esp-emu fails, using the bundled C6 firmware and the real esp-emu adapter.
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
            self.serial.extend(event.ended);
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
/// The process IDs of every esp-emu running this firmware file.
fn emulators(firmware: &std::path::Path) -> Vec<String> {
    let firmware = firmware.to_string_lossy();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|process| {
            let line = std::fs::read(process.path().join("cmdline")).unwrap_or_default();
            let line = String::from_utf8_lossy(&line);
            line.starts_with("esp-emu\0") && line.contains(&*firmware)
        })
        .filter_map(|process| process.file_name().into_string().ok())
        .collect()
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
    check(
        started.len() == 1,
        "the second app did not start one simulation",
    )?;
    check(
        emulators(firmware).is_empty(),
        "a killed app left esp-emu running",
    )?;
    Ok(())
}
/// Every way esp-emu can fail must say so, and why.
fn check_failures(firmware: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut crashing = Session::start(firmware)?;
    crashing.wait(BOOTED, 1)?;
    for id in emulators(firmware) {
        std::process::Command::new("kill")
            .args(["-9", &id])
            .status()?;
    }
    crashing.wait("esp-emu stopped unexpectedly: it gave no reason", 1)?;

    // The chip ID in the image header, set to the ESP32-S3's.
    let mut other_chip = std::fs::read(firmware)?;
    other_chip[12..14].copy_from_slice(&[9, 0]);
    std::fs::write(firmware, other_chip)?;
    Session::start(firmware)?.wait("chip_id mismatch", 1)?;

    let tools = std::env::temp_dir().join(format!("lifecycle-tools-{}", std::process::id()));
    std::fs::create_dir(&tools)?;
    let result = check_versions(firmware, &tools);
    std::fs::remove_dir_all(&tools)?;
    result
}
/// Runs this probe again with only `tools` on PATH: empty, then with an old esp-emu.
fn check_versions(
    firmware: &std::path::Path,
    tools: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let refusal = || -> std::io::Result<String> {
        let output = std::process::Command::new(std::env::current_exe()?)
            .arg(firmware)
            .env("PATH", tools)
            .output()?;
        Ok(String::from_utf8_lossy(&output.stderr).into_owned())
    };
    check(
        refusal()?.contains("esp-emu is not on PATH"),
        "a missing esp-emu was not reported",
    )?;
    let old = tools.join("esp-emu");
    std::fs::write(&old, "#!/bin/sh\necho esp-emu 1.6.9\n")?;
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755))?;
    check(
        refusal()?.contains("found 1.6.9"),
        "an old esp-emu was not refused",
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
    let result = run(&firmware)
        .and_then(|()| check_killed_app(&firmware))
        .and_then(|()| check_failures(&firmware));
    std::fs::remove_file(&firmware)?;
    result?;
    println!(
        "Lifecycle verified: parallel simulations, reset, rebuilt firmware, killed app, reported failures"
    );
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
