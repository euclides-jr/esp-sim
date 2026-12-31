use super::{Studio, part_shape, wire_router::Rect};
use crate::domain::{
    Component, PartKind, Rotation,
    board::Board,
    module::{Action, REMOTE_KEYS, Shown, Sound},
};
use gpui::{AnyElement, Context, Div, SharedString, Stateful, div, prelude::*, px, rgb};

/// Convert an RGB888 controller frame to the BGRA texture GPUI expects,
/// turned the way the panel is.
pub(super) fn lcd_image(
    frame: &[u8],
    (width, height): (usize, usize),
    rotation: Rotation,
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let pixels = frame
        .chunks_exact(3)
        .flat_map(|p| [p[2], p[1], p[0], 0xff])
        .collect();
    let buffer = image::RgbaImage::from_raw(width as u32, height as u32, pixels)?;
    let buffer = match rotation {
        Rotation::Upright => buffer,
        Rotation::Quarter => image::imageops::rotate90(&buffer),
        Rotation::Half => image::imageops::rotate180(&buffer),
        Rotation::ThreeQuarters => image::imageops::rotate270(&buffer),
    };
    Some(std::sync::Arc::new(gpui::RenderImage::new(vec![
        image::Frame::new(buffer),
    ])))
}
const TEXT: u32 = 0xe6e8ec;
/// Where a knob is until it is turned, in percent.
pub(super) const KNOB_START: f32 = 50.;
const MUTED: u32 = 0x9ba3b1;

