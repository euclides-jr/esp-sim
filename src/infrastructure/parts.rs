//! Parts that esp-emu runs itself, placed by a board file.
use super::controls::{self, Controls, Watched};
use crate::{
    application::SimulationEvent,
    domain::{AnalogSource, I2cBus, PartKind, Wiring},
};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    net::SocketAddr,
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

/// A board file that exists until esp-emu has read it.
pub(super) struct BoardFile(PathBuf);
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
    /// The nets that parts share.
    fn wires(&self) -> Vec<serde_json::Value> {
        self.nets
            .iter()
            .filter(|(_, parts)| parts.len() > 1)
            .map(|(net, parts)| serde_json::json!({ "type": "net", "net": net, "parts": parts }))
            .collect()
    }
}

/// The parts of one circuit.
pub(super) struct Parts {
    /// Of the board file: each part, and the wires between parts.
    parts: serde_json::Map<String, serde_json::Value>,
    wires: Vec<serde_json::Value>,
    /// What esp-emu knows the parts by that are operated.
    names: HashMap<String, String>,
    /// Set whenever these parts are put in.
    initial: Vec<(String, &'static str, f32)>,
    watched: Vec<Watched>,
    /// What esp-emu knows the parts by that make a sound.
    pub(super) speakers: Vec<String>,
}
/// A name for a component. Its ID may hold spaces, which commands cannot.
fn part_name(id: &str) -> String {
    id.chars()
        .map(|letter| match letter {
            letter if letter.is_ascii_alphanumeric() => letter.to_string(),
            other => format!("_{:x}_", other as u32),
        })
        .collect()
}
impl Parts {
    pub(super) fn new(modules: &Path, wiring: &Wiring) -> io::Result<Self> {
        // A relative module path would be taken from the board file's folder.
        let modules = if modules.as_os_str().is_empty() {
            PathBuf::new()
        } else {
            std::path::absolute(modules)?
        };
        let mut board = Board::default();
        let mut names = HashMap::new();
        let mut initial = vec![];
        let mut wipers = HashMap::new();
        for knob in &wiring.knobs {
            let name = part_name(&knob.id);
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
        for sensor in &wiring.sensors {
            let name = part_name(&sensor.id);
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
        for adc in &wiring.adcs {
            let name = part_name(&adc.id);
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
        for touch in &wiring.touches {
            let name = part_name(&touch.id);
            let (scl, sda) = board.bus(&touch.bus, &name);
            let mut pins = serde_json::json!({ "SCL": scl, "SDA": sda });
            for (pin, gpio) in [("INT", touch.int), ("RST", touch.rst)] {
                if let Some(gpio) = gpio {
                    pins[pin] = gpio.into();
                }
            }
            board.parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("gt911.wasm"),
                    "pins": pins,
                    "params": {
                        "width": touch.size.0.to_string(),
                        "height": touch.size.1.to_string(),
                    },
                }),
            );
            names.insert(touch.id.clone(), name);
        }
        let mut watched = vec![];
        let mut speakers = vec![];
        for codec in &wiring.codecs {
            let name = part_name(&codec.id);
            let (scl, sda) = board.bus(&codec.bus, &name);
            let mut pins = serde_json::json!({ "SCL": scl, "SDA": sda });
            let sound = [
                ("DSDIN", codec.dsdin),
                ("ASDOUT", codec.asdout),
                ("PA", codec.pa),
            ];
            for (pin, gpio) in sound {
                if let Some(gpio) = gpio {
                    pins[pin] = gpio.into();
                }
            }
            board.parts.insert(
                name.clone(),
                serde_json::json!({
                    "module": modules.join("es8311.wasm"),
                    "pins": pins,
                    "addr": codec.address,
                }),
            );
            if codec.dsdin.is_some() {
                speakers.push(name.clone());
            }
            watched.push(Watched {
                id: codec.id.clone(),
                name: name.clone(),
                kind: PartKind::Es8311,
            });
            names.insert(codec.id.clone(), name);
        }
        for route in &wiring.modules {
            let name = part_name(&route.id);
            let (module, shows) = match route.kind {
                PartKind::Servo => ("sg90.wasm", true),
                PartKind::Encoder => ("ky040.wasm", true),
                PartKind::Strip => ("ws2812.wasm", true),
                PartKind::Dht22 => ("dht22.wasm", false),
                PartKind::IrReceiver => ("vs1838b.wasm", false),
                PartKind::Max98357a => ("max98357a.wasm", true),
                kind => return Err(io::Error::other(format!("No module for {kind:?}"))),
            };
            // The amplifier takes its clocks for granted, and calls SD by its full name.
            let pins: BTreeMap<_, _> = (route.pins.iter().copied())
                .filter(|(pin, _)| !["BCLK", "LRC"].contains(pin))
                .map(|(pin, gpio)| (if pin == "SD" { "SD_MODE" } else { pin }, gpio))
                .collect();
            board.parts.insert(
                name.clone(),
                serde_json::json!({ "module": modules.join(module), "pins": pins }),
            );
            if shows {
                watched.push(Watched {
                    id: route.id.clone(),
                    name: name.clone(),
                    kind: route.kind,
                });
            }
            if route.kind == PartKind::Max98357a {
                speakers.push(name.clone());
            }
            names.insert(route.id.clone(), name);
        }
        // Last, when it is known which channels are in use.
        for switch in &wiring.switches {
            let name = part_name(&switch.id);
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
        Ok(Self {
            wires: board.wires(),
            parts: board.parts,
            names,
            initial,
            watched,
            speakers,
        })
    }
    /// Places the parts, and says where to operate them.
    pub(super) fn add_to(&self, command: &mut Command) -> io::Result<BoardFile> {
        let board = serde_json::json!({ "parts": self.parts, "wires": self.wires });
        let file = BoardFile::write(&board)?;
        command
            .arg("--cosim-board")
            .arg(&file.0)
            .args(["--control-tcp", "127.0.0.1:0"]);
        Ok(file)
    }
    /// Takes commands as soon as esp-emu announces its control channel, which it does
    /// after reading the board file.
    pub(super) fn control(
        self,
        file: BoardFile,
        address: mpsc::Receiver<SocketAddr>,
        events: async_channel::Sender<SimulationEvent>,
    ) -> Controls {
        let (commands, waiting) = mpsc::channel();
        let controls = Controls {
            names: self.names,
            commands,
            parts: self.parts,
            wires: self.wires,
        };
        controls.set_all(self.initial);
        let watched = self.watched;
        thread::spawn(move || {
            // Without an address esp-emu has exited, which its log explains.
            let address = address.recv();
            drop(file);
            if let Ok(address) = address
                && let Err(error) = controls::serve(address, waiting, watched, &events)
            {
                let _ = events.send_blocking(SimulationEvent::serial(format!(
                    "Lost control of the parts: {error}"
                )));
            }
        });
        controls
    }
    /// Turns the running parts into these. False if that is not possible: only parts that
    /// are not wired to one another can be put in and taken out, and esp-emu records only the
    /// speakers it starts with.
    pub(super) fn replace(self, running: &mut Controls) -> bool {
        let changed = |name: &String| running.parts.get(name) != self.parts.get(name);
        let joined = |wires: &[serde_json::Value], name: &str| {
            let holds = |wire: &serde_json::Value| {
                let parts = wire["parts"].as_array();
                parts.is_some_and(|parts| parts.iter().any(|part| part == name))
            };
            wires.iter().any(holds)
        };
        if self.wires != running.wires
            || self.speakers.iter().any(changed)
            || (running.parts.keys().chain(self.parts.keys()))
                .any(|name| changed(name) && joined(&self.wires, name))
        {
            return false;
        }
        let gone = running.parts.keys().filter(|name| changed(name));
        let mut lines: Vec<_> = gone.map(|name| format!("part {name} remove")).collect();
        for (name, part) in self.parts.iter().filter(|(name, _)| changed(name)) {
            let module = part["module"].as_str().unwrap_or_default();
            if module.contains(char::is_whitespace) {
                return false;
            }
            let mut line = format!("part {name} add {module}");
            for (pin, gpio) in part["pins"].as_object().into_iter().flatten() {
                line += &format!(" {pin}={gpio}");
            }
            if let Some(address) = part.get("addr") {
                line += &format!(" addr={address}");
            }
            for (key, value) in part["params"].as_object().into_iter().flatten() {
                line += &format!(" param:{key}={}", value.as_str().unwrap_or_default());
            }
            lines.push(line);
        }
        let replug = controls::Command::Replug(lines, self.watched);
        let _ = running.commands.send(replug);
        running.parts = self.parts;
        running.names = self.names;
        running.set_all(self.initial);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ModuleRoute;

    fn servos(pins: &[(&str, u8)]) -> Parts {
        let route = |(id, pin): &(&str, u8)| ModuleRoute {
            id: (*id).into(),
            kind: PartKind::Servo,
            pins: vec![("SIG", *pin)],
        };
        let wiring = Wiring {
            modules: pins.iter().map(route).collect(),
            ..Default::default()
        };
        Parts::new(Path::new("/parts"), &wiring).unwrap()
    }
    #[test]
    fn an_amplifier_gets_only_the_pins_it_knows() {
        let pins = [("BCLK", 1), ("LRC", 2), ("DIN", 3), ("SD", 4)];
        let wiring = Wiring {
            modules: vec![ModuleRoute {
                id: "amp".into(),
                kind: PartKind::Max98357a,
                pins: pins.into(),
            }],
            ..Default::default()
        };
        let parts = Parts::new(Path::new("/parts"), &wiring).unwrap();
        let expected = serde_json::json!({ "DIN": 3, "SD_MODE": 4 });
        assert_eq!(parts.parts["amp"]["pins"], expected);
        assert_eq!(parts.speakers, ["amp"]);
    }
    #[test]
    fn a_speaker_can_go_but_not_come_while_running() {
        let with = |din: Option<u8>| {
            let route = |pin| ModuleRoute {
                id: "amp".into(),
                kind: PartKind::Max98357a,
                pins: vec![("DIN", pin)],
            };
            let wiring = Wiring {
                modules: din.into_iter().map(route).collect(),
                ..Default::default()
            };
            Parts::new(Path::new("/parts"), &wiring).unwrap()
        };
        let (commands, _waiting) = mpsc::channel();
        let before = with(Some(3));
        let mut running = Controls {
            names: before.names,
            commands,
            parts: before.parts,
            wires: before.wires,
        };
        assert!(with(Some(3)).replace(&mut running));
        assert!(!with(Some(4)).replace(&mut running));
        assert!(with(None).replace(&mut running));
        assert!(!with(Some(3)).replace(&mut running));
    }
    #[test]
    fn only_changed_parts_are_replaced() {
        let (commands, waiting) = mpsc::channel();
        let before = servos(&[("kept", 1), ("moved", 2), ("gone", 3)]);
        let mut running = Controls {
            names: before.names,
            commands,
            parts: before.parts,
            wires: before.wires,
        };
        let after = servos(&[("kept", 1), ("moved", 4), ("a new one", 5)]);
        assert!(after.replace(&mut running));
        let Ok(controls::Command::Replug(lines, watched)) = waiting.try_recv() else {
            panic!("nothing was replaced");
        };
        assert_eq!(
            lines,
            [
                "part moved remove",
                "part gone remove",
                "part moved add /parts/sg90.wasm SIG=4",
                "part a_20_new_20_one add /parts/sg90.wasm SIG=5",
            ]
        );
        assert_eq!(watched.len(), 3);
    }
}
