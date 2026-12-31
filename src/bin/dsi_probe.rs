//! End-to-end check of the MIPI DSI panel: the firmware of the P4 dev kit must light it and
//! draw its screen, change it at a touch, and draw it again after a chip reset. Build the
//! firmware first with `simulator/build.sh` in that project, which is expected beside this one.
//! Pass a circuit to use another, and a path to also save the last picture as a PPM image.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::{dsi_panel, module::Action};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The clock's tab, on the upright panel.
const TAB: (u16, u16) = (518, 1217);
/// Where the bar with the tabs starts. It is drawn last, and only a change of tab changes it.
const TAB_BAR: usize = 1160;
const LIMIT: Duration = Duration::from_secs(20);

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let circuit = args.next().map(Into::into).unwrap_or_else(|| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../p4-dev-kit/simulator/circuit.json")
    });
    let project = infrastructure::layout_store::JsonLayoutStore(circuit).load()?;
    let wiring = project.layout.wiring()?;
    let panel = wiring
        .dsi
        .as_ref()
        .ok_or("no DSI panel is wired")?
        .id
        .clone();
    let firmware = project.firmware.ok_or("the circuit names no firmware")?;
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let events = backend.start(&firmware, wiring)?;

    let start = Instant::now();
    let first = wait(&events, "a picture", is_drawn)?;
    println!("Drawn after {:.1?}", start.elapsed());
    // The firmware looks for its touch controller only after that.
    std::thread::sleep(Duration::from_secs(2));
    backend.operate(&panel, Action::Touch(TAB.0, TAB.1))?;
    backend.operate(&panel, Action::Lift)?;
    let touched = Instant::now();
    let changed = |frame: &[u8]| is_drawn(frame) && differing(frame, &first) > 5_000;
    let last = wait(&events, "another screen after a touch", changed)?;
    println!("Changed {:.1?} after the touch", touched.elapsed());

    if !backend.reset() {
        return Err("the chip was not reset".into());
    }
    wait(&events, "a dark panel after a reset", |frame| {
        frame.iter().all(|value| *value == 0)
    })?;
    // The clock is no longer shown, so this is the first screen again.
    wait(&events, "the first screen after a reset", |frame| {
        is_drawn(frame) && differing(frame, &first) < 1_000
    })?;
    if let Some(path) = args.next() {
        let mut ppm = format!("P6 {} {} 255\n", dsi_panel::WIDTH, dsi_panel::HEIGHT).into_bytes();
        ppm.extend_from_slice(&last);
        std::fs::write(path, ppm)?;
    }
    println!("DSI panel verified: drawn, touched, and drawn again after a chip reset");
    Ok(())
}
fn tab_bar(frame: &[u8]) -> &[u8] {
    &frame[TAB_BAR * dsi_panel::WIDTH * 3..]
}
/// Whether the picture is there down to the last line, not only its beginning.
fn is_drawn(frame: &[u8]) -> bool {
    tab_bar(frame).chunks_exact(3).all(|pixel| pixel != [0; 3])
}
fn differing(frame: &[u8], other: &[u8]) -> usize {
    let pixels = tab_bar(frame)
        .chunks_exact(3)
        .zip(tab_bar(other).chunks_exact(3));
    pixels.filter(|(a, b)| a != b).count()
}
/// The first picture that is as wanted.
fn wait(
    events: &async_channel::Receiver<SimulationEvent>,
    what: &str,
    wanted: impl Fn(&[u8]) -> bool,
) -> Result<Vec<u8>> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        while let Ok(event) = events.try_recv() {
            if let Some(reason) = event.ended {
                return Err(reason.into());
            }
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if let Some((_, frame)) = event.display
                && wanted(&frame)
            {
                return Ok(frame);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(format!("DSI check failed: never saw {what}").into())
}
