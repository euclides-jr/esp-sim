//! A rotary encoder turns a servo, an infrared remote lights an LED strip, and a DHT22
//! measures the air.
#![no_std]
#![no_main]

use core::cell::RefCell;
use critical_section::Mutex;
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    gpio::{DriveMode, Event, Flex, Input, InputConfig, Io, Level, OutputConfig, Pull},
    handler, main,
    mcpwm::{McPwm, PeripheralClockConfig, operator::PwmPinConfig, timer::PwmWorkingMode},
    ram,
    rmt::{PulseCode, Rmt, TxChannelConfig, TxChannelCreator},
    time::{Duration, Instant, Rate},
};
use esp_println::println;

const CENTER: i32 = 90;
const DEGREES_PER_CLICK: i32 = 10;
const PIXELS: usize = 8;
const PIXEL_COLOR: [u8; 3] = [0, 40, 80];
/// The sensor needs this long between two readings.
const READING_INTERVAL: Duration = Duration::from_secs(2);
/// What the remote sends for the keys 0 to 9.
const DIGIT_KEYS: [u8; 10] = [0x19, 0x45, 0x46, 0x47, 0x44, 0x40, 0x43, 0x07, 0x15, 0x09];

/// Bits that arrive as the time from one falling edge to the next.
struct Bits {
    last_edge: Instant,
    bits: u64,
    count: u8,
}
impl Bits {
    const fn new() -> Self {
        Self {
            last_edge: Instant::EPOCH,
            bits: 0,
            count: 0,
        }
    }
    /// Microseconds since the edge before this one.
    fn edge(&mut self) -> u64 {
        let now = Instant::now();
        let elapsed = now - self.last_edge;
        self.last_edge = now;
        elapsed.as_micros()
    }
    fn restart(&mut self) {
        (self.bits, self.count) = (0, 0);
    }
}
/// The pins that are followed by interrupt, and what they said.
struct Inputs {
    clk: Input<'static>,
    dt: Input<'static>,
    levels: u8,
    /// Quarter clicks, clockwise positive.
    quarters: i32,
    remote: Input<'static>,
    remote_bits: Bits,
    command: Option<u8>,
    sensor: Flex<'static>,
    sensor_bits: Bits,
}
static INPUTS: Mutex<RefCell<Option<Inputs>>> = Mutex::new(RefCell::new(None));

