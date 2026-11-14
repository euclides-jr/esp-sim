use super::Studio;
use gpui::{AnyElement, Context, Window, div, prelude::*, px, rgb};

pub(super) fn render(studio: &Studio, window: &Window, cx: &Context<Studio>) -> Option<AnyElement> {
    let (index, position) = studio.wire_menu?;
    let viewport = window.viewport_size();
    let left = position.x.min((viewport.width - px(170.)).max(px(0.)));
    let top = position.y.min((viewport.height - px(48.)).max(px(0.)));
    Some(
        gpui::deferred(
            div()
                .id("wire-context-menu")
                .absolute()
                .left(left)
                .top(top)
                .w(px(170.))
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(rgb(0x48515e))
                .bg(rgb(0x252a32))
                .shadow_lg()
                .occlude()
                .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                    v.wire_menu = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("remove-wire")
                        .px_3()
                        .py_2()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x38404c)))
                        .child("Remove wire")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.remove_wire(index, cx);
                            }),
                        ),
                ),
        )
        .with_priority(3)
        .into_any_element(),
    )
}
