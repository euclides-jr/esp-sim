mod application;
mod domain;
mod infrastructure;
mod presentation;
use gpui::{
    App, Application, Bounds, WindowBounds, WindowDecorations, WindowOptions, prelude::*, px, size,
};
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
            gpui::KeyBinding::new("r", Rotate, Some("Studio")),
            gpui::KeyBinding::new("f5", Run, Some("Studio")),
            gpui::KeyBinding::new("f6", Stop, Some("Studio")),
            gpui::KeyBinding::new("f7", Reset, Some("Studio")),
            gpui::KeyBinding::new("f8", Pause, Some("Studio")),
            gpui::KeyBinding::new("f9", Step, Some("Studio")),
        ]);
        let b = Bounds::centered(None, size(px(1280.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(b)),
                window_decorations: Some(window_decorations()),
                window_min_size: Some(size(px(900.), px(500.))),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    Studio::new(
                        cx,
                        Box::new(EspEmulator::new(resources.assets.join("parts"))),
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

/// GNOME on Wayland never draws window borders, and GPUI does not notice that the request
/// went unanswered, so ask for our own there. Other desktops keep their native borders.
fn window_decorations() -> WindowDecorations {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktops| desktops.split(':').any(|name| name == "GNOME"));
    if gnome {
        WindowDecorations::Client
    } else {
        WindowDecorations::Server
    }
}
