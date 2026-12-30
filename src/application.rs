use crate::domain::{
    Layout,
    module::{Action, Shown},
};
use std::{collections::HashMap, io, time::Duration};

/// How fast emulated time goes by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pace {
    #[default]
    Normal,
    /// This many times slower than normal.
    Slowed(u32),
    Paused,
}
#[derive(Default)]
pub struct SimulationEvent {
    /// The circuit is connected to the running chip.
    pub started: bool,
    /// Why the simulation ended by itself.
    pub ended: Option<String>,
    /// An LED and how bright it looks, from 0 to 1.
    pub led: Option<(String, f32)>,
    pub serial: String,
    pub display: Option<(String, Vec<u8>)>,
    /// What a part shows of its state.
    pub shown: Option<(String, Shown)>,
    /// The chip stands still at this time since its last reset.
    pub paused: Option<Duration>,
}
impl SimulationEvent {
    pub fn started() -> Self {
        Self {
            started: true,
            ..Default::default()
        }
    }
    pub fn ended(reason: String) -> Self {
        Self {
            ended: Some(reason),
            ..Default::default()
        }
    }
    pub fn paused(at: Duration) -> Self {
        Self {
            paused: Some(at),
            ..Default::default()
        }
    }
    pub fn serial(serial: String) -> Self {
        Self {
            serial,
            ..Default::default()
        }
    }
    pub fn led(id: String, brightness: f32) -> Self {
        Self {
            led: Some((id, brightness)),
            ..Default::default()
        }
    }
    pub fn display(id: String, frame: Vec<u8>) -> Self {
        Self {
            display: Some((id, frame)),
            ..Default::default()
        }
    }
}
pub trait Simulator {
    fn start(
        &mut self,
        firmware: &std::path::Path,
        wiring: crate::domain::Wiring,
    ) -> io::Result<async_channel::Receiver<SimulationEvent>>;
    fn set_sensor(&mut self, id: &str, reading: crate::domain::reading::Reading) -> io::Result<()>;
    /// Turns a knob to a position from 0 to 100 percent.
    fn set_knob(&mut self, id: &str, percent: u8);
    fn operate(&mut self, id: &str, action: Action) -> io::Result<()>;
    /// Whether the computer plays what the circuit's speakers make. At first it does not.
    fn set_sound(&mut self, on: bool);
    fn set_pace(&mut self, pace: Pace) -> io::Result<()>;
    /// Lets a paused chip run for a moment.
    fn step(&mut self);
    /// Changes the circuit while it runs. False if that needs a new start.
    fn rewire(&mut self, wiring: crate::domain::Wiring) -> bool;
    /// Resets the chip but not the board, as a reset button does. False if nothing was
    /// reset because the simulation has to be started afresh instead.
    fn reset(&mut self) -> bool;
    fn stop(&mut self);
    fn is_running(&self) -> bool;
    fn set_button(&mut self, id: &str, pressed: bool) -> io::Result<()>;
}
/// How the user set the parts, by component ID. Parts left alone may be missing.
#[derive(Debug, Default, PartialEq)]
pub struct Settings {
    /// Knob positions in percent.
    pub knobs: HashMap<String, u8>,
    pub sensors: HashMap<String, crate::domain::reading::Reading>,
}
pub struct Project {
    pub layout: Layout,
    pub settings: Settings,
    pub firmware: Option<std::path::PathBuf>,
}
pub trait LayoutStore {
    fn save(&self, project: &Project) -> io::Result<()>;
    fn load(&self) -> io::Result<Project>;
}
