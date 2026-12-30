//! Holds the chip's clock: it stands still, or runs slower than real time.
use super::protocol::{Claim, connect, fld, nested, read_frame, register, scalar, send};
use crate::application::{Pace, SimulationEvent};
use std::{
    io,
    net::{SocketAddr, TcpStream},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// How much emulated time a single step takes.
const STEP: Duration = Duration::from_millis(10);
/// How often a slowed chip is let go on.
const TICK: Duration = Duration::from_millis(10);

enum Command {
    Pace(Pace),
    Step,
}
/// The chip runs only as far as this lets it. Dropping it lets go of the clock.
pub(super) struct ClockHold(mpsc::Sender<Command>);
impl ClockHold {
    /// Does not wait for the chip to stand still, which an event tells.
    pub(super) fn new(
        address: SocketAddr,
        pace: Pace,
        events: async_channel::WeakSender<SimulationEvent>,
    ) -> Self {
        let (commands, waiting) = mpsc::channel();
        thread::spawn(move || {
            // The connection is lost when the simulation ends, which others report.
            let _ = hold(address, pace, &waiting, &events);
        });
        Self(commands)
    }
    pub(super) fn set_pace(&self, pace: Pace) {
        let _ = self.0.send(Command::Pace(pace));
    }
    pub(super) fn step(&self) {
        let _ = self.0.send(Command::Step);
    }
}
fn hold(
    address: SocketAddr,
    mut pace: Pace,
    commands: &mpsc::Receiver<Command>,
    events: &async_channel::WeakSender<SimulationEvent>,
) -> io::Result<()> {
    // A connection of its own, because the clock is held for as long as it lasts.
    let mut stream = connect(address)?;
    register(&mut stream, "esp-sim-clock", &[Claim::time()])?;
    let mut now = standstill(&mut stream)?;
    let tell = |now| {
        if let Some(events) = events.upgrade() {
            let _ = events.send_blocking(SimulationEvent::paused(now));
        }
    };
    if pace == Pace::Paused {
        tell(now);
    }
    let mut next_tick = Instant::now();
    loop {
        let command = match pace {
            Pace::Slowed(times) => {
                match commands.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        // A computer that cannot keep up must not catch up later.
                        next_tick = (next_tick + TICK).max(Instant::now());
                        grant(&mut stream, TICK / times.max(1))?;
                        now = standstill(&mut stream)?;
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    Ok(command) => command,
                }
            }
            Pace::Paused | Pace::Normal => match commands.recv() {
                Ok(command) => command,
                Err(mpsc::RecvError) => return Ok(()),
            },
        };
        match command {
            Command::Pace(wanted) => {
                pace = wanted;
                next_tick = Instant::now();
            }
            Command::Step => {
                grant(&mut stream, STEP)?;
                now = standstill(&mut stream)?;
            }
        }
        if pace == Pace::Paused {
            tell(now);
        }
    }
}
fn grant(stream: &mut TcpStream, time: Duration) -> io::Result<()> {
    let mut amount = vec![];
    fld(1, time.as_nanos() as u64, &mut amount);
    let mut message = vec![];
    super::protocol::bytes(40, &amount, &mut message);
    send(stream, &message)
}
/// Waits until the chip has used up what it was granted. Returns its time.
fn standstill(stream: &mut TcpStream) -> io::Result<Duration> {
    loop {
        let (_, message) = read_frame(stream)?;
        if nested(&message, 41).is_some() {
            return Ok(Duration::from_nanos(scalar(&message, 1).unwrap_or(0)));
        }
    }
}
