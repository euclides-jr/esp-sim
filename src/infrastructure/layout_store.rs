use crate::domain::board::Board;
use crate::{
    application::{LayoutStore, Project, Settings},
    domain::{Component, Connection, Layout, PartKind, PinRef, Rotation, reading::Reading},
};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};
pub struct JsonLayoutStore(pub PathBuf);
#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    firmware: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    board: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    led: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    button: Option<(f32, f32)>,
    #[serde(default)]
    components: Vec<PartDocument>,
    #[serde(default)]
    connections: Vec<WireDocument>,
}
#[derive(Serialize, Deserialize)]
struct PartDocument {
    id: String,
    kind: String,
    position: (f32, f32),
    /// Clockwise, in degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rotation: Option<u16>,
    /// How far a knob is turned, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turned: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reading: Option<ReadingDocument>,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
struct ReadingDocument {
    temperature: f32,
    humidity: f32,
}
#[derive(Serialize, Deserialize)]
struct PinDocument {
    component: String,
    pin: String,
}
#[derive(Serialize, Deserialize)]
struct WireDocument {
    from: PinDocument,
    to: PinDocument,
}
impl From<&PinRef> for PinDocument {
    fn from(p: &PinRef) -> Self {
        Self {
            component: p.component.clone(),
            pin: p.pin.clone(),
        }
    }
}
impl From<PinDocument> for PinRef {
    fn from(p: PinDocument) -> Self {
        Self {
            component: p.component,
            pin: p.pin,
        }
    }
}
fn kind_name(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Board(board) => match board {
            Board::XiaoEsp32C6 => "esp32c6",
            Board::XiaoEsp32S3 => "xiao-esp32s3",
            Board::Esp32P4FunctionEv => "esp32-p4-function-ev-board",
            Board::WaveshareP4Wifi6 => "waveshare-esp32-p4-wifi6-dev-kit",
            Board::Esp32S31FunctionCore => "esp32-s31-function-coreboard-1",
            Board::Dfr1154 => "dfr1154",
        },
        PartKind::Led => "led",
        PartKind::Button => "button",
        PartKind::Resistor => "resistor",
        PartKind::Oled => "ssd1306",
        PartKind::Sht31 => "sht31",
        PartKind::WaveshareLcd35F => "waveshare-3.5-rpi-lcd-f",
        PartKind::Waveshare5Dsi => "waveshare-5-dsi-touch-a",
        PartKind::Knob => "knob",
        PartKind::Ads1115 => "ads1115",
        PartKind::Tca9548a => "tca9548a",
        PartKind::Servo => "sg90",
        PartKind::Encoder => "ky040",
        PartKind::Dht22 => "dht22",
        PartKind::Strip => "ws2812",
        PartKind::IrReceiver => "vs1838b",
        PartKind::Max98357a => "max98357a",
        PartKind::Es8311 => "es8311",
    }
}
fn parse_kind(name: &str) -> io::Result<PartKind> {
    match name {
        "esp32c6" => Ok(PartKind::Board(Board::XiaoEsp32C6)),
        "xiao-esp32s3" => Ok(PartKind::Board(Board::XiaoEsp32S3)),
        "esp32-p4-function-ev-board" => Ok(PartKind::Board(Board::Esp32P4FunctionEv)),
        "waveshare-esp32-p4-wifi6-dev-kit" => Ok(PartKind::Board(Board::WaveshareP4Wifi6)),
        "esp32-s31-function-coreboard-1" => Ok(PartKind::Board(Board::Esp32S31FunctionCore)),
        "dfr1154" => Ok(PartKind::Board(Board::Dfr1154)),
        "led" => Ok(PartKind::Led),
        "button" => Ok(PartKind::Button),
        "resistor" => Ok(PartKind::Resistor),
        "ssd1306" => Ok(PartKind::Oled),
        "sht31" => Ok(PartKind::Sht31),
        "waveshare-3.5-rpi-lcd-f" => Ok(PartKind::WaveshareLcd35F),
        "waveshare-5-dsi-touch-a" => Ok(PartKind::Waveshare5Dsi),
        "knob" => Ok(PartKind::Knob),
        "ads1115" => Ok(PartKind::Ads1115),
        "tca9548a" => Ok(PartKind::Tca9548a),
        "sg90" => Ok(PartKind::Servo),
        "ky040" => Ok(PartKind::Encoder),
        "max98357a" => Ok(PartKind::Max98357a),
        "es8311" => Ok(PartKind::Es8311),
        "dht22" => Ok(PartKind::Dht22),
        "ws2812" => Ok(PartKind::Strip),
        "vs1838b" => Ok(PartKind::IrReceiver),
        _ => Err(io::Error::other(format!("Unknown component kind {name}"))),
    }
}
fn parse_rotation(degrees: Option<u16>) -> io::Result<Rotation> {
    let degrees = degrees.unwrap_or_default();
    Rotation::from_degrees(degrees)
        .ok_or_else(|| io::Error::other(format!("Cannot rotate a part by {degrees} degrees")))
}
impl LayoutStore for JsonLayoutStore {
    fn save(&self, project: &Project) -> io::Result<()> {
        project.layout.validate().map_err(io::Error::other)?;
        let doc =
            Document {
                version: 2,
                firmware: project.firmware.clone(),
                board: None,
                led: None,
                button: None,
                components: project
                    .layout
                    .components
                    .iter()
                    .map(|p| PartDocument {
                        id: p.id.clone(),
                        kind: kind_name(p.kind).into(),
                        position: p.position,
                        rotation: Some(p.rotation.degrees()).filter(|degrees| *degrees != 0),
                        turned: project.settings.knobs.get(&p.id).copied(),
                        reading: project.settings.sensors.get(&p.id).map(|reading| {
                            ReadingDocument {
                                temperature: reading.temperature,
                                humidity: reading.humidity,
                            }
                        }),
                    })
                    .collect(),
                connections: project
                    .layout
                    .connections
                    .iter()
                    .map(|w| WireDocument {
                        from: (&w.from).into(),
                        to: (&w.to).into(),
                    })
                    .collect(),
            };
        std::fs::write(
            &self.0,
            serde_json::to_vec_pretty(&doc).map_err(io::Error::other)?,
        )
    }
    fn load(&self) -> io::Result<Project> {
        let doc: Document =
            serde_json::from_slice(&std::fs::read(&self.0)?).map_err(io::Error::other)?;
        let mut settings = Settings::default();
        for part in &doc.components {
            if let Some(turned) = part.turned {
                settings.knobs.insert(part.id.clone(), turned.min(100));
            }
            if let Some(reading) = part.reading {
                let reading = Reading {
                    temperature: reading.temperature,
                    humidity: reading.humidity,
                };
                let reading = reading.clamped(parse_kind(&part.kind)?);
                settings.sensors.insert(part.id.clone(), reading);
            }
        }
        let layout = match doc.version {
            1 => {
                let mut layout = Layout::default();
                *layout.position_mut("board") = doc
                    .board
                    .ok_or_else(|| io::Error::other("Missing board position"))?;
                *layout.position_mut("led") = doc
                    .led
                    .ok_or_else(|| io::Error::other("Missing LED position"))?;
                if let Some(p) = doc.button {
                    *layout.position_mut("button") = p;
                }
                layout
            }
            2 => Layout {
                components: doc
                    .components
                    .into_iter()
                    .map(|p| {
                        Ok(Component {
                            id: p.id,
                            kind: parse_kind(&p.kind)?,
                            position: p.position,
                            rotation: parse_rotation(p.rotation)?,
                        })
                    })
                    .collect::<io::Result<_>>()?,
                connections: doc
                    .connections
                    .into_iter()
                    .map(|w| Connection {
                        from: w.from.into(),
                        to: w.to.into(),
                    })
                    .collect(),
            },
            _ => return Err(io::Error::other("Unsupported circuit version")),
        };
        layout.validate().map_err(io::Error::other)?;
        let firmware = doc.firmware.map(|p| {
            if p.is_absolute() {
                p
            } else {
                self.0.parent().unwrap_or(std::path::Path::new(".")).join(p)
            }
        });
        Ok(Project {
            layout,
            settings,
            firmware,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of its own for each test, removed afterwards.
    struct Circuit(JsonLayoutStore);
    impl Circuit {
        fn new(test: &str) -> Self {
            let name = format!("esp-sim-{test}-{}.json", std::process::id());
            Self(JsonLayoutStore(std::env::temp_dir().join(name)))
        }
    }
    impl Drop for Circuit {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0.0);
        }
    }

    #[test]
    fn settings_are_saved_with_their_parts() {
        let circuit = Circuit::new("settings");
        let mut layout = Layout::default();
        for (id, kind) in [("knob", PartKind::Knob), ("air", PartKind::Sht31)] {
            layout.components.push(Component {
                id: id.into(),
                kind,
                position: (0., 0.),
                rotation: Default::default(),
            });
        }
        let reading = Reading {
            temperature: -10.,
            humidity: 60.,
        };
        let mut project = Project {
            layout,
            settings: Settings {
                knobs: [("knob".into(), 25), ("removed".into(), 75)].into(),
                sensors: [("air".into(), reading)].into(),
            },
            firmware: None,
        };
        circuit.0.save(&project).unwrap();
        project.settings.knobs.remove("removed");
        assert_eq!(circuit.0.load().unwrap().settings, project.settings);
    }
    #[test]
    fn rotation_is_saved_only_when_turned() {
        let circuit = Circuit::new("rotation");
        let mut layout = Layout::default();
        for (index, rotation) in Rotation::ALL.into_iter().enumerate() {
            layout.components.push(Component {
                id: format!("lcd{index}"),
                kind: PartKind::WaveshareLcd35F,
                position: (0., 0.),
                rotation,
            });
        }
        let project = Project {
            layout,
            settings: Settings::default(),
            firmware: None,
        };
        circuit.0.save(&project).unwrap();
        let file = std::fs::read_to_string(&circuit.0.0).unwrap();
        assert_eq!(file.matches("rotation").count(), 3);
        assert!(circuit.0.load().unwrap().layout == project.layout);

        std::fs::write(&circuit.0.0, file.replace("270", "45")).unwrap();
        assert!(circuit.0.load().is_err());
    }
    #[test]
    fn settings_are_optional_and_kept_in_range() {
        let circuit = Circuit::new("ranges");
        let file = r#"{ "version": 2, "components": [
            { "id": "board", "kind": "esp32c6", "position": [0, 0] },
            { "id": "old", "kind": "knob", "position": [0, 0] },
            { "id": "knob", "kind": "knob", "position": [0, 0], "turned": 200 },
            { "id": "air", "kind": "sht31", "position": [0, 0],
              "reading": { "temperature": 500, "humidity": -1 } } ] }"#;
        std::fs::write(&circuit.0.0, file).unwrap();
        let settings = circuit.0.load().unwrap().settings;
        assert_eq!(settings.knobs, [("knob".into(), 100)].into());
        let limit = Reading {
            temperature: 130.,
            humidity: 0.,
        };
        assert_eq!(settings.sensors, [("air".into(), limit)].into());
    }
}
