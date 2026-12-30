//! End-to-end touch check: fingers on the LCD must work the stopwatch of the S3 example, through
//! our GT911 part in the real esp-emu, which its firmware reads over I2C when INT tells it to.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::module::Action;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/s3-lcd-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let firmware = example.join("target/s3-lcd-demo.bin");
    let events = backend.start(&firmware, project.layout.wiring()?)?;
    let expect = |lines: &[&str]| expect(&events, lines);
    expect(&["SLINT_READY"])?;

    // On the button, and lifted at once.
    backend.operate("lcd", Action::Touch(160, 430))?;
    backend.operate("lcd", Action::Lift)?;
    let pressed = "BUTTON:pressed running=true";
    expect(&["TOUCH:160,430", pressed, "TOUCH:up", "BUTTON:released"])?;

    // Beside the button, then across the glass and over the button.
    backend.operate("lcd", Action::Touch(0, 0))?;
    expect(&["TOUCH:0,0"])?;
    backend.operate("lcd", Action::Drag(319, 479))?;
    expect(&["TOUCH:319,479"])?;
    backend.operate("lcd", Action::Drag(160, 430))?;
    expect(&["TOUCH:160,430"])?;
    backend.operate("lcd", Action::Lift)?;
    expect(&["TOUCH:up"])?;

    // The controller is reset together with the chip's firmware.
    if !backend.reset() {
        return Err("the chip was not reset".into());
    }
    expect(&["SLINT_READY"])?;
    backend.operate("lcd", Action::Touch(160, 430))?;
    // Held for a second, which resets the stopwatch.
    expect(&[
        "TOUCH:160,430",
        pressed,
        "BUTTON:pressed running=false ms=0",
    ])?;
    backend.operate("lcd", Action::Lift)?;
    expect(&["TOUCH:up", "BUTTON:released running=false"])?;
    println!("Touch verified: tap, drag, hold, and a chip reset");
    Ok(())
}
/// These lines must come next, in this order and with none like them in between.
fn expect(events: &async_channel::Receiver<SimulationEvent>, lines: &[&str]) -> Result<()> {
    let start = Instant::now();
    let mut lines = lines.iter();
    let Some(mut wanted) = lines.next() else {
        return Ok(());
    };
    while start.elapsed() < Duration::from_secs(20) {
        while let Ok(event) = events.try_recv() {
            if let Some(reason) = event.ended {
                return Err(reason.into());
            }
            let line = event.serial;
            if line.is_empty() {
                continue;
            }
            println!("{:>5} ms  {line}", start.elapsed().as_millis());
            if line.contains(wanted) {
                match lines.next() {
                    Some(next) => wanted = next,
                    None => return Ok(()),
                }
            } else if ["TOUCH:", "BUTTON:"].iter().any(|kind| line.contains(kind)) {
                return Err(format!("Touch check failed: {line} instead of {wanted}").into());
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(format!("Touch check failed: never saw {wanted}").into())
}
