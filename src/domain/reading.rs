use super::PartKind;

/// The air around a sensor, in °C and % relative humidity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub temperature: f32,
    pub humidity: f32,
}
impl Reading {
    /// Kept to what the sensor can report.
    pub fn clamped(self, sensor: PartKind) -> Self {
        let (coldest, hottest, wettest) = match sensor {
            PartKind::Dht22 => (-40., 80., 99.9),
            _ => (-45., 130., 100.),
        };
        Self {
            temperature: self.temperature.clamp(coldest, hottest),
            humidity: self.humidity.clamp(0., wettest),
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
