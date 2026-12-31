//! The ESP32-C6 that gives an ESP32-P4 board its Wi-Fi: a second esp-emu, which runs
//! Espressif's ESP-Hosted firmware and is joined to the first by the board's SDIO bus.
use crate::application::SimulationEvent;
use std::{
    fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

/// The access point in the emulator. It is on this computer only, so this is no secret.
const SSID: &str = "ESP-Studio";
const PASSWORD: &str = "esp-studio";
/// The firmware is `.2` here and reaches the outside through this computer.
const NETWORK: &str = "user,net=10.0.2.0/24";
const START_LIMIT: Duration = Duration::from_secs(10);

pub(super) struct Coprocessor {
    process: Child,
    /// Holds the socket that is the SDIO bus.
    folder: PathBuf,
}
impl Coprocessor {
    /// Starts it from its firmware in `images`, and has `host` connect to it. It resets when
    /// the host's firmware pulls `reset_pin` low.
    pub(super) fn start(
        images: &Path,
        reset_pin: u8,
        host: &mut Command,
        events: async_channel::Sender<SimulationEvent>,
    ) -> io::Result<Self> {
        let folder = new_folder()?;
        let socket = folder.join("sdio");
        let mut command = Command::new("esp-emu");
        command
            .args(["--chip", "esp32c6", "--net", NETWORK])
            .args(["--wifi-ssid", SSID, "--wifi-password", PASSWORD])
            .arg("--firmware")
            .arg(images.join("esp-hosted-c6.bin"))
            // It stands in for functions of the closed Wi-Fi library, which it finds by name.
            .arg("--elf")
            .arg(images.join("esp-hosted-c6.elf"))
            .arg("--hosted")
            .arg(format!("bridge:slave:{}", socket.display()))
            .env("RUST_LOG", "warn")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(target_os = "linux")]
        super::emulator::die_with_parent(&mut command);
        let process = command.spawn().inspect_err(|_| {
            let _ = fs::remove_dir(&folder);
        })?;
        let mut coprocessor = Self { process, folder };
        coprocessor.report_failures(events);
        // The host gives up if nobody listens yet.
        let start = Instant::now();
        while !socket.exists() {
            if coprocessor.process.try_wait()?.is_some() || start.elapsed() > START_LIMIT {
                return Err(io::Error::other("The ESP32-C6 did not start"));
            }
            thread::sleep(Duration::from_millis(5));
        }
        host.arg("--hosted")
            .arg(format!("bridge:host:{}", socket.display()))
            .args(["--hosted-reset-gpio", &reset_pin.to_string()]);
        Ok(coprocessor)
    }
    /// Shows what goes wrong, such as a server that cannot be reached, among the messages of
    /// the firmware. Reads to the end, so that esp-emu never blocks on a full pipe.
    fn report_failures(&mut self, events: async_channel::Sender<SimulationEvent>) {
        let Some(log) = self.process.stderr.take() else {
            return;
        };
        thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(log).lines().map_while(Result::ok) {
                // The firmware tries again and again.
                if line != last && is_failure(&line) {
                    let _ = events.send_blocking(SimulationEvent::serial(format!("C6: {line}")));
                    last = line;
                }
            }
        });
    }
}
impl Drop for Coprocessor {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn is_failure(line: &str) -> bool {
    ["Error", "error:", "[ERROR"]
        .iter()
        .any(|start| line.starts_with(start))
        || line.contains("user-net: ") && line.contains(" failed: ")
        || line.contains("panicked")
}

/// A folder that only this user can open.
fn new_folder() -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let parent = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    loop {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = parent.join(format!("esp-sim-{}-{number}", std::process::id()));
        match fs::DirBuilder::new().mode(0o700).create(&folder) {
            // Left by an earlier process with this number.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result.map(|()| folder),
        }
    }
}
