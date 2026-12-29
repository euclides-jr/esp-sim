//! Connects an ST77xx panel to esp-emu's SPI transfers and control pins.
use super::protocol::{first_packed, nested, scalar};
use crate::domain::{
    SpiDisplayRoute,
    st77xx::{St77xx, WAVESHARE_35_LCD_F},
};
use std::time::{Duration, Instant};

/// Firmware may send thousands of transfers per picture; show at most 30 pictures a second.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

pub(super) struct Lcd {
    route: SpiDisplayRoute,
    controller: St77xx,
    backlight: bool,
    /// PWM dimming is shown as on: lit if the pin was high at any time since the last frame.
    lit: bool,
    in_reset: bool,
    dirty: bool,
    shown: Instant,
}
impl Lcd {
    pub(super) fn new(route: SpiDisplayRoute, pin_levels: u64) -> Self {
        let high = |pin: u8| pin_levels & (1 << pin) != 0;
        // The module pulls an unwired backlight input low and an unwired reset high.
        let backlight = route.bl.is_some_and(high);
        Self {
            in_reset: route.rst.is_some_and(|pin| !high(pin)),
            route,
            controller: St77xx::new(WAVESHARE_35_LCD_F),
            backlight,
            lit: backlight,
            dirty: true,
            shown: Instant::now(),
        }
    }
    pub(super) fn pin_changed(&mut self, pin: u8, high: bool) {
        if self.route.bl == Some(pin) && self.backlight != high {
            self.backlight = high;
            self.lit |= high;
            self.dirty = true;
        }
        if self.route.rst == Some(pin) {
            self.in_reset = !high;
            if self.in_reset {
                self.controller.reset();
                self.dirty = true;
            }
        }
    }
    /// The chip reset and let go of its pins. The panel itself keeps its picture.
    pub(super) fn chip_reset(&mut self, pin_levels: u64) {
        for pin in [self.route.rst, self.route.bl].into_iter().flatten() {
            self.pin_changed(pin, pin_levels & (1 << pin) != 0);
        }
    }
    /// One SpiTransfer. D/C comes from the pin levels sampled as it was clocked.
    pub(super) fn transfer(&mut self, transfer: &[u8]) {
        let mosi = nested(transfer, 13).and_then(first_packed);
        if self.in_reset || mosi.is_some_and(|pin| pin != u64::from(self.route.mosi)) {
            return;
        }
        let data = scalar(transfer, 5).unwrap_or(0) & (1 << self.route.dc) != 0;
        let phases = [
            nested(transfer, 6).and_then(|phase| nested(phase, 3)),
            nested(transfer, 7).and_then(|phase| nested(phase, 3)),
            nested(transfer, 3),
        ];
        for bytes in phases.into_iter().flatten() {
            if data {
                self.controller.data(bytes);
            } else {
                self.controller.commands(bytes);
            }
            self.dirty = true;
        }
    }
    /// The next picture, if something changed and the last one is old enough.
    pub(super) fn poll_frame(&mut self) -> Option<(String, Vec<u8>)> {
        if !self.dirty || self.shown.elapsed() < FRAME_INTERVAL {
            return None;
        }
        self.dirty = false;
        self.shown = Instant::now();
        let mut frame = self.controller.frame();
        if !self.lit {
            frame.fill(0);
        }
        // Recheck once more after a falling edge in case it was the end of PWM.
        self.dirty |= self.lit != self.backlight;
        self.lit = self.backlight;
        Some((self.route.id.clone(), frame))
    }
}
