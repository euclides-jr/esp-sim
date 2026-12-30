//! A Slint stopwatch on the Waveshare 3.5inch RPi LCD (F), worked by touch or a push
//! button: press to start or stop, hold for a second to reset.
#![no_std]
#![no_main]
#![deny(clippy::mem_forget)]
extern crate alloc;

use alloc::{boxed::Box, rc::Rc};
use core::{ops::Range, time::Duration};
use embedded_graphics::pixelcolor::{Rgb565, raw::RawU16};
use esp_hal::{
    clock::CpuClock,
    main,
    time::{Duration as Elapsed, Instant},
};
use esp_println::println;
use s3_lcd_demo::{
    lcd::{self, Display},
    stopwatch::Stopwatch,
    ticker::Ticker,
    touch::{Gt911, Touch},
};
use slint::platform::{
    Platform, PointerEventButton, WindowAdapter, WindowEvent,
    software_renderer::{
        LineBufferProvider, MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel,
    },
};

slint::include_modules!();

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    loop {}
}

esp_bootloader_esp_idf::esp_app_desc!();

struct SlintPlatform(Rc<MinimalSoftwareWindow>);
impl Platform for SlintPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        Duration::from_micros(Instant::now().duration_since_epoch().as_micros())
    }
}

/// Renders one line at a time, so no full framebuffer is needed.
struct Lines<'a, 'b> {
    display: &'a mut Display<'b>,
    line: &'a mut [Rgb565Pixel; lcd::WIDTH as usize],
}
impl LineBufferProvider for Lines<'_, '_> {
    type TargetPixel = Rgb565Pixel;
    fn process_line(
        &mut self,
        line: usize,
        range: Range<usize>,
        render: impl FnOnce(&mut [Rgb565Pixel]),
    ) {
        let pixels = &mut self.line[range.clone()];
        render(pixels);
        let (y, start, end) = (line as u16, range.start as u16, range.end as u16 - 1);
        let colors = pixels.iter().map(|p| Rgb565::from(RawU16::new(p.0)));
        self.display.set_pixels(start, y, end, y, colors).unwrap();
    }
}

#[allow(clippy::large_stack_frames, reason = "main owns the pixel buffers")]
#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size: 160 * 1024);
    let mut buffer = [0u8; 512];
    let lcd::Board {
        mut display,
        mut backlight,
        button,
        timers,
        mut touch,
        reset: _reset,
        ..
    } = lcd::init(p, &mut buffer);

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(SlintPlatform(window.clone()))).unwrap();
    let app = App::new().unwrap();
    window.set_size(slint::PhysicalSize::new(lcd::WIDTH, lcd::HEIGHT));
    app.show().unwrap();

    let mut line = [Rgb565Pixel(0); lcd::WIDTH as usize];
    if touch.is_none() {
        println!("TOUCH:none");
    }
    let mut finger = None;
    let mut stopwatch = Stopwatch::default();
    let mut lit = false;
    let ticker = Ticker::new(timers, Elapsed::from_millis(5));
    loop {
        let now = Instant::now().duration_since_epoch();
        if let Some(touch) = &mut touch {
            follow(touch, &mut finger, &window);
        }
        if stopwatch.update(app.get_touched() || button.is_low(), now) {
            println!(
                "BUTTON:{} running={} ms={}",
                if stopwatch.pressed() {
                    "pressed"
                } else {
                    "released"
                },
                stopwatch.running(),
                stopwatch.elapsed(now).as_millis()
            );
        }
        show(&app, &stopwatch, now);
        slint::platform::update_timers_and_animations();
        let drawn = window.draw_if_needed(|renderer| {
            renderer.render_by_line(Lines {
                display: &mut display,
                line: &mut line,
            });
        });
        if drawn && !lit {
            lit = true;
            backlight.set_high();
            println!("SLINT_READY");
        }
        if !drawn {
            ticker.wait();
        }
    }
}

/// Passes what the finger does on to Slint.
fn follow(
    touch: &mut Gt911,
    finger: &mut Option<slint::LogicalPosition>,
    window: &MinimalSoftwareWindow,
) {
    let button = PointerEventButton::Left;
    match touch.poll() {
        Ok(None) => {}
        Ok(Some(Touch::Down { x, y })) => {
            let position = slint::LogicalPosition::new(x.into(), y.into());
            let old = finger.replace(position);
            if old != Some(position) {
                println!("TOUCH:{x},{y}");
                window.dispatch_event(match old {
                    None => WindowEvent::PointerPressed { position, button },
                    Some(_) => WindowEvent::PointerMoved { position },
                });
            }
        }
        Ok(Some(Touch::Up)) => {
            if let Some(position) = finger.take() {
                println!("TOUCH:up");
                window.dispatch_event(WindowEvent::PointerReleased { position, button });
                window.dispatch_event(WindowEvent::PointerExited);
            }
        }
        Err(error) => println!("TOUCH:{error:?}"),
    }
}

/// Slint redraws only what these values change.
fn show(app: &App, stopwatch: &Stopwatch, now: Elapsed) {
    app.set_tenths((stopwatch.elapsed(now).as_millis() / 100) as i32);
    app.set_running(stopwatch.running());
    app.set_pressed(stopwatch.pressed());
    app.set_presses(stopwatch.presses());
    app.set_free_heap_kb((esp_alloc::HEAP.free() / 1024) as i32);
}
