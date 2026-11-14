use super::*;
use gpui::{IntoElement, Render, SharedString, Window, div, px, rgb};
pub(super) fn label(t: impl Into<SharedString>, c: u32) -> impl IntoElement {
    div().text_sm().text_color(rgb(c)).child(t.into())
}
pub(super) fn btn(
    t: &'static str,
    c: u32,
    cb: impl Fn(&mut Studio, &mut Context<Studio>) + 'static,
    cx: &Context<Studio>,
) -> impl IntoElement {
    div()
        .id(t)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(c))
        .text_sm()
        .child(t)
        .on_click(cx.listener(move |v, _, _, cx| cb(v, cx)))
}
impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let z = self.zoom;
        let (pan_x, pan_y) = self.pan;
        let menu = super::wire_menu::render(self, window, cx);
        let status = self.status.clone();
        let logs = self.serial.clone();
        div()
            .relative()
            .key_context("Studio")
            .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| v.move_pointer(e, cx)))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|v, _, _, _| {
                    v.drag = None;
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Middle,
                cx.listener(|v, _, _, _| {
                    v.pan_pointer = None;
                }),
            )
            .track_focus(&self.focus)
            .on_action(cx.listener(|v, _: &Undo, _, cx| v.undo(cx)))
            .on_action(cx.listener(|v, _: &Redo, _, cx| v.redo(cx)))
            .on_action(cx.listener(|v, _: &Run, _, cx| v.run(cx)))
            .on_action(cx.listener(|v, _: &Stop, _, cx| v.stop(cx)))
            .on_action(cx.listener(|v, _: &Reset, _, cx| v.reset(cx)))
            .on_action(cx.listener(|v, _: &SaveLayout, _, cx| v.save_layout(cx)))
            .on_action(cx.listener(|v, _: &OpenLayout, _, cx| v.open_layout(cx)))
            .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    v.wire_menu = None;
                    cx.notify();
                    return;
                }
                let step = if e.keystroke.modifiers.shift { 20. } else { 5. };
                v.move_selection(&e.keystroke.key, step, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x111318))
            .text_color(rgb(0xe6e8ec))
            .child(
                div()
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .bg(rgb(0x191c22))
                    .child("ESP Studio")
                    .child(label(status, 0x93d7b1))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(btn("Firmware…", 0x343943, |v, c| v.choose_firmware(c), cx))
                            .child(btn("Run · F5", 0x225c47, |v, c| v.run(c), cx))
                            .child(btn("Stop · F6", 0x343943, |v, c| v.stop(c), cx))
                            .child(btn("Reset · F7", 0x343943, |v, c| v.reset(c), cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(170.))
                            .p_3()
                            .child("COMPONENTS")
                            .child(label("ESP32-C6", 0xcbd0d9))
                            .child(btn(
                                "Add SHT31",
                                0x343943,
                                |v, c| v.add_part(crate::domain::PartKind::Sht31, c),
                                cx,
                            ))
                            .child(btn(
                                "Add OLED",
                                0x343943,
                                |v, c| v.add_part(crate::domain::PartKind::Oled, c),
                                cx,
                            ))
                            .child(btn(
                                "Add resistor",
                                0x343943,
                                |v, c| v.add_part(crate::domain::PartKind::Resistor, c),
                                cx,
                            ))
                            .child(btn(
                                "Add LED",
                                0x343943,
                                |v, c| v.add_part(crate::domain::PartKind::Led, c),
                                cx,
                            ))
                            .child(btn(
                                "Add button",
                                0x343943,
                                |v, c| v.add_part(crate::domain::PartKind::Button, c),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .relative()
                            .bg(rgb(0x15191f))
                            .on_mouse_down(
                                gpui::MouseButton::Middle,
                                cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
                                    v.drag = None;
                                    v.pan_pointer = Some(e.position);
                                    cx.notify();
                                }),
                            )
                            .overflow_hidden()
                            .on_scroll_wheel(cx.listener(|v, e: &gpui::ScrollWheelEvent, _, cx| {
                                let delta = e.delta.pixel_delta(px(20.));
                                let dy: f32 = delta.y.into();
                                let dx: f32 = delta.x.into();
                                if e.modifiers.alt {
                                    // Wayland may translate Shift+wheel into horizontal delta.
                                    // Accept either axis for explicit vertical panning.
                                    v.pan.1 += if dy.abs() > dx.abs() { dy } else { dx };
                                } else if e.modifiers.shift {
                                    v.pan.0 += if dx.abs() > dy.abs() { dx } else { dy };
                                } else {
                                    v.zoom = (v.zoom * (dy * 0.002).exp()).clamp(0.35, 2.5);
                                }
                                cx.notify();
                            }))
                            .children(self.layout.connections.iter().enumerate().filter_map(
                                |(index, connection)| {
                                    let from = pin_position(&self.layout, &connection.from)?;
                                    let to = pin_position(&self.layout, &connection.to)?;
                                    let color = if connection.from.pin == "GND"
                                        || connection.to.pin == "GND"
                                    {
                                        0x969da8
                                    } else {
                                        0x65ce91
                                    };
                                    Some(
                                        gpui::deferred(wire(
                                            from,
                                            to,
                                            z,
                                            (pan_x, pan_y),
                                            color,
                                            index,
                                            cx,
                                        ))
                                        .with_priority(1),
                                    )
                                },
                            ))
                            .children(
                                self.layout
                                    .components
                                    .iter()
                                    .map(|part| super::components::render(self, part, cx)),
                            )
                            .children(
                                self.layout
                                    .components
                                    .iter()
                                    .flat_map(|part| {
                                        part.kind.pins().iter().map(move |pin| {
                                            crate::domain::PinRef {
                                                component: part.id.clone(),
                                                pin: (*pin).into(),
                                            }
                                        })
                                    })
                                    .filter_map(|pin| {
                                        let position = pin_position(&self.layout, &pin)?;
                                        let active = self
                                            .pending_pin
                                            .as_ref()
                                            .map(|p| {
                                                p.component == pin.component && p.pin == pin.pin
                                            })
                                            .unwrap_or(false);
                                        Some(
                                            gpui::deferred(pin_marker(
                                                position,
                                                z,
                                                (pan_x, pan_y),
                                                self.layout
                                                    .components
                                                    .iter()
                                                    .find(|p| p.id == pin.component)
                                                    .map(|part| {
                                                        if part.kind
                                                            == crate::domain::PartKind::Board
                                                        {
                                                            position.0 < part.position.0 + 125.
                                                        } else {
                                                            pin.pin == "C" || pin.pin == "1"
                                                            || (part.kind
                                                                == crate::domain::PartKind::Button
                                                                && pin.pin == "A")
                                                        }
                                                    })
                                                    .unwrap_or(false),
                                                pin,
                                                active,
                                                cx,
                                            ))
                                            .with_priority(2),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("properties-panel")
                            .w(px(230.))
                            .flex_shrink_0()
                            .overflow_y_scroll()
                            .p_3()
                            .child("PROPERTIES")
                            .child(label(format!("Selected: {}", self.selected), 0x9ba3b1))
                            .child(btn(
                                "Remove selected part",
                                0x343943,
                                |v, c| v.remove_selected(c),
                                cx,
                            ))
                            .child(label("Click two pins to connect", 0x9ba3b1))
                            .child(label("Right-click wire for options", 0x9ba3b1))
                            .child(label(
                                self.pending_pin
                                    .as_ref()
                                    .map(|pin| format!("From: {}.{}", pin.component, pin.pin))
                                    .unwrap_or_else(|| "Select a starting pin".into()),
                                0xe9c46a,
                            ))
                            .child(btn(
                                "Cancel wire",
                                0x343943,
                                |v, cx| {
                                    v.pending_pin = None;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(label(
                                format!(
                                    "Firmware: {}",
                                    self.firmware
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                ),
                                0x9ba3b1,
                            ))
                            .child(label("Undo: Ctrl+Z", 0x9ba3b1))
                            .child(label("Redo: Ctrl+Shift+Z", 0x9ba3b1))
                            .child(label("Drag a component to move", 0x9ba3b1))
                            .child(label("Arrow keys: move selection", 0x9ba3b1))
                            .child(label("Shift: larger steps", 0x9ba3b1))
                            .child(btn("Save · Ctrl+S", 0x343943, |v, c| v.save_layout(c), cx))
                            .child(btn("Open · Ctrl+O", 0x343943, |v, c| v.open_layout(c), cx))
                            .child(label(
                                if self.layout.components.iter().any(|p| {
                                    p.id == self.selected && p.kind == crate::domain::PartKind::Led
                                }) {
                                    "Red LED · A / C"
                                } else if self.layout.components.iter().any(|p| {
                                    p.id == self.selected
                                        && p.kind == crate::domain::PartKind::Button
                                }) {
                                    "Push button · A / B"
                                } else {
                                    if self.layout.components.iter().any(|p| {
                                        p.id == self.selected
                                            && p.kind == crate::domain::PartKind::Resistor
                                    }) {
                                        "220 Ω · series connectivity only; no analog current model"
                                    } else {
                                        "XIAO ESP32C6 · esp-hal firmware"
                                    }
                                },
                                0xd5d9df,
                            ))
                            .child(label(format!("Zoom: {:.0}%", z * 100.), 0x9ba3b1))
                            .child(label("Middle-drag: pan", 0x9ba3b1))
                            .child(label("Wheel: zoom", 0x9ba3b1))
                            .child(label("Shift+wheel: pan horizontally", 0x9ba3b1))
                            .child(label("Alt+wheel: pan vertically", 0x9ba3b1))
                            .child(btn(
                                "Center canvas",
                                0x343943,
                                |v, cx| {
                                    v.zoom = 1.;
                                    v.pan = (0., 0.);
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .h(px(150.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_2()
                    .bg(rgb(0x171a20))
                    .child(label("SERIAL MONITOR", 0x9ba3b1))
                    .child(
                        div()
                            .id("serial-output")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.serial_scroll)
                            .children(logs.into_iter().map(|l| {
                                div()
                                    .flex_shrink_0()
                                    .font_family("monospace")
                                    .text_sm()
                                    .text_color(rgb(0xa8dfbf))
                                    .child(l)
                            })),
                    ),
            )
            .children(menu)
    }
}

fn wire(
    from: (f32, f32),
    to: (f32, f32),
    zoom: f32,
    pan: (f32, f32),
    color: u32,
    index: usize,
    cx: &Context<Studio>,
) -> impl IntoElement {
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .child(
            div()
                .absolute()
                .left(px(from.0.min(to.0) * zoom + pan.0))
                .top(px(from.1 * zoom + pan.1))
                .w(px((from.0 - to.0).abs() * zoom + 2.))
                .h(px(6.))
                .child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .w_full()
                        .h(px(2.))
                        .bg(rgb(color)),
                )
                .id(("wire-h", index))
                .cursor_pointer()
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        v.wire_menu = Some((index, e.position));
                        cx.notify();
                    }),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px(to.0 * zoom + pan.0))
                .top(px(from.1.min(to.1) * zoom + pan.1))
                .w(px(6.))
                .h(px((from.1 - to.1).abs() * zoom + 2.))
                .child(
                    div()
                        .absolute()
                        .left(px(2.))
                        .h_full()
                        .w(px(2.))
                        .bg(rgb(color)),
                )
                .id(("wire-v", index))
                .cursor_pointer()
                .on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        v.wire_menu = Some((index, e.position));
                        cx.notify();
                    }),
                ),
        )
}

fn pin_marker(
    position: (f32, f32),
    zoom: f32,
    pan: (f32, f32),
    label_left: bool,
    pin: crate::domain::PinRef,
    active: bool,
    cx: &Context<Studio>,
) -> impl IntoElement {
    let pin_label = if pin.component == "board" {
        super::board_pins::label(&pin.pin)
    } else {
        pin.pin.clone()
    };
    div()
        .absolute()
        .left(px(position.0 * zoom + pan.0 - 7.))
        .top(px(position.1 * zoom + pan.1 - 7.))
        .size(px(14.))
        .rounded_full()
        .border_2()
        .border_color(rgb(0xe6e8ec))
        .bg(rgb(if active { 0xe9c46a } else { 0x3883b5 }))
        .cursor_pointer()
        .id(gpui::SharedString::from(format!(
            "pin-{}-{}",
            pin.component, pin.pin
        )))
        .child(
            div()
                .absolute()
                .left(px(if label_left { -151. } else { 17. }))
                .w(px(148.))
                .whitespace_nowrap()
                .text_align(if label_left {
                    gpui::TextAlign::Right
                } else {
                    gpui::TextAlign::Left
                })
                .top(px(-3.))
                .text_xs()
                .text_color(rgb(0xe6e8ec))
                .child(pin_label),
        )
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                v.click_pin(pin.clone(), cx);
            }),
        )
}

fn pin_position(layout: &crate::domain::Layout, pin: &crate::domain::PinRef) -> Option<(f32, f32)> {
    let part = layout.components.iter().find(|p| p.id == pin.component)?;
    let (x, y) = part.position;
    match part.kind {
        crate::domain::PartKind::Board => Some(super::board_pins::position((x, y), &pin.pin)),
        crate::domain::PartKind::Led => {
            Some((x + if pin.pin == "A" { 65. } else { 45. }, y + 110.))
        }
        crate::domain::PartKind::Sht31 => Some((
            x + match pin.pin.as_str() {
                "GND" => 20.,
                "VCC" => 80.,
                "SCL" => 150.,
                _ => 220.,
            },
            y + 180.,
        )),
        crate::domain::PartKind::Oled => Some((
            x + match pin.pin.as_str() {
                "GND" => 32.,
                "VCC" => 100.,
                "SCL" => 180.,
                _ => 250.,
            },
            y + 195.,
        )),
        crate::domain::PartKind::Resistor => {
            Some((x + if pin.pin == "1" { 10. } else { 140. }, y + 28.))
        }
        crate::domain::PartKind::Button => {
            Some((x + if pin.pin == "A" { 0. } else { 110. }, y + 65.))
        }
    }
}
