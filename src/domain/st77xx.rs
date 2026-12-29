//! Sitronix ST77xx TFT controllers: the command set and frame memory shared by the
//! family, with the ST7796S scan-direction register (B6h).
//! Reference: https://files.waveshare.com/wiki/common/ST7796S_Datasheet.pdf

/// How a module's glass is bonded to its controller. Firmware must configure the
/// controller to match, or colors and orientation come out wrong as on hardware.
#[derive(Clone, Copy)]
pub struct Panel {
    pub width: usize,
    pub height: usize,
    /// Subpixels are ordered BGR, so MADCTL must select BGR.
    pub bgr: bool,
    /// IPS glass: colors are negative until INVON.
    pub inverted: bool,
    /// Source outputs run right to left, so upright text needs MADCTL MX or DFC SS.
    pub mirrored: bool,
}

/// Waveshare 3.5inch RPi LCD (F): ST7796S, 320x480 IPS.
/// Bonding inferred from the vendor's ESP32-S3 and Pico demo initialization.
pub const WAVESHARE_35_LCD_F: Panel = Panel {
    width: 320,
    height: 480,
    bgr: true,
    inverted: true,
    mirrored: true,
};

const MADCTL_MY: u8 = 0x80;
const MADCTL_MX: u8 = 0x40;
const MADCTL_MV: u8 = 0x20;
const MADCTL_BGR: u8 = 0x08;
const DFC_GS: u8 = 0x40;
const DFC_SS: u8 = 0x20;

