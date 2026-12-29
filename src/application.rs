use crate::domain::Layout;
use std::io;
pub struct SimulationEvent {
    /// An LED and how bright it looks, from 0 to 1.
    pub led: Option<(String, f32)>,
    pub serial: String,
    pub display: Option<(String, Vec<u8>)>,
}
impl SimulationEvent {
    pub fn serial(serial: String) -> Self {
        Self {
            led: None,
            serial,
            display: None,
        }
    }
    pub fn led(id: String, brightness: f32) -> Self {
        Self {
            led: Some((id, brightness)),
            serial: String::new(),
            display: None,
        }
    }
    pub fn display(id: String, frame: Vec<u8>) -> Self {
        Self {
            led: None,
            serial: String::new(),
            display: Some((id, frame)),
        }
    }
}
pub trait Simulator {
    fn start(
        &mut self,
        firmware: &std::path::Path,
        wiring: crate::domain::Wiring,
    ) -> io::Result<async_channel::Receiver<SimulationEvent>>;
    fn set_sensor(&mut self, id: &str, reading: crate::domain::sht31::Reading) -> io::Result<()>;
    /// Turns a knob to a position from 0 to 100 percent.
    fn set_knob(&mut self, id: &str, percent: u8);
    /// Resets the chip but not the board, as a reset button does. False if nothing was
    /// reset because the simulation has to be started afresh instead.
    fn reset(&mut self) -> bool;
    fn stop(&mut self);
    fn is_running(&self) -> bool;
    fn set_button(&mut self, id: &str, pressed: bool) -> io::Result<()>;
}
pub struct Project {
    pub layout: Layout,
    pub firmware: Option<std::path::PathBuf>,
}
pub trait LayoutStore {
    fn save(&self, project: &Project) -> io::Result<()>;
    fn load(&self) -> io::Result<Project>;
}
