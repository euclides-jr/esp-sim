/// SSD1306 128x64 display RAM, horizontal/vertical/page addressing.
pub struct Ssd1306 {
    pub ram: Vec<u8>,
    pub enabled: bool,
    pub inverted: bool,
    column: usize,
    page: usize,
    columns: (usize, usize),
    pages: (usize, usize),
    mode: u8,
    pending: Option<(u8, Vec<u8>, usize)>,
}
impl Default for Ssd1306 {
    fn default() -> Self {
        Self {
            ram: vec![0; 1024],
            enabled: false,
            inverted: false,
            column: 0,
            page: 0,
            columns: (0, 127),
            pages: (0, 7),
            mode: 2,
            pending: None,
        }
    }
}
impl Ssd1306 {
    pub fn write(&mut self, transaction: &[u8]) {
        let mut i = 0;
        while i < transaction.len() {
            let control = transaction[i];
            i += 1;
            let end = if control & 0x80 != 0 {
                (i + 1).min(transaction.len())
            } else {
                transaction.len()
            };
            for byte in &transaction[i..end] {
                if control & 0x40 != 0 {
                    self.data(*byte)
                } else {
                    self.command(*byte)
                }
            }
            i = end;
        }
    }
    fn data(&mut self, byte: u8) {
        self.ram[self.page * 128 + self.column] = byte;
        if self.mode == 1 {
            self.page += 1;
            if self.page > self.pages.1 {
                self.page = self.pages.0;
                self.column += 1;
                if self.column > self.columns.1 {
                    self.column = self.columns.0;
                }
            }
        } else {
            self.column += 1;
            let end = if self.mode == 2 { 127 } else { self.columns.1 };
            if self.column > end {
                self.column = if self.mode == 2 { 0 } else { self.columns.0 };
                if self.mode != 2 {
                    self.page += 1;
                    if self.page > self.pages.1 {
                        self.page = self.pages.0;
                    }
                }
            }
        }
    }
    fn command(&mut self, byte: u8) {
        if let Some((command, mut args, count)) = self.pending.take() {
            args.push(byte);
            if args.len() < count {
                self.pending = Some((command, args, count));
                return;
            }
            match command {
                0x20 => self.mode = args[0].min(2),
                0x21 => {
                    self.columns = (args[0].min(127) as usize, args[1].min(127) as usize);
                    self.columns.1 = self.columns.1.max(self.columns.0);
                    self.column = self.columns.0;
                }
                0x22 => {
                    self.pages = (args[0].min(7) as usize, args[1].min(7) as usize);
                    self.pages.1 = self.pages.1.max(self.pages.0);
                    self.page = self.pages.0;
                }
                _ => {}
            }
            return;
        }
        match byte {
            0xae => self.enabled = false,
            0xaf => self.enabled = true,
            0xa6 => self.inverted = false,
            0xa7 => self.inverted = true,
            0x00..=0x0f => self.column = (self.column & 0x70) | byte as usize,
            0x10..=0x1f => self.column = (self.column & 0x0f) | (((byte & 7) as usize) << 4),
            0xb0..=0xb7 => self.page = (byte & 7) as usize,
            0x21 | 0x22 | 0xa3 => self.pending = Some((byte, vec![], 2)),
            0x20 | 0x81 | 0x8d | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb => {
                self.pending = Some((byte, vec![], 1))
            }
            _ => {}
        }
    }
    pub fn frame(&self) -> Vec<u8> {
        if !self.enabled {
            vec![0; 1024]
        } else if self.inverted {
            self.ram.iter().map(|v| !v).collect()
        } else {
            self.ram.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizontal_addressing_and_display_power() {
        let mut d = Ssd1306::default();
        d.write(&[0, 0x20, 0, 0x21, 2, 3, 0x22, 1, 1, 0xaf]);
        d.write(&[0x40, 0x55, 0xaa]);
        assert_eq!(d.frame()[130..132], [0x55, 0xaa]);
        d.write(&[0, 0xae]);
        assert!(d.frame().iter().all(|b| *b == 0));
        d.write(&[0, 0xaf]);
        assert_eq!(d.frame()[130], 0x55);
    }
    #[test]
    fn commands_can_span_transactions() {
        let mut d = Ssd1306::default();
        d.write(&[0, 0x21]);
        d.write(&[0, 10, 11, 0x22, 0, 0, 0x20, 0, 0xaf]);
        d.write(&[0x40, 0x81]);
        assert_eq!(d.frame()[10], 0x81);
    }
    #[test]
    fn malformed_address_ranges_remain_in_bounds() {
        let mut d = Ssd1306::default();
        d.write(&[0, 0x21, 255, 0, 0x22, 255, 0, 0x20, 1, 0xaf]);
        d.write(&[0x40; 200]);
        assert_eq!(d.frame().len(), 1024);
    }
}
