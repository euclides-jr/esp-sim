//! The Waveshare 5-DSI-TOUCH-A: a 720x1280 panel with an HX8394 controller on MIPI DSI, and
//! a backlight controller on I2C. It shows the video stream while firmware has the panel
//! awake and on, and the backlight lit.
use super::light::{Light, dim};

pub const WIDTH: usize = 720;
pub const HEIGHT: usize = 1280;
/// Of the backlight controller.
pub const BACKLIGHT_ADDRESS: u8 = 0x45;
const BRIGHTNESS: u8 = 0x96;

/// How the pixels of the video stream lie in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PixelFormat {
    /// Two bytes, the low one first.
    Rgb565,
    /// Three bytes, blue first.
    Bgr888,
}
impl PixelFormat {
    fn bytes(self) -> usize {
        match self {
            Self::Rgb565 => 2,
            Self::Bgr888 => 3,
        }
    }
    fn rgb(self, pixel: &[u8]) -> [u8; 3] {
        match self {
            Self::Rgb565 => {
                let pixel = u16::from_le_bytes([pixel[0], pixel[1]]);
                let (r, g, b) = (pixel >> 11, pixel >> 5 & 0x3f, pixel & 0x1f);
                [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2].map(|value| value as u8)
            }
            Self::Bgr888 => [pixel[2], pixel[1], pixel[0]],
        }
    }
}

pub struct DsiPanel {
    /// RGB888, as the last frames of the stream left it.
    picture: Vec<u8>,
    /// Of the stream, while there is one that fits the panel.
    format: Option<PixelFormat>,
    awake: bool,
    on: bool,
    inverted: bool,
    /// The registers of the backlight controller, and the one addressed last.
    backlight: [u8; 256],
    register: u8,
}
impl Default for DsiPanel {
    fn default() -> Self {
        Self {
            picture: vec![0; WIDTH * HEIGHT * 3],
            format: None,
            awake: false,
            on: false,
            inverted: false,
            backlight: [0; 256],
            register: 0,
        }
    }
}
impl DsiPanel {
    /// A DCS command. Those that set up voltages, timing, and gamma change nothing here.
    pub fn command(&mut self, command: u8) {
        match command {
            0x01 => (self.awake, self.on, self.inverted) = (false, false, false),
            0x10 => self.awake = false,
            0x11 => self.awake = true,
            0x20 => self.inverted = false,
            0x21 => self.inverted = true,
            0x28 => self.on = false,
            0x29 => self.on = true,
            _ => {}
        }
    }
    /// The stream started with this size and format.
    pub fn stream(&mut self, size: (usize, usize), format: PixelFormat) -> Result<(), String> {
        let fits = size == (WIDTH, HEIGHT);
        self.format = fits.then_some(format);
        if fits {
            Ok(())
        } else {
            Err(format!(
                "The DSI stream is {}×{}, but the panel needs {WIDTH}×{HEIGHT}",
                size.0, size.1
            ))
        }
    }
    pub fn stream_stopped(&mut self) {
        self.format = None;
    }
    /// Whole rows of the stream, from this one on.
    pub fn rows(&mut self, first: usize, pixels: &[u8]) {
        let Some(format) = self.format else {
            return;
        };
        let start = first.min(HEIGHT) * WIDTH * 3;
        let dots = self.picture[start..].chunks_exact_mut(3);
        for (dot, pixel) in dots.zip(pixels.chunks_exact(format.bytes())) {
            dot.copy_from_slice(&format.rgb(pixel));
        }
    }
    /// An I2C transfer with the backlight controller: a register, then what to write there.
    pub fn backlight_transfer(&mut self, write: &[u8], read: usize) -> Vec<u8> {
        if let [register, data @ ..] = write {
            self.register = *register;
            for byte in data {
                self.backlight[usize::from(self.register)] = *byte;
                self.register = self.register.wrapping_add(1);
            }
        }
        let first = usize::from(self.register);
        let registers = self.backlight.iter().cycle().skip(first);
        registers.take(read).copied().collect()
    }
    /// What is seen, as RGB888.
    pub fn frame(&self) -> Vec<u8> {
        if !self.awake || !self.on || self.format.is_none() {
            return vec![0; self.picture.len()];
        }
        let mut frame = self.picture.clone();
        if self.inverted {
            frame.iter_mut().for_each(|value| *value = !*value);
        }
        let mut light = Light::default();
        light.set_pwm(255, self.backlight[usize::from(BRIGHTNESS)].into());
        dim(&mut frame, light.brightness());
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit() -> DsiPanel {
        let mut panel = DsiPanel::default();
        panel.command(0x11);
        panel.command(0x29);
        panel.backlight_transfer(&[BRIGHTNESS, 0xff], 0);
        panel
    }
    fn dot(panel: &DsiPanel, x: usize, y: usize) -> [u8; 3] {
        let at = (y * WIDTH + x) * 3;
        panel.frame()[at..at + 3].try_into().unwrap()
    }

    #[test]
    fn rows_land_where_they_belong_in_either_format() {
        let mut panel = lit();
        let size = (WIDTH, HEIGHT);
        panel.stream(size, PixelFormat::Rgb565).unwrap();
        panel.rows(HEIGHT - 1, &[0x00, 0xf8, 0xe0, 0x07]);
        assert_eq!(dot(&panel, 0, HEIGHT - 1), [255, 0, 0]);
        assert_eq!(dot(&panel, 1, HEIGHT - 1), [0, 255, 0]);
        panel.stream(size, PixelFormat::Bgr888).unwrap();
        panel.rows(2, &[1, 2, 3]);
        assert_eq!(dot(&panel, 0, 2), [3, 2, 1]);
        panel.rows(HEIGHT + 5, &[9; 6]);
    }
    #[test]
    fn it_is_dark_unless_awake_on_streaming_and_lit() {
        let shows = |change: fn(&mut DsiPanel)| {
            let mut panel = lit();
            panel.stream((WIDTH, HEIGHT), PixelFormat::Rgb565).unwrap();
            panel.rows(0, &[0xff, 0xff]);
            change(&mut panel);
            dot(&panel, 0, 0)
        };
        assert_eq!(shows(|_| {}), [255; 3]);
        assert_eq!(shows(|panel| panel.command(0x28)), [0; 3]);
        assert_eq!(shows(|panel| panel.command(0x10)), [0; 3]);
        assert_eq!(shows(DsiPanel::stream_stopped), [0; 3]);
        let dimmed = |level| {
            let mut panel = lit();
            panel.stream((WIDTH, HEIGHT), PixelFormat::Rgb565).unwrap();
            panel.rows(0, &[0xff, 0xff]);
            panel.backlight_transfer(&[BRIGHTNESS, level], 0);
            dot(&panel, 0, 0)[0]
        };
        assert_eq!(dimmed(0), 0);
        assert!((1..255).contains(&dimmed(64)));
    }
    #[test]
    fn a_stream_of_another_size_is_refused() {
        let mut panel = lit();
        assert!(panel.stream((800, 1280), PixelFormat::Rgb565).is_err());
        panel.rows(0, &[0xff; 4]);
        assert_eq!(dot(&panel, 0, 0), [0; 3]);
    }
    #[test]
    fn the_backlight_controller_reads_back_what_was_written() {
        let mut panel = DsiPanel::default();
        panel.backlight_transfer(&[0x95, 0x17, 0x80], 0);
        assert_eq!(panel.backlight_transfer(&[0x95], 2), [0x17, 0x80]);
    }
}
