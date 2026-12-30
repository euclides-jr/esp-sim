//! Size of each part on the canvas and where its pins sit. Pins are always on an edge,
//! facing out, so wires never need to enter a part; their labels go inside.
use super::wire_router::{Rect, Side, Terminal};
use crate::domain::{Component, Layout, PartKind, PinRef, board::Board};

pub(super) fn size(kind: PartKind) -> (f32, f32) {
    match kind {
        PartKind::Board(board) if board.is_xiao() => (340., 320.),
        PartKind::Board(board) => (300., 50. + PIN_PITCH * board.left_pins() as f32),
        PartKind::Led => (110., 130.),
        PartKind::Button => (170., 140.),
        PartKind::Resistor => (150., 80.),
        PartKind::Oled => (284., 210.),
        PartKind::Sht31 => (240., 190.),
        PartKind::WaveshareLcd35F => (340., 450.),
        PartKind::Knob => (130., 150.),
        PartKind::Ads1115 => (190., 230.),
        PartKind::Tca9548a => (150., 450.),
        PartKind::Servo => (150., 170.),
        PartKind::Encoder => (200., 170.),
        PartKind::Dht22 => (240., 190.),
        PartKind::Strip => (300., 120.),
        PartKind::IrReceiver => (150., 300.),
    }
}
pub(super) fn bounds(part: &Component) -> Rect {
    let (w, h) = size(part.kind);
    Rect {
        x: part.position.0,
        y: part.position.1,
        w,
        h,
    }
}
/// Top left of the board artwork, centered between the two columns of labels.
pub(super) const BOARD_ART: (f32, f32) = (77., 24.);

pub(super) fn terminal(part: &Component, pin: &str) -> Option<Terminal> {
    let index = part.kind.pins().iter().position(|name| *name == pin)? as f32;
    let (w, h) = size(part.kind);
    let (side, along) = match part.kind {
        PartKind::Board(board) => board_pin(board, pin)?,
        PartKind::Led => (Side::Bottom, if pin == "C" { 35. } else { 75. }),
        PartKind::Button => (left_or_right(index), 75.),
        PartKind::Resistor => (left_or_right(index), 34.),
        PartKind::Oled | PartKind::Sht31 => {
            let slot = match pin {
                "GND" => 0.,
                "VCC" => 1.,
                "SCL" => 2.,
                "SDA" => 3.,
                _ => 4.,
            };
            let count = part.kind.pins().len() as f32;
            (
                Side::Bottom,
                w / 2. + (slot - (count - 1.) / 2.) * 240. / count,
            )
        }
        PartKind::Knob => (Side::Bottom, 30. + 35. * index),
        // The bus on one side and the four inputs on the other.
        PartKind::Ads1115 if index < 5. => (Side::Left, 70. + 32. * index),
        PartKind::Ads1115 => (Side::Right, 86. + 32. * (index - 5.)),
        // The main bus on one side and the eight channels on the other.
        PartKind::Tca9548a if index < 7. => (Side::Left, 70. + 32. * index),
        PartKind::Tca9548a => (Side::Right, 64. + 24. * (index - 7.)),
        PartKind::WaveshareLcd35F => (Side::Left, 50. + 50. * index),
        // Evenly along the bottom.
        _ => {
            let middle = (part.kind.pins().len() as f32 - 1.) / 2.;
            (Side::Bottom, w / 2. + (index - middle) * 40.)
        }
    };
    let (x, y) = part.position;
    let at = match side {
        Side::Left => (x, y + along),
        Side::Right => (x + w, y + along),
        Side::Bottom => (x + along, y + h),
    };
    Some(Terminal { at, side })
}
pub(super) fn find(layout: &Layout, pin: &PinRef) -> Option<Terminal> {
    let part = layout.components.iter().find(|p| p.id == pin.component)?;
    terminal(part, &pin.pin)
}
fn left_or_right(index: f32) -> Side {
    if index == 0. { Side::Left } else { Side::Right }
}
/// Distance between the pins of the boards that are drawn without artwork.
const PIN_PITCH: f32 = 26.;
fn board_pin(board: Board, pin: &str) -> Option<(Side, f32)> {
    let pins = board.pins();
    let index = pins.iter().position(|name| *name == pin)?;
    if !board.is_xiao() {
        let left = board.left_pins();
        return Some(match index.checked_sub(left) {
            None => (Side::Left, 36. + PIN_PITCH * index as f32),
            Some(row) => (Side::Right, 36. + PIN_PITCH * row as f32),
        });
    }
    // Pads keep the vertical positions they have in the artwork.
    // Connector centers: assets/seeed/xiao-esp32c6.svg, rotated clockwise with the artwork.
    let (side, x) = match board.label(pin) {
        Some("D0") => (Side::Left, 56.431179),
        Some("D1") => (Side::Left, 58.944271),
        Some("D2") => (Side::Left, 61.474659),
        Some("D3") => (Side::Left, 64.011963),
        Some("D4") => (Side::Left, 66.55619),
        Some("D5") => (Side::Left, 69.065826),
        Some("D6") => (Side::Left, 71.592758),
        Some("GND") => (Side::Right, 58.985424),
        Some("3V3") => (Side::Right, 61.510921),
        Some("D10") => (Side::Right, 64.028656),
        Some("D9") => (Side::Right, 66.553314),
        Some("D8") => (Side::Right, 69.072739),
        Some("D7") => (Side::Right, 71.580101),
        _ => return Some((Side::Bottom, 270.)),
    };
    Some((side, BOARD_ART.1 + (x - 51.506439) * 240. / 23.395663))
}
pub(super) fn label(kind: PartKind, pin: &str) -> String {
    match kind {
        // The two leads look alike and are interchangeable.
        PartKind::Resistor => String::new(),
        PartKind::Board(board) => match board.label(pin) {
            Some(label) if label != pin => format!("{label} {pin}"),
            None if board.is_xiao() => format!("{pin} (internal)"),
            _ => pin.into(),
        },
        _ => pin.into(),
    }
}
