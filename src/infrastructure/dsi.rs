//! Connects a MIPI DSI panel to what the chip's DSI host sends, and its backlight
//! controller to I2C.
use super::protocol::{Bus, Claim, bus_reply, connect, nested, read_frame, register, scalar};
use crate::{
    application::SimulationEvent,
    domain::{
        DsiDisplayRoute,
        dsi_panel::{BACKLIGHT_ADDRESS, DsiPanel, PixelFormat},
    },
};
use std::{
    io,
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

/// Show at most 30 pictures a second.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// The channel of the link that the panel listens to.
const VIRTUAL_CHANNEL: u8 = 0;

/// Connects the panel and keeps it up to date until the simulation ends.
pub(super) fn attach(
    address: SocketAddr,
    route: &DsiDisplayRoute,
    events: async_channel::Sender<SimulationEvent>,
) -> io::Result<()> {
    let mut stream = connect(address)?;
    let mut claims = vec![Claim::dsi(VIRTUAL_CHANNEL)];
    if let Some((scl, sda)) = route.i2c {
        claims.push(Claim::i2c(BACKLIGHT_ADDRESS, scl, sda));
    }
    register(&mut stream, &route.id, &claims)?;
    let id = route.id.clone();
    thread::spawn(move || {
        let mut panel = DsiPanel::default();
        let mut dirty = false;
        let mut shown = Instant::now();
        while let Ok((_, payload)) = read_frame(&mut stream) {
            if let Some(event) = nested(&payload, 36) {
                dirty = true;
                if let Err(problem) = handle(&mut panel, event) {
                    let _ = events.send_blocking(SimulationEvent::serial(problem));
                }
            }
            if let Some(request) = nested(&payload, 7) {
                dirty = true;
                if answer(&mut panel, request, &mut stream).is_err() {
                    return;
                }
            }
            // Clock messages keep arriving, so the last change is always shown.
            if dirty && shown.elapsed() >= FRAME_INTERVAL {
                (dirty, shown) = (false, Instant::now());
                let frame = SimulationEvent::display(id.clone(), panel.frame());
                if events.send_blocking(frame).is_err() {
                    return;
                }
            }
        }
    });
    Ok(())
}
/// A DsiEvent: a command, the format of the stream, or rows of a frame.
fn handle(panel: &mut DsiPanel, event: &[u8]) -> Result<(), String> {
    if let Some(packet) = nested(event, 1) {
        // DCS writes: short without and with a parameter, and long.
        if matches!(scalar(packet, 1), Some(0x05 | 0x15 | 0x39))
            && let Some([command, ..]) = nested(packet, 2)
        {
            panel.command(*command);
        }
    }
    if let Some(stream) = nested(event, 2) {
        let field = |number| scalar(stream, number).unwrap_or(0);
        let format = match field(4) {
            1 => PixelFormat::Rgb565,
            2 => PixelFormat::Bgr888,
            other => return Err(format!("Unknown pixel format {other} in the DSI stream")),
        };
        if field(1) == 0 {
            panel.stream_stopped();
        } else {
            panel.stream((field(2) as usize, field(3) as usize), format)?;
        }
    }
    if let Some(rows) = nested(event, 3) {
        let first = scalar(rows, 2).unwrap_or(0) as usize;
        panel.rows(first, nested(rows, 4).unwrap_or(&[]));
    }
    Ok(())
}
/// Answers a transfer with the backlight controller.
fn answer(panel: &mut DsiPanel, request: &[u8], stream: &mut TcpStream) -> io::Result<()> {
    let Some(transaction) = nested(request, 2) else {
        return Ok(());
    };
    let ours = scalar(transaction, 2) == Some(BACKLIGHT_ADDRESS.into());
    let data = if ours {
        let read = scalar(transaction, 4).unwrap_or(0).min(4096) as usize;
        panel.backlight_transfer(nested(transaction, 3).unwrap_or(&[]), read)
    } else {
        vec![]
    };
    let id = scalar(request, 1).unwrap_or(0);
    bus_reply(stream, Bus::I2c, id, ours, &data)
}
