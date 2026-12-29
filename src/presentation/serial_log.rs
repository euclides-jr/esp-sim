//! The serial monitor's text. Only the lines in view are laid out, and the view follows
//! new lines unless it is scrolled up.
use super::Studio;
use gpui::{Context, ListAlignment, ListState, SharedString, div, list, prelude::*, px, rgb};
use std::collections::VecDeque;

const MAX_LINES: usize = 500;

pub(super) struct SerialLog {
    lines: VecDeque<SharedString>,
    /// Knows how many lines there are, so change it together with `lines`.
    list: ListState,
}
impl SerialLog {
    pub(super) fn new(lines: Vec<String>) -> Self {
        Self {
            list: ListState::new(lines.len(), ListAlignment::Bottom, px(100.)),
            lines: lines.into_iter().map(SharedString::from).collect(),
        }
    }
    pub(super) fn push(&mut self, line: impl Into<SharedString>) {
        let count = self.lines.len();
        self.lines.push_back(line.into());
        self.list.splice(count..count, 1);
        if self.lines.len() > MAX_LINES {
            self.lines.pop_front();
            self.list.splice(0..1, 0);
        }
    }
    pub(super) fn render(&self, cx: &Context<Studio>) -> impl IntoElement + use<> {
        list(
            self.list.clone(),
            cx.processor(|studio: &mut Studio, index: usize, _, _| {
                div()
                    .font_family("monospace")
                    .text_sm()
                    .text_color(rgb(0xa8dfbf))
                    .children(studio.serial.lines.get(index).cloned())
                    .into_any_element()
            }),
        )
        .flex_1()
        .min_h_0()
    }
}
