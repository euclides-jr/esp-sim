use std::{
    env,
    io::{self, Read, Write},
    net::TcpStream,
};

const LED_PIN: u32 = 2;
const BUTTON_PIN: u32 = 3;

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn scalar(field: u32, value: u64, out: &mut Vec<u8>) {
    varint((field as u64) << 3, out);
    varint(value, out);
}

fn bytes(field: u32, value: &[u8], out: &mut Vec<u8>) {
    varint(((field as u64) << 3) | 2, out);
    varint(value.len() as u64, out);
    out.extend_from_slice(value);
}

fn envelope(field: u32, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    bytes(field, value, &mut out);
    out
}

fn registration() -> Vec<u8> {
    let mut gpio_claim = Vec::new();
    // Claim.gpio: watch LED pin transitions, claim button pin for driving.
    scalar(1, 1u64 << BUTTON_PIN, &mut gpio_claim);
    scalar(2, 1u64 << LED_PIN, &mut gpio_claim);
    let claim = envelope(1, &gpio_claim);

    let mut register = Vec::new();
    scalar(1, 1, &mut register); // current protocol version
    bytes(2, b"esp-sim-probe", &mut register);
    bytes(3, &claim, &mut register);
    envelope(4, &register) // EmulatorMessage.register
}

fn gpio_drive(at_ns: u64, pin: u32, high: bool) -> Vec<u8> {
    let mut drive = Vec::new();
    scalar(1, pin as u64, &mut drive);
    scalar(2, u64::from(high), &mut drive);
    let mut message = Vec::new();
    scalar(1, at_ns, &mut message);
    bytes(6, &drive, &mut message);
    message
}

fn write_frame(stream: &mut TcpStream, message: &[u8]) -> io::Result<()> {
    let length = u32::try_from(message.len()).map_err(|_| io::Error::other("frame too large"))?;
    stream.write_all(&length.to_le_bytes())?;
    stream.write_all(message)
}

fn read_frame(stream: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > 256 * 1024 {
        return Err(io::Error::other("frame too large"));
    }
    let mut frame = vec![0; length];
    stream.read_exact(&mut frame)?;
    if frame.len() < 2 {
        return Err(io::Error::other("short co-sim frame"));
    }
    let topic_len = u16::from_le_bytes([frame[0], frame[1]]) as usize;
    if frame.len() < 2 + topic_len {
        return Err(io::Error::other("invalid topic length"));
    }
    let topic = String::from_utf8_lossy(&frame[2..2 + topic_len]).into_owned();
    Ok((topic, frame[2 + topic_len..].to_vec()))
}

fn decode_varint(input: &[u8], cursor: &mut usize) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = *input
            .get(*cursor)
            .ok_or_else(|| io::Error::other("truncated protobuf"))?;
        *cursor += 1;
        value |= u64::from(byte & 0x7f)
            .checked_shl(shift)
            .ok_or_else(|| io::Error::other("varint overflow"))?;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(io::Error::other("invalid protobuf varint"))
}

fn field(input: &[u8], wanted: u32) -> io::Result<Option<Vec<u8>>> {
    let mut cursor = 0;
    while cursor < input.len() {
        let tag = decode_varint(input, &mut cursor)?;
        let (number, wire) = ((tag >> 3) as u32, tag & 7);
        let value = match wire {
            0 => decode_varint(input, &mut cursor)?.to_le_bytes().to_vec(),
            1 => {
                let end = cursor + 8;
                let value = input
                    .get(cursor..end)
                    .ok_or_else(|| io::Error::other("truncated fixed64"))?
                    .to_vec();
                cursor = end;
                value
            }
            2 => {
                let len = decode_varint(input, &mut cursor)? as usize;
                let end = cursor
                    .checked_add(len)
                    .ok_or_else(|| io::Error::other("length overflow"))?;
                let value = input
                    .get(cursor..end)
                    .ok_or_else(|| io::Error::other("truncated bytes"))?
                    .to_vec();
                cursor = end;
                value
            }
            5 => {
                let end = cursor + 4;
                let value = input
                    .get(cursor..end)
                    .ok_or_else(|| io::Error::other("truncated fixed32"))?
                    .to_vec();
                cursor = end;
                value
            }
            _ => {
                return Err(io::Error::other(format!(
                    "unsupported protobuf wire type {wire}"
                )));
            }
        };
        if number == wanted {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn scalar_field(input: &[u8], number: u32) -> io::Result<u64> {
    let bytes = field(input, number)?.unwrap_or_else(|| vec![0; 8]);
    Ok(u64::from_le_bytes(
        bytes
            .try_into()
            .map_err(|_| io::Error::other("invalid scalar"))?,
    ))
}

fn main() -> io::Result<()> {
    let address = env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:5590".into());
    let mut stream = TcpStream::connect(&address)?;
    stream.set_nodelay(true)?;
    write_frame(&mut stream, &registration())?;

    // Each TCP connection first returns a private router reply (topic starts `@`).
    let (topic, ack) = read_frame(&mut stream)?;
    let ack = field(&ack, 5)?.ok_or_else(|| io::Error::other("expected RegisterAck"))?;
    let accepted = scalar_field(&ack, 5)? != 0;
    if !accepted {
        let reason = field(&ack, 6)?
            .map(|v| String::from_utf8_lossy(&v).into_owned())
            .unwrap_or_default();
        return Err(io::Error::other(format!(
            "registration refused on {topic}: {reason}"
        )));
    }
    let chip = field(&ack, 2)?
        .map(|v| String::from_utf8_lossy(&v).into_owned())
        .unwrap_or_default();
    println!("registered on {chip}; watching GPIO{LED_PIN}, driving GPIO{BUTTON_PIN}");

    let mut button_pressed = false;
    loop {
        let (topic, payload) = match read_frame(&mut stream) {
            Ok(frame) => frame,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        };
        if topic.starts_with("HW/GPIO/") {
            let gpio = field(&payload, 3)?
                .ok_or_else(|| io::Error::other("GPIO topic missing payload"))?;
            let pin = scalar_field(&gpio, 1)? as u32;
            let level = scalar_field(&gpio, 2)? != 0;
            println!("{topic}: GPIO{pin}={}", if level { "high" } else { "low" });
        } else if topic == "SIM/CLOCK" && !button_pressed {
            let time = scalar_field(&payload, 1)?;
            write_frame(
                &mut stream,
                &gpio_drive(time.saturating_add(5_000_000), BUTTON_PIN, false),
            )?;
            button_pressed = true;
            println!(
                "scheduled button press at {} ns",
                time.saturating_add(5_000_000)
            );
            let release_time = time.saturating_add(505_000_000);
            write_frame(&mut stream, &gpio_drive(release_time, BUTTON_PIN, true))?;
            println!("scheduled button release at {release_time} ns");
        } else if topic == "SIM/RESET" {
            println!("chip reset");
            button_pressed = false;
        }
    }
}
