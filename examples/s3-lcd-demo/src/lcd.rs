//! Waveshare 3.5inch RPi LCD (F) on a XIAO ESP32S3.
//! Pins follow the XIAO adapter: BL=D0, CS=D1, RST=D2, DC=D3, SCLK=D8, MOSI=D10. Touch has
//! SDA=D4, SCL=D5, INT=D7, and the panel's RST.
use crate::touch::{self, Gt911};
use embedded_hal::spi::{ErrorType, SpiBus, SpiDevice};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::{
    Blocking,
    delay::Delay,
    gpio::{Flex, Input, InputConfig, Level, Output, OutputConfig, Pull},
    peripherals::{GPIO7, GPIO9, LEDC, Peripherals, SPI2, TIMG0},
    spi::{
        Mode,
        master::{Address, Command, Config, DataMode, Spi},
    },
    time::Rate,
};
use mipidsi::{
    Builder, NoResetPin,
    interface::SpiInterface,
    models::ST7796,
    options::{ColorInversion, ColorOrder, Orientation},
};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 480;

type Device = ExclusiveDevice<WriteOnly, Output<'static>, Delay>;
pub type Display<'a> =
    mipidsi::Display<SpiInterface<'a, Device, Output<'static>>, ST7796, NoResetPin>;

/// SPI without a read phase, since the panel has no MISO wire. `Spi::write` is
/// full-duplex, and the emulator pauses for an answer to every read.
pub struct WriteOnly(Spi<'static, Blocking>);
impl WriteOnly {
    pub fn new(spi: SPI2<'static>, sclk: GPIO7<'static>, mosi: GPIO9<'static>) -> Self {
        let config = Config::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(Mode::_0);
        Self(
            Spi::new(spi, config)
                .unwrap()
                .with_sck(sclk)
                .with_mosi(mosi),
        )
    }
}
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
    pub timers: TIMG0<'static>,
    /// Push button on D9 to ground: low while pressed.
    pub button: Input<'static>,
    /// None if no controller answers; the display works without it.
    pub touch: Option<Gt911>,
    /// Has to stay high.
    pub reset: Output<'static>,
}

/// A panel to start with `init`, after adding its reset pin if that is wired.
pub fn panel<'a, Device: SpiDevice>(
    device: Device,
    dc: Output<'static>,
    buffer: &'a mut [u8],
) -> Builder<SpiInterface<'a, Device, Output<'static>>, ST7796, NoResetPin> {
    // The panel is IPS with BGR subpixels, and its source lines run right to left.
    Builder::new(ST7796, SpiInterface::new(device, dc, buffer))
        .color_order(ColorOrder::Bgr)
        .invert_colors(ColorInversion::Inverted)
        .orientation(Orientation::new().flip_horizontal())
}

/// Start the board's one panel.
pub fn init(p: Peripherals, buffer: &mut [u8]) -> Board<'_> {
    let mut delay = Delay::new();
    let output = OutputConfig::default();
    let backlight = Output::new(p.GPIO1, Level::Low, output);
    let cs = Output::new(p.GPIO2, Level::High, output);
    let mut reset = Output::new(p.GPIO3, Level::High, output);
    let dc = Output::new(p.GPIO4, Level::Low, output);
    let mut interrupt = Flex::new(p.GPIO44);
    touch::reset(&mut reset, &mut interrupt);
    let spi = WriteOnly::new(p.SPI2, p.GPIO7, p.GPIO9);
    let device = ExclusiveDevice::new(spi, cs, delay).unwrap();
    let display = panel(device, dc, buffer).init(&mut delay).unwrap();
    Board {
        display,
        backlight,
        ledc: p.LEDC,
        timers: p.TIMG0,
        button: Input::new(p.GPIO8, InputConfig::default().with_pull(Pull::Up)),
        touch: Gt911::find(p.I2C0, p.GPIO5, p.GPIO6, interrupt, p.IO_MUX),
        reset,
    }
}
