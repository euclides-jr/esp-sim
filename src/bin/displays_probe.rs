//! End-to-end check of several displays: C6 firmware must draw on two LCDs that share an SPI
//! bus and two OLEDs that share an I2C bus, each its own picture, through the real esp-emu
//! adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, Simulator};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Whether a frame is the background and marks that firmware draws on this display only.
fn belongs_to(id: &str, frame: &[u8]) -> bool {
    let filled = |color: [u8; 3]| {
        // Everything but the rows with the text.
        let text = 220 * 320 * 3..260 * 320 * 3;
        frame[..text.start]
            .chunks(3)
            .chain(frame[text.end..].chunks(3))
            .all(|pixel| pixel == color)
    };
    let bar = |left: u8, right: u8| {
        let (first, second) = frame[7 * 128..].split_at(64);
        first.iter().all(|column| *column == left) && second.iter().all(|column| *column == right)
    };
    match id {
        "lcd1" => filled([255, 0, 0]),
        "lcd2" => filled([0, 0, 255]),
        "oled1" => bar(0xff, 0),
        "oled2" => bar(0, 0xff),
        _ => false,
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let example =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/c6-lcd-demo/four-displays");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let mut backend = infrastructure::emulator::EspEmulator::default();
    let firmware = project.firmware.ok_or("the circuit names no firmware")?;
    let events = backend.start(&firmware, project.layout.wiring()?)?;
    // The different pictures each display showed, once the backlight was on.
    let mut pictures: HashMap<String, Vec<Vec<u8>>> = HashMap::new();
    let start = Instant::now();
    let done = |pictures: &HashMap<String, Vec<Vec<u8>>>| {
        pictures.len() == 4 && pictures.values().all(|shown| shown.len() >= 3)
    };
    while start.elapsed() < Duration::from_secs(20) && !done(&pictures) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if let Some((id, frame)) = event.display
                && belongs_to(&id, &frame)
            {
                let shown = pictures.entry(id).or_default();
                if shown.last() != Some(&frame) {
                    shown.push(frame);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    backend.stop();
    if !done(&pictures) {
        let counts: Vec<_> = pictures
            .iter()
            .map(|(id, shown)| (id, shown.len()))
            .collect();
        return Err(format!("Displays check failed: right pictures seen: {counts:?}").into());
    }
    println!(
        "Displays verified after {:.1?}: two LCDs and two OLEDs, each with its own counting picture",
        start.elapsed()
    );
    Ok(())
}
