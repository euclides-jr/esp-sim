//! Parts that esp-emu runs itself: placed by a board file, and operated over its control
//! channel while the firmware runs.
use crate::{application::SimulationEvent, domain::Wiring};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
};

/// A board file that exists until esp-emu has read it.
struct BoardFile(PathBuf);
impl BoardFile {
    fn write(board: &serde_json::Value) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "esp-sim-{}-{}.json",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let file = Self(std::env::temp_dir().join(name));
        std::fs::write(&file.0, board.to_string())?;
        Ok(file)
    }
}
impl Drop for BoardFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The parts of one circuit.
pub(super) struct Parts {
    file: BoardFile,
    /// Component IDs may hold spaces, which commands cannot, so parts get their own names.
    names: HashMap<String, String>,
}
/// Turns knobs in a running simulation, without waiting for it. Closes when dropped.
pub(super) struct Controls {
    names: HashMap<String, String>,
    turns: mpsc::Sender<(String, u8)>,
}
impl Parts {
    /// None if the circuit has no parts for esp-emu to run.
    pub(super) fn new(modules: &Path, wiring: &Wiring) -> io::Result<Option<Self>> {
        if wiring.knobs.is_empty() {
            return Ok(None);
        }
        // A relative module path would be taken from the board file's folder.
        let modules = std::path::absolute(modules)?;
        let mut parts = serde_json::Map::new();
        let mut names = HashMap::new();
        for (index, (id, pin)) in wiring.knobs.iter().enumerate() {
            let name = format!("knob{index}");
            parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("potentiometer.wasm"),
                    "pins": { "W": pin },
                }),
            );
            names.insert(id.clone(), name);
        }
        let file = BoardFile::write(&serde_json::json!({ "parts": parts }))?;
        Ok(Some(Self { file, names }))
    }
    pub(super) fn add_to(&self, command: &mut Command) {
        command
            .arg("--cosim-board")
            .arg(&self.file.0)
            .args(["--control-tcp", "127.0.0.1:0"]);
    }
    /// Takes commands as soon as esp-emu announces its control channel, which it does
    /// after reading the board file.
    pub(super) fn control(
        self,
        address: mpsc::Receiver<SocketAddr>,
        events: async_channel::Sender<SimulationEvent>,
    ) -> Controls {
        let (turns, waiting) = mpsc::channel();
        let file = self.file;
        thread::spawn(move || {
            // Without an address esp-emu has exited, which its log explains.
            let address = address.recv();
            drop(file);
            if let Ok(address) = address
                && let Err(error) = send_turns(address, waiting, &events)
            {
                let _ = events.send_blocking(SimulationEvent::serial(format!(
                    "Lost control of the knobs: {error}"
                )));
            }
        });
        Controls {
            names: self.names,
            turns,
        }
    }
}
impl Controls {
    pub(super) fn turn(&self, id: &str, percent: u8) {
        if let Some(name) = self.names.get(id) {
            let _ = self.turns.send((name.clone(), percent));
        }
    }
}
fn send_turns(
    address: SocketAddr,
    waiting: mpsc::Receiver<(String, u8)>,
    events: &async_channel::Sender<SimulationEvent>,
) -> io::Result<()> {
    let mut channel = TcpStream::connect(address)?;
    channel.set_nodelay(true)?;
    let mut replies = BufReader::new(channel.try_clone()?);
    while let Ok(first) = waiting.recv() {
        // Only the latest position of each knob matters.
        let latest: HashMap<_, _> = std::iter::once(first).chain(waiting.try_iter()).collect();
        for (name, percent) in latest {
            channel.write_all(format!("part {name} input set:position={percent}\n").as_bytes())?;
            let mut reply = String::new();
            if replies.read_line(&mut reply)? == 0 {
                return Ok(());
            }
            if reply.starts_with("err") {
                let _ = events.send_blocking(SimulationEvent::serial(reply.trim().into()));
            }
        }
    }
    Ok(())
}
