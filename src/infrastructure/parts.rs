//! Parts that esp-emu runs itself: placed by a board file, and operated over its control
//! channel while the firmware runs.
use crate::{
    application::SimulationEvent,
    domain::{AnalogSource, Wiring},
};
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

/// Nets from here up join parts to one another; lower numbers are GPIOs.
const FIRST_PART_NET: usize = 64;
/// What an ADC input wired to 3V3 reads.
const SUPPLY_MILLIVOLTS: u32 = 3300;

/// A value to give a part: its name, what to set, and to what.
type Setting = (String, &'static str, u32);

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
    /// Set once, when the simulation starts.
    initial: Vec<Setting>,
}
/// Turns knobs in a running simulation, without waiting for it. Closes when dropped.
pub(super) struct Controls {
    names: HashMap<String, String>,
    settings: mpsc::Sender<Setting>,
}
impl Parts {
    /// None if the circuit has no parts for esp-emu to run.
    pub(super) fn new(modules: &Path, wiring: &Wiring) -> io::Result<Option<Self>> {
        if wiring.knobs.is_empty() && wiring.adcs.is_empty() {
            return Ok(None);
        }
        // A relative module path would be taken from the board file's folder.
        let modules = std::path::absolute(modules)?;
        let mut parts = serde_json::Map::new();
        let mut names = HashMap::new();
        let mut knob_nets = vec![];
        for (index, knob) in wiring.knobs.iter().enumerate() {
            let name = format!("knob{index}");
            let net = knob.pin.map_or(FIRST_PART_NET + index, usize::from);
            parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("potentiometer.wasm"),
                    "pins": { "W": net },
                }),
            );
            knob_nets.push((&knob.id, net, vec![name.clone()]));
            names.insert(knob.id.clone(), name);
        }
        let mut initial = vec![];
        for (index, adc) in wiring.adcs.iter().enumerate() {
            let name = format!("adc{index}");
            let mut pins = serde_json::json!({ "SCL": adc.scl, "SDA": adc.sda });
            let inputs = [("A0", "a0"), ("A1", "a1"), ("A2", "a2"), ("A3", "a3")];
            for (source, (pin, setting)) in adc.inputs.iter().zip(inputs) {
                match source {
                    AnalogSource::Ground => {}
                    AnalogSource::Supply => {
                        initial.push((name.clone(), setting, SUPPLY_MILLIVOLTS));
                    }
                    AnalogSource::Knob(id) => {
                        // A knob without power drives nothing, so it has no net.
                        let knob = knob_nets.iter_mut().find(|(knob, ..)| *knob == id);
                        if let Some((_, net, members)) = knob {
                            pins[pin] = (*net).into();
                            if !members.contains(&name) {
                                members.push(name.clone());
                            }
                        }
                    }
                }
            }
            parts.insert(
                name,
                serde_json::json!({
                    "module": modules.join("ads1115.wasm"),
                    "pins": pins,
                    "addr": adc.address,
                }),
            );
        }
        let wires: Vec<_> = knob_nets
            .iter()
            .filter(|(.., members)| members.len() > 1)
            .map(|(_, net, members)| {
                serde_json::json!({ "type": "net", "net": net, "parts": members })
            })
            .collect();
        let file = BoardFile::write(&serde_json::json!({ "parts": parts, "wires": wires }))?;
        Ok(Some(Self {
            file,
            names,
            initial,
        }))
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
        let (settings, waiting) = mpsc::channel();
        for setting in self.initial {
            let _ = settings.send(setting);
        }
        let file = self.file;
        thread::spawn(move || {
            // Without an address esp-emu has exited, which its log explains.
            let address = address.recv();
            drop(file);
            if let Ok(address) = address
                && let Err(error) = send_settings(address, waiting, &events)
            {
                let _ = events.send_blocking(SimulationEvent::serial(format!(
                    "Lost control of the parts: {error}"
                )));
            }
        });
        Controls {
            names: self.names,
            settings,
        }
    }
}
impl Controls {
    pub(super) fn turn(&self, id: &str, percent: u8) {
        if let Some(name) = self.names.get(id) {
            let _ = self
                .settings
                .send((name.clone(), "position", percent.into()));
        }
    }
}
fn send_settings(
    address: SocketAddr,
    waiting: mpsc::Receiver<Setting>,
    events: &async_channel::Sender<SimulationEvent>,
) -> io::Result<()> {
    let mut channel = TcpStream::connect(address)?;
    channel.set_nodelay(true)?;
    let mut replies = BufReader::new(channel.try_clone()?);
    while let Ok(first) = waiting.recv() {
        // Only the latest value of each setting matters.
        let latest: HashMap<_, _> = std::iter::once(first)
            .chain(waiting.try_iter())
            .map(|(name, setting, value)| ((name, setting), value))
            .collect();
        for ((name, setting), value) in latest {
            channel.write_all(format!("part {name} input set:{setting}={value}\n").as_bytes())?;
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
