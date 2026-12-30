//! Waveshare 3.5inch RPi LCD (F) test card, using the mipidsi ST7796 driver.
#![no_std]
#![no_main]
#![deny(clippy::mem_forget)]

use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    gpio::DriveMode,
    ledc::{
        LSGlobalClkSource, Ledc, LowSpeed,
        channel::{self, ChannelIFace},
        timer::{self, TimerIFace},
    },
    main,
    time::Rate,
};
use esp_println::println;
use s3_lcd_demo::lcd;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(clippy::large_stack_frames, reason = "main owns the pixel buffer")]
#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    println!("LCD_DEMO_READY");
    let mut buffer = [0u8; 512];
    let lcd::Board {
        mut display,
        backlight,
        ledc,
        ..
    } = lcd::init(p, &mut buffer);
    let delay = Delay::new();

    display.clear(Rgb565::BLACK).unwrap();
    // A different color in each corner shows orientation and color order at a glance.
    for (x, y, color) in [
        (0, 0, Rgb565::RED),
        (280, 0, Rgb565::GREEN),
        (0, 440, Rgb565::BLUE),
        (280, 440, Rgb565::YELLOW),
    ] {
        fill(&mut display, x, y, 40, 40, color);
    }
    for i in 0..32 {
        let level = i as u8;
        fill(&mut display, i * 10, 200, 10, 30, Rgb565::new(level, 0, 0));
        fill(
            &mut display,
            i * 10,
            230,
            10,
            30,
            Rgb565::new(0, level * 2, 0),
        );
        fill(&mut display, i * 10, 260, 10, 30, Rgb565::new(0, 0, level));
    }
    Text::with_alignment(
        "Waveshare 3.5 LCD (F)\nST7796S 320x480\nESP32-S3 + mipidsi",
        Point::new(160, 110),
        MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE),
        Alignment::Center,
    )
    .draw(&mut display)
    .unwrap();
    let mut ledc = Ledc::new(ledc);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);
    let mut pwm = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    pwm.configure(timer::config::Config {
        duty: timer::config::Duty::Duty10Bit,
        clock_source: timer::LSClockSource::APBClk,
        frequency: Rate::from_khz(5),
    })
    .unwrap();
    let mut brightness = ledc.channel(channel::Number::Channel0, backlight);
    brightness
        .configure(channel::config::Config {
            timer: &pwm,
            duty_pct: 100,
            drive_mode: DriveMode::PushPull,
        })
        .unwrap();
    println!("LCD_FRAME");

    let mut x = 0;
    let mut step = 8;
    let mut moves = 0u32;
    loop {
        moves = moves.saturating_add(1);
        // Half a second at full brightness, then a quarter of the light.
        if moves == 12 {
            brightness.set_duty(25).unwrap();
            println!("LCD_DIMMED");
        }
        fill(&mut display, x, 350, 24, 24, Rgb565::BLACK);
        if !(0..=296).contains(&(x + step)) {
            step = -step;
        }
        x += step;
        fill(&mut display, x, 350, 24, 24, Rgb565::CYAN);
        delay.delay_millis(40);
    }
}

fn fill<D>(display: &mut D, x: i32, y: i32, width: u32, height: u32, color: Rgb565)
where
    D: DrawTarget<Color = Rgb565, Error: core::fmt::Debug>,
{
    Rectangle::new(Point::new(x, y), Size::new(width, height))
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(display)
        .unwrap();
}
