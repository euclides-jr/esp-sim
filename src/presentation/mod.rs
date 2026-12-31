use crate::{
    application::{LayoutStore, Pace, Project, Settings, SimulationEvent, Simulator},
    domain::{
        Layout, PartKind, Rotation,
        board::Board,
        module::{Action, Shown},
    },
};
use gpui::{Context, prelude::*};
mod components;
mod history;
mod part_shape;
mod serial_log;
mod view;
mod window_frame;
mod wire_menu;
mod wire_router;
mod wires;
gpui::actions!(
    studio,
    [
        Run, Stop, Reset, Pause, Step, SaveLayout, OpenLayout, Undo, Redo, Rotate
    ]
);
struct ComponentDrag {
    pointer: gpui::Point<gpui::Pixels>,
    recorded: bool,
}
/// A finger, moved by the mouse, on an LCD.
struct Finger {
    lcd: String,
    glass: gpui::Bounds<gpui::Pixels>,
    pixel: (u16, u16),
}
/// What an LCD shows, and the texture made of it.
struct LcdPicture {
    frame: Vec<u8>,
    size: (usize, usize),
    rotation: Rotation,
    image: std::sync::Arc<gpui::RenderImage>,
    /// It may have a texture, which has to be released.
    drawn: bool,
}
impl LcdPicture {
    fn new(frame: Vec<u8>, size: (usize, usize), rotation: Rotation) -> Option<Self> {
        let image = components::lcd_image(&frame, size, rotation)?;
        Some(Self {
            frame,
            size,
            rotation,
            image,
            drawn: false,
        })
    }
}
/// Only the last picture of each display will be seen, and large ones take long to prepare.
fn keep_last_pictures(events: &mut [SimulationEvent]) {
    let mut seen = std::collections::HashSet::new();
    for event in events.iter_mut().rev() {
        event.display.take_if(|(id, _)| !seen.insert(id.clone()));
    }
}
/// What the speed button goes through.
const SLOWDOWNS: [u32; 4] = [1, 2, 10, 100];

