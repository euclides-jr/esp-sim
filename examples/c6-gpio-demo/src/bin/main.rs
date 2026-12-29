#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use esp_hal::delay::Delay;
use esp_hal::main;
use esp_hal::{
    analog::adc::{Adc, AdcCalCurve, AdcConfig, Attenuation},
    clock::CpuClock,
    gpio::{DriveMode, Input, InputConfig, Level, Output, OutputConfig, Pull},
    ledc::{
        LSGlobalClkSource, Ledc, LowSpeed,
        channel::{self, ChannelIFace},
        timer::{self, TimerIFace},
    },
    time::Rate,
};
use esp_println::println;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    // generator version: 2.0.0
    // generator parameters: -o esp32c6 -o esp32c6-mini-1

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    let mut led = Output::new(peripherals.GPIO2, Level::Low, OutputConfig::default());
    let button = Input::new(
        peripherals.GPIO3,
        InputConfig::default().with_pull(Pull::Up),
    );
    println!("C6_DEMO_READY led=2 button=3 fading_led=21");

    // The LEDC peripheral fades the second LED by itself while the loop does other work.
    let mut ledc = Ledc::new(peripherals.LEDC);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);
    let mut pwm = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    pwm.configure(timer::config::Config {
        duty: timer::config::Duty::Duty10Bit,
        clock_source: timer::LSClockSource::APBClk,
        frequency: Rate::from_khz(5),
    })
    .unwrap();
    let mut fading_led = ledc.channel(channel::Number::Channel0, peripherals.GPIO21);
    fading_led
        .configure(channel::config::Config {
            timer: &pwm,
            duty_pct: 0,
            drive_mode: DriveMode::PushPull,
        })
        .unwrap();
    let mut brighter = false;

    let mut adc_config = AdcConfig::new();
    let mut knob =
        adc_config.enable_pin_with_cal::<_, AdcCalCurve<_>>(peripherals.GPIO0, Attenuation::_11dB);
    let mut adc = Adc::new(peripherals.ADC1, adc_config);
    let mut previous_knob = 0;
    let mut i2c =
        esp_hal::i2c::master::I2c::new(peripherals.I2C0, esp_hal::i2c::master::Config::default())
            .unwrap()
            .with_sda(peripherals.GPIO22)
            .with_scl(peripherals.GPIO23);

    let mut previous_button = false;
    let delay = Delay::new();

    // The following pins are used to bootstrap the chip. They are available
    // for use, but check the datasheet of the module for more information on them.
    // - GPIO4
    // - GPIO5
    // - GPIO8
    // - GPIO9
    // - GPIO15
    // These GPIO pins are in use by some feature of the module and should not be used.
    let _gpio24 = peripherals.GPIO24;
    let _gpio25 = peripherals.GPIO25;
    let _gpio26 = peripherals.GPIO26;
    let _gpio27 = peripherals.GPIO27;
    let _gpio28 = peripherals.GPIO28;
    let _gpio29 = peripherals.GPIO29;
    let _gpio30 = peripherals.GPIO30;

    loop {
        led.toggle();
        if !fading_led.is_duty_fade_running() {
            brighter = !brighter;
            let (from, to) = if brighter { (0, 100) } else { (100, 0) };
            fading_led.start_duty_fade(from, to, 1000).unwrap();
        }
        let pressed = button.is_low();
        if pressed != previous_button {
            println!("BUTTON:{}", if pressed { "pressed" } else { "released" });
            previous_button = pressed;
        }
        // Calibrated readings are in millivolts. The first one never matches.
        let millivolts = loop {
            if let Ok(value) = adc.read_oneshot(&mut knob) {
                break value;
            }
        };
        if millivolts.abs_diff(previous_knob) > 20 {
            println!("KNOB: millivolts={millivolts}");
            previous_knob = millivolts;
        }
        if oled_write(
            &mut i2c,
            &[0x00, 0xae, 0x20, 0x00, 0x21, 0, 127, 0x22, 0, 7, 0xaf],
        ) {
            let mut packet = [0u8; 17];
            packet[0] = 0x40;
            const IMAGE: &[u8; 1024] = include_bytes!("../../assets/mountains.ssd1306.bin");
            for chunk in IMAGE.chunks_exact(16) {
                packet[1..].copy_from_slice(chunk);
                let _ = oled_write(&mut i2c, &packet);
            }
            println!("OLED_FRAME image=mountains");
        }
        let _ = i2c.write(0x44u8, &[0x24, 0x00]);
        delay.delay_millis(15);
        let mut measurement = [0u8; 6];
        let result = i2c.read(0x44u8, &mut measurement);
        if measurement[2] == sht_crc(&measurement[..2])
            && measurement[5] == sht_crc(&measurement[3..5])
        {
            let raw_t = u16::from_be_bytes([measurement[0], measurement[1]]) as i32;
            let raw_h = u16::from_be_bytes([measurement[3], measurement[4]]) as u32;
            println!(
                "SHT31: temperature_centi={} humidity_centi={}",
                -4500 + 17500 * raw_t / 65535,
                10000 * raw_h / 65535
            );
        } else if result.is_ok() {
            println!("SHT31: invalid CRC");
        }
        delay.delay_millis(250);
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/esp-hal-v1.2.2/examples
}

fn oled_write(i2c: &mut esp_hal::i2c::master::I2c<'_, esp_hal::Blocking>, data: &[u8]) -> bool {
    i2c.write(0x3cu8, data).is_ok()
}

fn sht_crc(bytes: &[u8]) -> u8 {
    let mut crc = 0xff;
    for b in bytes {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x31
            } else {
                crc << 1
            };
        }
    }
    crc
}
