//! Blinks an LED, reads a button, and reads an SHT31 over I2C on the ESP32-S3, ESP32-P4,
//! or ESP32-S31.
#![no_std]
#![no_main]

use esp_hal::{
    delay::Delay,
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    i2c::master::{Config, I2c},
    main,
    time::{Duration, Instant},
};
use esp_println::println;

const SENSOR: u8 = 0x44;
/// A single measurement of high repeatability, without holding the clock line.
const MEASURE: [u8; 2] = [0x24, 0x00];
const BLINK_INTERVAL: Duration = Duration::from_millis(250);
const READING_INTERVAL: Duration = Duration::from_millis(500);

/// What the pins are used for on each board: LED, button, SDA, SCL.
macro_rules! pins {
    ($p:ident) => {{
        #[cfg(feature = "esp32s3")]
        let pins = ("ESP32-S3", $p.GPIO2, $p.GPIO4, $p.GPIO5, $p.GPIO6);
        #[cfg(feature = "esp32p4")]
        let pins = ("ESP32-P4", $p.GPIO20, $p.GPIO21, $p.GPIO7, $p.GPIO8);
        #[cfg(feature = "esp32s31")]
        let pins = ("ESP32-S31", $p.GPIO1, $p.GPIO4, $p.GPIO2, $p.GPIO3);
        pins
    }};
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("{info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default());
    let (chip, led, button, sda, scl) = pins!(p);
    let mut led = Output::new(led, Level::Low, OutputConfig::default());
    let button = Input::new(button, InputConfig::default().with_pull(Pull::Up));
    let mut i2c = I2c::new(p.I2C0, Config::default())
        .unwrap()
        .with_sda(sda)
        .with_scl(scl);
    let delay = Delay::new();
    println!("CHIP: {chip} ready");

    let mut pressed = false;
    let mut blinked = Instant::now();
    let mut read = Instant::now();
    loop {
        if blinked.elapsed() > BLINK_INTERVAL {
            blinked = Instant::now();
            led.toggle();
        }
        if button.is_low() != pressed {
            pressed = !pressed;
            println!("BUTTON: {}", if pressed { "pressed" } else { "released" });
        }
        if read.elapsed() > READING_INTERVAL {
            read = Instant::now();
            let mut answer = [0; 6];
            let result = i2c.write(SENSOR, &MEASURE).and_then(|()| {
                delay.delay_millis(16);
                i2c.read(SENSOR, &mut answer)
            });
            match result {
                Ok(()) => {
                    // In hundredths, with a checksum after each value.
                    let raw =
                        |at: usize| i32::from(u16::from_be_bytes([answer[at], answer[at + 1]]));
                    let temperature = raw(0) * 17_500 / 65_535 - 4_500;
                    let humidity = raw(3) * 10_000 / 65_535;
                    println!("SHT31: temperature={temperature} humidity={humidity}");
                }
                Err(error) => println!("SHT31: {error:?}"),
            }
        }
        delay.delay_millis(5);
    }
}