pub struct Studio {
    asset_root: std::path::PathBuf,
    sensors: std::collections::HashMap<String, crate::domain::reading::Reading>,
    generation: u64,
    wire_menu: Option<(usize, gpui::Point<gpui::Pixels>)>,
    pending_pin: Option<crate::domain::PinRef>,
    firmware: std::path::PathBuf,
    default_firmware: std::path::PathBuf,
    drag: Option<ComponentDrag>,
    pan_pointer: Option<gpui::Point<gpui::Pixels>>,
    simulator: Box<dyn Simulator>,
    store: Box<dyn LayoutStore>,
    pressed: std::collections::HashSet<String>,
    /// The button held down by the mouse; a latched one stays pressed without it.
    held_button: Option<String>,
    /// Knob positions in percent, and the knob being turned by the mouse.
    knobs: std::collections::HashMap<String, f32>,
    held_knob: Option<(String, gpui::Point<gpui::Pixels>)>,
    finger: Option<Finger>,
    layout: Layout,
    wires: wires::WireCache,
    history: history::LayoutHistory,
    focus: gpui::FocusHandle,
    zoom: f32,
    pan: (f32, f32),
    selected: String,
    leds: std::collections::HashMap<String, f32>,
    shown: std::collections::HashMap<String, Shown>,
    paused: bool,
    /// How many times slower than normal the chip runs when it is not paused.
    slowdown: u32,
    /// Whether the computer plays the speakers of the circuit.
    sound: bool,
    displays: std::collections::HashMap<String, Vec<u8>>,
    lcds: std::collections::HashMap<String, LcdPicture>,
    /// Pictures that were drawn, but no longer are.
    old_pictures: Vec<std::sync::Arc<gpui::RenderImage>>,
    status: String,
    serial: serial_log::SerialLog,
}
impl Studio {
    pub fn new(
        cx: &mut Context<Self>,
        simulator: Box<dyn Simulator>,
        store: Box<dyn LayoutStore>,
        firmware: std::path::PathBuf,
        asset_root: std::path::PathBuf,
    ) -> Self {
        let (layout, settings, saved_firmware, serial) = match store.load() {
            Ok(project) => (
                project.layout,
                project.settings,
                project.firmware,
                vec!["Opened circuit.json".into()],
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                (Layout::default(), Settings::default(), None, vec![])
            }
            Err(error) => (
                Layout::default(),
                Settings::default(),
                None,
                vec![format!("Could not open circuit.json: {error}")],
            ),
        };
        let mut studio = Self {
            asset_root,
            sensors: Default::default(),
            generation: 0,
            wire_menu: None,
            pending_pin: None,
            default_firmware: firmware.clone(),
            firmware: saved_firmware.unwrap_or(firmware),
            drag: None,
            pan_pointer: None,
            simulator,
            store,
            layout,
            wires: Default::default(),
            history: history::LayoutHistory::default(),
            focus: cx.focus_handle(),
            pressed: Default::default(),
            held_button: None,
            knobs: Default::default(),
            held_knob: None,
            finger: None,
            zoom: 1.,
            pan: (0., 0.),
            selected: "board".into(),
            leds: Default::default(),
            shown: Default::default(),
            paused: false,
            slowdown: 1,
            sound: false,
            displays: Default::default(),
            lcds: Default::default(),
            old_pictures: vec![],
            status: "Ready".into(),
            serial: serial_log::SerialLog::new(serial),
        };
        studio.apply_settings(&settings);
        studio.toggle_sound();
        studio
    }
    pub fn focus(&self, window: &mut gpui::Window) {
        self.focus.focus(window);
    }
    fn click_pin(&mut self, pin: crate::domain::PinRef, cx: &mut Context<Self>) {
        self.drag = None;
        let Some(from) = self.pending_pin.take() else {
            self.pending_pin = Some(pin);
            cx.notify();
            return;
        };
        let mut candidate = self.layout.clone();
        candidate
            .connections
            .push(crate::domain::Connection { from, to: pin });
        match candidate.wiring() {
            Ok(_) => {
                self.history.record(&self.layout);
                self.layout = candidate;
                self.rewire(cx);
            }
            Err(error) => self.serial.push(format!("Connection rejected: {error}")),
        }
        cx.notify();
    }
    fn remove_wire(&mut self, index: usize, cx: &mut Context<Self>) {
        self.wire_menu = None;
        if index >= self.layout.connections.len() {
            return;
        }
        self.pending_pin = None;
        self.history.record(&self.layout);
        self.layout.connections.remove(index);
        self.rewire(cx);
        cx.notify();
    }
    fn begin_drag(
        &mut self,
        component: String,
        pointer: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.selected = component;
        self.drag = Some(ComponentDrag {
            pointer,
            recorded: false,
        });
        cx.notify();
    }
    fn move_pointer(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button == Some(gpui::MouseButton::Middle) {
            if let Some(previous) = self.pan_pointer {
                self.pan_pointer = Some(event.position);
                self.pan.0 += f32::from(event.position.x - previous.x);
                self.pan.1 += f32::from(event.position.y - previous.y);
                cx.notify();
            }
        } else {
            self.pan_pointer = None;
        }
        self.drag_knob(event, cx);
        self.drag_finger(event);
        self.drag_component(event, cx);
    }
    fn drag_component(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.drag = None;
            return;
        }
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let dx: f32 = (event.position.x - drag.pointer.x).into();
        let dy: f32 = (event.position.y - drag.pointer.y).into();
        if dx == 0. && dy == 0. {
            return;
        }
        if !drag.recorded {
            self.history.record(&self.layout);
            drag.recorded = true;
        }
        drag.pointer = event.position;
        let position = self.layout.position_mut(&self.selected);
        position.0 += dx / self.zoom;
        position.1 += dy / self.zoom;
        cx.notify();
    }
    fn undo(&mut self, cx: &mut Context<Self>) {
        self.wire_menu = None;
        self.pending_pin = None;
        self.history.undo(&mut self.layout);
        self.rewire(cx);
        self.selected = "board".into();
        self.drag = None;
        cx.notify();
    }
    fn redo(&mut self, cx: &mut Context<Self>) {
        self.wire_menu = None;
        self.pending_pin = None;
        self.history.redo(&mut self.layout);
        self.rewire(cx);
        self.selected = "board".into();
        self.drag = None;
        cx.notify();
    }
    fn move_selection(&mut self, direction: &str, step: f32, cx: &mut Context<Self>) {
        let delta = match direction {
            "left" => (-step, 0.),
            "right" => (step, 0.),
            "up" => (0., -step),
            "down" => (0., step),
            _ => return,
        };
        self.history.record(&self.layout);
        let position = self.layout.position_mut(&self.selected);
        position.0 += delta.0;
        position.1 += delta.1;
        cx.notify();
    }
    /// Turns the selected display a quarter clockwise around its center. The wiring stays,
    /// so a running simulation goes on.
    fn rotate_selected(&mut self, cx: &mut Context<Self>) {
        let selected = |part: &&mut crate::domain::Component| part.id == self.selected;
        let before = self.layout.clone();
        let Some(part) = self.layout.components.iter_mut().find(selected) else {
            return;
        };
        if !part.kind.is_display() {
            return;
        }
        let (w, h) = part_shape::size(part);
        part.rotation = part.rotation.next();
        let (turned_w, turned_h) = part_shape::size(part);
        part.position.0 += (w - turned_w) / 2.;
        part.position.1 += (h - turned_h) / 2.;
        self.history.record(&before);
        self.drag = None;
        cx.notify();
    }
    fn hold_knob(&mut self, id: String, pointer: gpui::Point<gpui::Pixels>) {
        self.selected = id.clone();
        self.held_knob = Some((id, pointer));
    }
    /// Up and right turn it up. The full range takes `TRAVEL` pixels.
    fn drag_knob(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        const TRAVEL: f32 = 150.;
        const CLICK_TRAVEL: f32 = 12.;
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.held_knob = None;
        }
        let Some((id, pointer)) = self.held_knob.clone() else {
            return;
        };
        let moved = event.position - pointer;
        let moved = f32::from(moved.x - moved.y);
        if self.kind(&id) == Some(PartKind::Encoder) {
            // Keep the pointer until it has moved far enough for a click.
            let clicks = (moved / CLICK_TRAVEL).trunc();
            if clicks != 0. {
                self.held_knob = Some((id.clone(), event.position));
                self.turn_encoder(&id, clicks as i32, cx);
            }
            return;
        }
        self.held_knob = Some((id.clone(), event.position));
        self.turn_knob(&id, moved * 100. / TRAVEL, cx);
    }
    fn turn_knob(&mut self, id: &str, percent: f32, cx: &mut Context<Self>) {
        let position = self.knobs.get(id).unwrap_or(&components::KNOB_START);
        self.set_knob(id, (position + percent).clamp(0., 100.));
        cx.notify();
    }
    fn set_knob(&mut self, id: &str, percent: f32) {
        self.knobs.insert(id.into(), percent);
        self.simulator.set_knob(id, percent.round() as u8);
    }
    fn kind(&self, id: &str) -> Option<PartKind> {
        let part = self.layout.components.iter().find(|part| part.id == id)?;
        Some(part.kind)
    }
    /// Turns an encoder by some clicks, clockwise if positive.
    fn turn_encoder(&mut self, id: &str, clicks: i32, cx: &mut Context<Self>) {
        let clockwise = clicks > 0;
        for _ in 0..clicks.abs() {
            self.operate(id, Action::Turn { clockwise }, cx);
        }
    }
    fn operate(&mut self, id: &str, action: Action, cx: &mut Context<Self>) {
        if let Err(error) = self.simulator.operate(id, action) {
            self.serial.push(error.to_string());
            // Say it once, not for every step of a drag.
            self.held_knob = None;
            cx.notify();
        }
    }
    /// Puts a finger on the glass of an LCD. False if nothing there feels it, because its
    /// touch controller is not wired or nothing runs.
    fn touch(
        &mut self,
        id: &str,
        glass: gpui::Bounds<gpui::Pixels>,
        pointer: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let pixel = self.lcd_pixel(id, glass, pointer);
        let touched = (self.simulator)
            .operate(id, Action::Touch(pixel.0, pixel.1))
            .is_ok();
        if touched {
            self.selected = id.into();
            self.drag = None;
            self.finger = Some(Finger {
                lcd: id.into(),
                glass,
                pixel,
            });
            cx.notify();
        }
        touched
    }
    fn lcd_pixel(
        &self,
        id: &str,
        glass: gpui::Bounds<gpui::Pixels>,
        pointer: gpui::Point<gpui::Pixels>,
    ) -> (u16, u16) {
        let place = pointer - glass.origin;
        let place = (place.x / glass.size.width, place.y / glass.size.height);
        let size = self.kind(id).and_then(PartKind::color_pixels);
        part_shape::lcd_pixel(place, size.unwrap_or((1, 1)), self.layout.rotation(id))
    }
    /// A finger that leaves the glass stays at its edge until it is lifted.
    fn drag_finger(&mut self, event: &gpui::MouseMoveEvent) {
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.lift_finger();
        }
        let Some(finger) = &self.finger else {
            return;
        };
        let pixel = self.lcd_pixel(&finger.lcd, finger.glass, event.position);
        if pixel != finger.pixel {
            // An LCD that is no longer wired feels nothing, which needs no message.
            let _ = (self.simulator).operate(&finger.lcd, Action::Drag(pixel.0, pixel.1));
            self.finger = self.finger.take().map(|finger| Finger { pixel, ..finger });
        }
    }
    fn lift_finger(&mut self) {
        if let Some(finger) = self.finger.take() {
            let _ = self.simulator.operate(&finger.lcd, Action::Lift);
        }
    }
    fn hold_button(&mut self, id: String, cx: &mut Context<Self>) {
        self.set_button(&id, true, cx);
        self.held_button = Some(id);
    }
    fn release_held_button(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.held_button.take()
            && self.pressed.contains(&id)
        {
            self.set_button(&id, false, cx);
        }
    }
    fn latch_button(&mut self, id: &str, cx: &mut Context<Self>) {
        self.set_button(id, !self.pressed.contains(id), cx);
    }
    fn set_button(&mut self, id: &str, pressed: bool, cx: &mut Context<Self>) {
        let done = if self.kind(id) == Some(PartKind::Encoder) {
            let action = if pressed {
                Action::Press
            } else {
                Action::Release
            };
            self.simulator.operate(id, action)
        } else {
            self.simulator.set_button(id, pressed)
        };
        match done {
            Ok(()) => {
                if pressed {
                    self.pressed.insert(id.into());
                } else {
                    self.pressed.remove(id);
                }
            }
            Err(e) => self.serial.push(e.to_string()),
        }
        cx.notify();
    }
    fn adjust_sensor(&mut self, id: &str, temperature: f32, humidity: f32, cx: &mut Context<Self>) {
        let mut reading = self.sensors.get(id).copied().unwrap_or_default();
        reading.temperature += temperature;
        reading.humidity += humidity;
        let kind = self.kind(id).unwrap_or(PartKind::Sht31);
        self.set_sensor(id, reading.clamped(kind));
        cx.notify();
    }
    fn set_sensor(&mut self, id: &str, reading: crate::domain::reading::Reading) {
        match self.simulator.set_sensor(id, reading) {
            Ok(()) => {
                self.sensors.insert(id.into(), reading);
            }
            Err(e) => self.serial.push(e.to_string()),
        }
    }
    /// Sets every knob and sensor of the circuit, those without a setting to their default.
    fn apply_settings(&mut self, settings: &Settings) {
        for part in self.layout.components.clone() {
            match part.kind {
                PartKind::Knob => {
                    let turned = settings.knobs.get(&part.id).copied().map(f32::from);
                    self.set_knob(&part.id, turned.unwrap_or(components::KNOB_START));
                }
                PartKind::Sht31 | PartKind::Dht22 => {
                    let reading = settings.sensors.get(&part.id).copied();
                    self.set_sensor(&part.id, reading.unwrap_or_default());
                }
                _ => {}
            }
        }
    }
    fn settings(&self) -> Settings {
        Settings {
            knobs: self
                .knobs
                .iter()
                .map(|(id, percent)| (id.clone(), percent.round() as u8))
                .collect(),
            sensors: self.sensors.clone(),
        }
    }
    fn add_part(&mut self, kind: crate::domain::PartKind, cx: &mut Context<Self>) {
        self.history.record(&self.layout);
        let prefix = match kind {
            crate::domain::PartKind::Led => "led",
            crate::domain::PartKind::Resistor => "resistor",
            crate::domain::PartKind::Oled => "oled",
            crate::domain::PartKind::Sht31 => "sensor",
            crate::domain::PartKind::WaveshareLcd35F => "lcd",
            PartKind::Waveshare5Dsi => "panel",
            crate::domain::PartKind::Knob => "knob",
            crate::domain::PartKind::Ads1115 => "adc",
            crate::domain::PartKind::Tca9548a => "switch",
            PartKind::Servo => "servo",
            PartKind::Encoder => "encoder",
            PartKind::Dht22 => "dht",
            PartKind::Strip => "strip",
            PartKind::IrReceiver => "remote",
            PartKind::Max98357a => "amplifier",
            PartKind::Es8311 => "codec",
            _ => "button",
        };
        let mut number = 1;
        while self
            .layout
            .components
            .iter()
            .any(|p| p.id == format!("{prefix}{number}"))
        {
            number += 1;
        }
        let id = format!("{prefix}{number}");
        self.layout.components.push(crate::domain::Component {
            id: id.clone(),
            kind,
            position: (
                (430. - self.pan.0) / self.zoom,
                (120. - self.pan.1) / self.zoom,
            ),
            rotation: Default::default(),
        });
        // The ID may have belonged to a removed part.
        self.knobs.remove(&id);
        self.sensors.remove(&id);
        let settings = self.settings();
        self.apply_settings(&settings);
        self.selected = id;
        cx.notify();
    }
    fn change_board(&mut self, board: Board, cx: &mut Context<Self>) {
        if self.layout.board() == board {
            return;
        }
        self.history.record(&self.layout);
        let removed = self.layout.change_board(board);
        if removed > 0 {
            self.serial.push(format!(
                "Removed {removed} wires: {} has no such pins",
                board.name()
            ));
        }
        self.serial
            .push(format!("Select firmware built for the {}", board.chip()));
        self.pending_pin = None;
        self.wire_menu = None;
        self.rewire(cx);
        cx.notify();
    }
    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        if self.selected == "board" {
            return;
        }
        self.history.record(&self.layout);
        self.layout.components.retain(|p| p.id != self.selected);
        self.layout
            .connections
            .retain(|w| w.from.component != self.selected && w.to.component != self.selected);
        self.selected = "board".into();
        self.pending_pin = None;
        self.wire_menu = None;
        self.drag = None;
        self.rewire(cx);
        cx.notify();
    }
    fn save_layout(&mut self, cx: &mut Context<Self>) {
        let message = match self.store.save(&Project {
            layout: self.layout.clone(),
            settings: self.settings(),
            firmware: Some(self.firmware.clone()),
        }) {
            Ok(()) => String::from("Saved circuit.json"),
            Err(e) => format!("Save failed: {e}"),
        };
        self.serial.push(message);
        cx.notify();
    }
    fn open_layout(&mut self, cx: &mut Context<Self>) {
        self.wire_menu = None;
        match self.store.load() {
            Ok(project) => {
                let firmware = project
                    .firmware
                    .unwrap_or_else(|| self.default_firmware.clone());
                if self.firmware != firmware {
                    self.stop(cx);
                    self.firmware = firmware;
                }
                self.history.record(&self.layout);
                self.layout = project.layout;
                self.apply_settings(&project.settings);
                self.rewire(cx);
                self.selected = "board".into();
                self.drag = None;
                self.serial.push("Opened circuit.json");
            }
            Err(e) => self.serial.push(format!("Open failed: {e}")),
        }
        cx.notify();
    }
    fn choose_firmware(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                format!(
                    "Select merged {} flash image (.bin)",
                    self.layout.board().chip()
                )
                .into(),
            ),
        });
        cx.spawn(async move |view, cx| {
            let result = picker.await;
            let _ = view.update(cx, |v, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            if path.extension().and_then(|s| s.to_str()) != Some("bin") {
                                v.serial.push("Select a merged .bin flash image");
                            } else {
                                v.stop(cx);
                                v.firmware = path;
                                v.serial
                                    .push(format!("Selected firmware: {}", v.firmware.display()));
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(e)) => v.serial.push(format!("File picker failed: {e}")),
                    Err(e) => v.serial.push(format!("File picker closed: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }
    /// Makes the running circuit follow the drawn one, or stops it if that needs a new start.
    fn rewire(&mut self, cx: &mut Context<Self>) {
        if !self.simulator.is_running() {
            return;
        }
        let wiring = self.layout.wiring();
        if wiring.is_ok_and(|wiring| self.simulator.rewire(wiring)) {
            // Parts that stay tell again what they show.
            self.shown.clear();
        } else {
            self.stop(cx);
            self.serial
                .push("Stopped, because this change needs a new start");
        }
    }
    fn toggle_sound(&mut self) {
        self.sound = !self.sound;
        self.simulator.set_sound(self.sound);
    }
    fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.set_pace(!self.paused, self.slowdown, cx);
    }
    fn change_speed(&mut self, cx: &mut Context<Self>) {
        let slower = SLOWDOWNS.iter().find(|times| **times > self.slowdown);
        self.set_pace(self.paused, *slower.unwrap_or(&SLOWDOWNS[0]), cx);
    }
    fn set_pace(&mut self, paused: bool, slowdown: u32, cx: &mut Context<Self>) {
        let pace = match (paused, slowdown) {
            (true, _) => Pace::Paused,
            (false, 1) => Pace::Normal,
            (false, times) => Pace::Slowed(times),
        };
        match self.simulator.set_pace(pace) {
            Ok(()) => {
                self.paused = paused;
                if !paused {
                    self.status = format!("Running · {}", self.layout.board().chip());
                }
            }
            // The speed is kept for the next start.
            Err(_) if !paused => {}
            Err(error) => self.serial.push(error.to_string()),
        }
        self.slowdown = slowdown;
        cx.notify();
    }
    fn step(&mut self, cx: &mut Context<Self>) {
        if self.paused {
            self.simulator.step();
        } else {
            self.set_pace(true, self.slowdown, cx);
        }
    }
    fn run(&mut self, cx: &mut Context<Self>) {
        if self.simulator.is_running() {
            return;
        }
        let wiring = match self.layout.wiring() {
            Ok(wiring) => wiring,
            Err(error) => {
                self.fail(error, cx);
                return;
            }
        };
        self.leds.clear();
        self.shown.clear();
        self.clear_displays();
        let rx = match self.simulator.start(&self.firmware, wiring) {
            Ok(rx) => rx,
            Err(e) => {
                self.fail(e.to_string(), cx);
                return;
            }
        };
        self.status = "Starting…".into();
        cx.notify();
        let generation = self.generation;
        cx.spawn(async move |view, cx| {
            while let Ok(first) = rx.recv().await {
                let update = view.update(cx, |v, cx| {
                    if v.generation != generation {
                        return;
                    }
                    // Firmware may cause thousands of events a second, so take all that
                    // are waiting at once.
                    let waiting = std::iter::from_fn(|| rx.try_recv().ok());
                    let mut events: Vec<_> = std::iter::once(first).chain(waiting).collect();
                    keep_last_pictures(&mut events);
                    for event in events {
                        v.show_event(event, cx);
                    }
                    cx.notify();
                });
                if update.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
    /// The reason goes to the serial monitor, which has room for all of it.
    fn fail(&mut self, reason: String, cx: &mut Context<Self>) {
        self.stop(cx);
        self.status = "Not running: see the serial monitor".into();
        self.serial.push(reason);
    }
    fn show_event(&mut self, event: SimulationEvent, cx: &mut Context<Self>) {
        if event.started {
            self.set_pace(false, self.slowdown, cx);
        }
        if let Some(at) = event.paused
            && self.paused
        {
            self.status = format!("Paused at {:.3} s", at.as_secs_f64());
        }
        if let Some((id, frame)) = event.display {
            self.show_frame(id, frame);
        }
        if let Some((id, shown)) = event.shown {
            self.shown.insert(id, shown);
        }
        if let Some((id, brightness)) = event.led {
            self.leds.insert(id, brightness);
        }
        if !event.serial.is_empty() {
            self.serial.push(event.serial);
        }
        if let Some(reason) = event.ended {
            self.fail(reason, cx);
        }
    }
    fn show_frame(&mut self, id: String, frame: Vec<u8>) {
        let Some(size) = self.kind(&id).and_then(PartKind::color_pixels) else {
            self.displays.insert(id, frame);
            return;
        };
        if let Some(lcd) = LcdPicture::new(frame, size, self.layout.rotation(&id)) {
            // Each frame is a new texture, so release the one it replaces.
            let old = self.lcds.insert(id, lcd);
            self.retire(old);
        }
    }
    fn clear_displays(&mut self) {
        self.displays.clear();
        let lcds = std::mem::take(&mut self.lcds);
        self.retire(lcds.into_values());
    }
    fn retire(&mut self, pictures: impl IntoIterator<Item = LcdPicture>) {
        let drawn = pictures.into_iter().filter(|picture| picture.drawn);
        self.old_pictures.extend(drawn.map(|picture| picture.image));
    }
    /// Releases the textures of old pictures. GPUI panics if one is released before it was
    /// uploaded, which happens when a frame is presented. As a key press has GPUI draw
    /// without presenting, only the end of the next frame is late enough.
    fn release_old_pictures(&mut self, window: &gpui::Window) {
        if self.old_pictures.is_empty() {
            return;
        }
        let pictures = std::mem::take(&mut self.old_pictures);
        // These calls come before a frame is presented, so wait for the one after it.
        window.on_next_frame(|window, _| {
            window.on_next_frame(|window, _| {
                for picture in pictures {
                    let _ = window.drop_image(picture);
                }
            });
        });
    }
    /// Firmware may not draw again after its LCD was turned, so turn the last picture.
    fn turn_pictures(&mut self) {
        let mut replaced = vec![];
        for (id, lcd) in &mut self.lcds {
            let rotation = self.layout.rotation(id);
            if lcd.rotation == rotation {
                continue;
            }
            if let Some(turned) =
                LcdPicture::new(std::mem::take(&mut lcd.frame), lcd.size, rotation)
            {
                replaced.push(std::mem::replace(lcd, turned));
            }
        }
        self.retire(replaced);
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.simulator.stop();
        self.paused = false;
        self.pressed.clear();
        self.held_button = None;
        self.finger = None;
        self.leds.clear();
        self.shown.clear();
        self.clear_displays();
        self.status = "Stopped".into();
        cx.notify();
    }
    /// The board keeps its state across a chip reset: a latched button stays pressed and
    /// a display keeps its picture.
    fn reset(&mut self, cx: &mut Context<Self>) {
        if self.simulator.reset() {
            return;
        }
        self.stop(cx);
        self.run(cx);
    }
}
