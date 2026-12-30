//! End-to-end check of the parts that are wired by their signals alone: C6 firmware must turn
//! a servo by an encoder, light an LED strip by a remote, and read a DHT22, through the real
//! esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::{
    module::{Action, Shown},
    reading::Reading,
};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/c6-parts-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let reading = |temperature, humidity| Reading {
        temperature,
        humidity,
    };
    backend.set_sensor("dht", reading(21.5, 40.))?;
    let firmware = example.join("target/c6-parts-demo.bin");
    let events = backend.start(&firmware, project.layout.wiring()?)?;
    let angle = |wanted: f32| {
        move |event: &SimulationEvent| {
            matches!(&event.shown, Some((id, Shown::Angle(Some(angle))))
                if id == "servo" && (angle - wanted).abs() < 0.5)
        }
    };
    let lit = |wanted: usize| {
        move |event: &SimulationEvent| {
            matches!(&event.shown, Some((id, Shown::Pixels(pixels)))
            if id == "strip"
                && pixels.len() == 8
                && pixels.iter().enumerate().all(|(index, pixel)| {
                    *pixel == if index < wanted { [0, 40, 80] } else { [0; 3] }
                }))
        }
    };
    let says = |line: &'static str| move |event: &SimulationEvent| event.serial.contains(line);

    expect(&events, "the servo in the middle", angle(90.))?;
    expect(&events, "one pixel lit", lit(1))?;
    let right = Action::Turn { clockwise: true };
    backend.operate("encoder", right)?;
    backend.operate("encoder", right)?;
    expect(&events, "the servo turned right", angle(110.))?;
    for _ in 0..5 {
        backend.operate("encoder", Action::Turn { clockwise: false })?;
    }
    expect(&events, "the servo turned left", angle(60.))?;
    backend.operate("encoder", Action::Press)?;
    expect(&events, "the servo back in the middle", angle(90.))?;
    backend.operate("encoder", Action::Release)?;
    backend.operate("remote", Action::Key("5"))?;
    expect(&events, "five pixels lit", lit(5))?;
    backend.operate("remote", Action::Key("0"))?;
    expect(&events, "no pixel lit", lit(0))?;
    expect(
        &events,
        "the first reading",
        says("temperature_tenths=215 humidity_tenths=400"),
    )?;
    backend.set_sensor("dht", reading(-7.5, 99.5))?;
    expect(
        &events,
        "the second reading",
        says("temperature_tenths=-75 humidity_tenths=995"),
    )?;
    if backend.operate("nothing", right).is_ok() {
        return Err("a part that does not exist was turned".into());
    }
    println!("Parts verified: servo, encoder, LED strip, infrared remote and DHT22");
    Ok(())
}
fn expect(
    events: &async_channel::Receiver<SimulationEvent>,
    what: &str,
    seen: impl Fn(&SimulationEvent) -> bool,
) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if let Some(shown) = &event.shown {
                println!("{shown:?}");
            }
            if seen(&event) {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("Parts check failed: never saw {what}").into())
}
