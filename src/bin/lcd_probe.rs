//! End-to-end SPI check: the mipidsi ST7796 driver in S3 firmware, through the real esp-emu
//! adapter, must draw its test card upright and in the right colors, then dim it with PWM.
//! Pass a path to also save the picture as a PPM image.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, Simulator};
use std::time::{Duration, Instant};

/// x, y and color of dots inside the corner blocks, the background, and the gradients.
const EXPECTED: [(usize, usize, [u8; 3]); 9] = [
    (0, 0, [255, 0, 0]),
    (319, 0, [0, 255, 0]),
    (0, 479, [0, 0, 255]),
    (319, 479, [255, 255, 0]),
    (41, 0, [0, 0, 0]),
    (160, 440, [0, 0, 0]),
    (315, 210, [255, 0, 0]),
    (315, 240, [0, 251, 0]),
    (315, 270, [0, 0, 255]),
];
/// 255 at a quarter of the light: 255 * 0.25^(1 / 2.2).
const DIMMED: u8 = 136;

/// The test card with its brightest value shown as `white`.
fn matches(frame: &[u8], white: u8) -> bool {
    EXPECTED.iter().all(|&(x, y, color)| {
        let at = (y * 320 + x) * 3;
        let scaled = color.map(|v| (f32::from(v) * f32::from(white) / 255.).round() as i16);
        (0..3).all(|i| (i16::from(frame[at + i]) - scaled[i]).abs() <= i16::from(white != 255))
    })
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/s3-lcd-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    // The circuit itself runs the Slint app; the test card is wired the same way.
    let firmware = example.join("target/test-card.bin");
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let events = backend.start(&firmware, project.layout.wiring()?)?;
    let start = Instant::now();
    let (mut frames, mut drawn, mut matched_at) = (0, false, None);
    let (mut moved, mut dimmed, mut first_match) = (false, false, None);
    let mut last = vec![];
    while start.elapsed() < Duration::from_secs(15) && !(moved && dimmed) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
                drawn |= event.serial.contains("LCD_FRAME");
            }
            if let Some((_, frame)) = event.display {
                frames += 1;
                dimmed |= moved && matches(&frame, DIMMED);
                if matches(&frame, 255) && drawn {
                    matched_at.get_or_insert_with(|| start.elapsed());
                    // The moving square proves later updates keep arriving.
                    moved |= first_match.get_or_insert_with(|| frame.clone()) != &frame;
                }
                last = frame;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    backend.stop();
    if let Some(path) = std::env::args_os().nth(1) {
        let mut ppm = b"P6 320 480 255\n".to_vec();
        ppm.extend_from_slice(&last);
        std::fs::write(path, ppm)?;
    }
    match matched_at {
        Some(at) if moved && dimmed => {
            println!("LCD verified: test card matched after {at:.1?}; {frames} frames, animating, dimmed by PWM");
            Ok(())
        }
        _ => Err(format!(
            "LCD check failed: {frames} frames; firmware finished drawing={drawn}; test card matched={}; animating={moved}; dimmed={dimmed}",
            matched_at.is_some()
        )
        .into()),
    }
}
