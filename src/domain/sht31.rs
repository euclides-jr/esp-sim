/// The air around an SHT31, in °C and % relative humidity.
#[derive(Clone, Copy)]
pub struct Reading {
    pub temperature: f32,
    pub humidity: f32,
}
impl Default for Reading {
    fn default() -> Self {
        Self {
            temperature: 22.5,
            humidity: 45.,
        }
    }
}
