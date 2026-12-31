//! End-to-end check of the Wi-Fi of the ESP32-P4 board: the firmware of the P4 dev kit must
//! join the network through the simulated ESP32-C6, and join again after a chip reset. Build
//! the firmware first with `simulator/build.sh` in that project, which is expected beside
//! this one.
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

const LIMIT: Duration = Duration::from_secs(25);

fn main() -> Result<()> {
    let circuit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../p4-dev-kit/simulator/circuit.json");
    let project = infrastructure::layout_store::JsonLayoutStore(circuit).load()?;
    let firmware = project.firmware.ok_or("the circuit names no firmware")?;
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let events = backend.start(&firmware, project.layout.wiring()?)?;
    println!("Joined after {:.1?}", wait_until_joined(&events)?);
    if !backend.reset() {
        return Err("the chip was not reset".into());
    }
    println!("Joined {:.1?} after a reset", wait_until_joined(&events)?);
    println!("Wi-Fi verified: joined, and joined again after a chip reset");
    Ok(())
}
fn wait_until_joined(events: &async_channel::Receiver<SimulationEvent>) -> Result<Duration> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        while let Ok(event) = events.try_recv() {
            if let Some(reason) = event.ended {
                return Err(reason.into());
            }
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if event.serial.contains("Wi-Fi joined ") {
                return Ok(start.elapsed());
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err("Wi-Fi check failed: the firmware did not join".into())
}