fn with_inputs<T>(act: impl FnOnce(&mut Inputs) -> T) -> T {
    critical_section::with(|cs| act(INPUTS.borrow_ref_mut(cs).as_mut().unwrap()))
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("{info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

#[handler]
#[ram]
fn on_edge() {
    with_inputs(|inputs| {
        if inputs.clk.is_interrupt_set() || inputs.dt.is_interrupt_set() {
            inputs.clk.clear_interrupt();
            inputs.dt.clear_interrupt();
            inputs.follow_encoder();
        }
        if inputs.remote.is_interrupt_set() {
            inputs.remote.clear_interrupt();
            inputs.follow_remote();
        }
        if inputs.sensor.is_interrupt_set() {
            inputs.sensor.clear_interrupt();
            let bits = &mut inputs.sensor_bits;
            // A 0 takes about 76 us and a 1 about 120 us.
            let one = bits.edge() > 100;
            bits.bits = bits.bits << 1 | u64::from(one);
            bits.count += 1;
        }
    });
}
impl Inputs {
    fn follow_encoder(&mut self) {
        // Rows are the levels before, columns the levels now, both as CLK and DT.
        const STEPS: [[i32; 4]; 4] = [[0, -1, 1, 0], [1, 0, 0, -1], [-1, 0, 0, 1], [0, 1, -1, 0]];
        let levels = u8::from(self.clk.is_high()) << 1 | u8::from(self.dt.is_high());
        self.quarters += STEPS[usize::from(self.levels)][usize::from(levels)];
        self.levels = levels;
    }
    fn follow_remote(&mut self) {
        let bits = &mut self.remote_bits;
        match bits.edge() {
            13_000..14_000 => bits.restart(),
            time @ 900..2_700 => {
                // Least significant bit first: address, command, each followed by its inverse.
                bits.bits = bits.bits >> 1 | u64::from(time > 1_700) << 31;
                bits.count += 1;
                if bits.count == 32 {
                    let [_, _, command, inverse] = (bits.bits as u32).to_le_bytes();
                    self.command = (command == !inverse).then_some(command);
                }
            }
            // More than any frame has, so that what follows is ignored until the next one.
            _ => bits.count = 100,
        }
    }
}

#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let delay = Delay::new();

    // LEDC would do as well, but esp-hal 1.2.2 runs it twice as fast as asked on this chip.
    let clock = PeripheralClockConfig::with_frequency(Rate::from_mhz(32)).unwrap();
    let mut mcpwm = McPwm::new(p.MCPWM0, clock);
    mcpwm.operator0.set_timer(&mcpwm.timer0);
    let mut servo = mcpwm
        .operator0
        .with_pin_a(p.GPIO0, PwmPinConfig::UP_ACTIVE_HIGH);
    // Counts microseconds, every 20 ms.
    mcpwm.timer0.start(
        clock
            .timer_clock_with_frequency(19_999, PwmWorkingMode::Increase, Rate::from_hz(50))
            .unwrap(),
    );

    let rmt = Rmt::new(p.RMT, Rate::from_mhz(80)).unwrap();
    let mut strip = rmt
        .channel0
        .configure_tx(
            &TxChannelConfig::default()
                .with_clk_divider(1)
                .with_idle_output_level(Level::Low)
                .with_idle_output(true),
        )
        .unwrap()
        .with_pin(p.GPIO18);

    let pulled_up = InputConfig::default().with_pull(Pull::Up);
    let push = Input::new(p.GPIO21, pulled_up);
    let mut sensor = Flex::new(p.GPIO22);
    sensor.apply_output_config(
        &OutputConfig::default()
            .with_drive_mode(DriveMode::OpenDrain)
            .with_pull(Pull::Up),
    );
    sensor.set_level(Level::High);
    sensor.set_output_enable(true);
    sensor.set_input_enable(true);
    let mut inputs = Inputs {
        clk: Input::new(p.GPIO1, pulled_up),
        dt: Input::new(p.GPIO2, pulled_up),
        levels: 0,
        quarters: 0,
        remote: Input::new(p.GPIO23, pulled_up),
        remote_bits: Bits::new(),
        command: None,
        sensor,
        sensor_bits: Bits::new(),
    };
    inputs.follow_encoder();
    inputs.quarters = 0;
    critical_section::with(|cs| INPUTS.borrow_ref_mut(cs).replace(inputs));
    Io::new(p.IO_MUX).set_interrupt_handler(on_edge);
    with_inputs(|inputs| {
        inputs.clk.listen(Event::AnyEdge);
        inputs.dt.listen(Event::AnyEdge);
        inputs.remote.listen(Event::FallingEdge);
    });

    let mut angle = None;
    let mut clicks = 0;
    let mut lit = None;
    // The sensor needs a while after power is applied as well.
    let mut last_reading = Instant::now();
    println!("PARTS: ready");
    loop {
        let (now, command) = with_inputs(|inputs| (inputs.quarters / 4, inputs.command.take()));
        let turned = now - clicks;
        clicks = now;
        let wanted = if push.is_low() {
            CENTER
        } else {
            (angle.unwrap_or(CENTER) + turned * DEGREES_PER_CLICK).clamp(0, 180)
        };
        if angle != Some(wanted) {
            angle = Some(wanted);
            // 1 ms is 0 degrees and 2 ms is 180.
            servo.set_timestamp(1_000 + (wanted * 1_000 / 180) as u16);
            println!("SERVO: angle={wanted}");
        }

        if let Some(command) = command {
            println!("REMOTE: command=0x{command:02x}");
        }
        let digit = command.and_then(|command| DIGIT_KEYS.iter().position(|key| *key == command));
        let wanted = digit.or(lit).unwrap_or(1).min(PIXELS);
        if lit != Some(wanted) {
            lit = Some(wanted);
            strip = strip
                .transmit(&strip_pulses(wanted))
                .unwrap()
                .wait()
                .unwrap_or_else(|(error, _)| panic!("LED strip: {error:?}"));
            println!("STRIP: lit={wanted}");
        }

        if last_reading.elapsed() > READING_INTERVAL {
            last_reading = Instant::now();
            match read_sensor(&delay) {
                Some((temperature, humidity)) => {
                    println!("DHT22: temperature_tenths={temperature} humidity_tenths={humidity}")
                }
                None => println!("DHT22: no answer"),
            }
        }
        delay.delay_millis(5);
    }
}
/// The first `lit` pixels on and the others off.
fn strip_pulses(lit: usize) -> [PulseCode; PIXELS * 24 + 1] {
    // In steps of 12.5 ns: 0.4 us high for a 0 and 0.8 us for a 1.
    let zero = PulseCode::new(Level::High, 32, Level::Low, 68);
    let one = PulseCode::new(Level::High, 64, Level::Low, 36);
    let [red, green, blue] = PIXEL_COLOR;
    let color = u32::from_be_bytes([0, green, red, blue]);
    let mut pulses = [zero; PIXELS * 24 + 1];
    for (index, pulse) in pulses.iter_mut().take(lit * 24).enumerate() {
        if color >> (23 - index % 24) & 1 == 1 {
            *pulse = one;
        }
    }
    pulses[PIXELS * 24] = PulseCode::end_marker();
    pulses
}
/// Temperature and humidity in tenths.
fn read_sensor(delay: &Delay) -> Option<(i16, u16)> {
    with_inputs(|inputs| inputs.sensor.set_low());
    delay.delay_micros(1_200);
    with_inputs(|inputs| {
        inputs.sensor.set_high();
        inputs.sensor_bits.restart();
        inputs.sensor.clear_interrupt();
        inputs.sensor.listen(Event::FallingEdge);
    });
    delay.delay_millis(8);
    let (bits, count) = with_inputs(|inputs| {
        inputs.sensor.unlisten();
        (inputs.sensor_bits.bits, inputs.sensor_bits.count)
    });
    // One edge starts the answer, one ends its greeting, and one ends each of 40 bits.
    if count != 42 {
        return None;
    }
    let [_, _, _, a, b, c, d, sum] = bits.to_be_bytes();
    if a.wrapping_add(b).wrapping_add(c).wrapping_add(d) != sum {
        return None;
    }
    let size = i16::from_be_bytes([c & 0x7f, d]);
    let temperature = if c & 0x80 == 0 { size } else { -size };
    Some((temperature, u16::from_be_bytes([a, b])))
}
