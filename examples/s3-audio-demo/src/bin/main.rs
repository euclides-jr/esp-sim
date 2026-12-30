//! Plays a chord note by note through a MAX98357A, while an ES8311 plays back what its
//! microphone hears. Prints the pitch of both.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
#![deny(clippy::mem_forget)]

use core::cell::RefCell;
use critical_section::Mutex;
use es8311::{ClockConfig, Es8311, Resolution};
use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    handler,
    i2c::master::{Config, I2c},
    i2s::master::{Channels, DataFormat, I2s, TdmConfig},
    main, ram,
    time::{Duration, Rate},
    timer::{PeriodicTimer, timg::TimerGroup},
};
use esp_println::println;

const SAMPLE_RATE: u32 = 16_000;
/// What the I2S driver puts on MCLK.
const MCLK: u32 = 256 * SAMPLE_RATE;
/// Two 16-bit slots, left and right.
const FRAME: usize = 4;
/// 10 ms.
const BLOCK: usize = SAMPLE_RATE as usize / 100 * FRAME;
const CODEC: u8 = 0x18;
/// C major, one second each.
const NOTES: [u32; 4] = [262, 330, 392, 523];

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

static TIMER: Mutex<RefCell<Option<PeriodicTimer<'static, Blocking>>>> =
    Mutex::new(RefCell::new(None));

/// Wakes the CPU, which sleeps between two looks at the sound.
#[handler]
#[ram]
fn on_tick() {
    critical_section::with(|cs| {
        if let Some(timer) = TIMER.borrow_ref_mut(cs).as_mut() {
            timer.clear_interrupt();
        }
    });
}

#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let config = TdmConfig::new_tdm_philips()
        .with_sample_rate(Rate::from_hz(SAMPLE_RATE))
        .with_data_format(DataFormat::Data16Channel16)
        .with_channels(Channels::STEREO);

    // The codec needs its clocks from here on.
    let shared_clocks = config.with_signal_loopback(true);
    let codec = I2s::new(p.I2S0, p.DMA_CH0, shared_clocks)
        .unwrap()
        .with_mclk(p.GPIO1);
    let speaker = codec
        .i2s_tx
        .with_bclk(p.GPIO2)
        .with_ws(p.GPIO3)
        .with_dout(p.GPIO4)
        .build();
    let microphone = codec.i2s_rx.with_din(p.GPIO44).build();
    let mut speaker = speaker
        .write(silent(esp_hal::dma_tx_stream_buffer!(8 * BLOCK, BLOCK)))
        .map_err(|(error, ..)| error)
        .unwrap();
    let mut microphone = microphone
        .read(esp_hal::dma_rx_stream_buffer!(8 * BLOCK, BLOCK))
        .map_err(|(error, ..)| error)
        .unwrap();

    let mut i2c = I2c::new(
        p.I2C0,
        Config::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(p.GPIO5)
    .with_scl(p.GPIO6);
    match set_up(&mut i2c) {
        Ok(()) => println!("CODEC:ready"),
        Err(error) => println!("CODEC:{error:?}"),
    }

    let amplifier = I2s::new(p.I2S1, p.DMA_CH1, config)
        .unwrap()
        .i2s_tx
        .with_bclk(p.GPIO7)
        .with_ws(p.GPIO8)
        .with_dout(p.GPIO9)
        .build();
    let mut amplifier = amplifier
        .write(silent(esp_hal::dma_tx_stream_buffer!(8 * BLOCK, BLOCK)))
        .map_err(|(error, ..)| error)
        .unwrap();

    let mut timer = PeriodicTimer::new(TimerGroup::new(p.TIMG0).timer0);
    timer.set_interrupt_handler(on_tick);
    timer.start(Duration::from_millis(5)).unwrap();
    timer.listen();
    critical_section::with(|cs| TIMER.borrow_ref_mut(cs).replace(timer));

    let mut chord = Chord::default();
    let mut pitch = Pitch::default();
    let mut block = [0; BLOCK];
    loop {
        while amplifier.available_bytes() >= BLOCK {
            fill(&mut block, &mut chord);
            push(&block, |bytes| amplifier.push(bytes));
        }
        while microphone.available_bytes() >= BLOCK {
            let mut heard = 0;
            while heard < BLOCK {
                match microphone.pop(&mut block[heard..]) {
                    0 => break,
                    count => heard += count,
                }
            }
            pitch.hear(&block[..heard]);
            // Without room, the oldest sound still plays, and this is lost.
            if speaker.available_bytes() >= heard {
                push(&block[..heard], |bytes| speaker.push(bytes));
            }
        }
        // SAFETY: lets every interrupt through and stops until one arrives.
        unsafe { core::arch::asm!("waiti 0") };
    }
}

