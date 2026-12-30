//! Operates the parts that esp-emu runs, over its control channel: one command a line, one
//! reply a line.
use crate::{
    application::SimulationEvent,
    domain::{
        PartKind,
        module::{Action, Shown, Sound},
        reading::Reading,
    },
};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    sync::mpsc,
    time::{Duration, Instant},
};

/// How often to look at what parts show.
const POLL_INTERVAL: Duration = Duration::from_millis(33);
/// How the input starts that moves a finger.
const MOVE: &str = "move:";

pub(super) enum Command {
    /// A value to give a part: its name, what to set, and to what.
    Set(String, &'static str, f32),
    /// An interaction, by its name in the part.
    Input(String, String),
    /// Puts parts in and takes them out, by these commands. These are watched from then on.
    Replug(Vec<String>, Vec<Watched>),
}
/// A part whose state is shown.
pub(super) struct Watched {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) kind: PartKind,
}
/// Operates the parts of a running simulation, without waiting for it. Closes when dropped.
pub(super) struct Controls {
    /// The name esp-emu knows each component by.
    pub(super) names: HashMap<String, String>,
    pub(super) commands: mpsc::Sender<Command>,
    /// The parts as they are placed, and the wires between them.
    pub(super) parts: serde_json::Map<String, serde_json::Value>,
    pub(super) wires: Vec<serde_json::Value>,
}
impl Controls {
    pub(super) fn turn(&self, id: &str, percent: u8) {
        self.set(id, "position", percent.into());
    }
    pub(super) fn sense(&self, id: &str, reading: Reading) {
        self.set(id, "temperature", reading.temperature);
        self.set(id, "humidity", reading.humidity);
    }
    /// Sets parts by the names esp-emu knows them by.
    pub(super) fn set_all(&self, settings: Vec<(String, &'static str, f32)>) {
        for (name, setting, value) in settings {
            let _ = self.commands.send(Command::Set(name, setting, value));
        }
    }
    fn set(&self, id: &str, setting: &'static str, value: f32) {
        if let Some(name) = self.names.get(id) {
            let _ = self
                .commands
                .send(Command::Set(name.clone(), setting, value));
        }
    }
    /// False if the circuit has no such part.
    pub(super) fn operate(&self, id: &str, action: Action) -> bool {
        let input = match action {
            Action::Turn { clockwise: true } => "cw".into(),
            Action::Turn { clockwise: false } => "ccw".into(),
            Action::Press => "press".into(),
            Action::Release => "release".into(),
            Action::Key(key) => key.into(),
            Action::Touch(x, y) => format!("down:{x},{y}"),
            Action::Drag(x, y) => format!("{MOVE}{x},{y}"),
            Action::Lift => "up".into(),
            Action::Tone(hertz) => format!("set:tone-hz={hertz}"),
        };
        self.names.get(id).is_some_and(|name| {
            let command = Command::Input(name.clone(), input);
            self.commands.send(command).is_ok()
        })
    }
}

/// Carries out commands and reports what parts show, until esp-emu or the user is done.
pub(super) fn serve(
    address: SocketAddr,
    commands: mpsc::Receiver<Command>,
    mut watched: Vec<Watched>,
    events: &async_channel::Sender<SimulationEvent>,
) -> io::Result<()> {
    let mut channel = Channel::connect(address)?;
    let mut shown: Vec<Option<Shown>> = vec![None; watched.len()];
    let mut next_look = Instant::now();
    loop {
        let wait = if watched.is_empty() {
            Duration::MAX
        } else {
            next_look.saturating_duration_since(Instant::now())
        };
        match commands.recv_timeout(wait) {
            Ok(first) => {
                let batch = std::iter::once(first).chain(commands.try_iter());
                let (lines, replugged) = lines(batch);
                if let Some(parts) = replugged {
                    shown = vec![None; parts.len()];
                    watched = parts;
                }
                for line in lines {
                    let Some(reply) = channel.ask(&line)? else {
                        return Ok(());
                    };
                    if reply.starts_with("err") {
                        let _ = events.send_blocking(SimulationEvent::serial(reply));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() < next_look {
            continue;
        }
        next_look = Instant::now() + POLL_INTERVAL;
        for (part, last) in watched.iter().zip(&mut shown) {
            let Some(reply) = channel.ask(&format!("part {} state", part.name))? else {
                return Ok(());
            };
            let now = parse_state(part.kind, &reply);
            if now.is_some() && now != *last {
                last.clone_from(&now);
                let event = SimulationEvent {
                    shown: now.map(|shown| (part.id.clone(), shown)),
                    ..Default::default()
                };
                if events.send_blocking(event).is_err() {
                    return Ok(());
                }
            }
        }
    }
}
/// The commands as text, and the parts to watch if that changes. Only the latest value of
/// each setting matters, and the latest place of a finger that moves, but every other
/// interaction does, in order.
fn lines(commands: impl Iterator<Item = Command>) -> (Vec<String>, Option<Vec<Watched>>) {
    fn settle(latest: &mut HashMap<(String, &str), f32>, lines: &mut Vec<String>) {
        lines.extend(
            latest
                .drain()
                .map(|((name, setting), value)| format!("part {name} input set:{setting}={value}")),
        );
    }
    let mut latest = HashMap::new();
    let mut lines = vec![];
    let mut watched = None;
    for command in commands {
        match command {
            Command::Set(name, setting, value) => {
                latest.insert((name, setting), value);
            }
            Command::Input(name, input) => {
                settle(&mut latest, &mut lines);
                let moves = format!("part {name} input {MOVE}");
                if input.starts_with(MOVE) {
                    lines.pop_if(|last| last.starts_with(&moves));
                }
                lines.push(format!("part {name} input {input}"));
            }
            Command::Replug(changes, parts) => {
                // What was set may be for a part that goes, and still exists now.
                settle(&mut latest, &mut lines);
                lines.extend(changes);
                watched = Some(parts);
            }
        }
    }
    settle(&mut latest, &mut lines);
    (lines, watched)
}
/// Reads a reply such as `ok angle=90.0 driven=true pulse_us=1500`.
fn parse_state(kind: PartKind, reply: &str) -> Option<Shown> {
    let fields: HashMap<_, _> = reply
        .strip_prefix("ok")?
        .split_whitespace()
        .filter_map(|field| field.split_once('='))
        .collect();
    match kind {
        PartKind::Servo => Some(Shown::Angle(
            fields.get("angle").and_then(|angle| angle.parse().ok()),
        )),
        PartKind::Encoder => Some(Shown::Clicks(fields.get("position")?.parse().ok()?)),
        PartKind::Strip => {
            let count = fields.get("pixels")?.parse().ok()?;
            let pixel = |index: usize| {
                let color = fields.get(index.to_string().as_str())?.strip_prefix('#')?;
                let [_, red, green, blue] = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
                Some([red, green, blue])
            };
            (0..count)
                .map(pixel)
                .collect::<Option<_>>()
                .map(Shown::Pixels)
        }
        PartKind::Max98357a => Some(Shown::Amplifier {
            sound: sound(&fields, fields.get("channel") != Some(&"shutdown"))?,
            hertz: fields.get("frequency-hz")?.parse().ok()?,
        }),
        PartKind::Es8311 => {
            let on =
                fields.get("muted") == Some(&"false") && fields.get("amplifier") == Some(&"true");
            Some(Shown::Codec {
                sound: sound(&fields, on)?,
                tone: fields.get("tone-hz")?.parse().ok()?,
            })
        }
        _ => None,
    }
}
fn sound(fields: &HashMap<&str, &str>, on: bool) -> Option<Sound> {
    Some(match *fields.get("playing")? {
        _ if !on => Sound::Off,
        "true" => Sound::Playing(fields.get("level-dbfs")?.parse().ok()?),
        _ => Sound::Silent,
    })
}
struct Channel {
    stream: TcpStream,
    replies: BufReader<TcpStream>,
}
impl Channel {
    fn connect(address: SocketAddr) -> io::Result<Self> {
        let stream = TcpStream::connect(address)?;
        stream.set_nodelay(true)?;
        let replies = BufReader::new(stream.try_clone()?);
        Ok(Self { stream, replies })
    }
    /// The reply, or None if esp-emu is gone.
    fn ask(&mut self, line: &str) -> io::Result<Option<String>> {
        self.stream.write_all(format!("{line}\n").as_bytes())?;
        let mut reply = String::new();
        let length = self.replies.read_line(&mut reply)?;
        Ok((length > 0).then(|| reply.trim().into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_parts_show() {
        let state = |kind, reply: &str| parse_state(kind, reply);
        assert_eq!(
            state(PartKind::Servo, "ok angle=90.5 driven=true pulse_us=1505"),
            Some(Shown::Angle(Some(90.5)))
        );
        assert_eq!(
            state(PartKind::Servo, "ok driven=false pulse_us=0"),
            Some(Shown::Angle(None))
        );
        assert_eq!(
            state(PartKind::Encoder, "ok position=-3 pressed=false"),
            Some(Shown::Clicks(-3))
        );
        assert_eq!(
            state(PartKind::Strip, "ok 0=#ff8000 1=#000001 frames=2 pixels=2"),
            Some(Shown::Pixels(vec![[255, 128, 0], [0, 0, 1]]))
        );
        assert_eq!(state(PartKind::Servo, "err: no such part"), None);
        let amplifier = |channel| {
            let reply =
                format!("ok channel={channel} frequency-hz=440 level-dbfs=-12 playing=true");
            state(PartKind::Max98357a, &reply)
        };
        let shown = |sound| Some(Shown::Amplifier { sound, hertz: 440 });
        assert_eq!(amplifier("mix"), shown(Sound::Playing(-12)));
        assert_eq!(amplifier("shutdown"), shown(Sound::Off));
        assert_eq!(
            state(
                PartKind::Es8311,
                "ok amplifier=true level-dbfs=-99 muted=false play-hz=0 playing=false record-hz=0 tone-hz=1000 volume-db=-95.5"
            ),
            Some(Shown::Codec {
                sound: Sound::Silent,
                tone: 1000
            })
        );
    }
    #[test]
    fn settings_are_merged_and_interactions_are_not() {
        let set = |value| Command::Set("knob0".into(), "position", value);
        let click = || Command::Input("module0".into(), "cw".into());
        let replug = || Command::Replug(vec!["part knob0 remove".into()], vec![]);
        let commands = [set(1.), set(2.5), click(), click(), replug(), set(3.)];
        let (lines, watched) = lines(commands.into_iter());
        assert_eq!(
            lines,
            [
                "part knob0 input set:position=2.5",
                "part module0 input cw",
                "part module0 input cw",
                "part knob0 remove",
                "part knob0 input set:position=3",
            ]
        );
        assert!(watched.is_some());
    }
    #[test]
    fn a_finger_skips_places_it_has_left() {
        let input = |input: &str| Command::Input("lcd".into(), input.into());
        let inputs = ["down:1,1", "move:2,2", "move:3,3", "up", "down:4,4"];
        let (lines, _) = lines(inputs.into_iter().map(input));
        let expected = ["down:1,1", "move:3,3", "up", "down:4,4"];
        assert_eq!(
            lines,
            expected.map(|input| format!("part lcd input {input}"))
        );
    }
}
