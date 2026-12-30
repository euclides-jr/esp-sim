//! End-to-end sound check: S3 firmware must play a chord through a MAX98357A, and play back
//! what the microphone of an ES8311 hears, through the real esp-emu adapter.
#![allow(dead_code)]
#[path = "../application.rs"]
mod application;
#[path = "../domain.rs"]
mod domain;
#[path = "../infrastructure/mod.rs"]
mod infrastructure;
use application::{LayoutStore, SimulationEvent, Simulator};
use domain::module::{Action, Shown, Sound};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/s3-audio-demo");
    let project =
        infrastructure::layout_store::JsonLayoutStore(example.join("circuit.json")).load()?;
    let mut backend = infrastructure::emulator::EspEmulator::new(
        infrastructure::resources::Resources::discover()
            .assets
            .join("parts"),
    );
    let events = backend.start(
        &example.join("target/s3-audio-demo.bin"),
        project.layout.wiring()?,
    )?;
    let says = |line: &'static str| move |event: &SimulationEvent| event.serial.contains(line);
    let note = |wanted: u32| {
        move |event: &SimulationEvent| {
            matches!(&event.shown, Some((id, Shown::Amplifier { sound: Sound::Playing(level), hertz }))
                if id == "amplifier" && hertz.abs_diff(wanted) <= 1 && (-13..=-11).contains(level))
        }
    };
    // The firmware plays back the microphone at the volume it has set.
    let echo = |wanted: u32, audible: bool| {
        move |event: &SimulationEvent| {
            matches!(&event.shown, Some((id, Shown::Codec { sound, tone }))
                if id == "codec"
                    && *tone == wanted
                    && matches!(sound, Sound::Playing(-40..=-5)) == audible)
        }
    };
    expect(&events, "the codec set up", says("CODEC:ready"))?;
    for wanted in [262, 330, 392, 523] {
        expect(&events, "a note of the chord", note(wanted))?;
    }
    for (hertz, line) in [(440, "MICROPHONE:440 Hz"), (1000, "MICROPHONE:1000 Hz")] {
        backend.operate("codec", Action::Tone(hertz))?;
        expect(&events, "the tone played back", echo(hertz.into(), true))?;
        expect(&events, "the tone heard", says(line))?;
    }
    backend.operate("codec", Action::Tone(0))?;
    expect(&events, "silence played back", echo(0, false))?;
    expect(&events, "silence heard", says("MICROPHONE:0 Hz"))?;
    if !backend.reset() {
        return Err("the chip was not reset".into());
    }
    expect(&events, "the codec set up again", says("CODEC:ready"))?;
    expect(&events, "the chord from its start", note(262))?;
    println!("Sound verified: a chord, two tones heard and played back, and a chip reset");
    Ok(())
}
fn expect(
    events: &async_channel::Receiver<SimulationEvent>,
    what: &str,
    seen: impl Fn(&SimulationEvent) -> bool,
) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        while let Ok(event) = events.try_recv() {
            if let Some(reason) = event.ended {
                return Err(reason.into());
            }
            if !event.serial.is_empty() {
                println!("{}", event.serial);
            }
            if let Some(shown) = &event.shown {
                println!("{shown:?}");
            }
            if seen(&event) {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(format!("Sound check failed: never saw {what}").into())
}
