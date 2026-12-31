//! A light on one pin, such as an LED or a backlight, driven steadily or by PWM.

/// Screens and eyes respond to light roughly by this power.
const GAMMA: f32 = 2.2;

#[derive(Clone, Default)]
pub struct Light {
    high: bool,
    duty: Option<f32>,
}
impl Light {
    pub fn new(high: bool) -> Self {
        Self { high, duty: None }
    }
    pub fn set_level(&mut self, high: bool) {
        self.high = high;
    }
    /// A period of zero means the pin carries no waveform, so its level counts again.
    pub fn set_pwm(&mut self, period_ns: u64, high_ns: u64) {
        self.duty = (period_ns != 0).then(|| (high_ns as f32 / period_ns as f32).min(1.));
    }
    /// How bright it looks, from 0 to 1: the factor for a color on screen. Half the
    /// light looks well over half as bright.
    pub fn brightness(&self) -> f32 {
        let light = self.duty.unwrap_or(f32::from(u8::from(self.high)));
        light.powf(1. / GAMMA)
    }
}

/// Shows a picture with a backlight this bright.
pub fn dim(picture: &mut [u8], brightness: f32) {
    if brightness < 1. {
        let dimmed: [u8; 256] =
            std::array::from_fn(|value| (value as f32 * brightness).round() as u8);
        for value in picture {
            *value = dimmed[usize::from(*value)];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_overrides_the_level_until_it_stops() {
        let mut light = Light::new(true);
        assert_eq!(light.brightness(), 1.);
        light.set_pwm(1000, 0);
        assert_eq!(light.brightness(), 0.);
        light.set_pwm(1000, 250);
        assert!((light.brightness() - 0.533).abs() < 0.001);
        light.set_pwm(0, 0);
        assert_eq!(light.brightness(), 1.);
        light.set_level(false);
        assert_eq!(light.brightness(), 0.);
    }
}