pub(super) fn render(studio: &Studio, part: &Component, cx: &Context<Studio>) -> AnyElement {
    let z = studio.zoom;
    let wokwi = studio.asset_root.join("wokwi");
    match part.kind {
        PartKind::Board(Board::XiaoEsp32C6) => body(studio, part, 0x26303a, cx)
            .child(
                gpui::img(studio.asset_root.join("seeed/xiao-esp32c6-vertical.png"))
                    .absolute()
                    .left(px(part_shape::BOARD_ART.0 * z))
                    .top(px(part_shape::BOARD_ART.1 * z))
                    .w(px(185.658 * z))
                    .h(px(240. * z)),
            )
            .child(caption("XIAO ESP32C6", 278., z)),
        PartKind::Board(board) => {
            let (width, height) = part_shape::size(part);
            let art = (120., 130.);
            body(studio, part, 0x26303a, cx)
                .child(
                    div()
                        .absolute()
                        .left(px((width - art.0) / 2. * z))
                        .top(px((height - art.1) / 2. * z))
                        .w(px(art.0 * z))
                        .h(px(art.1 * z))
                        .rounded(px(8. * z))
                        .bg(rgb(0x9aa3ad))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(15. * z))
                        .text_color(rgb(0x1a1e25))
                        .child(board.chip()),
                )
                .child(caption(board.name(), 6., z))
        }
        PartKind::Led => {
            let brightness = studio.leds.get(&part.id).copied().unwrap_or(0.);
            let artwork = |file| artwork_at(wokwi.join(file), (31., 32.), (48., 60.), z);
            body(studio, part, 0x252a32, cx)
                .child(caption("LED", 8., z))
                .child(artwork("led-off.png"))
                .child(artwork("led-on.png").opacity(brightness))
        }
        PartKind::Resistor => body(studio, part, 0x252a32, cx)
            .child(artwork_at(
                wokwi.join("resistor-220.png"),
                (8., 21.3),
                (134., 25.4),
                z,
            ))
            .child(caption("220 Ω", 54., z)),
        PartKind::Button => {
            let pressed = studio.pressed.contains(&part.id);
            let artwork = if pressed {
                "button-down.png"
            } else {
                "button-up.png"
            };
            let (held, latched) = (part.id.clone(), part.id.clone());
            body(studio, part, 0x252a32, cx)
                .child(caption("Push button", 10., z))
                .child(
                    div()
                        .id(SharedString::from(format!("control-{}", part.id)))
                        .absolute()
                        .left(px(40. * z))
                        .top(px(45. * z))
                        .cursor_pointer()
                        .child(gpui::img(wokwi.join(artwork)).w(px(90. * z)).h(px(60. * z)))
                        // Pressing the button must not drag the part.
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.hold_button(held.clone(), cx)
                            }),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(move |v, _, _, cx| v.latch_button(&latched, cx)),
                        ),
                )
                .child(note(if pressed { "Pressed" } else { "Released" }, 112., z))
        }
        PartKind::Oled => {
            let frame = studio
                .displays
                .get(&part.id)
                .cloned()
                .unwrap_or_else(|| vec![0; 1024]);
            let address = studio.layout.oled_address(&part.id).unwrap_or(0x3c);
            body(studio, part, 0x123253, cx)
                .child(caption(
                    format!("SSD1306 · 128×64 · 0x{address:02X}"),
                    part_shape::caption_top(part),
                    z,
                ))
                .child(over_glass(
                    oled_glass(frame, part.rotation).absolute(),
                    part,
                    z,
                ))
        }
        PartKind::Sht31 | PartKind::Dht22 => {
            let (color, name) = if part.kind == PartKind::Sht31 {
                (0x22463d, "SHT31 · 0x44")
            } else {
                (0x39424d, "DHT22")
            };
            let reading = studio.sensors.get(&part.id).copied().unwrap_or_default();
            body(studio, part, color, cx)
                .child(caption(name, 12., z))
                .child(caption(
                    format!(
                        "{:.1} °C · {:.0}% RH",
                        reading.temperature, reading.humidity
                    ),
                    48.,
                    z,
                ))
                .child(
                    div()
                        .absolute()
                        .top(px(90. * z))
                        .w_full()
                        .flex()
                        .justify_center()
                        .gap(px(6. * z))
                        // Adjusting a reading must not drag the part.
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(sensor_button("T −", &part.id, -1., 0., z, cx))
                        .child(sensor_button("T +", &part.id, 1., 0., z, cx))
                        .child(sensor_button("RH −", &part.id, 0., -5., z, cx))
                        .child(sensor_button("RH +", &part.id, 0., 5., z, cx)),
                )
        }
        PartKind::Knob => {
            let percent = studio.knobs.get(&part.id).copied().unwrap_or(KNOB_START);
            let (turned, scrolled) = (part.id.clone(), part.id.clone());
            body(studio, part, 0x252a32, cx)
                .child(caption("Knob", 6., z))
                .child(
                    knob(percent / 100.)
                        .id(SharedString::from(format!("control-{}", part.id)))
                        .absolute()
                        .left(px(31. * z))
                        .top(px(30. * z))
                        .size(px(68. * z))
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        // Turning the knob must neither drag the part nor zoom.
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                v.hold_knob(turned.clone(), e.position);
                            }),
                        )
                        .on_scroll_wheel(cx.listener(
                            move |v, e: &gpui::ScrollWheelEvent, _, cx| {
                                cx.stop_propagation();
                                let notches = f32::from(e.delta.pixel_delta(px(20.)).y) / 20.;
                                v.turn_knob(&scrolled, notches, cx);
                            },
                        )),
                )
                .child(note(format!("{percent:.0} %"), 101., z))
        }
        PartKind::Ads1115 => body(studio, part, 0x1f3550, cx)
            .child(caption("ADS1115", 8., z))
            .child(note("16-bit ADC · I2C", 28., z))
            .child(chip((72., 108.), (46., 52.), z)),
        PartKind::Tca9548a => body(studio, part, 0x3a2f55, cx)
            .child(caption("TCA9548A", 8., z))
            .child(note("I2C switch", 28., z))
            .child(chip((55., 330.), (40., 80.), z)),
        PartKind::Servo => {
            let angle = match studio.shown.get(&part.id) {
                Some(Shown::Angle(angle)) => *angle,
                _ => None,
            };
            let text = angle.map_or("Not driven yet".into(), |angle| format!("{angle:.0}°"));
            body(studio, part, 0x252a32, cx)
                .child(caption("Servo SG90", 6., z))
                .child(
                    horn(angle.unwrap_or(90.))
                        .absolute()
                        .left(px(35. * z))
                        .top(px(30. * z))
                        .size(px(80. * z)),
                )
                .child(note(text, 114., z))
        }
        PartKind::Encoder => {
            let clicks = match studio.shown.get(&part.id) {
                Some(Shown::Clicks(clicks)) => *clicks,
                _ => 0,
            };
            let pressed = studio.pressed.contains(&part.id);
            let (turned, scrolled) = (part.id.clone(), part.id.clone());
            let (held, latched) = (part.id.clone(), part.id.clone());
            body(studio, part, 0x252a32, cx)
                .child(caption("Encoder", 6., z))
                .child(
                    // 20 clicks a turn; the pointer starts at the top.
                    knob(0.5 + clicks as f32 * 18. / 270.)
                        .id(SharedString::from(format!("control-{}", part.id)))
                        .absolute()
                        .left(px(24. * z))
                        .top(px(34. * z))
                        .size(px(68. * z))
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                v.hold_knob(turned.clone(), e.position);
                            }),
                        )
                        .on_scroll_wheel(cx.listener(
                            move |v, e: &gpui::ScrollWheelEvent, _, cx| {
                                cx.stop_propagation();
                                let clicks = match e.delta {
                                    gpui::ScrollDelta::Lines(lines) => lines.y.signum(),
                                    gpui::ScrollDelta::Pixels(pixels) => {
                                        (f32::from(pixels.y) / 12.).round()
                                    }
                                };
                                v.turn_encoder(&scrolled, clicks as i32, cx);
                            },
                        )),
                )
                .child(
                    key("Push", pressed, z)
                        .id(SharedString::from(format!("push-{}", part.id)))
                        .absolute()
                        .left(px(112. * z))
                        .top(px(54. * z))
                        .w(px(64. * z))
                        .h(px(28. * z))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.hold_button(held.clone(), cx)
                            }),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(move |v, _, _, cx| v.latch_button(&latched, cx)),
                        ),
                )
                .child(note(format!("Clicks: {clicks}"), 112., z))
        }
        PartKind::Strip => {
            let pixels = match studio.shown.get(&part.id) {
                Some(Shown::Pixels(pixels)) if !pixels.is_empty() => pixels.clone(),
                _ => vec![[0; 3]; 8],
            };
            let text = format!("WS2812 · {} LEDs", pixels.len());
            body(studio, part, 0x252a32, cx)
                .child(caption(text, 6., z))
                .child(
                    strip(pixels)
                        .absolute()
                        .left(px(14. * z))
                        .top(px(32. * z))
                        .w(px(272. * z))
                        .h(px(44. * z)),
                )
        }
        PartKind::Max98357a => {
            let (sound, hertz) = match studio.shown.get(&part.id) {
                Some(Shown::Amplifier { sound, hertz }) => (Some(*sound), *hertz),
                _ => (None, 0),
            };
            let mut text = describe_sound(sound);
            if matches!(sound, Some(Sound::Playing(_))) && hertz > 0 {
                text = format!("{hertz} Hz · {text}");
            }
            body(studio, part, 0x1f3550, cx)
                .child(caption("MAX98357A", 6., z))
                .child(meter(sound, (30., 36.), (200., 12.), z))
                .child(note(text, 56., z))
        }
        PartKind::Es8311 => {
            let (sound, tone) = match studio.shown.get(&part.id) {
                Some(Shown::Codec { sound, tone }) => (Some(*sound), *tone),
                _ => (None, 0),
            };
            let address = studio.layout.es8311_address(&part.id).unwrap_or(0x18);
            body(studio, part, 0x22463d, cx)
                .child(caption(format!("ES8311 · 0x{address:02X}"), 8., z))
                .child(note("Speaker", 48., z))
                .child(meter(sound, (75., 70.), (100., 12.), z))
                .child(note(describe_sound(sound), 86., z))
                .child(note("Microphone hears", 122., z))
                .child(
                    div()
                        .absolute()
                        .top(px(144. * z))
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4. * z))
                        // Choosing a tone must not drag the part.
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .children(MICROPHONE_TONES.map(|(text, hertz)| {
                            let id = part.id.clone();
                            key(text, u32::from(hertz) == tone, z)
                                .w(px(76. * z))
                                .h(px(22. * z))
                                .id(SharedString::from(format!("{id}-tone-{hertz}")))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.operate(&id, Action::Tone(hertz), cx)
                                }))
                        })),
                )
        }
        PartKind::IrReceiver => body(studio, part, 0x2b2530, cx)
            .child(caption("Remote + VS1838B", 6., z))
            .child(
                div()
                    .absolute()
                    .top(px(34. * z))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4. * z))
                    // Pressing a key must not drag the part.
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(REMOTE_KEYS.iter().map(|row| {
                        div()
                            .flex()
                            .gap(px(4. * z))
                            .children(row.iter().map(|slot| {
                                let size = |d: Div| d.w(px(36. * z)).h(px(26. * z));
                                let Some((name, text)) = slot else {
                                    return size(div()).into_any_element();
                                };
                                let (id, name) = (part.id.clone(), *name);
                                size(key(text, false, z))
                                    .id(SharedString::from(format!("{id}-{name}")))
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.operate(&id, Action::Key(name), cx)
                                    }))
                                    .into_any_element()
                            }))
                    })),
            ),
        PartKind::WaveshareLcd35F | PartKind::Waveshare5Dsi => {
            let (name, details) = if part.kind == PartKind::Waveshare5Dsi {
                ("Waveshare 5-DSI-TOUCH-A", "HX8394 · GT911 · 720×1280")
            } else {
                ("Waveshare 3.5 LCD (F)", "ST7796S · GT911 · 320×480")
            };
            let id = part.id.clone();
            // Where the glass is in the window, known once it is laid out.
            let glass = std::rc::Rc::new(std::cell::Cell::new(gpui::Bounds::default()));
            let measured = glass.clone();
            body(studio, part, 0x14181d, cx)
                .child(
                    over_glass(div().absolute(), part, z)
                        .bg(rgb(0x000000))
                        .children(
                            studio
                                .lcds
                                .get(&part.id)
                                .map(|lcd| gpui::img(lcd.image.clone()).size_full()),
                        )
                        .child(
                            gpui::canvas(move |bounds, _, _| measured.set(bounds), |_, _, _, _| {})
                                .absolute()
                                // Not below the picture.
                                .top_0()
                                .left_0()
                                .size_full(),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                // Glass that cannot feel a touch drags the part instead.
                                if v.touch(&id, glass.get(), e.position, cx) {
                                    cx.stop_propagation();
                                }
                            }),
                        ),
                )
                .child(caption(name, part_shape::caption_top(part), z))
                .child(note(details, part_shape::caption_top(part) + 22., z))
        }
    }
    .into_any_element()
}

