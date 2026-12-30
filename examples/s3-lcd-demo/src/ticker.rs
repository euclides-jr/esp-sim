//! Lets the CPU sleep between two looks at the button, instead of spinning: that saves power
//! on hardware, and is what keeps the emulator at real time.
use core::cell::RefCell;
use critical_section::Mutex;
use esp_hal::{
    Blocking, handler,
    peripherals::TIMG0,
    ram,
    time::Duration,
    timer::{PeriodicTimer, timg::TimerGroup},
};

static TIMER: Mutex<RefCell<Option<PeriodicTimer<'static, Blocking>>>> =
    Mutex::new(RefCell::new(None));

pub struct Ticker(());
impl Ticker {
    pub fn new(group: TIMG0<'static>, period: Duration) -> Self {
        let mut timer = PeriodicTimer::new(TimerGroup::new(group).timer0);
        timer.set_interrupt_handler(on_tick);
        timer.start(period).unwrap();
        timer.listen();
        critical_section::with(|cs| TIMER.borrow_ref_mut(cs).replace(timer));
        Self(())
    }
    /// Sleeps until the next tick, or another interrupt.
    pub fn wait(&self) {
        // SAFETY: lets every interrupt through and stops until one arrives.
        unsafe { core::arch::asm!("waiti 0") };
    }
}
#[handler]
#[ram]
fn on_tick() {
    critical_section::with(|cs| {
        if let Some(timer) = TIMER.borrow_ref_mut(cs).as_mut() {
            timer.clear_interrupt();
        }
    });
}
