use crate::domain::SpiDisplayRoute;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
};
fn varint(mut n: u64, o: &mut Vec<u8>) {
    while n >= 128 {
        o.push((n as u8 & 127) | 128);
        n >>= 7
    }
    o.push(n as u8)
}
pub(super) fn fld(n: u32, v: u64, o: &mut Vec<u8>) {
    varint((n as u64) << 3, o);
    varint(v, o)
}
pub(super) fn bytes(n: u32, b: &[u8], o: &mut Vec<u8>) {
    varint(((n as u64) << 3) | 2, o);
    varint(b.len() as u64, o);
    o.extend_from_slice(b)
}
/// Connects to esp-emu, which counts every connection as a device of its own.
pub(super) fn connect(address: SocketAddr) -> io::Result<TcpStream> {
    let stream = TcpStream::connect(address)?;
    stream.set_nodelay(true)?;
    Ok(stream)
}
/// Something of the chip that a connection takes part in.
pub(super) struct Claim(Vec<u8>);
impl Claim {
    fn new(kind: u32, fields: &[u8]) -> Self {
        let mut claim = vec![];
        bytes(kind, fields, &mut claim);
        Self(claim)
    }
    /// Pins to drive, to follow every edge of, and to follow only the waveform of:
    /// watching a pin that carries PWM would report thousands of edges a second.
    pub(super) fn gpio(
        driven: impl IntoIterator<Item = u8>,
        edges: impl IntoIterator<Item = u8>,
        lights: impl IntoIterator<Item = u8>,
    ) -> Self {
        fn mask(pins: impl IntoIterator<Item = u8>) -> u64 {
            pins.into_iter().fold(0, |mask, pin| mask | (1 << pin))
        }
        let mut gpio = vec![];
        fld(1, mask(driven), &mut gpio);
        fld(2, mask(edges), &mut gpio);
        fld(3, mask(lights), &mut gpio);
        Self::new(1, &gpio)
    }
    pub(super) fn i2c(address: u8, scl: u8, sda: u8) -> Self {
        let mut i2c = vec![];
        fld(1, address.into(), &mut i2c);
        fld(2, scl.into(), &mut i2c);
        fld(3, sda.into(), &mut i2c);
        Self::new(2, &i2c)
    }
    pub(super) fn spi(lcd: &SpiDisplayRoute) -> Self {
        let mut spi = vec![];
        fld(1, lcd.cs.into(), &mut spi);
        fld(2, lcd.sclk.into(), &mut spi);
        fld(3, lcd.mosi.into(), &mut spi);
        Self::new(3, &spi)
    }
    /// The panel on a virtual channel of the MIPI DSI link.
    pub(super) fn dsi(virtual_channel: u8) -> Self {
        let mut dsi = vec![];
        fld(1, virtual_channel.into(), &mut dsi);
        Self::new(20, &dsi)
    }
    /// The chip runs only as far as the connection lets it.
    pub(super) fn time() -> Self {
        Self::new(23, &[])
    }
    /// The chip's reset pin.
    pub(super) fn en() -> Self {
        Self::new(19, &[])
    }
}
/// Introduces a connection by name. Returns the level of every pin.
pub(super) fn register(s: &mut TcpStream, name: &str, claims: &[Claim]) -> io::Result<u64> {
    let mut reg = vec![];
    fld(1, 1, &mut reg);
    bytes(2, name.as_bytes(), &mut reg);
    for Claim(claim) in claims {
        bytes(3, claim, &mut reg);
    }
    let mut msg = vec![];
    bytes(4, &reg, &mut msg);
    send(s, &msg)?;
    let (_, ack) = read_frame(s)?;
    if nested(&ack, 5).and_then(|a| scalar(a, 5)).unwrap_or(0) == 0 {
        return Err(io::Error::other("co-sim registration rejected"));
    }
    Ok(nested(&ack, 5).and_then(|a| scalar(a, 7)).unwrap_or(0))
}
/// Drives the chip's EN pin at an emulated time; a time already past means now.
pub(super) fn drive_en(s: &mut TcpStream, at_ns: u64, high: bool) -> io::Result<()> {
    let mut level = vec![];
    fld(1, u64::from(high), &mut level);
    let mut msg = vec![];
    fld(1, at_ns, &mut msg);
    bytes(34, &level, &mut msg);
    send(s, &msg)
}
pub(super) fn send(s: &mut TcpStream, b: &[u8]) -> io::Result<()> {
    // One write per frame: the emulated bus waits for each reply, and a split header
    // costs a delayed-ACK round trip (about 40 ms) every time.
    let mut frame = (b.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(b);
    s.write_all(&frame)
}
pub(super) fn read_frame(s: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut h = [0; 4];
    s.read_exact(&mut h)?;
    let n = u32::from_le_bytes(h) as usize;
    let mut b = vec![0; n];
    s.read_exact(&mut b)?;
    let k = u16::from_le_bytes([b[0], b[1]]) as usize;
    Ok((
        String::from_utf8_lossy(&b[2..2 + k]).to_string(),
        b[2 + k..].to_vec(),
    ))
}
pub(super) fn scalar(b: &[u8], want: u32) -> Option<u64> {
    let mut i = 0;
    while i < b.len() {
        let mut tag = 0;
        let mut sh = 0;
        loop {
            let x = *b.get(i)?;
            i += 1;
            tag |= ((x & 127) as u64) << sh;
            sh += 7;
            if x < 128 {
                break;
            }
        }
        let n = (tag >> 3) as u32;
        let wire = tag & 7;
        let mut val = 0;
        if wire == 0 {
            sh = 0;
            loop {
                let x = *b.get(i)?;
                i += 1;
                val |= ((x & 127) as u64) << sh;
                sh += 7;
                if x < 128 {
                    break;
                }
            }
        } else if wire == 2 {
            let mut len = 0;
            sh = 0;
            loop {
                let x = *b.get(i)?;
                i += 1;
                len |= ((x & 127) as usize) << sh;
                sh += 7;
                if x < 128 {
                    break;
                }
            }
            let sub = b.get(i..i + len)?;
            i += len;
            if n == want {
                return scalar(sub, 1);
            }
        } else {
            return None;
        }
        if n == want {
            return Some(val);
        }
    }
    None
}
pub(super) fn nested(b: &[u8], want: u32) -> Option<&[u8]> {
    let mut i = 0;
    while i < b.len() {
        let tag = take_varint(b, &mut i)?;
        match tag & 7 {
            0 => {
                take_varint(b, &mut i)?;
            }
            2 => {
                let n = take_varint(b, &mut i)? as usize;
                let v = b.get(i..i.checked_add(n)?)?;
                i += n;
                if tag >> 3 == want as u64 {
                    return Some(v);
                }
            }
            _ => return None,
        }
    }
    None
}
/// The first value of a packed repeated integer field.
pub(super) fn first_packed(b: &[u8]) -> Option<u64> {
    take_varint(b, &mut 0)
}
fn take_varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        v |= ((x & 127) as u64) << shift;
        if x < 128 {
            return Some(v);
        }
    }
    None
}

/// `BusOp` of a reply: the kind of transaction it answers.
#[derive(Clone, Copy)]
pub(super) enum Bus {
    I2c = 1,
    Spi = 2,
}
pub(super) fn bus_reply(
    s: &mut TcpStream,
    bus: Bus,
    correlation: u64,
    ack: bool,
    data: &[u8],
) -> io::Result<()> {
    let mut reply = vec![];
    fld(1, correlation, &mut reply);
    fld(2, ack as u64, &mut reply);
    bytes(3, data, &mut reply);
    fld(4, bus as u64, &mut reply);
    let mut msg = vec![];
    bytes(8, &reply, &mut msg);
    send(s, &msg)
}
