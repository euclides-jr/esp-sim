use super::{Studio, view::label};
use crate::domain::{Component, PartKind};
use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
pub(super) fn render(studio: &Studio, part: &Component, cx: &Context<Studio>) -> AnyElement {
    let z = studio.zoom;
    let (pan_x, pan_y) = studio.pan;
    let led_artwork = studio.asset_root.join("wokwi").join(
        if studio.leds.get(&part.id).copied().unwrap_or(false) {
            "led-on.png"
        } else {
            "led-off.png"
        },
    );
    match part.kind {
        PartKind::Sht31 => {
            let id = part.id.clone();
            let reading = studio.sensors.get(&id).copied().unwrap_or_default();
            div()
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .absolute()
                .left(px(part.position.0 * z + pan_x))
                .top(px(part.position.1 * z + pan_y))
                .w(px(240. * z))
                .h(px(180. * z))
                .rounded_md()
                .bg(rgb(0x22463d))
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x48515e
                }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .id(gpui::SharedString::from(format!("drag-{}", id)))
                        .child("SHT31 · drag here")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.begin_drag(id.clone(), e.position, cx)
                            }),
                        ),
                )
                .child(label(
                    format!(
                        "{:.1} °C · {:.0}% RH",
                        reading.temperature, reading.humidity
                    ),
                    0xe6e8ec,
                ))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(sensor_button("T −", &part.id, -1., 0., cx))
                        .child(sensor_button("T +", &part.id, 1., 0., cx))
                        .child(sensor_button("RH −", &part.id, 0., -5., cx))
                        .child(sensor_button("RH +", &part.id, 0., 5., cx)),
                )
                .child(label("I²C · 0x44", 0x9ba3b1))
                .into_any_element()
        }
        PartKind::Oled => {
            let id = part.id.clone();
            let frame = studio
                .displays
                .get(&part.id)
                .cloned()
                .unwrap_or_else(|| vec![0; 1024]);
            div()
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .absolute()
                .left(px(part.position.0 * z + pan_x))
                .top(px(part.position.1 * z + pan_y))
                .w(px(284. * z))
                .h(px(195. * z))
                .bg(rgb(0x123253))
                .rounded_md()
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x48515e
                }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            window.paint_quad(gpui::fill(bounds, rgb(0x050a0f)));
                            let sx = bounds.size.width / 128.;
                            let sy = bounds.size.height / 64.;
                            for y in 0..64 {
                                for x in 0..128 {
                                    if frame[(y / 8) * 128 + x] & (1 << (y % 8)) != 0 {
                                        window.paint_quad(gpui::fill(
                                            gpui::Bounds::new(
                                                bounds.origin
                                                    + gpui::point(sx * x as f32, sy * y as f32),
                                                gpui::size(sx, sy),
                                            ),
                                            rgb(0x7ceeff),
                                        ));
                                    }
                                }
                            }
                        },
                    )
                    .w(px(256. * z))
                    .h(px(128. * z)),
                )
                .child(label("SSD1306 · 128×64 · 0x3C", 0xe6e8ec))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.begin_drag(id.clone(), e.position, cx)
                    }),
                )
                .into_any_element()
        }
        PartKind::Resistor => {
            let id = part.id.clone();
            div()
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .absolute()
                .left(px(part.position.0 * z + pan_x))
                .top(px(part.position.1 * z + pan_y))
                .w(px(150. * z))
                .h(px(80. * z))
                .rounded_md()
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x343943
                }))
                .bg(rgb(0x252a32))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    gpui::img(studio.asset_root.join("wokwi/resistor-220.png"))
                        .w(px(130. * z))
                        .h(px(25. * z)),
                )
                .child(label("220 Ω · series", 0xe6e8ec))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.begin_drag(id.clone(), e.position, cx)
                    }),
                )
                .into_any_element()
        }
        PartKind::Board => {
            let component_id = part.id.clone();
            div()
                .absolute()
                .top(px(part.position.1 * z + pan_y))
                .left(px(part.position.0 * z + pan_x))
                .w(px(300. * z))
                .h(px(380. * z))
                .rounded_xl()
                .bg(rgb(0x26303a))
                .flex()
                .items_center()
                .justify_center()
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x26303a
                }))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.begin_drag(component_id.clone(), e.position, cx);
                    }),
                )
                .child(
                    div().absolute().left(px(30. * z)).top(px(30. * z)).child(
                        gpui::img(studio.asset_root.join("seeed/xiao-esp32c6-vertical.png"))
                            .w(px(185.658 * z))
                            .h(px(240. * z)),
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(20. * z))
                        .top(px(285. * z))
                        .whitespace_nowrap()
                        .child("XIAO ESP32C6"),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(20. * z))
                        .top(px(315. * z))
                        .child(label("D2 = GPIO2 · D3 = GPIO21", 0x9ba3b1)),
                )
                .into_any_element()
        }
        PartKind::Led => {
            let component_id = part.id.clone();
            div()
                .absolute()
                .top(px(part.position.1 * z + pan_y))
                .left(px(part.position.0 * z + pan_x))
                .size(px(110. * z))
                .rounded_lg()
                .bg(rgb(0x252a32))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(gpui::img(led_artwork).w(px(48. * z)).h(px(60. * z)))
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x252a32
                }))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.begin_drag(component_id.clone(), e.position, cx);
                    }),
                )
                .child("LED")
                .into_any_element()
        }
        PartKind::Button => {
            let component_id = part.id.clone();
            div()
                .absolute()
                .left(px(part.position.0 * z + pan_x))
                .top(px(part.position.1 * z + pan_y))
                .id(gpui::SharedString::from(format!("component-{}", part.id)))
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .rounded_md()
                .border_2()
                .border_color(rgb(if studio.selected == part.id {
                    0x69a9ef
                } else {
                    0x343943
                }))
                .child(
                    div()
                        .id(gpui::SharedString::from(format!("drag-{}", part.id)))
                        .child("Push button · drag here")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.begin_drag(component_id.clone(), e.position, cx)
                            }),
                        ),
                )
                .child(
                    div()
                        .id(gpui::SharedString::from(format!("control-{}", part.id)))
                        .cursor_pointer()
                        .child(
                            gpui::img(studio.asset_root.join("wokwi").join(
                                if studio.pressed.contains(&part.id) {
                                    "button-down.png"
                                } else {
                                    "button-up.png"
                                },
                            ))
                            .w(px(90. * z))
                            .h(px(60. * z)),
                        )
                        .on_click({
                            let id = part.id.clone();
                            cx.listener(move |v, _, _, cx| v.toggle_button(&id, cx))
                        }),
                )
                .child(label(
                    if studio.pressed.contains(&part.id) {
                        "Button · PRESSED"
                    } else {
                        "Button · RELEASED"
                    },
                    0xd5d9df,
                ))
                .into_any_element()
        }
    }
}

fn sensor_button(
    text: &'static str,
    id: &str,
    t: f32,
    h: f32,
    cx: &Context<Studio>,
) -> impl IntoElement {
    let id = id.to_owned();
    div()
        .id(gpui::SharedString::from(format!("{id}-{text}")))
        .px_2()
        .py_1()
        .bg(rgb(0x343943))
        .rounded_md()
        .cursor_pointer()
        .child(text)
        .on_click(cx.listener(move |v, _, _, cx| v.adjust_sensor(&id, t, h, cx)))
}
