//! End-to-end I2C switch check: C6 firmware must read two SHT31s with the same address
//! behind different channels, through the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::{AdcRoute, I2cBus, reading::Reading};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/c6-switch-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let mut wiring = project.layout.wiring()?;
    // Other parts than the circuit has: an ADC that shares a channel, another address.
    wiring.switches[0].address = 0x77;
    wiring.adcs.push(AdcRoute {
        id: "adc".into(),
        bus: I2cBus::Channel {
            switch: "switch".into(),
            channel: 1,
        },
        address: 0x48,
        inputs: Default::default(),
    });
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let reading = |temperature, humidity| Reading {
        temperature,
        humidity,
    };
    // One set before the start, then one changed while running.
    backend.set_sensor("sensor0", reading(-10.5, 60.))?;
    let events = backend.start(&example.join("target/c6-switch-demo.bin"), wiring)?;
    for line in [
        "SWITCH: address=0x77",
        "CHANNEL 0: 0x44",
        "CHANNEL 1: 0x44 0x48",
        "CHANNEL 2:",
        "SHT31 0: temperature_centi=-1050 humidity_centi=6000",
        "SHT31 1: temperature_centi=2250 humidity_centi=4500",
    ] {
        expect(&events, line)?;
    }
    backend.set_sensor("sensor1", reading(30., 45.))?;
    expect(
        &events,
        "SHT31 1: temperature_centi=3000 humidity_centi=4500",
    )?;
    println!("I2C switch verified: two SHT31s at one address, and an ADS1115 beside one");
    Ok(())
}
/// Waits for exactly this line.
fn expect(events: &async_channel::Receiver<SimulationEvent>, line: &str) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if event.serial.trim_end() == line {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("I2C switch check failed: never saw {line:?}").into())
}
