//! A GT911 capacitive touch controller on I2C, written as a virtual part somebody touches.
//!
//! Firmware writes a 16-bit register address, high byte first, and reads or writes from
//! there. A new measurement sets the ready bit of the status register and pulses INT; the
//! next one waits until firmware has cleared the status. README.md lists what is left out.

use esp_part::prelude::*;

const SCL: &str = "SCL";
const SDA: &str = "SDA";
/// Low for a moment at each measurement. During a reset the firmware drives it instead,
/// to choose the address.
const INT: &str = "INT";
/// Active low.
const RST: &str = "RST";

/// The address when INT is low at the end of a reset, and when it is high.
const ADDRESSES: [u32; 2] = [0x5D, 0x14];

/// The registers modeled: commands, configuration, identity and measurements.
const FIRST_REGISTER: u16 = 0x8040;
const REGISTERS: usize = 0x140;
const CONFIG: u16 = 0x8047;
const CONFIG_CHECKSUM: u16 = 0x80FF;
const PRODUCT_ID: u16 = 0x8140;
const STATUS: u16 = 0x814E;
const FIRST_POINT: u16 = 0x814F;
/// In the status register, above the number of fingers.
const READY: u8 = 0x80;

/// The width and height of the panel the controller is bonded to, unless the board says
/// otherwise with the params `width` and `height`.
const PANEL: (u16, u16) = (320, 480);
const MAX_FINGERS: u8 = 5;
/// The contact area reported for a finger.
const FINGER_SIZE: u16 = 30;

const MEASURE_NS: u64 = 10_000_000;
const INT_LOW_NS: u32 = 1_000_000;

struct Gt911 {
    panel: (u16, u16),
    scl: Option<u32>,
    sda: Option<u32>,
    int: Option<u32>,
    rst: Option<u32>,
    address: u32,
    in_reset: bool,
    /// The register that the last write addressed.
    register: u16,
    memory: [u8; REGISTERS],
    finger: Option<(u16, u16)>,
    /// The finger was lifted, but its touch has yet to be measured once.
    lifting: bool,
    /// The last measurement had a finger in it.
    reported: bool,
    measured_at: Option<u64>,
}
impl Default for Gt911 {
    fn default() -> Self {
        Self {
            panel: PANEL,
            scl: None,
            sda: None,
            int: None,
            rst: None,
            address: ADDRESSES[0],
            in_reset: false,
            register: 0,
            memory: power_on_memory(PANEL),
            finger: None,
            lifting: false,
            reported: false,
            measured_at: None,
        }
    }
}

impl Device for Gt911 {
    const NAME: &'static str = "gt911";
    const ON_BUS: bool = true;

    fn configure(&mut self, config: &PartConfig) {
        let pin = |name: &str| config.pins.get(name).copied();
        (self.scl, self.sda) = (pin(SCL), pin(SDA));
        (self.int, self.rst) = (pin(INT), pin(RST));
        let size = |name: &str| {
            config
                .params
                .get(name)?
                .parse()
                .ok()
                .filter(|size| *size > 0)
        };
        self.panel = (
            size("width").unwrap_or(PANEL.0),
            size("height").unwrap_or(PANEL.1),
        );
        self.memory = power_on_memory(self.panel);
    }

    /// Both addresses, because firmware can choose either while it runs.
    fn claims(&self) -> Vec<Claim> {
        let mut claims: Vec<_> = ADDRESSES
            .iter()
            .map(|&addr| {
                let i2c = I2cClaim {
                    addr,
                    scl_pin: self.scl,
                    sda_pin: self.sda,
                };
                Claim {
                    what: Some(claim::What::I2c(i2c)),
                }
            })
            .collect();
        claims.extend(self.int.and_then(drives_pin));
        claims.extend(
            [self.int, self.rst]
                .into_iter()
                .flatten()
                .filter_map(watches_pin),
        );
        claims
    }

