use crate::domain::Layout;

/// Bounded layout snapshots; simulation and viewport state are independent.
#[derive(Default)]
pub(super) struct LayoutHistory {
    undo: Vec<Layout>,
    redo: Vec<Layout>,
}

impl LayoutHistory {
    pub fn record(&mut self, layout: &Layout) {
        self.undo.push(layout.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, layout: &mut Layout) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(layout, previous));
        }
    }

    pub fn redo(&mut self, layout: &mut Layout) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(layout, next));
        }
    }
}
