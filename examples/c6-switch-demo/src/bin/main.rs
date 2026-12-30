//! Lists what is on each channel of a TCA9548A I2C switch, then prints the readings of the
//! SHT31s behind it when one changes. They all have the same address.
#![no_std]
#![no_main]

use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    i2c::master::{Config, Error, I2c},
    main,
};
use esp_println::{print, println};

const SWITCH_ADDRESSES: core::ops::RangeInclusive<u8> = 0x70..=0x77;
const SHT31: u8 = 0x44;
/// One measurement at high repeatability, which takes up to 15 ms.
const MEASURE: [u8; 2] = [0x24, 0x00];

/// Hundredths of a degree Celsius and of a percent.
type Reading = (i32, i32);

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

    let switch = loop {
        if let Some(found) = SWITCH_ADDRESSES.into_iter().find(|a| answers(&mut i2c, *a)) {
            break found;
        }
        println!("SWITCH: not found");
        delay.delay_millis(1000);
    };
    println!("SWITCH: address=0x{switch:02x}");
    for channel in 0..8 {
        if open(&mut i2c, switch, channel).is_ok() {
            print!("CHANNEL {channel}:");
            for address in (0x08..0x78).filter(|a| !SWITCH_ADDRESSES.contains(a)) {
                if answers(&mut i2c, address) {
                    print!(" 0x{address:02x}");
                }
            }
            println!();
        }
    }

    let mut shown = [None; 8];
    loop {
        for (channel, shown) in (0u8..).zip(&mut shown) {
            let reading = open(&mut i2c, switch, channel)
                .ok()
                .and_then(|()| measure(&mut i2c, &delay));
            if reading != *shown {
                match reading {
                    Some((temperature, humidity)) => println!(
                        "SHT31 {channel}: temperature_centi={temperature} humidity_centi={humidity}"
                    ),
                    None => println!("SHT31 {channel}: no answer"),
                }
                *shown = reading;
            }
        }
        delay.delay_millis(200);
    }
}

/// Connects one channel to the bus and disconnects the others.
fn open(i2c: &mut I2c<'_, Blocking>, switch: u8, channel: u8) -> Result<(), Error> {
    i2c.write(switch, &[1 << channel])
}

fn answers(i2c: &mut I2c<'_, Blocking>, address: u8) -> bool {
    i2c.write(address, &[]).is_ok()
}

fn measure(i2c: &mut I2c<'_, Blocking>, delay: &Delay) -> Option<Reading> {
    i2c.write(SHT31, &MEASURE).ok()?;
    delay.delay_millis(15);
    let mut data = [0; 6];
    i2c.read(SHT31, &mut data).ok()?;
    let word = |at: usize| {
        let bytes = [data[at], data[at + 1]];
        (crc(&bytes) == data[at + 2]).then(|| i64::from(u16::from_be_bytes(bytes)))
    };
    // Rounded to the nearest hundredth.
    let scaled = |raw: i64, range: i64| ((raw * range + 32767) / 65535) as i32;
    Some((scaled(word(0)?, 17500) - 4500, scaled(word(3)?, 10000)))
}

fn crc(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0xff, |crc, byte| {
        (0..8).fold(crc ^ byte, |crc, _| {
            if crc & 0x80 != 0 {
                (crc << 1) ^ 0x31
            } else {
                crc << 1
            }
        })
    })
}
