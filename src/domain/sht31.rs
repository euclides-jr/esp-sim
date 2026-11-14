/// SHT31 single-shot measurements (0x2400 family), status, and reset.
/// Conversion is immediate; heating, alerts, and periodic mode are not modeled.
#[derive(Default)]
pub struct Sht31 {
    response: Vec<u8>,
    offset: usize,
}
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
pub fn crc(bytes: &[u8]) -> u8 {
    let mut crc = 0xff;
    for b in bytes {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x31
            } else {
                crc << 1
            };
        }
    }
    crc
}
impl Sht31 {
    pub fn transfer(&mut self, write: &[u8], read_len: usize, reading: Reading) -> (bool, Vec<u8>) {
        if !write.is_empty() {
            self.offset = 0;
            match write {
                [0x24, 0x00 | 0x0b | 0x16] | [0x2c, 0x06 | 0x0d | 0x10] => {
                    let t = (((reading.temperature.clamp(-45., 130.) + 45.) / 175.) * 65535.)
                        .round() as u16;
                    let h = ((reading.humidity.clamp(0., 100.) / 100.) * 65535.).round() as u16;
                    self.response.clear();
                    for bytes in [t.to_be_bytes(), h.to_be_bytes()] {
                        self.response.extend_from_slice(&bytes);
                        self.response.push(crc(&bytes));
                    }
                }
                [0xf3, 0x2d] => self.response = vec![0, 0, crc(&[0, 0])],
                [0x30, 0xa2] | [0x30, 0x41] => self.response.clear(),
                _ => return (false, vec![]),
            }
        }
        if read_len == 0 {
            return (true, vec![]);
        }
        if self.offset + read_len > self.response.len() {
            return (false, vec![]);
        }
        let data = self.response[self.offset..self.offset + read_len].to_vec();
        self.offset += read_len;
        (true, data)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn datasheet_crc_vector() {
        assert_eq!(crc(&[0xbe, 0xef]), 0x92);
    }
    #[test]
    fn measurement_roundtrip() {
        let mut s = Sht31::default();
        assert!(s.transfer(&[0x24, 0], 0, Reading::default()).0);
        let (ack, data) = s.transfer(&[], 6, Reading::default());
        assert!(ack);
        assert_eq!(crc(&data[..2]), data[2]);
        assert_eq!(crc(&data[3..5]), data[5]);
        let t = -45. + 175. * u16::from_be_bytes([data[0], data[1]]) as f32 / 65535.;
        assert!((t - 22.5).abs() < 0.01);
    }
}
