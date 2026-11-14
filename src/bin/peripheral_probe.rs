//! End-to-end OLED and SHT31 I2C check using the bundled C6 firmware and the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::Simulator;
use std::time::{Duration, Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let firmware = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/c6-gpio-demo/target/c6-gpio-demo.bin"
    ));
    let mut wiring = domain::Layout::default().wiring()?;
    wiring.displays.push(domain::DisplayRoute {
        id: "oled".into(),
        sda: 22,
        scl: 23,
    });
    wiring.sensors.push(domain::DisplayRoute {
        id: "sensor".into(),
        sda: 22,
        scl: 23,
    });
    let mut backend = infrastructure::emulator::EspEmulator::default();
    backend.set_sensor(
        "sensor",
        domain::sht31::Reading {
            temperature: 30.,
            humidity: 60.,
        },
    )?;
    let events = backend.start(firmware, wiring)?;
    let start = Instant::now();
    let mut frames = 0;
    let mut firmware_confirmed = false;
    let expected = include_bytes!("../../examples/c6-gpio-demo/assets/mountains.ssd1306.bin");
    let mut image_matched = false;
    let mut sensor_matched = false;
    while start.elapsed() < Duration::from_secs(6) {
        while let Ok(event) = events.try_recv() {
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if event
                .serial
                .contains("SHT31: temperature_centi=2999 humidity_centi=6000")
            {
                sensor_matched = true;
            }
            if event.serial.contains("OLED_FRAME") {
                firmware_confirmed = true;
            }
            if let Some((_, pixels)) = event.display {
                image_matched |= pixels.as_slice() == expected;
                if pixels.iter().any(|p| *p != 0) {
                    frames += 1;
                }
            }
        }
        if frames >= 8 && firmware_confirmed && image_matched && sensor_matched {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    backend.stop();
    if frames < 8 || !firmware_confirmed || !image_matched || !sensor_matched {
        return Err(format!(
            "Peripheral check failed: {frames} nonblank updates; firmware confirmed={firmware_confirmed}; image matched={image_matched}; sensor matched={sensor_matched}"
        )
        .into());
    }
    println!(
        "Peripherals verified: {frames} OLED updates match the image; firmware read SHT31 at 30°C / 60% RH"
    );
    Ok(())
}
