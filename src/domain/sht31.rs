/// The air around an SHT31, in °C and % relative humidity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub temperature: f32,
    pub humidity: f32,
}
impl Reading {
    /// Kept to what the sensor can report.
    pub fn clamped(self) -> Self {
        Self {
            temperature: self.temperature.clamp(-45., 130.),
            humidity: self.humidity.clamp(0., 100.),
        }
    }
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            temperature: 22.5,
            humidity: 45.,
        }
    }
}