    fn on_pins(&mut self, levels: u64, _now_ns: u64) {
        // A pin nothing drives reads high. One that is not wired leaves the power-on state.
        let is_low = |pin: Option<u32>| {
            pin.and_then(|pin| levels.checked_shr(pin))
                .is_some_and(|level| level & 1 == 0)
        };
        let in_reset = is_low(self.rst);
        if in_reset && !self.in_reset {
            self.memory = power_on_memory(self.panel);
            self.reported = false;
        }
        if self.in_reset && !in_reset {
            let high = self.int.is_some() && !is_low(self.int);
            self.address = ADDRESSES[usize::from(high)];
        }
        self.in_reset = in_reset;
    }

    fn on_bus(&mut self, request: &BusRequest) -> Option<BusReply> {
        let mut reply = BusReply {
            correlation_id: request.correlation_id,
            op: BusOp::I2c as i32,
            ..Default::default()
        };
        let Some(bus_request::Op::I2c(i2c)) = &request.op else {
            return Some(reply);
        };
        if self.in_reset || i2c.addr != self.address {
            return Some(reply);
        }
        if let [high, low, data @ ..] = &i2c.write[..] {
            self.register = u16::from_be_bytes([*high, *low]);
            for (offset, byte) in (0u16..).zip(data) {
                self.write(self.register.wrapping_add(offset), *byte);
            }
        }
        reply.ack = true;
        reply.data = (0..i2c.read_len as u16)
            .map(|offset| self.read(self.register.wrapping_add(offset)))
            .collect();
        Some(reply)
    }

    fn poll(&mut self, now_ns: u64) -> Option<EmulatorMessage> {
        // Emulated time starts over at a chip reset.
        let due = self
            .measured_at
            .is_none_or(|at| now_ns < at || now_ns - at >= MEASURE_NS);
        let waiting = self.read(STATUS) & READY != 0;
        if !due || waiting || self.in_reset {
            return None;
        }
        if self.lifting && self.reported {
            self.finger = None;
            self.lifting = false;
        }
        if self.finger.is_none() && !self.reported {
            return None;
        }
        self.measured_at = Some(now_ns);
        self.measure();
        self.int.map(|int| play(int, false, &[INT_LOW_NS], now_ns))
    }

    /// `down:X,Y` puts a finger on the panel, `move:X,Y` moves it, and `up` lifts it.
    fn on_input(&mut self, name: &str) {
        let (kind, at) = name.split_once(':').unwrap_or((name, ""));
        let point = at.split_once(',').and_then(|(x, y)| {
            let (x, y) = (x.trim().parse::<u16>().ok()?, y.trim().parse::<u16>().ok()?);
            Some((x.min(self.panel.0 - 1), y.min(self.panel.1 - 1)))
        });
        match (kind, point) {
            ("down", Some(_)) => (self.finger, self.lifting) = (point, false),
            ("move", Some(_)) if self.finger.is_some() && !self.lifting => self.finger = point,
            ("up", None) => self.lifting = self.finger.is_some(),
            _ => {}
        }
    }

    fn state(&self) -> Option<State> {
        let finger = self.finger.filter(|_| !self.lifting);
        let state = State::new()
            .set("address", format!("0x{:02x}", self.address))
            .set("touched", finger.is_some());
        Some(match finger {
            Some((x, y)) => state.set("x", x).set("y", y),
            None => state,
        })
    }
}

impl Gt911 {
    fn measure(&mut self) {
        let mut point = [0; 8];
        if let Some((x, y)) = self.finger {
            // Byte 0 is the track ID and byte 7 is reserved.
            point[1..3].copy_from_slice(&x.to_le_bytes());
            point[3..5].copy_from_slice(&y.to_le_bytes());
            point[5..7].copy_from_slice(&FINGER_SIZE.to_le_bytes());
        }
        self.reported = self.finger.is_some();
        put(&mut self.memory, FIRST_POINT, &point);
        put(&mut self.memory, STATUS, &[READY | u8::from(self.reported)]);
    }
    fn read(&self, register: u16) -> u8 {
        index(register).map_or(0, |index| self.memory[index])
    }
    /// Identity and measurements are read-only, except that writing the status clears it.
    fn write(&mut self, register: u16, byte: u8) {
        if let Some(index) = index(register)
            && (register < PRODUCT_ID || register == STATUS)
        {
            self.memory[index] = byte;
        }
    }
}

