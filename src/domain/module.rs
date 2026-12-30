//! What one does with parts, and what parts show.

/// Something the user does to a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// One click of a rotary encoder.
    Turn {
        clockwise: bool,
    },
    Press,
    Release,
    /// A key of an infrared remote, by its name in `REMOTE_KEYS`.
    Key(&'static str),
    /// A finger put on a touch panel, at this pixel.
    Touch(u16, u16),
    /// The finger moved to this pixel.
    Drag(u16, u16),
    /// The finger taken off.
    Lift,
    /// What the microphone of a codec hears, in hertz, or silence.
    Tone(u16),
}
/// What a part shows of its state.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// Where a servo's horn is, in degrees. None until it is first driven.
    Angle(Option<f32>),
    /// Clicks an encoder was turned, clockwise positive.
    Clicks(i32),
    /// The color of every pixel of an LED strip, red first.
    Pixels(Vec<[u8; 3]>),
    /// What an amplifier plays, and its pitch in hertz.
    Amplifier { sound: Sound, hertz: u32 },
    /// What a codec plays, and the tone its microphone hears, or 0.
    Codec { sound: Sound, tone: u32 },
}
/// What comes out of a speaker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// Shut down or muted by the firmware.
    Off,
    Silent,
    /// The loudest of the last tenth of a second, in decibels below full scale.
    Playing(i32),
}
/// Rows of the remote as they are laid out: a key's name and its label.
pub const REMOTE_KEYS: [[Option<(&str, &str)>; 3]; 7] = [
    [None, Some(("up", "▲")), None],
    [
        Some(("left", "◀")),
        Some(("ok", "OK")),
        Some(("right", "▶")),
    ],
    [None, Some(("down", "▼")), None],
    [Some(("1", "1")), Some(("2", "2")), Some(("3", "3"))],
    [Some(("4", "4")), Some(("5", "5")), Some(("6", "6"))],
    [Some(("7", "7")), Some(("8", "8")), Some(("9", "9"))],
    [Some(("star", "*")), Some(("0", "0")), Some(("hash", "#"))],
];