/// The outline every part shares: placed on the canvas, selectable, and draggable.
fn body(studio: &Studio, part: &Component, color: u32, cx: &Context<Studio>) -> Stateful<Div> {
    let z = studio.zoom;
    let (w, h) = part_shape::size(part);
    let id = part.id.clone();
    div()
        .id(SharedString::from(format!("component-{}", part.id)))
        .absolute()
        .left(px(part.position.0 * z + studio.pan.0))
        .top(px(part.position.1 * z + studio.pan.1))
        .w(px(w * z))
        .h(px(h * z))
        .rounded(px(8. * z))
        .bg(rgb(color))
        // An overlay, so the border does not shift the contents off the pins.
        .child(
            div()
                .absolute()
                .size_full()
                .rounded(px(8. * z))
                .border_1()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x48515e
                })),
        )
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                v.begin_drag(id.clone(), e.position, cx)
            }),
        )
}
/// The black package of an integrated circuit.
fn chip(at: (f32, f32), size: (f32, f32), z: f32) -> Div {
    div()
        .absolute()
        .left(px(at.0 * z))
        .top(px(at.1 * z))
        .w(px(size.0 * z))
        .h(px(size.1 * z))
        .rounded(px(3. * z))
        .bg(rgb(0x11161d))
}
fn artwork_at(path: std::path::PathBuf, at: (f32, f32), size: (f32, f32), z: f32) -> gpui::Img {
    gpui::img(path)
        .absolute()
        .left(px(at.0 * z))
        .top(px(at.1 * z))
        .w(px(size.0 * z))
        .h(px(size.1 * z))
}
/// A centered line of text that scales with the canvas.
fn line(text: impl Into<SharedString>, top: f32, size: f32, color: u32, z: f32) -> Div {
    div()
        .absolute()
        .top(px(top * z))
        .w_full()
        .text_align(gpui::TextAlign::Center)
        .whitespace_nowrap()
        .text_size(px(size * z))
        .line_height(px(size * 1.4 * z))
        .text_color(rgb(color))
        .child(text.into())
}
fn caption(text: impl Into<SharedString>, top: f32, z: f32) -> Div {
    line(text, top, 14., TEXT, z)
}
fn note(text: impl Into<SharedString>, top: f32, z: f32) -> Div {
    line(text, top, 12., MUTED, z)
}
/// A cap with a pointer that sweeps 270 degrees, from bottom left to bottom right.
fn knob(turned: f32) -> Div {
    let pointer = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let angle = (turned * 270. - 135.).to_radians();
            let radius = bounds.size.width / 2.;
            let at = |distance: f32| {
                bounds.center()
                    + gpui::point(
                        radius * (angle.sin() * distance),
                        -radius * (angle.cos() * distance),
                    )
            };
            let mut pen = gpui::PathBuilder::stroke(radius * 0.13);
            pen.move_to(at(0.35));
            pen.line_to(at(0.8));
            if let Ok(line) = pen.build() {
                window.paint_path(line, rgb(0xf4f6f8));
            }
        },
    );
    div()
        .rounded_full()
        .bg(rgb(0x3a4453))
        .border_2()
        .border_color(rgb(0x7b889b))
        .child(pointer.size_full())
}
/// A servo seen from above. Its horn sweeps half a turn, from left to right.
fn horn(degrees: f32) -> Div {
    let arm = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let angle = (degrees - 90.).to_radians();
            let length = bounds.size.width * 0.46;
            let mut pen = gpui::PathBuilder::stroke(bounds.size.width * 0.13);
            pen.move_to(bounds.center());
            pen.line_to(bounds.center() + gpui::point(length * angle.sin(), -length * angle.cos()));
            if let Ok(line) = pen.build() {
                window.paint_path(line, rgb(0xf4f6f8));
            }
        },
    );
    div()
        .rounded_full()
        .bg(rgb(0x2f5f9e))
        .child(arm.size_full())
}
/// What a codec's microphone can be made to hear.
const MICROPHONE_TONES: [(&str, u16); 3] = [("Silence", 0), ("440 Hz", 440), ("1000 Hz", 1000)];
fn describe_sound(sound: Option<Sound>) -> String {
    match sound {
        Some(Sound::Playing(level)) => format!("{level} dB"),
        Some(Sound::Off) => "Off".into(),
        Some(Sound::Silent) | None => "Silent".into(),
    }
}
/// A bar as long as a sound is loud, from -60 dB to full scale.
fn meter(sound: Option<Sound>, at: (f32, f32), size: (f32, f32), z: f32) -> Div {
    let loudness = match sound {
        Some(Sound::Playing(level)) => (1. + level as f32 / 60.).clamp(0., 1.),
        _ => 0.,
    };
    chip(at, size, z).child(
        div()
            .h_full()
            .w(gpui::relative(loudness))
            .rounded(px(3. * z))
            .bg(rgb(0x5fc98a)),
    )
}
/// A button with a label.
fn key(text: &'static str, pressed: bool, z: f32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5. * z))
        .bg(rgb(if pressed { 0x69a9ef } else { 0x434a57 }))
        .text_size(px(12. * z))
        .text_color(rgb(TEXT))
        .cursor_pointer()
        .child(text)
}
/// Pixels in as few rows as fit, as large as they fit.
fn strip(pixels: Vec<[u8; 3]>) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let count = pixels.len();
            let pitch = |rows: usize| {
                let across = count.div_ceil(rows) as f32;
                (width / across).min(height / rows as f32)
            };
            let rows = (1..=count).max_by(|a, b| pitch(*a).total_cmp(&pitch(*b)));
            let rows = rows.unwrap_or(1);
            let (columns, pitch) = (count.div_ceil(rows), pitch(rows));
            for (index, [red, green, blue]) in pixels.iter().enumerate() {
                let (row, column) = (index / columns, index % columns);
                let left = (width - pitch * columns as f32) / 2.;
                let at = gpui::point(
                    px(left + pitch * (column as f32 + 0.1)),
                    px(pitch * (row as f32 + 0.1)),
                );
                let size = px(pitch * 0.8);
                // An LED at a tenth of its power looks far brighter than a tenth.
                let bright = |light: u8| ((f32::from(light) / 255.).powf(1. / 2.2) * 255.) as u8;
                let color = u32::from_be_bytes([0, bright(*red), bright(*green), bright(*blue)]);
                let light = gpui::Bounds::new(bounds.origin + at, gpui::size(size, size));
                window.paint_quad(
                    gpui::fill(light, rgb(if color == 0 { 0x11161d } else { color }))
                        .corner_radii(size / 5.),
                );
            }
        },
    )
}
/// Puts something exactly over the glass of a display.
fn over_glass<E: Styled>(element: E, part: &Component, z: f32) -> E {
    let glass = part_shape::glass(part);
    element
        .left(px(glass.x * z))
        .top(px(glass.y * z))
        .w(px(glass.w * z))
        .h(px(glass.h * z))
}
fn oled_glass(frame: Vec<u8>, rotation: Rotation) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            window.paint_quad(gpui::fill(bounds, rgb(0x050a0f)));
            let (columns, rows) = if rotation.is_sideways() {
                (64., 128.)
            } else {
                (128., 64.)
            };
            let sx = bounds.size.width / columns;
            let sy = bounds.size.height / rows;
            // One rectangle per run of lit pixels in a row.
            for y in 0..64 {
                let lit = |x: &usize| frame[(y / 8) * 128 + x] & (1 << (y % 8)) != 0;
                let mut x = 0;
                while x < 128 {
                    let run = (x..128).take_while(lit).count();
                    if run > 0 {
                        let lit = Rect {
                            x: x as f32,
                            y: y as f32,
                            w: run as f32,
                            h: 1.,
                        };
                        let lit = part_shape::turn(lit, (128., 64.), rotation);
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(
                                bounds.origin + gpui::point(sx * lit.x, sy * lit.y),
                                gpui::size(sx * lit.w, sy * lit.h),
                            ),
                            rgb(0x7ceeff),
                        ));
                    }
                    x += run + 1;
                }
            }
        },
    )
}
fn sensor_button(
    text: &'static str,
    id: &str,
    t: f32,
    h: f32,
    z: f32,
    cx: &Context<Studio>,
) -> impl IntoElement {
    let id = id.to_owned();
    div()
        .id(gpui::SharedString::from(format!("{id}-{text}")))
        .px(px(8. * z))
        .py(px(4. * z))
        .text_size(px(12. * z))
        .line_height(px(17. * z))
        .text_color(rgb(TEXT))
        .bg(rgb(0x343943))
        .rounded_md()
        .cursor_pointer()
        .child(text)
        .on_click(cx.listener(move |v, _, _, cx| v.adjust_sensor(&id, t, h, cx)))
}