fn index(register: u16) -> Option<usize> {
    let index = usize::from(register.checked_sub(FIRST_REGISTER)?);
    (index < REGISTERS).then_some(index)
}
fn put(memory: &mut [u8; REGISTERS], register: u16, bytes: &[u8]) {
    let at = usize::from(register - FIRST_REGISTER);
    memory[at..at + bytes.len()].copy_from_slice(bytes);
}
fn power_on_memory((width, height): (u16, u16)) -> [u8; REGISTERS] {
    let mut memory = [0; REGISTERS];
    let [w0, w1] = width.to_le_bytes();
    let [h0, h1] = height.to_le_bytes();
    // Version, output size, and how many fingers are reported.
    put(&mut memory, CONFIG, &[b'A', w0, w1, h0, h1, MAX_FINGERS]);
    let sum = (CONFIG..CONFIG_CHECKSUM)
        .filter_map(index)
        .fold(0u8, |sum, index| sum.wrapping_add(memory[index]));
    put(&mut memory, CONFIG_CHECKSUM, &[sum.wrapping_neg()]);
    // Product ID, firmware version 0x1060, and the output size again.
    put(&mut memory, PRODUCT_ID, b"911\0");
    put(&mut memory, PRODUCT_ID + 4, &[0x60, 0x10, w0, w1, h0, h1]);
    memory
}

// Room for a write of the whole configuration.
esp_part::export_part!(Gt911, buffer = 1024);

#[cfg(test)]
mod tests {
    use super::*;

    const INT_PIN: u32 = 18;
    const RST_PIN: u32 = 21;
    const HIGH: u64 = 1 << INT_PIN | 1 << RST_PIN;

    fn wired(pins: &[(&str, u32)]) -> Gt911 {
        let mut part = Gt911::default();
        let pins = pins
            .iter()
            .map(|(name, pin)| (name.to_string(), *pin))
            .collect();
        part.configure(&PartConfig {
            pins,
            ..Default::default()
        });
        part
    }
    fn part() -> Gt911 {
        wired(&[(SCL, 9), (SDA, 8), (INT, INT_PIN), (RST, RST_PIN)])
    }
    /// What it answers, or None if it does not acknowledge.
    fn transfer(part: &mut Gt911, addr: u32, write: &[u8], read_len: u32) -> Option<Vec<u8>> {
        let i2c = I2cTransaction {
            addr,
            write: write.to_vec(),
            read_len,
            ..Default::default()
        };
        let op = Some(bus_request::Op::I2c(i2c));
        let reply = part
            .on_bus(&BusRequest {
                op,
                ..Default::default()
            })
            .unwrap();
        reply.ack.then_some(reply.data)
    }
    /// The status and the first point, which are then cleared.
    fn report(part: &mut Gt911) -> (u8, u16, u16) {
        let data = transfer(part, 0x5D, &[0x81, 0x4E], 9).unwrap();
        transfer(part, 0x5D, &[0x81, 0x4E, 0], 0).unwrap();
        let word = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
        (data[0], word(2), word(4))
    }

