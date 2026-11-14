mod application;
mod domain;
mod infrastructure;
mod presentation;
use gpui::{App, Application, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use infrastructure::{emulator::EspEmulator, layout_store::JsonLayoutStore};
use presentation::*;
fn main() {
    let resources = infrastructure::resources::Resources::discover();
    Application::new().run(move |cx: &mut App| {
        cx.bind_keys([
            gpui::KeyBinding::new("ctrl-z", Undo, Some("Studio")),
            gpui::KeyBinding::new("ctrl-shift-z", Redo, Some("Studio")),
            gpui::KeyBinding::new("ctrl-s", SaveLayout, Some("Studio")),
            gpui::KeyBinding::new("ctrl-o", OpenLayout, Some("Studio")),
            gpui::KeyBinding::new("f5", Run, Some("Studio")),
            gpui::KeyBinding::new("f6", Stop, Some("Studio")),
            gpui::KeyBinding::new("f7", Reset, Some("Studio")),
        ]);
        let b = Bounds::centered(None, size(px(1280.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(b)),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    Studio::new(
                        cx,
                        Box::new(EspEmulator::default()),
                        Box::new(JsonLayoutStore("circuit.json".into())),
                        resources.firmware,
                        resources.assets,
                    )
                });
                view.read(cx).focus(window);
                view
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
