//! End-to-end external ADC check: C6 firmware must read knobs that are wired only to an
//! ADS1115, through the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/c6-adc-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let firmware = example.join("target/c6-adc-demo.bin");
    let wiring = project.layout.wiring()?;
    check(&firmware, wiring.clone(), 0x48)?;
    // The same with another address, and with one knob on a pin of the chip as well.
    let mut shared = wiring;
    shared.adcs[0].address = 0x49;
    shared.knobs[0].pin = Some(0);
    check(&firmware, shared, 0x49)?;
    println!("External ADC verified: both knobs and 3V3 read at addresses 0x48 and 0x49");
    Ok(())
}
fn check(firmware: &std::path::Path, wiring: domain::Wiring, address: u8) -> Result<()> {
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    // Set before the start, then turned while running.
    backend.set_knob("knob1", 25);
    let events = backend.start(firmware, wiring)?;
    expect(&events, &format!("ADS1115: address=0x{address:02x}"))?;
    expect(&events, "ADC: a0=825 a1=1650 a2=3300 a3=0 mV")?;
    backend.set_knob("knob2", 100);
    expect(&events, "ADC: a0=825 a1=3300 a2=3300 a3=0 mV")?;
    backend.set_knob("knob1", 0);
    expect(&events, "ADC: a0=0 a1=3300 a2=3300 a3=0 mV")
}
fn expect(events: &async_channel::Receiver<SimulationEvent>, line: &str) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if event.serial.contains(line) {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("External ADC check failed: never saw {line:?}").into())
}
