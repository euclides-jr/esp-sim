//! End-to-end check of the ESP32-S3, ESP32-P4, and ESP32-S31: firmware on each must blink an
//! LED, read a button and an SHT31, and survive a reset, through the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::reading::Reading;
use infrastructure::{emulator::EspEmulator, layout_store::JsonLayoutStore};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;

fn main() -> Result<()> {
    let checks =
        ["esp32s3", "esp32p4", "esp32s31"].map(|chip| (chip, thread::spawn(move || check(chip))));
    for (chip, check) in checks {
        let result = check.join().unwrap_or_else(|_| Err("panicked".into()));
        result.map_err(|error| format!("{chip}: {error}"))?;
    }
    println!("Chips verified: ESP32-S3, ESP32-P4, and ESP32-S31 run LED, button, and SHT31");
    Ok(())
}
fn check(chip: &str) -> Result<()> {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/chips-demo");
    let circuit = example.join(chip).join("circuit.json");
    let store = JsonLayoutStore(circuit.clone());
    let project = store.load().map_err(|error| error.to_string())?;

    // What is saved must be the same circuit when it is opened again.
    let copy = JsonLayoutStore(
        std::env::temp_dir().join(format!("esp-sim-chips-{}-{chip}.json", std::process::id())),
    );
    let reopened = copy.save(&project).and_then(|()| copy.load());
    let _ = std::fs::remove_file(&copy.0);
    if reopened.map_err(|error| error.to_string())?.layout != project.layout {
        return Err("the saved circuit is a different one".into());
    }

    let mut emulator = EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let mut wiring = project.layout.wiring()?;
    // Every ADC pin of the board has to suit esp-emu, which refuses others.
    let used = [&wiring.leds, &wiring.buttons].map(|parts| parts[0].1);
    for name in wiring.board.pins() {
        let gpio = name.strip_prefix("GPIO").and_then(|gpio| gpio.parse().ok());
        let Some(gpio) = gpio.filter(|gpio| wiring.board.has_adc(*gpio)) else {
            continue;
        };
        let on_bus = project
            .layout
            .connections
            .iter()
            .any(|wire| wire.from.pin == *name && wire.to.component == "sensor");
        if !used.contains(&gpio) && !on_bus {
            wiring.knobs.push(domain::KnobRoute {
                id: format!("knob {gpio}"),
                pin: Some(gpio),
            });
        }
    }
    if wiring.knobs.is_empty() {
        return Err("no ADC pin was tried".into());
    }
    let firmware = project.firmware.ok_or("no firmware")?;
    let start = |emulator: &mut EspEmulator| {
        emulator
            .start(&firmware, wiring.clone())
            .map_err(|error| error.to_string())
    };
    let set = |emulator: &mut EspEmulator, temperature, humidity| {
        emulator
            .set_sensor(
                "sensor",
                Reading {
                    temperature,
                    humidity,
                },
            )
            .map_err(|error| error.to_string())
    };
    set(&mut emulator, 21.5, 40.)?;
    let events = start(&mut emulator)?;
    let ready = format!("CHIP: {} ready", wiring.board.chip());
    for round in ["after the start", "after a reset"] {
        expect(&events, &ready, |event| event.serial.contains(&ready))?;
        for lit in [true, false, true] {
            expect(
                &events,
                "the LED blinking",
                |event| matches!(&event.led, Some((_, brightness)) if (*brightness > 0.5) == lit),
            )?;
        }
        for (pressed, line) in [(true, "BUTTON: pressed"), (false, "BUTTON: released")] {
            emulator
                .set_button("button", pressed)
                .map_err(|error| error.to_string())?;
            expect(&events, line, |event| event.serial.contains(line))?;
        }
        set(&mut emulator, -5., 80.)?;
        // -5.00 °C, give or take the sensor's rounding.
        expect(&events, "the new reading", |event| {
            event.serial.contains("temperature=-50")
        })?;
        println!("{chip}: passed {round}");
        if round == "after the start" && !emulator.reset() {
            return Err("the chip was not reset".into());
        }
    }
    Ok(())
}
fn expect(
    events: &async_channel::Receiver<SimulationEvent>,
    what: &str,
    seen: impl Fn(&SimulationEvent) -> bool,
) -> Result<()> {
    let start = Instant::now();
    let mut last = String::new();
    while start.elapsed() < Duration::from_secs(20) {
        while let Ok(event) = events.try_recv() {
            if seen(&event) {
                return Ok(());
            }
            if !event.serial.is_empty() {
                last = event.serial;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    Err(format!("never saw {what}; the last line was {last:?}"))
}
