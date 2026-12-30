//! GT911 touch controller of the LCD. It pulls INT low for each new measurement, so the bus
//! is quiet until a finger is on the glass.
use core::cell::RefCell;
use critical_section::Mutex;
use esp_hal::{
    Blocking,
    delay::Delay,
    gpio::{Event, Flex, InputConfig, Io, Output, Pull},
    handler,
    i2c::master::{Config, Error, I2c, SoftwareTimeout},
    peripherals::{GPIO5, GPIO6, I2C0, IO_MUX},
    ram,
    time::{Duration, Rate},
};

/// It takes this address because INT is low when its reset ends.
const ADDRESS: u8 = 0x5d;
const PRODUCT_ID: u16 = 0x8140;
const STATUS: u16 = 0x814e;
/// Track ID, then little-endian x and y.
const FIRST_POINT: u16 = 0x814f;
const READY: u8 = 0x80;
/// Longest time one transfer may take, so a stuck bus cannot stop the app.
const LIMIT: Duration = Duration::from_millis(20);

static INTERRUPT: Mutex<RefCell<Option<Flex<'static>>>> = Mutex::new(RefCell::new(None));

/// What changed on the glass. The places are the panel's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Down { x: u16, y: u16 },
    Up,
}

/// Resets the panel and the controller, which share the reset pin.
pub fn reset(reset: &mut Output<'static>, interrupt: &mut Flex<'static>) {
    let delay = Delay::new();
    interrupt.set_low();
    interrupt.set_output_enable(true);
    reset.set_low();
    delay.delay_millis(10);
    reset.set_high();
    delay.delay_millis(10);
    // From here on the controller drives INT.
    interrupt.set_output_enable(false);
    interrupt.apply_input_config(&InputConfig::default().with_pull(Pull::Up));
    interrupt.set_input_enable(true);
    delay.delay_millis(60);
}

pub struct Gt911(I2c<'static, Blocking>);
impl Gt911 {
    /// The controller, after its reset. None if nothing answers as it should.
    pub fn find(
        i2c: I2C0<'static>,
        sda: GPIO5<'static>,
        scl: GPIO6<'static>,
        mut interrupt: Flex<'static>,
        io: IO_MUX<'static>,
    ) -> Option<Self> {
        let config = Config::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(LIMIT));
        let i2c = I2c::new(i2c, config).unwrap().with_sda(sda).with_scl(scl);
        let mut touch = Self(i2c);
        let mut id = [0; 4];
        touch.read(PRODUCT_ID, &mut id).ok()?;
        if id != *b"911\0" {
            return None;
        }
        Io::new(io).set_interrupt_handler(on_measurement);
        critical_section::with(|cs| {
            interrupt.listen(Event::FallingEdge);
            INTERRUPT.borrow_ref_mut(cs).replace(interrupt);
        });
        // A finger may have been there before anyone listened.
        touch.clear().ok()?;
        Some(touch)
    }

    /// The latest measurement, if there is a new one.
    pub fn poll(&mut self) -> Result<Option<Touch>, Error> {
        let measured = critical_section::with(|cs| {
            let interrupt = INTERRUPT.borrow_ref(cs);
            interrupt.as_ref().is_some_and(Flex::is_interrupt_set)
        });
        if !measured {
            return Ok(None);
        }
        let mut status = [0];
        self.read(STATUS, &mut status)?;
        let touch = if status[0] & READY == 0 {
            None
        } else if status[0] & 0x0f == 0 {
            Some(Touch::Up)
        } else {
            let mut point = [0; 5];
            self.read(FIRST_POINT, &mut point)?;
            let [_, x0, x1, y0, y1] = point;
            Some(Touch::Down {
                x: u16::from_le_bytes([x0, x1]),
                y: u16::from_le_bytes([y0, y1]),
            })
        };
        // Listen again before the controller may go on, so no measurement is missed.
        critical_section::with(|cs| {
            if let Some(interrupt) = INTERRUPT.borrow_ref_mut(cs).as_mut() {
                interrupt.clear_interrupt();
                interrupt.listen(Event::FallingEdge);
            }
        });
        self.clear()?;
        Ok(touch)
    }
    /// The controller measures again only after this.
    fn clear(&mut self) -> Result<(), Error> {
        let [high, low] = STATUS.to_be_bytes();
        self.0.write(ADDRESS, &[high, low, 0])
    }
    fn read(&mut self, register: u16, bytes: &mut [u8]) -> Result<(), Error> {
        self.0.write_read(ADDRESS, &register.to_be_bytes(), bytes)
    }
}

/// Wakes the CPU. The interrupt stays set, which tells `poll`, but does not come again.
#[handler]
#[ram]
fn on_measurement() {
    critical_section::with(|cs| {
        if let Some(interrupt) = INTERRUPT.borrow_ref_mut(cs).as_mut() {
            interrupt.unlisten();
        }
    });
}