fn set_up(i2c: &mut I2c<'_, Blocking>) -> Result<(), es8311::Error<esp_hal::i2c::master::Error>> {
    let codec = Es8311::new(CODEC);
    let clocks = ClockConfig {
        mclk_inverted: false,
        sclk_inverted: false,
        mclk_from_mclk_pin: true,
        mclk_frequency: MCLK,
        sample_frequency: SAMPLE_RATE,
    };
    let bits = Resolution::Bits16;
    codec.init(i2c, &clocks, bits, bits, &mut Delay::new())?;
    codec.microphone_config(i2c, false)?;
    codec.volume_set(i2c, 75, None)?;
    codec.mute(i2c, false)
}

/// Starts a buffer with silence, so that there is sound to send at once.
fn silent(mut buffer: esp_hal::dma::DmaTxStreamBuf) -> esp_hal::dma::DmaTxStreamBuf {
    buffer.push_with(|bytes| {
        bytes.fill(0);
        bytes.len()
    });
    buffer
}

/// Hands over all bytes, in as many pieces as the end of the ring makes of them.
fn push(mut bytes: &[u8], mut push: impl FnMut(&[u8]) -> usize) {
    while !bytes.is_empty() {
        match push(bytes) {
            0 => return,
            count => bytes = &bytes[count..],
        }
    }
}

fn fill(block: &mut [u8; BLOCK], chord: &mut Chord) {
    for frame in block.as_chunks_mut::<FRAME>().0 {
        let [low, high] = chord.next_sample().to_le_bytes();
        *frame = [low, high, low, high];
    }
}

/// The notes, one after the other.
#[derive(Default)]
struct Chord {
    played: u32,
    phase: u32,
}
impl Chord {
    fn next_sample(&mut self) -> i16 {
        let note = NOTES[(self.played / SAMPLE_RATE) as usize % NOTES.len()];
        if self.played.is_multiple_of(SAMPLE_RATE) {
            println!("AMPLIFIER:{note} Hz");
        }
        self.played += 1;
        self.phase = self
            .phase
            .wrapping_add(((u64::from(note) << 32) / u64::from(SAMPLE_RATE)) as u32);
        // Two parabolas, close to a sine, at a quarter of full scale.
        let x = (self.phase as i32) >> 16;
        ((x * (32_768 - x.abs())) >> 15) as i16
    }
}

/// Counts upward zero crossings on the left, and says how many there were each second.
#[derive(Default)]
struct Pitch {
    frames: u32,
    crossings: u32,
    last: i16,
}
impl Pitch {
    fn hear(&mut self, block: &[u8]) {
        for frame in block.as_chunks::<FRAME>().0 {
            let sample = i16::from_le_bytes([frame[0], frame[1]]);
            self.crossings += u32::from(self.last < 0 && sample >= 0);
            self.last = sample;
            self.frames += 1;
            if self.frames == SAMPLE_RATE {
                println!("MICROPHONE:{} Hz", self.crossings);
                (self.frames, self.crossings) = (0, 0);
            }
        }
    }
}
