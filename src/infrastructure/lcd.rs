//! Connects an ST77xx panel to esp-emu's SPI transfers and control pins.
use super::protocol::{
    Bus, Claim, bus_reply, connect, first_packed, nested, read_frame, register, scalar,
};
use crate::{
    application::SimulationEvent,
    domain::{
        SpiDisplayRoute,
        light::Light,
        st77xx::{St77xx, WAVESHARE_35_LCD_F},
    },
};
use std::{
    io,
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

/// Firmware may send thousands of transfers per picture; show at most 30 pictures a second.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// Connects a panel and keeps it up to date until the simulation ends. Transfers do not
/// say which chip select they are for, but esp-emu sends each to the connection that
/// claimed it, so every panel has its own.
pub(super) fn attach(
    address: SocketAddr,
    route: &SpiDisplayRoute,
    events: async_channel::Sender<SimulationEvent>,
) -> io::Result<()> {
    let mut stream = connect(address)?;
    let claims = [Claim::gpio([], route.rst, route.bl), Claim::spi(route)];
    let pin_levels = register(&mut stream, &route.id, &claims)?;
    let mut lcd = Lcd::new(route.clone(), pin_levels);
    thread::spawn(move || {
        while let Ok((_, payload)) = read_frame(&mut stream) {
            if lcd.handle(&payload, &mut stream).is_err() {
                return;
            }
            // Clock messages keep arriving while the bus is idle, so the last write of a
            // picture is always shown.
            if let Some((id, frame)) = lcd.poll_frame()
                && events
                    .send_blocking(SimulationEvent::display(id, frame))
                    .is_err()
            {
                return;
            }
        }
    });
    Ok(())
}

struct Lcd {
    route: SpiDisplayRoute,
    controller: St77xx,
    backlight: Light,
    /// The brightest the backlight was since the last frame, so that firmware toggling
    /// the pin itself to dim it does not flicker.
    lit: f32,
    in_reset: bool,
    dirty: bool,
    shown: Instant,
}
impl Lcd {
    fn new(route: SpiDisplayRoute, pin_levels: u64) -> Self {
        let high = |pin: u8| pin_levels & (1 << pin) != 0;
        // The module pulls an unwired backlight input low and an unwired reset high.
        let backlight = Light::new(route.bl.is_some_and(high));
        Self {
            in_reset: route.rst.is_some_and(|pin| !high(pin)),
            route,
            controller: St77xx::new(WAVESHARE_35_LCD_F),
            lit: backlight.brightness(),
            backlight,
            dirty: true,
            shown: Instant::now(),
        }
    }
    fn handle(&mut self, payload: &[u8], stream: &mut TcpStream) -> io::Result<()> {
        if let Some(request) = nested(payload, 7)
            && let Some(transfer) = nested(request, 3)
        {
            self.transfer(transfer);
            // Writes need no answer. The panel has no MISO wire, so a read is answered
            // as an undriven line.
            if scalar(transfer, 4).unwrap_or(0) != 0 {
                let id = scalar(request, 1).unwrap_or(0);
                bus_reply(stream, Bus::Spi, id, false, &[])?;
            }
        }
        if let Some(reset) = nested(payload, 9) {
            self.chip_reset(scalar(reset, 1).unwrap_or(0));
        }
        if let Some(pwm) = nested(payload, 12) {
            let field = |number| scalar(pwm, number).unwrap_or(0);
            self.pwm_changed(field(1) as u8, field(2), field(3));
        }
        if let Some(gpio) = nested(payload, 3) {
            let field = |number| scalar(gpio, number).unwrap_or(0);
            self.pin_changed(field(1) as u8, field(2) != 0);
        }
        Ok(())
    }
    fn pin_changed(&mut self, pin: u8, high: bool) {
        if self.route.bl == Some(pin) {
            self.backlight.set_level(high);
            self.backlight_changed();
        }
        if self.route.rst == Some(pin) {
            self.in_reset = !high;
            if self.in_reset {
                self.controller.reset();
                self.dirty = true;
            }
        }
    }
    fn pwm_changed(&mut self, pin: u8, period_ns: u64, high_ns: u64) {
        if self.route.bl == Some(pin) {
            self.backlight.set_pwm(period_ns, high_ns);
            self.backlight_changed();
        }
    }
    fn backlight_changed(&mut self) {
        let brightness = self.backlight.brightness();
        self.dirty |= brightness != self.lit;
        self.lit = self.lit.max(brightness);
    }
    /// The chip reset and let go of its pins. The panel itself keeps its picture.
    fn chip_reset(&mut self, pin_levels: u64) {
        for pin in [self.route.rst, self.route.bl].into_iter().flatten() {
            self.pin_changed(pin, pin_levels & (1 << pin) != 0);
        }
    }
    /// One SpiTransfer. D/C comes from the pin levels sampled as it was clocked.
    fn transfer(&mut self, transfer: &[u8]) {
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
    fn poll_frame(&mut self) -> Option<(String, Vec<u8>)> {
        if !self.dirty || self.shown.elapsed() < FRAME_INTERVAL {
            return None;
        }
        self.dirty = false;
        self.shown = Instant::now();
        let mut frame = self.controller.frame();
        if self.lit < 1. {
            let dimmed: [u8; 256] =
                std::array::from_fn(|value| (value as f32 * self.lit).round() as u8);
            for value in &mut frame {
                *value = dimmed[usize::from(*value)];
            }
        }
        // Show a backlight that got darker in the next frame.
        let brightness = self.backlight.brightness();
        self.dirty |= self.lit != brightness;
        self.lit = brightness;
        Some((self.route.id.clone(), frame))
    }
}
