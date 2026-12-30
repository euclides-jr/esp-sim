//! End-to-end OLED, SHT31 and PWM check using the bundled C6 firmware and the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::Simulator;
use std::time::{Duration, Instant};
/// A smooth climb from dark to full, which for an LEDC fade is 1023/1024 of the time.
fn faded(brightness: &[f32]) -> bool {
    brightness
        .chunk_by(|a, b| b > a && b - a < 0.2)
        .any(|climb| climb.len() > 50 && climb[0] < 0.1 && climb[climb.len() - 1] > 0.999)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let firmware = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/c6-gpio-demo/target/c6-gpio-demo.bin"
    ));
    let mut wiring = domain::Layout::default().wiring()?;
    wiring.displays.push(domain::DisplayRoute {
        address: 0x3c,
        id: "oled".into(),
        sda: 22,
        scl: 23,
    });
    wiring.sensors.push(domain::SensorRoute {
        id: "sensor".into(),
        bus: domain::I2cBus::Board { scl: 23, sda: 22 },
    });
    wiring.leds.push(("fading".into(), 21));
    // A name with a space, which control commands could not carry.
    wiring.knobs.push(domain::KnobRoute {
        id: "my knob".into(),
        pin: Some(0),
    });
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    backend.set_sensor(
        "sensor",
        domain::reading::Reading {
            temperature: 30.,
            humidity: 60.,
        },
    )?;
    backend.set_knob("my knob", 25);
    let events = backend.start(firmware, wiring)?;
    let start = Instant::now();
    let mut frames = 0;
    let mut firmware_confirmed = false;
    let expected = include_bytes!("../../examples/c6-gpio-demo/assets/mountains.ssd1306.bin");
    let mut image_matched = false;
    let mut sensor_matched = false;
    // Set before the start, then turned while running.
    let mut turns = [(25, 825), (75, 2475)].into_iter();
    let mut turn = turns.next();
    let mut fade = vec![];
    let mut blinking_led_dimmed = false;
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
            if let Some(reading) = event.serial.strip_prefix("KNOB: millivolts=")
                && let Some((_, expected)) = turn
                && reading.parse::<i32>()?.abs_diff(expected) < 30
            {
                turn = turns.next();
                if let Some((percent, _)) = turn {
                    backend.set_knob("my knob", percent);
                }
            }
            if event.serial.contains("OLED_FRAME") {
                firmware_confirmed = true;
            }
            match event.led {
                Some((id, brightness)) if id == "fading" => fade.push(brightness),
                Some((_, brightness)) => blinking_led_dimmed |= ![0., 1.].contains(&brightness),
                None => {}
            }
            if let Some((_, pixels)) = event.display {
                image_matched |= pixels.as_slice() == expected;
                if pixels.iter().any(|p| *p != 0) {
                    frames += 1;
                }
            }
        }
        if frames >= 8
            && firmware_confirmed
            && image_matched
            && sensor_matched
            && faded(&fade)
            && turn.is_none()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    backend.stop();
    if let Some((percent, expected)) = turn {
        return Err(
            format!("Knob check failed: no reading near {expected} mV at {percent} %").into(),
        );
    }
    if !faded(&fade) || blinking_led_dimmed {
        return Err(format!(
            "PWM check failed: blinking LED dimmed={blinking_led_dimmed}; fade={fade:?}"
        )
        .into());
    }
    if frames < 8 || !firmware_confirmed || !image_matched || !sensor_matched {
        return Err(format!(
            "Peripheral check failed: {frames} nonblank updates; firmware confirmed={firmware_confirmed}; image matched={image_matched}; sensor matched={sensor_matched}"
        )
        .into());
    }
    println!(
        "Peripherals verified: {frames} OLED updates match the image; firmware read SHT31 at 30°C / 60% RH; LED faded in {} steps; knob read at 25 % and 75 %",
        fade.len()
    );
    Ok(())
}
