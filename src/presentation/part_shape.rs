//! Size of each part on the canvas and where its pins sit. Pins are always on an edge,
//! facing out, so wires never need to enter a part; their labels go inside.
use super::wire_router::{Rect, Side, Terminal};
use crate::domain::{Component, Layout, PartKind, PinRef};

pub(super) fn size(kind: PartKind) -> (f32, f32) {
    match kind {
        PartKind::Board => (340., 320.),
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
        PartKind::Board => board_pin(pin)?,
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
/// Pads keep the vertical positions they have in the artwork.
/// Header mapping: https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/#pin-map
/// Connector centers: assets/seeed/xiao-esp32c6.svg, rotated clockwise with the artwork.
fn board_pin(pin: &str) -> Option<(Side, f32)> {
    let row = |x: f32| BOARD_ART.1 + (x - 51.506439) * 240. / 23.395663;
    Some(match pin {
        "GPIO0" => (Side::Left, row(56.431179)),
        "GPIO1" => (Side::Left, row(58.944271)),
        "GPIO2" => (Side::Left, row(61.474659)),
        "GPIO21" => (Side::Left, row(64.011963)),
        "GPIO22" => (Side::Left, row(66.55619)),
        "GPIO23" => (Side::Left, row(69.065826)),
        "GPIO16" => (Side::Left, row(71.592758)),
        "GND" => (Side::Right, row(58.985424)),
        "3V3" => (Side::Right, row(61.510921)),
        "GPIO18" => (Side::Right, row(64.028656)),
        "GPIO20" => (Side::Right, row(66.553314)),
        "GPIO19" => (Side::Right, row(69.072739)),
        "GPIO17" => (Side::Right, row(71.580101)),
        // Not on the header; only the chip has it.
        "GPIO3" => (Side::Bottom, 270.),
        _ => return None,
    })
}
pub(super) fn label(kind: PartKind, pin: &str) -> String {
    let header = match (kind, pin) {
        // The two leads look alike and are interchangeable.
        (PartKind::Resistor, _) => return String::new(),
        (PartKind::Board, "GPIO0") => "D0",
        (PartKind::Board, "GPIO1") => "D1",
        (PartKind::Board, "GPIO2") => "D2",
        (PartKind::Board, "GPIO21") => "D3",
        (PartKind::Board, "GPIO22") => "D4",
        (PartKind::Board, "GPIO23") => "D5",
        (PartKind::Board, "GPIO16") => "D6",
        (PartKind::Board, "GPIO17") => "D7",
        (PartKind::Board, "GPIO19") => "D8",
        (PartKind::Board, "GPIO20") => "D9",
        (PartKind::Board, "GPIO18") => "D10",
        (PartKind::Board, "GPIO3") => return "GPIO3 (internal)".into(),
        _ => return pin.into(),
    };
    format!("{header} {pin}")
}