pub struct St77xx {
    panel: Panel,
    /// One RGB888 triple per dot, in frame memory order.
    ram: Vec<[u8; 3]>,
    command: u8,
    args: Vec<u8>,
    pixel: Vec<u8>,
    columns: (usize, usize),
    rows: (usize, usize),
    cursor: (usize, usize),
    madctl: u8,
    colmod: u8,
    scan: u8,
    unlocked: (bool, bool),
    awake: bool,
    enabled: bool,
    inverted: bool,
}
impl St77xx {
    pub fn new(panel: Panel) -> Self {
        Self {
            panel,
            ram: vec![[0; 3]; panel.width * panel.height],
            command: 0,
            args: vec![],
            pixel: vec![],
            columns: (0, panel.width - 1),
            rows: (0, panel.height - 1),
            cursor: (0, 0),
            madctl: 0,
            colmod: 0x66,
            scan: 0,
            unlocked: (false, false),
            awake: false,
            enabled: false,
            inverted: false,
        }
    }
    /// RESET pin. Frame memory survives, as it does on the chip.
    pub fn reset(&mut self) {
        let ram = std::mem::take(&mut self.ram);
        *self = Self {
            ram,
            ..Self::new(self.panel)
        };
    }
    /// Bytes clocked while D/C is low.
    pub fn commands(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.command(byte);
        }
    }
    /// Bytes clocked while D/C is high: parameters, or pixels after a memory write.
    pub fn data(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if matches!(self.command, 0x2c | 0x3c) {
                self.pixel_byte(byte);
            } else {
                self.args.push(byte);
                self.parameter();
            }
        }
    }
    fn command(&mut self, command: u8) {
        self.command = command;
        self.args.clear();
        self.pixel.clear();
        match command {
            0x01 => {
                // Software reset leaves MADCTL and COLMOD unchanged.
                let (madctl, colmod) = (self.madctl, self.colmod);
                self.reset();
                (self.madctl, self.colmod) = (madctl, colmod);
            }
            0x10 => self.awake = false,
            0x11 => self.awake = true,
            0x20 => self.inverted = false,
            0x21 => self.inverted = true,
            0x28 => self.enabled = false,
            0x29 => self.enabled = true,
            0x2c => self.cursor = (self.columns.0, self.rows.0),
            _ => {}
        }
    }
    fn parameter(&mut self) {
        match (self.command, self.args.as_slice()) {
            (0x2a, &[a, b, c, d]) => set_window(&mut self.columns, [a, b, c, d]),
            (0x2b, &[a, b, c, d]) => set_window(&mut self.rows, [a, b, c, d]),
            (0x36, &[madctl]) => self.madctl = madctl,
            (0x3a, &[colmod]) => self.colmod = colmod,
            (0xb6, &[_, scan]) if self.unlocked == (true, true) => self.scan = scan,
            (0xf0, &[0xc3]) => self.unlocked.0 = true,
            (0xf0, &[0x96]) => self.unlocked.1 = true,
            (0xf0, &[0x3c]) => self.unlocked.0 = false,
            (0xf0, &[0x69]) => self.unlocked.1 = false,
            _ => {}
        }
    }
    fn pixel_byte(&mut self, byte: u8) {
        self.pixel.push(byte);
        let color = match (self.colmod & 7, self.pixel.as_slice()) {
            (5, &[high, low]) => {
                let value = u16::from_be_bytes([high, low]);
                [
                    widen((value >> 11) as u8, 5),
                    widen((value >> 5) as u8 & 0x3f, 6),
                    widen(value as u8 & 0x1f, 5),
                ]
            }
            // The panel keeps six bits per channel even for 24-bit writes.
            (6 | 7, &[r, g, b]) => [r, g, b].map(|channel| widen(channel >> 2, 6)),
            (5..=7, _) => return,
            _ => {
                self.pixel.clear();
                return;
            }
        };
        self.pixel.clear();
        self.store(color);
    }
    fn store(&mut self, color: [u8; 3]) {
        let (column, row) = self.cursor;
        let (mut x, mut y) = if self.madctl & MADCTL_MV != 0 {
            (row, column)
        } else {
            (column, row)
        };
        // Writes outside frame memory are ignored.
        if x < self.panel.width && y < self.panel.height {
            if self.madctl & MADCTL_MX != 0 {
                x = self.panel.width - 1 - x;
            }
            if self.madctl & MADCTL_MY != 0 {
                y = self.panel.height - 1 - y;
            }
            self.ram[y * self.panel.width + x] = color;
        }
        self.cursor = if column < self.columns.1 {
            (column + 1, row)
        } else if row < self.rows.1 {
            (self.columns.0, row + 1)
        } else {
            (self.columns.0, self.rows.0)
        };
    }
    /// What the glass shows, as RGB888 rows from the top left.
    pub fn frame(&self) -> Vec<u8> {
        let Panel { width, height, .. } = self.panel;
        if !self.awake || !self.enabled {
            return vec![0; width * height * 3];
        }
        let flip_x = (self.scan & DFC_SS != 0) != self.panel.mirrored;
        let flip_y = self.scan & DFC_GS != 0;
        let swap = (self.madctl & MADCTL_BGR != 0) != self.panel.bgr;
        let negative = self.inverted != self.panel.inverted;
        let mut frame = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let y = if flip_y { height - 1 - y } else { y };
            for x in 0..width {
                let x = if flip_x { width - 1 - x } else { x };
                let mut color = self.ram[y * width + x];
                if swap {
                    color.swap(0, 2);
                }
                if negative {
                    color = color.map(|channel| !channel);
                }
                frame.extend_from_slice(&color);
            }
        }
        frame
    }
}
fn set_window(window: &mut (usize, usize), [a, b, c, d]: [u8; 4]) {
    let (start, end) = (
        u16::from_be_bytes([a, b]) as usize,
        u16::from_be_bytes([c, d]) as usize,
    );
    if start <= end {
        *window = (start, end);
    }
}
/// Scale a `bits`-wide channel to eight bits so full intensity is 0xff.
fn widen(value: u8, bits: u32) -> u8 {
    (value << (8 - bits)) | (value >> (2 * bits - 8))
}

