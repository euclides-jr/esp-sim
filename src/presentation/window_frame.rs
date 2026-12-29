//! Resize edges and title bar behavior for desktops, such as GNOME on Wayland, that
//! leave window decorations to the application.
use gpui::{
    AnyElement, CursorStyle, Decorations, MouseButton, MouseDownEvent, ResizeEdge, Window, div,
    prelude::*, px,
};

const EDGE: f32 = 6.;
const CORNER: f32 = 14.;

/// Invisible strips along the free edges of the window. Corners come last, on top.
pub(super) fn resize_edges(window: &Window) -> Vec<AnyElement> {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return vec![];
    };
    if window.is_maximized() || window.is_fullscreen() {
        return vec![];
    }
    use ResizeEdge::*;
    [
        Top,
        Bottom,
        Left,
        Right,
        TopLeft,
        TopRight,
        BottomLeft,
        BottomRight,
    ]
    .into_iter()
    .filter_map(|edge| {
        let top = matches!(edge, Top | TopLeft | TopRight);
        let bottom = matches!(edge, Bottom | BottomLeft | BottomRight);
        let left = matches!(edge, Left | TopLeft | BottomLeft);
        let right = matches!(edge, Right | TopRight | BottomRight);
        if top && tiling.top
            || bottom && tiling.bottom
            || left && tiling.left
            || right && tiling.right
        {
            return None;
        }
        let corner = (top || bottom) && (left || right);
        let thickness = px(if corner { CORNER } else { EDGE });
        let strip = div()
            .absolute()
            .occlude()
            .cursor(match edge {
                Top | Bottom => CursorStyle::ResizeUpDown,
                Left | Right => CursorStyle::ResizeLeftRight,
                TopLeft | BottomRight => CursorStyle::ResizeUpLeftDownRight,
                TopRight | BottomLeft => CursorStyle::ResizeUpRightDownLeft,
            })
            .map(|strip| match (top, bottom) {
                (true, _) => strip.top_0().h(thickness),
                (_, true) => strip.bottom_0().h(thickness),
                _ => strip.top_0().h_full(),
            })
            .map(|strip| match (left, right) {
                (true, _) => strip.left_0().w(thickness),
                (_, true) => strip.right_0().w(thickness),
                _ => strip.left_0().w_full(),
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            });
        Some(gpui::deferred(strip).with_priority(4).into_any_element())
    })
    .collect()
}

/// Drag the title bar to move the window; double-click to maximize or restore it.
pub(super) fn title_bar_pressed(event: &MouseDownEvent, window: &Window) {
    if !matches!(window.window_decorations(), Decorations::Client { .. }) {
        return;
    }
    if event.click_count == 2 {
        window.zoom_window();
    } else {
        window.start_window_move();
    }
}
