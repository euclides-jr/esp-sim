use crate::{
    application::{LayoutStore, Project},
    domain::{Component, Connection, Layout, PartKind, PinRef},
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
        PartKind::Board => "esp32c6",
        PartKind::Led => "led",
        PartKind::Button => "button",
        PartKind::Resistor => "resistor",
        PartKind::Oled => "ssd1306",
        PartKind::Sht31 => "sht31",
        PartKind::WaveshareLcd35F => "waveshare-3.5-rpi-lcd-f",
        PartKind::Knob => "knob",
        PartKind::Ads1115 => "ads1115",
        PartKind::Tca9548a => "tca9548a",
    }
}
fn parse_kind(name: &str) -> io::Result<PartKind> {
    match name {
        "esp32c6" => Ok(PartKind::Board),
        "led" => Ok(PartKind::Led),
        "button" => Ok(PartKind::Button),
        "resistor" => Ok(PartKind::Resistor),
        "ssd1306" => Ok(PartKind::Oled),
        "sht31" => Ok(PartKind::Sht31),
        "waveshare-3.5-rpi-lcd-f" => Ok(PartKind::WaveshareLcd35F),
        "knob" => Ok(PartKind::Knob),
        "ads1115" => Ok(PartKind::Ads1115),
        "tca9548a" => Ok(PartKind::Tca9548a),
        _ => Err(io::Error::other(format!("Unknown component kind {name}"))),
    }
}
impl LayoutStore for JsonLayoutStore {
    fn save(&self, project: &Project) -> io::Result<()> {
        project.layout.validate().map_err(io::Error::other)?;
        let doc = Document {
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
        Ok(Project { layout, firmware })
    }
}
