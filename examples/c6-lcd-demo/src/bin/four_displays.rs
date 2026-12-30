//! Two LCDs on one SPI bus and two OLEDs on one I2C bus, each showing its name and a count.
//! The LCDs have CS on D1 and D2, DC on D3 and D9, and share BL on D0; RST is not wired.
//! The OLEDs are at 0x3C and 0x3D.
#![no_std]
#![no_main]
#![deny(clippy::mem_forget)]

use c6_lcd_demo::lcd::{WriteOnly, panel};
use core::{cell::RefCell, fmt::Write};
use embedded_graphics::{
    mono_font::{MonoTextStyleBuilder, ascii::FONT_10X20},
    pixelcolor::{BinaryColor, Rgb565},
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};
use embedded_hal_bus::{i2c::RefCellDevice as I2cDevice, spi::RefCellDevice as SpiDevice};
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    gpio::{AnyPin, Level, Output, OutputConfig},
    i2c::master::{Config, I2c},
    main,
};
use esp_println::println;
use ssd1306::{I2CDisplayInterface, Ssd1306, prelude::*};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(clippy::large_stack_frames, reason = "main owns the pixel buffers")]
#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut delay = Delay::new();
    let output = |pin: AnyPin<'static>, level| Output::new(pin, level, OutputConfig::default());
    let mut backlight = output(p.GPIO0.into(), Level::Low);

    // Both chip selects are high before either panel is spoken to.
    let selects = [p.GPIO1.into(), p.GPIO2.into()].map(|pin| output(pin, Level::High));
    let modes = [p.GPIO21.into(), p.GPIO20.into()].map(|pin| output(pin, Level::Low));
    let spi = RefCell::new(WriteOnly::new(p.SPI2, p.GPIO19, p.GPIO18));
    let mut buffers = [[0; 512]; 2];
    let [first, second] = &mut buffers;
    let mut lcds = {
        let [cs1, cs2] = selects;
        let [dc1, dc2] = modes;
        [(cs1, dc1, first), (cs2, dc2, second)].map(|(cs, dc, buffer)| {
            let device = SpiDevice::new(&spi, cs, delay).unwrap();
            panel(device, dc, buffer).init(&mut delay).unwrap()
        })
    };
    let colors = [Rgb565::RED, Rgb565::BLUE];
    for (lcd, color) in lcds.iter_mut().zip(colors) {
        lcd.clear(color).unwrap();
    }
    backlight.set_high();

    let i2c = I2c::new(p.I2C0, Config::default())
        .unwrap()
        .with_sda(p.GPIO22)
        .with_scl(p.GPIO23);
    let i2c = RefCell::new(i2c);
    let mut oleds = [
        I2CDisplayInterface::new(I2cDevice::new(&i2c)),
        I2CDisplayInterface::new_alternate_address(I2cDevice::new(&i2c)),
    ]
    .map(|interface| {
        let mut oled = Ssd1306::new(interface, DisplaySize128x64, DisplayRotation::Rotate0)
            .into_buffered_graphics_mode();
        oled.init().unwrap();
        oled
    });
    println!("DISPLAYS_READY");

    let mut count = 0u32;
    loop {
        for (number, (lcd, color)) in (1..).zip(lcds.iter_mut().zip(colors)) {
            write(lcd, "LCD", number, count, Rgb565::WHITE, color);
        }
        for (number, oled) in (1..).zip(&mut oleds) {
            write(
                oled,
                "OLED",
                number,
                count,
                BinaryColor::On,
                BinaryColor::Off,
            );
            // A bar along the bottom: on the left of the first, on the right of the second.
            Rectangle::new(Point::new((number - 1) * 64, 56), Size::new(64, 8))
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                .draw(oled)
                .unwrap();
            oled.flush().unwrap();
        }
        count = count.wrapping_add(1);
        delay.delay_millis(100);
    }
}

/// The name and count of a display, centered on it.
fn write<D>(display: &mut D, name: &str, number: i32, count: u32, ink: D::Color, paper: D::Color)
where
    D: DrawTarget<Error: core::fmt::Debug>,
{
    let mut text = Line::default();
    write!(text, "{name} {number}: {count}").unwrap();
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_10X20)
        .text_color(ink)
        .background_color(paper)
        .build();
    let centered = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Middle)
        .build();
    let middle = display.bounding_box().center();
    Text::with_text_style(text.as_str(), middle, style, centered)
        .draw(display)
        .unwrap();
}

/// Room for the longest line.
#[derive(Default)]
struct Line {
    bytes: [u8; 20],
    length: usize,
}
impl Line {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.length]).unwrap()
    }
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.length + text.len();
        let room = self
            .bytes
            .get_mut(self.length..end)
            .ok_or(core::fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}
