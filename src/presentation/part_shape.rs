//! Size of each part on the canvas and where its pins sit. Pins are always on an edge,
//! facing out, so wires never need to enter a part; their labels go inside.
use super::wire_router::{Rect, Side, Terminal};
use crate::domain::{Component, Layout, PartKind, PinRef, Rotation, board::Board};

pub(super) fn size(part: &Component) -> (f32, f32) {
    let (w, h) = upright_size(part.kind);
    if part.rotation.is_sideways() {
        (h, w + caption_room(part.kind))
    } else {
        (w, h)
    }
}
fn upright_size(kind: PartKind) -> (f32, f32) {
    match kind {
        PartKind::Board(board) if board.is_xiao() => (340., 320.),
        PartKind::Board(board) => (300., 50. + PIN_PITCH * board.rows() as f32),
        PartKind::Led => (110., 130.),
        PartKind::Button => (170., 140.),
        PartKind::Resistor => (150., 80.),
        PartKind::Oled => (284., 210.),
        PartKind::Sht31 => (240., 190.),
        PartKind::WaveshareLcd35F => (400., 450.),
        PartKind::Waveshare5Dsi => (460., 720.),
        PartKind::Knob => (130., 150.),
        PartKind::Ads1115 => (190., 230.),
        PartKind::Tca9548a => (150., 450.),
        PartKind::Servo => (150., 170.),
        PartKind::Encoder => (200., 170.),
        PartKind::Dht22 => (240., 190.),
        PartKind::Strip => (300., 120.),
        PartKind::IrReceiver => (150., 300.),
        PartKind::Max98357a => (260., 130.),
        PartKind::Es8311 => (250., 240.),
    }
}
/// Height a part gets at the top when it is on its side, because its caption, which is
/// never turned, does not fit beside the glass.
fn caption_room(kind: PartKind) -> f32 {
    if kind == PartKind::Oled { 26. } else { 0. }
}
/// Where the glass of a display is, from the top left of the part.
pub(super) fn glass(part: &Component) -> Rect {
    let (x, y, w, h) = match part.kind {
        PartKind::Oled => (14., 34., 256., 128.),
        PartKind::Waveshare5Dsi => (80., 24., 360., 640.),
        _ => (80., 24., 240., 360.),
    };
    turn_with(part, Rect { x, y, w, h })
}
/// The top of a display's caption, in the space its glass and pin labels leave.
pub(super) fn caption_top(part: &Component) -> f32 {
    let tops = match part.kind {
        PartKind::Oled => [8., 12., 182., 12.],
        PartKind::Waveshare5Dsi => [672., 32., 12., 388.],
        _ => [396., 32., 14., 324.],
    };
    tops[part.rotation as usize]
}
/// Moves something on an upright part to where it is once the part is turned.
fn turn_with(part: &Component, rect: Rect) -> Rect {
    let mut turned = turn(rect, upright_size(part.kind), part.rotation);
    if part.rotation.is_sideways() {
        turned.y += caption_room(part.kind);
    }
    turned
}
/// Turns a rectangle together with the area around it, whose top left stays at zero.
pub(super) fn turn(rect: Rect, (width, height): (f32, f32), rotation: Rotation) -> Rect {
    let Rect { x, y, w, h } = rect;
    let (right, below) = (width - x - w, height - y - h);
    let (x, y) = match rotation {
        Rotation::Upright => (x, y),
        Rotation::Quarter => (below, x),
        Rotation::Half => (right, below),
        Rotation::ThreeQuarters => (y, right),
    };
    let (w, h) = if rotation.is_sideways() {
        (h, w)
    } else {
        (w, h)
    };
    Rect { x, y, w, h }
}
/// The pixel of an LCD at a place on its turned glass, or the nearest one. The place is
/// given in parts of the glass's width and height as they are on the canvas.
pub(super) fn lcd_pixel(
    (x, y): (f32, f32),
    (width, height): (usize, usize),
    rotation: Rotation,
) -> (u16, u16) {
    let place = Rect { x, y, w: 0., h: 0. };
    let upright = turn(place, (1., 1.), rotation.inverse());
    let pixel = |part: f32, count: usize| (part * count as f32).clamp(0., count as f32 - 1.) as u16;
    (pixel(upright.x, width), pixel(upright.y, height))
}
fn turn_side(side: Side, rotation: Rotation) -> Side {
    const CLOCKWISE: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];
    CLOCKWISE[(side as usize + rotation as usize) % CLOCKWISE.len()]
}
pub(super) fn bounds(part: &Component) -> Rect {
    let (w, h) = size(part);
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
    let (w, h) = upright_size(part.kind);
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
        // Power and control on one side and sound on the other.
        PartKind::Es8311 if index < 5. => (Side::Left, 60. + 30. * index),
        PartKind::Es8311 => (Side::Right, 60. + 30. * (index - 5.)),
        // The panel on one side and its touch controller on the other.
        PartKind::WaveshareLcd35F if index < 8. => (Side::Left, 50. + 50. * index),
        PartKind::Waveshare5Dsi => (Side::Left, 60. + 60. * index),
        PartKind::WaveshareLcd35F => (Side::Right, 50. + 50. * (index - 8.)),
        // Evenly along the bottom.
        _ => {
            let middle = (part.kind.pins().len() as f32 - 1.) / 2.;
            (Side::Bottom, w / 2. + (index - middle) * 40.)
        }
    };
    let (x, y) = match side {
        Side::Left => (0., along),
        Side::Top => (along, 0.),
        Side::Right => (w, along),
        Side::Bottom => (along, h),
    };
    let pin = turn_with(part, Rect { x, y, w: 0., h: 0. });
    Some(Terminal {
        at: (part.position.0 + pin.x, part.position.1 + pin.y),
        side: turn_side(side, part.rotation),
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_display_keeps_its_pins_on_an_edge_and_off_its_glass() {
        for kind in [
            PartKind::Oled,
            PartKind::WaveshareLcd35F,
            PartKind::Waveshare5Dsi,
        ] {
            for rotation in Rotation::ALL {
                let part = Component {
                    id: "display".into(),
                    kind,
                    position: (100., 50.),
                    rotation,
                };
                let (w, h) = size(&part);
                for pin in kind.pins() {
                    let Terminal { at, side } = terminal(&part, pin).unwrap();
                    let (x, y) = (at.0 - 100., at.1 - 50.);
                    let on_edge = match side {
                        Side::Left => x == 0.,
                        Side::Top => y == 0.,
                        Side::Right => x == w,
                        Side::Bottom => y == h,
                    };
                    assert!(on_edge, "{kind:?} {rotation:?} {pin}: {x}, {y}");
                    assert!((0. ..=w).contains(&x) && (0. ..=h).contains(&y));
                }
                let glass = glass(&part);
                assert!(
                    glass.x > 0. && glass.x + glass.w < w,
                    "{kind:?} {rotation:?}"
                );
                assert!(
                    glass.y > 0. && glass.y + glass.h < h,
                    "{kind:?} {rotation:?}"
                );
            }
        }
    }
    #[test]
    fn a_touch_lands_on_the_pixel_that_is_seen_there() {
        // Where the pixel (80, 120) is seen, a quarter across and down the upright panel.
        let seen = [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75)];
        for (place, rotation) in seen.into_iter().zip(Rotation::ALL) {
            let near = |(x, y): (u16, u16)| x.abs_diff(80) <= 1 && y.abs_diff(120) <= 1;
            assert!(near(lcd_pixel(place, (320, 480), rotation)), "{rotation:?}");
        }
        assert_eq!(
            lcd_pixel((-0.1, 1.1), (320, 480), Rotation::Upright),
            (0, 479)
        );
        assert_eq!(lcd_pixel((1., 0.), (320, 480), Rotation::Quarter), (0, 0));
    }
    #[test]
    fn turning_goes_clockwise() {
        let corner = Rect {
            x: 0.,
            y: 0.,
            w: 2.,
            h: 1.,
        };
        let places = Rotation::ALL.map(|rotation| {
            let turned = turn(corner, (8., 4.), rotation);
            (turned.x, turned.y, turned.w, turned.h)
        });
        let expected = [
            (0., 0., 2., 1.),
            (3., 0., 1., 2.),
            (6., 3., 2., 1.),
            (0., 6., 1., 2.),
        ];
        assert_eq!(places, expected);
    }
}