#[cfg(test)]
mod tests {
    use super::*;
    const RED: [u8; 3] = [255, 0, 0];
    const BLACK: [u8; 3] = [0; 3];
    fn send(d: &mut St77xx, command: u8, args: &[u8]) {
        d.commands(&[command]);
        d.data(args);
    }
    /// The state a correct driver leaves behind, with 16-bit pixels.
    fn started(madctl: u8) -> St77xx {
        let mut d = St77xx::new(WAVESHARE_35_LCD_F);
        for (command, args) in [
            (0x11, &[][..]),
            (0x36, &[madctl][..]),
            (0x21, &[][..]),
            (0x3a, &[0x55][..]),
            (0x29, &[][..]),
        ] {
            send(&mut d, command, args);
        }
        d
    }
    fn dot(d: &St77xx, x: usize, y: usize) -> [u8; 3] {
        let at = (y * d.panel.width + x) * 3;
        d.frame()[at..at + 3].try_into().unwrap()
    }
    #[test]
    fn origin_follows_every_rotation() {
        for (madctl, corner) in [
            (0x48, (0, 0)),
            (0x28, (319, 0)),
            (0x88, (319, 479)),
            (0xe8, (0, 479)),
        ] {
            let mut d = started(madctl);
            send(&mut d, 0x2c, &[0xf8, 0x00]);
            assert_eq!(dot(&d, corner.0, corner.1), RED, "MADCTL {madctl:#x}");
        }
    }
    #[test]
    fn landscape_columns_run_down_the_long_side() {
        let mut d = started(0x28);
        send(&mut d, 0x2a, &[0x01, 0xdf, 0x01, 0xdf]);
        send(&mut d, 0x2c, &[0xf8, 0x00]);
        assert_eq!(dot(&d, 319, 479), RED);
    }
    #[test]
    fn window_wraps_and_pixels_span_transfers() {
        let mut d = started(0x48);
        send(&mut d, 0x2a, &[0, 2, 0, 3]);
        send(&mut d, 0x2b, &[0, 5]);
        d.data(&[0, 6]);
        send(&mut d, 0x2c, &[0, 0, 0, 0, 0xf8]);
        d.data(&[0x00]);
        assert_eq!(dot(&d, 2, 6), RED);
        send(&mut d, 0x3c, &[0xf8, 0x00, 0xf8, 0x00]);
        assert_eq!(dot(&d, 3, 6), RED);
        assert_eq!(dot(&d, 2, 5), RED);
        assert_eq!(dot(&d, 3, 5), BLACK);
    }
    #[test]
    fn misconfigured_colors_look_wrong() {
        let mut d = started(0x48);
        send(&mut d, 0x2c, &[0xf8, 0x00]);
        d.commands(&[0x20]);
        assert_eq!(dot(&d, 0, 0), [0, 255, 255]);
        d.commands(&[0x21]);
        send(&mut d, 0x36, &[0x40]);
        assert_eq!(dot(&d, 0, 0), [0, 0, 255]);
    }
    #[test]
    fn scan_direction_requires_unlocking() {
        let mut d = started(0x08);
        send(&mut d, 0x2c, &[0xf8, 0x00]);
        send(&mut d, 0xb6, &[0x80, 0x22, 0x3b]);
        assert_eq!(dot(&d, 319, 0), RED);
        send(&mut d, 0xf0, &[0xc3]);
        send(&mut d, 0xf0, &[0x96]);
        send(&mut d, 0xb6, &[0x80, 0x22, 0x3b]);
        assert_eq!(dot(&d, 0, 0), RED);
    }
    #[test]
    fn eighteen_bit_pixels_are_the_power_on_default() {
        let mut d = St77xx::new(WAVESHARE_35_LCD_F);
        d.commands(&[0x11, 0x21, 0x29]);
        send(&mut d, 0x36, &[0x48]);
        send(&mut d, 0x2c, &[0xfc, 0, 0]);
        assert_eq!(dot(&d, 0, 0), RED);
    }
    #[test]
    fn resets_blank_the_glass_until_reinitialized() {
        let mut d = started(0x48);
        send(&mut d, 0x2c, &[0xf8, 0x00]);
        d.commands(&[0x01]);
        assert_eq!(dot(&d, 0, 0), BLACK);
        d.commands(&[0x11, 0x21, 0x29]);
        assert_eq!(dot(&d, 0, 0), RED);
        d.reset();
        assert!(d.frame().iter().all(|b| *b == 0));
    }
    #[test]
    fn out_of_range_windows_stay_in_bounds() {
        let mut d = started(0x48);
        send(&mut d, 0x2a, &[0x01, 0x3f, 0xff, 0xff]);
        send(&mut d, 0x2b, &[0x01, 0xdf, 0xff, 0xff]);
        d.commands(&[0x2c]);
        d.data(&[0xf8, 0x00].repeat(1000));
        assert_eq!(dot(&d, 319, 479), RED);
        assert_eq!(dot(&d, 0, 479), BLACK);
    }
}
