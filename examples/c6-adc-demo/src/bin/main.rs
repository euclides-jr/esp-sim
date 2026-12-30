//! Reads the four inputs of an ADS1115 over I2C and prints them when one changes.
#![no_std]
#![no_main]

use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    i2c::master::{Config, Error, I2c},
    main,
};
use esp_println::println;

/// ADDR selects one of these: open or GND, VCC, SDA, SCL.
const ADDRESSES: core::ops::RangeInclusive<u8> = 0x48..=0x4b;
const CONVERSION: u8 = 0;
const CONFIG: u8 = 1;
/// Start a single conversion of input 0 against ground, up to 4.096 V, 128 per second.
const CONVERT_A0: u16 = 0xc383;
const READY: u16 = 1 << 15;
/// Readings on hardware wander by a few millivolts.
const NOISE_MILLIVOLTS: u32 = 5;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut i2c = I2c::new(peripherals.I2C0, Config::default())
        .unwrap()
        .with_sda(peripherals.GPIO22)
        .with_scl(peripherals.GPIO23);
    let delay = Delay::new();

    let address = loop {
        if let Some(found) = ADDRESSES
            .into_iter()
            .find(|a| read(&mut i2c, *a, CONFIG).is_ok())
        {
            break found;
        }
        println!("ADS1115: not found");
        delay.delay_millis(1000);
    };
    println!("ADS1115: address=0x{address:02x}");

    let mut shown = [i32::MIN; 4];
    loop {
        match read_inputs(&mut i2c, address) {
            Ok(now) => {
                let changed = |(now, shown): (&i32, &i32)| now.abs_diff(*shown) > NOISE_MILLIVOLTS;
                if now.iter().zip(&shown).any(changed) {
                    let [a0, a1, a2, a3] = now;
                    println!("ADC: a0={a0} a1={a1} a2={a2} a3={a3} mV");
                    shown = now;
                }
            }
            Err(error) => println!("ADS1115: {error}"),
        }
        delay.delay_millis(50);
    }
}

fn read_inputs(i2c: &mut I2c<'_, Blocking>, address: u8) -> Result<[i32; 4], Error> {
    let mut millivolts = [0; 4];
    for (input, value) in (0u16..).zip(&mut millivolts) {
        let [high, low] = (CONVERT_A0 | input << 12).to_be_bytes();
        i2c.write(address, &[CONFIG, high, low])?;
        while read(i2c, address, CONFIG)? & READY == 0 {}
        // 32768 steps make 4096 mV.
        *value = i32::from(read(i2c, address, CONVERSION)? as i16) / 8;
    }
    Ok(millivolts)
}

fn read(i2c: &mut I2c<'_, Blocking>, address: u8, register: u8) -> Result<u16, Error> {
    let mut value = [0; 2];
    i2c.write_read(address, &[register], &mut value)?;
    Ok(u16::from_be_bytes(value))
}
