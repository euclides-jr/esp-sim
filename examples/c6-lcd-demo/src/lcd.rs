//! Waveshare 3.5inch RPi LCD (F) on a XIAO ESP32C6.
//! Pins follow the XIAO adapter: BL=D0, CS=D1, RST=D2, DC=D3, SCLK=D8, MOSI=D10.
use embedded_hal::spi::{ErrorType, SpiBus};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::{
    Blocking,
    delay::Delay,
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    peripherals::{LEDC, Peripherals},
    spi::{
        Mode,
        master::{Address, Command, Config, DataMode, Spi},
    },
    time::Rate,
};
use mipidsi::{
    Builder,
    interface::SpiInterface,
    models::ST7796,
    options::{ColorInversion, ColorOrder, Orientation},
};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 480;

type Device = ExclusiveDevice<WriteOnly, Output<'static>, Delay>;
pub type Display<'a> =
    mipidsi::Display<SpiInterface<'a, Device, Output<'static>>, ST7796, Output<'static>>;

/// SPI without a read phase, since the panel has no MISO wire. `Spi::write` is
/// full-duplex, and the emulator pauses for an answer to every read.
pub struct WriteOnly(Spi<'static, Blocking>);
impl ErrorType for WriteOnly {
    type Error = esp_hal::spi::Error;
}
impl SpiBus for WriteOnly {
    fn write(&mut self, words: &[u8]) -> Result<(), Self::Error> {
        if words.is_empty() {
            return Ok(());
        }
        self.0.half_duplex_write(
            DataMode::SingleTwoDataLines,
            Command::None,
            Address::None,
            0,
            words,
        )
    }
    fn read(&mut self, _: &mut [u8]) -> Result<(), Self::Error> {
        Err(esp_hal::spi::Error::Unsupported)
    }
    fn transfer(&mut self, _: &mut [u8], _: &[u8]) -> Result<(), Self::Error> {
        Err(esp_hal::spi::Error::Unsupported)
    }
    fn transfer_in_place(&mut self, _: &mut [u8]) -> Result<(), Self::Error> {
        Err(esp_hal::spi::Error::Unsupported)
    }
    fn flush(&mut self) -> Result<(), Self::Error> {
        SpiBus::flush(&mut self.0)
    }
}

/// The board's parts, ready to use.
pub struct Board<'a> {
    pub display: Display<'a>,
    /// Still off, so draw before raising it.
    pub backlight: Output<'static>,
    /// PWM, for dimming the backlight.
    pub ledc: LEDC<'static>,
    /// Push button on D9 to ground: low while pressed.
    pub button: Input<'static>,
}

/// Start the panel.
pub fn init(p: Peripherals, buffer: &mut [u8]) -> Board<'_> {
    let mut delay = Delay::new();
    let output = OutputConfig::default();
    let backlight = Output::new(p.GPIO0, Level::Low, output);
    let cs = Output::new(p.GPIO1, Level::High, output);
    let reset = Output::new(p.GPIO2, Level::High, output);
    let dc = Output::new(p.GPIO21, Level::Low, output);
    let spi = Spi::new(
        p.SPI2,
        Config::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(p.GPIO19)
    .with_mosi(p.GPIO18);
    let device = ExclusiveDevice::new(WriteOnly(spi), cs, delay).unwrap();
    // The panel is IPS with BGR subpixels, and its source lines run right to left.
    let display = Builder::new(ST7796, SpiInterface::new(device, dc, buffer))
        .reset_pin(reset)
        .color_order(ColorOrder::Bgr)
        .invert_colors(ColorInversion::Inverted)
        .orientation(Orientation::new().flip_horizontal())
        .init(&mut delay)
        .unwrap();
    Board {
        display,
        backlight,
        ledc: p.LEDC,
        button: Input::new(p.GPIO20, InputConfig::default().with_pull(Pull::Up)),
    }
}
