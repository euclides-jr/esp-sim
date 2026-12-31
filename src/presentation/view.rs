use super::{wire_router::Side, *};
use crate::domain::{PartKind, board::Board};
use gpui::{IntoElement, Render, SharedString, Window, div, px, rgb};
pub(super) fn label(t: impl Into<SharedString>, c: u32) -> impl IntoElement {
    div().text_sm().text_color(rgb(c)).child(t.into())
}
const CATALOG: [(&str, PartKind); 17] = [
    ("Add LED", PartKind::Led),
    ("Add resistor", PartKind::Resistor),
    ("Add button", PartKind::Button),
    ("Add knob", PartKind::Knob),
    ("Add encoder", PartKind::Encoder),
    ("Add IR remote", PartKind::IrReceiver),
    ("Add SHT31", PartKind::Sht31),
    ("Add DHT22", PartKind::Dht22),
    ("Add servo", PartKind::Servo),
    ("Add LED strip", PartKind::Strip),
    ("Add amplifier", PartKind::Max98357a),
    ("Add audio codec", PartKind::Es8311),
    ("Add OLED", PartKind::Oled),
    ("Add 3.5 LCD (F)", PartKind::WaveshareLcd35F),
    ("Add 5 DSI Touch", PartKind::Waveshare5Dsi),
    ("Add ADS1115", PartKind::Ads1115),
    ("Add I2C switch", PartKind::Tca9548a),
];
fn describe(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Board(Board::XiaoEsp32C6) => "XIAO ESP32C6 · all header pins",
        PartKind::Board(Board::XiaoEsp32S3) => "XIAO ESP32S3 · all header pins",
        PartKind::Board(Board::Esp32P4FunctionEv) => {
            "ESP32-P4 Function EV Board · header J1 and DSI connector"
        }
        PartKind::Board(Board::WaveshareP4Wifi6) => {
            "Waveshare ESP32-P4-WIFI6-DEV-KIT · header, DSI connector, audio codec pins · log over USB"
        }
        PartKind::Board(Board::Esp32S31FunctionCore) => {
            "ESP32-S31-Function-CoreBoard-1 · header J2"
        }
        PartKind::Board(Board::Dfr1154) => {
            "DFR1154 AI camera board · CAM and Gravity connectors, BOOT button, LED, amplifier pins · log over USB"
        }
        PartKind::Led => "Red LED · A / C",
        PartKind::Button => "Push button · A / B · hold to press, right-click to latch",
        PartKind::Resistor => "220 Ω · series connectivity only; no analog current model",
        PartKind::WaveshareLcd35F => {
            "320×480 ST7796S over SPI · GT911 touch over I2C: wire TP_SDA and TP_SCL, run, and click the glass"
        }
        PartKind::Waveshare5Dsi => {
            "720×1280 HX8394 over MIPI DSI · backlight and GT911 touch on SDA and SCL: run, and click the glass"
        }
        PartKind::Knob => {
            "Potentiometer · drag or scroll to turn · SIG needs an ADC pin or an ADS1115 input"
        }
        PartKind::Max98357a => {
            "MAX98357A · I2S amplifier · shows what its speaker plays · SD low shuts it down"
        }
        PartKind::Es8311 => {
            "ES8311 · speaker and microphone on I2S, set up over I2C · CE open or GND 0x18, VCC 0x19"
        }
        PartKind::Ads1115 => "ADC · ADDR open or GND 0x48, VCC 0x49, SDA 0x4A, SCL 0x4B",
        PartKind::Oled => "128×64 over I2C · ADDR open or GND 0x3C, VCC 0x3D",
        PartKind::Sht31 => "Temperature and humidity sensor · address 0x44",
        PartKind::Tca9548a => "Eight I2C channels · 0x70, plus 1, 2 and 4 for A0, A1 and A2 at VCC",
        PartKind::Servo => "Turns to 0–180° for pulses of 1–2 ms",
        PartKind::Encoder => "KY-040 · drag or scroll to turn, 20 clicks a turn · SW is optional",
        PartKind::Dht22 => "Temperature and humidity sensor on one wire",
        PartKind::Strip => "WS2812 LEDs on one wire · as many as the firmware sends, up to 256",
        PartKind::IrReceiver => "Click a key to send its NEC code to the receiver",
    }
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
        self.turn_pictures();
        self.release_old_pictures(window);
        for lcd in self.lcds.values_mut() {
            lcd.drawn = true;
        }
        let z = self.zoom;
        let wires = super::wires::render(self, cx);
        let menu = super::wire_menu::render(self, window, cx);
        let status = self.status.clone();
        div()
            .relative()
            .key_context("Studio")
            .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| v.move_pointer(e, cx)))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.drag = None;
                    v.held_knob = None;
                    v.lift_finger();
                    v.release_held_button(cx);
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.lift_finger();
                    v.release_held_button(cx);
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
            .on_action(cx.listener(|v, _: &Pause, _, cx| v.toggle_pause(cx)))
            .on_action(cx.listener(|v, _: &Step, _, cx| v.step(cx)))
            .on_action(cx.listener(|v, _: &Rotate, _, cx| v.rotate_selected(cx)))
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
                    .on_mouse_down(gpui::MouseButton::Left, |event, window, _| {
                        super::window_frame::title_bar_pressed(event, window)
                    })
                    .child("ESP Studio")
                    .child(label(status, 0x93d7b1))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            // Pressing a button must not start a window move.
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .child(btn("Firmware…", 0x343943, |v, c| v.choose_firmware(c), cx))
                            .child(btn("Run · F5", 0x225c47, |v, c| v.run(c), cx))
                            .child(btn("Stop · F6", 0x343943, |v, c| v.stop(c), cx))
                            .child(btn("Reset · F7", 0x343943, |v, c| v.reset(c), cx))
                            .child(btn(
                                if self.paused {
                                    "Resume · F8"
                                } else {
                                    "Pause · F8"
                                },
                                0x343943,
                                |v, c| v.toggle_pause(c),
                                cx,
                            ))
                            .child(btn("Step · F9", 0x343943, |v, c| v.step(c), cx))
                            .child(btn(
                                match self.slowdown {
                                    1 => "Speed 100%",
                                    2 => "Speed 50%",
                                    10 => "Speed 10%",
                                    _ => "Speed 1%",
                                },
                                0x343943,
                                |v, c| v.change_speed(c),
                                cx,
                            ))
                            .child(btn(
                                if self.sound { "Sound on" } else { "Sound off" },
                                0x343943,
                                |v, c| {
                                    v.toggle_sound();
                                    c.notify();
                                },
                                cx,
                            )),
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
                            .child(label(self.layout.board().chip(), 0xcbd0d9))
                            .children(CATALOG.map(|(name, kind)| {
                                btn(name, 0x343943, move |v, c| v.add_part(kind, c), cx)
                            })),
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
                            // Painted in order, so wires cover components and pins cover wires.
                            .children(
                                self.layout
                                    .components
                                    .iter()
                                    .map(|part| super::components::render(self, part, cx)),
                            )
                            .children(wires)
                            .children(self.layout.components.iter().flat_map(|part| {
                                part.kind
                                    .pins()
                                    .iter()
                                    .filter_map(|pin| self.pin_marker(part, pin, cx))
                            })),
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
                            .children(
                                // The board stays, but can be another one.
                                (self.selected == "board")
                                    .then(|| {
                                        Board::ALL.map(|board| {
                                            let used = self.layout.board() == board;
                                            btn(
                                                board.name(),
                                                if used { 0x2f5f9e } else { 0x343943 },
                                                move |v, c| v.change_board(board, c),
                                                cx,
                                            )
                                        })
                                    })
                                    .into_iter()
                                    .flatten(),
                            )
                            .children(
                                self.kind(&self.selected)
                                    .is_some_and(PartKind::is_display)
                                    .then(|| {
                                        btn("Rotate · R", 0x343943, |v, c| v.rotate_selected(c), cx)
                                    }),
                            )
                            .children((self.selected != "board").then(|| {
                                btn(
                                    "Remove selected part",
                                    0x343943,
                                    |v, c| v.remove_selected(c),
                                    cx,
                                )
                            }))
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
                                describe(
                                    self.kind(&self.selected)
                                        .unwrap_or(PartKind::Board(Board::default())),
                                ),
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
                    .child(self.serial.render(cx)),
            )
            .children(menu)
            .children(super::window_frame::resize_edges(window))
    }
}

