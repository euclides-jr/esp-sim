//! Parts that esp-emu runs itself: placed by a board file, and operated over its control
//! channel while the firmware runs.
use crate::{
    application::SimulationEvent,
    domain::{AnalogSource, I2cBus, Wiring, sht31::Reading},
};
use std::{
    collections::{BTreeMap, HashMap},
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
const SUPPLY_MILLIVOLTS: f32 = 3300.;

/// A value to give a part: its name, what to set, and to what.
type Setting = (String, &'static str, f32);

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

/// What goes into a board file.
#[derive(Default)]
struct Board {
    parts: serde_json::Map<String, serde_json::Value>,
    /// The parts on each net where they have to hear one another.
    nets: BTreeMap<usize, Vec<String>>,
    /// How many nets have a number of their own instead of a GPIO's.
    part_nets: usize,
    /// The SCL and SDA nets of each switch channel in use.
    channels: BTreeMap<(String, u8), (usize, usize)>,
}
impl Board {
    fn new_net(&mut self) -> usize {
        self.part_nets += 1;
        FIRST_PART_NET + self.part_nets - 1
    }
    fn join(&mut self, net: usize, part: &str) {
        let parts = self.nets.entry(net).or_default();
        if !parts.iter().any(|other| other == part) {
            parts.push(part.into());
        }
    }
    /// The SCL and SDA nets for a part on this bus.
    fn bus(&mut self, bus: &I2cBus, part: &str) -> (usize, usize) {
        let (switch, channel) = match bus {
            I2cBus::Board { scl, sda } => return ((*scl).into(), (*sda).into()),
            I2cBus::Channel { switch, channel } => (switch, *channel),
        };
        let key = (switch.clone(), channel);
        let (scl, sda) = match self.channels.get(&key) {
            Some(nets) => *nets,
            None => {
                let nets = (self.new_net(), self.new_net());
                self.channels.insert(key, nets);
                nets
            }
        };
        self.join(scl, part);
        self.join(sda, part);
        (scl, sda)
    }
    fn into_json(self) -> serde_json::Value {
        let wires: Vec<_> = self
            .nets
            .iter()
            .filter(|(_, parts)| parts.len() > 1)
            .map(|(net, parts)| serde_json::json!({ "type": "net", "net": net, "parts": parts }))
            .collect();
        serde_json::json!({ "parts": self.parts, "wires": wires })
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
/// Operates the parts of a running simulation, without waiting for it. Closes when dropped.
pub(super) struct Controls {
    names: HashMap<String, String>,
    settings: mpsc::Sender<Setting>,
}
impl Parts {
    /// None if the circuit has no parts for esp-emu to run.
    pub(super) fn new(modules: &Path, wiring: &Wiring) -> io::Result<Option<Self>> {
        if wiring.knobs.is_empty()
            && wiring.sensors.is_empty()
            && wiring.adcs.is_empty()
            && wiring.switches.is_empty()
        {
            return Ok(None);
        }
        // A relative module path would be taken from the board file's folder.
        let modules = std::path::absolute(modules)?;
        let mut board = Board::default();
        let mut names = HashMap::new();
        let mut initial = vec![];
        let mut wipers = HashMap::new();
        for (index, knob) in wiring.knobs.iter().enumerate() {
            let name = format!("knob{index}");
            let net = match knob.pin {
                Some(pin) => pin.into(),
                None => board.new_net(),
            };
            board.join(net, &name);
            wipers.insert(&knob.id, net);
            board.parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("potentiometer.wasm"),
                    "pins": { "W": net },
                }),
            );
            names.insert(knob.id.clone(), name);
        }
        for (index, sensor) in wiring.sensors.iter().enumerate() {
            let name = format!("sensor{index}");
            let (scl, sda) = board.bus(&sensor.bus, &name);
            board.parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("sht31.wasm"),
                    "pins": { "SCL": scl, "SDA": sda },
                }),
            );
            names.insert(sensor.id.clone(), name);
        }
        for (index, adc) in wiring.adcs.iter().enumerate() {
            let name = format!("adc{index}");
            let (scl, sda) = board.bus(&adc.bus, &name);
            let mut pins = serde_json::json!({ "SCL": scl, "SDA": sda });
            let inputs = [("A0", "a0"), ("A1", "a1"), ("A2", "a2"), ("A3", "a3")];
            for (source, (pin, setting)) in adc.inputs.iter().zip(inputs) {
                match source {
                    AnalogSource::Ground => {}
                    AnalogSource::Supply => {
                        initial.push((name.clone(), setting, SUPPLY_MILLIVOLTS));
                    }
                    AnalogSource::Knob(id) => {
                        // A knob without power drives nothing, so it has no net.
                        if let Some(net) = wipers.get(id) {
                            pins[pin] = (*net).into();
                            board.join(*net, &name);
                        }
                    }
                }
            }
            board.parts.insert(
                name,
                serde_json::json!({
                    "module": modules.join("ads1115.wasm"),
                    "pins": pins,
                    "addr": adc.address,
                }),
            );
        }
        // Last, when it is known which channels are in use.
        for (index, switch) in wiring.switches.iter().enumerate() {
            let name = format!("switch{index}");
            let mut pins = serde_json::json!({ "SCL": switch.scl, "SDA": switch.sda });
            for ((id, channel), (scl, sda)) in board.channels.clone() {
                if id == switch.id {
                    pins[format!("SC{channel}")] = scl.into();
                    pins[format!("SD{channel}")] = sda.into();
                    board.join(scl, &name);
                    board.join(sda, &name);
                }
            }
            board.parts.insert(
                name,
                serde_json::json!({
                    "module": modules.join("tca9548a.wasm"),
                    "pins": pins,
                    "addr": switch.address,
                }),
            );
        }
        let file = BoardFile::write(&board.into_json())?;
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
        self.set(id, "position", percent.into());
    }
    pub(super) fn sense(&self, id: &str, reading: Reading) {
        self.set(id, "temperature", reading.temperature);
        self.set(id, "humidity", reading.humidity);
    }
    fn set(&self, id: &str, setting: &'static str, value: f32) {
        if let Some(name) = self.names.get(id) {
            let _ = self.settings.send((name.clone(), setting, value));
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
