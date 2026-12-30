use super::{Studio, part_shape};
use crate::domain::{Component, PartKind};
use gpui::{AnyElement, Context, Div, SharedString, Stateful, div, prelude::*, px, rgb};

/// Convert an RGB888 controller frame to the BGRA texture GPUI expects.
pub(super) fn lcd_image(frame: &[u8]) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let panel = crate::domain::st77xx::WAVESHARE_35_LCD_F;
    let pixels = frame
        .chunks_exact(3)
        .flat_map(|p| [p[2], p[1], p[0], 0xff])
        .collect();
    let buffer = image::RgbaImage::from_raw(panel.width as u32, panel.height as u32, pixels)?;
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
        PartKind::Board => body(studio, part, 0x26303a, cx)
            .child(
                gpui::img(studio.asset_root.join("seeed/xiao-esp32c6-vertical.png"))
                    .absolute()
                    .left(px(part_shape::BOARD_ART.0 * z))
                    .top(px(part_shape::BOARD_ART.1 * z))
                    .w(px(185.658 * z))
                    .h(px(240. * z)),
            )
            .child(caption("XIAO ESP32C6", 278., z)),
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
                    8.,
                    z,
                ))
                .child(
                    oled_glass(frame)
                        .absolute()
                        .left(px(14. * z))
                        .top(px(34. * z))
                        .w(px(256. * z))
                        .h(px(128. * z)),
                )
        }
        PartKind::Sht31 => {
            let reading = studio.sensors.get(&part.id).copied().unwrap_or_default();
            body(studio, part, 0x22463d, cx)
                .child(caption("SHT31 · 0x44", 12., z))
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
        PartKind::WaveshareLcd35F => body(studio, part, 0x14181d, cx)
            .child(
                div()
                    .absolute()
                    .left(px(80. * z))
                    .top(px(24. * z))
                    .w(px(240. * z))
                    .h(px(360. * z))
                    .bg(rgb(0x000000))
                    .children(
                        studio
                            .lcds
                            .get(&part.id)
                            .map(|image| gpui::img(image.clone()).size_full()),
                    ),
            )
            .child(caption("Waveshare 3.5 LCD (F)", 396., z))
            .child(note("ST7796S · 320×480", 418., z)),
    }
    .into_any_element()
}

/// The outline every part shares: placed on the canvas, selectable, and draggable.
fn body(studio: &Studio, part: &Component, color: u32, cx: &Context<Studio>) -> Stateful<Div> {
    let z = studio.zoom;
    let (w, h) = part_shape::size(part.kind);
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
fn oled_glass(frame: Vec<u8>) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            window.paint_quad(gpui::fill(bounds, rgb(0x050a0f)));
            let sx = bounds.size.width / 128.;
            let sy = bounds.size.height / 64.;
            // One rectangle per run of lit pixels in a row.
            for y in 0..64 {
                let lit = |x: &usize| frame[(y / 8) * 128 + x] & (1 << (y % 8)) != 0;
                let mut x = 0;
                while x < 128 {
                    let run = (x..128).take_while(lit).count();
                    if run > 0 {
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(
                                bounds.origin + gpui::point(sx * x as f32, sy * y as f32),
                                gpui::size(sx * run as f32, sy),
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
