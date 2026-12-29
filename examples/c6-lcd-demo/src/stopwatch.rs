//! One-button stopwatch: a press starts or stops it, holding the button resets it.
use esp_hal::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(20);
const HOLD: Duration = Duration::from_millis(1000);

pub struct Stopwatch {
    banked: Duration,
    started: Option<Duration>,
    pressed: bool,
    changed: Duration,
    reset_done: bool,
    presses: i32,
}
impl Default for Stopwatch {
    fn default() -> Self {
        Self {
            banked: Duration::ZERO,
            started: None,
            pressed: false,
            changed: Duration::ZERO,
            reset_done: false,
            presses: 0,
        }
    }
}
impl Stopwatch {
    /// Feed the button level; true when the button changed or a hold reset the time.
    pub fn update(&mut self, down: bool, now: Duration) -> bool {
        let steady = now - self.changed;
        if down != self.pressed && steady >= DEBOUNCE {
            self.pressed = down;
            self.changed = now;
            self.reset_done = false;
            if down {
                self.presses += 1;
                self.toggle(now);
            }
            return true;
        }
        if self.pressed && down && !self.reset_done && steady >= HOLD {
            self.reset_done = true;
            self.banked = Duration::ZERO;
            self.started = None;
            return true;
        }
        false
    }
    fn toggle(&mut self, now: Duration) {
        self.banked = self.elapsed(now);
        self.started = match self.started {
            Some(_) => None,
            None => Some(now),
        };
    }
    pub fn elapsed(&self, now: Duration) -> Duration {
        self.started
            .map_or(self.banked, |started| self.banked + (now - started))
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn pressed(&self) -> bool {
        self.pressed
    }
    pub fn presses(&self) -> i32 {
        self.presses
    }
}