impl Studio {
    /// A clickable pin on the edge of a part, with its label just inside.
    fn pin_marker(
        &self,
        part: &crate::domain::Component,
        name: &'static str,
        cx: &Context<Studio>,
    ) -> Option<impl IntoElement + use<>> {
        const SIZE: f32 = 12.;
        const LABEL: f32 = 120.;
        let z = self.zoom;
        let terminal = super::part_shape::terminal(part, name)?;
        let pin = crate::domain::PinRef {
            component: part.id.clone(),
            pin: name.into(),
        };
        let active = self.pending_pin.as_ref() == Some(&pin);
        let size = (SIZE * z).max(8.);
        let (align, left, top) = match terminal.side {
            Side::Left => (gpui::TextAlign::Left, 11., -8.),
            Side::Top => (gpui::TextAlign::Center, -LABEL / 2., 9.),
            Side::Right => (gpui::TextAlign::Right, -11. - LABEL, -8.),
            Side::Bottom => (gpui::TextAlign::Center, -LABEL / 2., -25.),
        };
        let label = div()
            .absolute()
            // From the marker's own corner to its center, then to the label.
            .left(px(size / 2. + left * z))
            .top(px(size / 2. + top * z))
            .w(px(LABEL * z))
            .whitespace_nowrap()
            .text_align(align)
            .text_size(px(11. * z))
            .line_height(px(16. * z))
            .text_color(rgb(0xc3cad5))
            .child(super::part_shape::label(part.kind, name));
        Some(
            div()
                .absolute()
                .left(px(terminal.at.0 * z + self.pan.0 - size / 2.))
                .top(px(terminal.at.1 * z + self.pan.1 - size / 2.))
                .size(px(size))
                .child(label)
                .child(
                    div()
                        .id(SharedString::from(format!("pin-{}-{name}", part.id)))
                        .size_full()
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(0xe6e8ec))
                        .bg(rgb(if active { 0xe9c46a } else { 0x3883b5 }))
                        .cursor_pointer()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.click_pin(pin.clone(), cx);
                            }),
                        ),
                ),
        )
    }
}
