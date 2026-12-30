//! End-to-end check of control over a running simulation: it must pause, step, run slower,
//! and take parts in and out, through the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, Pace, SimulationEvent, Simulator};
use domain::module::{Action, Shown};
use infrastructure::emulator::EspEmulator;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Events = async_channel::Receiver<SimulationEvent>;

const RIGHT: Action = Action::Turn { clockwise: true };

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/c6-parts-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let wiring = project.layout.wiring()?;
    let mut emulator = EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    if emulator.set_pace(Pace::Paused).is_ok() {
        return Err("paused without a simulation".into());
    }
    let events = emulator.start(&example.join("target/c6-parts-demo.bin"), wiring.clone())?;
    expect(&events, "the servo in the middle", angle(90.))?;

    // Paused: nothing moves until it is stepped.
    let paused = pause(&mut emulator, &events)?;
    emulator.operate("encoder", RIGHT)?;
    if find(&events, Duration::from_millis(400), angle(100.)).is_some() {
        return Err("the chip ran while it was paused".into());
    }
    let turned = std::cell::Cell::new(false);
    let follow = |event: &SimulationEvent| {
        turned.set(turned.get() || angle(100.)(event).is_some());
    };
    for step in 1..=10 {
        emulator.step();
        let time = expect(&events, "the end of a step", |event| {
            follow(event);
            event.paused
        })?;
        check_span("a step", time - paused, Duration::from_millis(10) * step)?;
    }
    // It may have been seen during the steps already.
    if !turned.get() {
        expect(&events, "the servo turned by steps", angle(100.))?;
    }

    // Slower, and back to normal.
    for (pace, part) in [(Pace::Slowed(10), 0.1), (Pace::Normal, 1.)] {
        let from = pause(&mut emulator, &events)?;
        let start = Instant::now();
        emulator.set_pace(pace)?;
        std::thread::sleep(Duration::from_millis(1500));
        let to = pause(&mut emulator, &events)?;
        let wanted = start.elapsed().mul_f64(part);
        println!("{pace:?}: {:?} in {:?}", to - from, start.elapsed());
        check_span("the pace", to - from, wanted)?;
    }

    // A reset takes effect while paused, but the chip boots when it runs again.
    if !emulator.reset() {
        return Err("a paused chip was not reset".into());
    }
    emulator.set_pace(Pace::Normal)?;
    expect(&events, "the firmware again", says("PARTS: ready"))?;
    expect(&events, "the servo in the middle again", angle(90.))?;

    // Parts come and go while the firmware runs on.
    let mut without = wiring.clone();
    without.modules.retain(|part| part.id != "servo");
    if !emulator.rewire(without) || emulator.operate("servo", RIGHT).is_ok() {
        return Err("the servo was not taken out".into());
    }
    emulator.operate("encoder", RIGHT)?;
    if !emulator.rewire(wiring.clone()) {
        return Err("the servo was not put back".into());
    }
    let restarted = |event: &SimulationEvent| {
        assert!(!event.serial.contains("PARTS: ready"), "the chip restarted");
        angle(100.)(event)
    };
    expect(&events, "the servo where the firmware wants it", restarted)?;
    let mut with_led = wiring;
    with_led.leds.push(("led".into(), 19));
    if emulator.rewire(with_led) {
        return Err("an LED cannot be put in while running".into());
    }
    println!("Control verified: pause, step, slow motion, reset, and parts in and out");
    Ok(())
}
fn pause(emulator: &mut EspEmulator, events: &Events) -> Result<Duration> {
    while events.try_recv().is_ok() {}
    emulator.set_pace(Pace::Paused)?;
    expect(events, "a standstill", |event| event.paused)
}
fn check_span(what: &str, span: Duration, wanted: Duration) -> Result<()> {
    let ratio = span.as_secs_f64() / wanted.as_secs_f64();
    if (0.75..1.25).contains(&ratio) {
        return Ok(());
    }
    Err(format!("{what} took {span:?} instead of {wanted:?}").into())
}
fn angle(wanted: f32) -> impl Fn(&SimulationEvent) -> Option<()> {
    move |event| {
        matches!(&event.shown, Some((_, Shown::Angle(Some(angle)))) if (angle - wanted).abs() < 0.5)
            .then_some(())
    }
}
fn says(line: &'static str) -> impl Fn(&SimulationEvent) -> Option<()> {
    move |event| event.serial.contains(line).then_some(())
}
fn expect<T>(
    events: &Events,
    what: &str,
    seen: impl Fn(&SimulationEvent) -> Option<T>,
) -> Result<T> {
    find(events, Duration::from_secs(10), seen)
        .ok_or_else(|| format!("Control check failed: never saw {what}").into())
}
fn find<T>(
    events: &Events,
    within: Duration,
    seen: impl Fn(&SimulationEvent) -> Option<T>,
) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < within {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if let Some(found) = seen(&event) {
                return Some(found);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}