    #[test]
    fn a_driver_finds_the_controller_it_expects() {
        let mut part = part();
        assert_eq!(
            transfer(&mut part, 0x5D, &[0x81, 0x40], 4).unwrap(),
            b"911\0"
        );
        let config = transfer(&mut part, 0x5D, &[0x80, 0x47], 0xB9).unwrap();
        assert_eq!(config[1..5], [0x40, 0x01, 0xE0, 0x01]);
        assert_eq!(
            config.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte)),
            0
        );
    }
    #[test]
    fn the_board_can_name_another_panel() {
        let mut part = part();
        part.configure(&PartConfig {
            params: [("width", "720"), ("height", "1280")]
                .map(|(name, size)| (name.to_string(), size.to_string()))
                .into(),
            ..Default::default()
        });
        let config = transfer(&mut part, 0x5D, &[0x80, 0x48], 4).unwrap();
        assert_eq!(config, [0xD0, 0x02, 0x00, 0x05]);
        part.on_input("down:900,1279");
        part.poll(0);
        assert_eq!(report(&mut part), (READY | 1, 719, 1279));
    }
    #[test]
    fn int_chooses_the_address_when_reset_ends() {
        let mut part = part();
        part.on_pins(HIGH, 0);
        assert!(transfer(&mut part, 0x5D, &[], 0).is_some(), "never reset");
        for (int, address, other) in [(1 << INT_PIN, 0x14, 0x5D), (0, 0x5D, 0x14)] {
            part.on_pins(int, 1);
            assert_eq!(transfer(&mut part, 0x5D, &[], 0), None, "in reset");
            assert_eq!(transfer(&mut part, 0x14, &[], 0), None, "in reset");
            part.on_pins(int | 1 << RST_PIN, 2);
            // INT is let go of later, which changes nothing.
            part.on_pins(HIGH, 3);
            assert!(transfer(&mut part, address, &[], 0).is_some());
            assert_eq!(transfer(&mut part, other, &[], 0), None);
        }
    }
    #[test]
    fn without_int_the_address_is_the_usual_one() {
        let mut part = wired(&[(SCL, 9), (SDA, 8), (RST, RST_PIN)]);
        part.on_pins(0, 0);
        part.on_pins(HIGH, 1);
        assert!(transfer(&mut part, 0x5D, &[], 0).is_some());
        part.on_input("down:1,2");
        assert!(part.poll(2).is_none(), "no INT to pulse");
        assert_eq!(report(&mut part), (READY | 1, 1, 2));
    }
    #[test]
    fn a_finger_is_measured_again_once_the_last_measurement_was_read() {
        let mut part = part();
        assert!(part.poll(0).is_none());
        assert_eq!(report(&mut part).0, 0);
        part.on_input("down:300,45");
        assert_eq!(part.poll(5), Some(play(INT_PIN, false, &[INT_LOW_NS], 5)));
        part.on_input("move:301,900");
        assert!(part.poll(5 + MEASURE_NS).is_none(), "not read yet");
        assert_eq!(report(&mut part), (READY | 1, 300, 45));
        assert!(part.poll(4 + MEASURE_NS).is_none(), "too soon");
        assert!(part.poll(5 + MEASURE_NS).is_some());
        assert_eq!(report(&mut part), (READY | 1, 301, 479));
    }
    #[test]
    fn even_a_quick_tap_is_a_touch_and_then_a_release() {
        let mut part = part();
        part.on_input("down:10,20");
        part.on_input("up");
        part.on_input("move:30,40");
        assert!(part.poll(0).is_some());
        assert_eq!(report(&mut part), (READY | 1, 10, 20));
        assert!(part.poll(MEASURE_NS).is_some());
        assert_eq!(report(&mut part).0, READY);
        assert!(
            part.poll(2 * MEASURE_NS).is_none(),
            "a release is told once"
        );
        assert_eq!(report(&mut part).0, 0);
    }
    #[test]
    fn a_touch_goes_on_after_either_reset() {
        let mut part = part();
        part.on_pins(HIGH, 0);
        part.on_input("down:1,2");
        assert!(part.poll(5_000_000_000).is_some());
        report(&mut part);
        // Emulated time starts over at a chip reset.
        assert!(part.poll(1_000).is_some());
        part.on_pins(0, 2_000);
        assert!(part.poll(MEASURE_NS + 1_000).is_none(), "in reset");
        part.on_pins(1 << RST_PIN, MEASURE_NS + 2_000);
        assert!(part.poll(MEASURE_NS + 3_000).is_some());
        assert_eq!(report(&mut part), (READY | 1, 1, 2));
    }
    #[test]
    fn only_configuration_and_status_can_be_written() {
        let mut part = part();
        transfer(&mut part, 0x5D, &[0x80, 0x48, 0x55], 0);
        transfer(&mut part, 0x5D, &[0x81, 0x40, 0x55], 0);
        transfer(&mut part, 0x5D, &[0xFF, 0xFF, 0x55, 0x55], 0);
        assert_eq!(transfer(&mut part, 0x5D, &[0x80, 0x48], 1).unwrap(), [0x55]);
        assert_eq!(transfer(&mut part, 0x5D, &[0x81, 0x40], 1).unwrap(), [b'9']);
        assert_eq!(transfer(&mut part, 0x5D, &[0xFF, 0xFF], 2).unwrap(), [0, 0]);
    }
}
