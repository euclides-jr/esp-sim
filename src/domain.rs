#[path = "domain/board.rs"]
pub mod board;
#[path = "domain/dsi_panel.rs"]
pub mod dsi_panel;
#[path = "domain/light.rs"]
pub mod light;
#[path = "domain/module.rs"]
pub mod module;
#[path = "domain/reading.rs"]
pub mod reading;
#[path = "domain/ssd1306.rs"]
pub mod ssd1306;
#[path = "domain/st77xx.rs"]
pub mod st77xx;
use board::Board;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Board(Board),
    Led,
    Button,
    Resistor,
    Oled,
    Sht31,
    WaveshareLcd35F,
    Waveshare5Dsi,
    Knob,
    Ads1115,
    Tca9548a,
    Servo,
    Encoder,
    Dht22,
    Strip,
    IrReceiver,
    Max98357a,
    Es8311,
}
impl PartKind {
    /// The signal pins of a part that needs nothing but power and these, and whether it
    /// works without one.
    fn signals(self) -> &'static [(&'static str, bool)] {
        match self {
            Self::Servo => &[("SIG", false)],
            Self::Encoder => &[("CLK", false), ("DT", false), ("SW", true)],
            Self::Dht22 => &[("DATA", false)],
            Self::Strip => &[("DIN", false)],
            Self::IrReceiver => &[("OUT", false)],
            Self::Max98357a => &[
                ("BCLK", false),
                ("LRC", false),
                ("DIN", false),
                ("SD", true),
            ],
            _ => &[],
        }
    }
    /// Displays are the parts that can be rotated.
    pub fn is_display(self) -> bool {
        self == Self::Oled || self.color_pixels().is_some()
    }
    /// The width and height of a color display, in pixels.
    pub fn color_pixels(self) -> Option<(usize, usize)> {
        let small = st77xx::WAVESHARE_35_LCD_F;
        match self {
            Self::WaveshareLcd35F => Some((small.width, small.height)),
            Self::Waveshare5Dsi => Some((dsi_panel::WIDTH, dsi_panel::HEIGHT)),
            _ => None,
        }
    }
    pub fn pins(self) -> &'static [&'static str] {
        match self {
            Self::Board(board) => board.pins(),
            Self::Led => &["A", "C"],
            Self::Button => &["A", "B"],
            Self::Resistor => &["1", "2"],
            Self::Oled => &["SCL", "SDA", "VCC", "GND", "ADDR"],
            Self::Sht31 => &["SCL", "SDA", "VCC", "GND"],
            Self::Knob => &["GND", "SIG", "VCC"],
            Self::Servo => &["GND", "VCC", "SIG"],
            Self::Encoder => &["CLK", "DT", "SW", "VCC", "GND"],
            Self::Dht22 => &["VCC", "DATA", "GND"],
            Self::Strip => &["DIN", "VCC", "GND"],
            Self::IrReceiver => &["OUT", "GND", "VCC"],
            Self::Max98357a => &["LRC", "BCLK", "DIN", "SD", "GND", "VCC"],
            Self::Es8311 => &[
                "VCC", "GND", "SCL", "SDA", "CE", "MCLK", "SCLK", "LRCK", "DSDIN", "ASDOUT", "PA",
            ],
            Self::Tca9548a => &[
                "VCC", "GND", "SCL", "SDA", "A0", "A1", "A2", "SD0", "SC0", "SD1", "SC1", "SD2",
                "SC2", "SD3", "SC3", "SD4", "SC4", "SD5", "SC5", "SD6", "SC6", "SD7", "SC7",
            ],
            Self::Ads1115 => &["VCC", "GND", "SCL", "SDA", "ADDR", "A0", "A1", "A2", "A3"],
            Self::Waveshare5Dsi => &["VCC", "GND", "SDA", "SCL", "DSI"],
            Self::WaveshareLcd35F => &[
                "VCC", "GND", "MOSI", "SCLK", "CS", "DC", "RST", "BL", "TP_SDA", "TP_SCL",
                "TP_INT", "TP_RST",
            ],
        }
    }
}
/// How far a part is turned clockwise on the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    Upright,
    Quarter,
    Half,
    ThreeQuarters,
}
impl Rotation {
    pub const ALL: [Self; 4] = [
        Self::Upright,
        Self::Quarter,
        Self::Half,
        Self::ThreeQuarters,
    ];
    pub fn degrees(self) -> u16 {
        self as u16 * 90
    }
    pub fn from_degrees(degrees: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.degrees() == degrees)
    }
    /// A quarter turn further clockwise.
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
    /// The turn that undoes this one.
    pub fn inverse(self) -> Self {
        Self::ALL[(Self::ALL.len() - self as usize) % Self::ALL.len()]
    }
    /// Whether width and height trade places.
    pub fn is_sideways(self) -> bool {
        matches!(self, Self::Quarter | Self::ThreeQuarters)
    }
}
#[derive(Clone, PartialEq)]
pub struct Component {
    pub id: String,
    pub kind: PartKind,
    pub position: (f32, f32),
    pub rotation: Rotation,
}
#[derive(Clone, PartialEq)]
pub struct PinRef {
    pub component: String,
    pub pin: String,
}
#[derive(Clone, PartialEq)]
pub struct Connection {
    pub from: PinRef,
    pub to: PinRef,
}
#[derive(Clone, PartialEq)]
pub struct Layout {
    pub components: Vec<Component>,
    pub connections: Vec<Connection>,
}
impl Default for Layout {
    fn default() -> Self {
        let components = [
            ("board", PartKind::Board(Board::default()), (80., 100.)),
            ("led", PartKind::Led, (540., 140.)),
            ("button", PartKind::Button, (540., 360.)),
        ]
        .into_iter()
        .map(|(id, kind, position)| Component {
            id: id.into(),
            kind,
            position,
            rotation: Default::default(),
        })
        .collect();
        let connections = [
            ("board", "GPIO2", "led", "A"),
            ("led", "C", "board", "GND"),
            ("board", "GPIO3", "button", "A"),
            ("button", "B", "board", "GND"),
        ]
        .into_iter()
        .map(|(a, b, c, d)| Connection {
            from: PinRef {
                component: a.into(),
                pin: b.into(),
            },
            to: PinRef {
                component: c.into(),
                pin: d.into(),
            },
        })
        .collect();
        Self {
            components,
            connections,
        }
    }
}
impl Layout {
    pub fn position_mut(&mut self, id: &str) -> &mut (f32, f32) {
        &mut self
            .components
            .iter_mut()
            .find(|p| p.id == id)
            .expect("validated demo component")
            .position
    }
    pub fn rotation(&self, id: &str) -> Rotation {
        let part = self.components.iter().find(|part| part.id == id);
        part.map(|part| part.rotation).unwrap_or_default()
    }
    pub fn board(&self) -> Board {
        let boards = self.components.iter().filter_map(|part| match part.kind {
            PartKind::Board(board) => Some(board),
            _ => None,
        });
        boards.last().unwrap_or_default()
    }
    /// Puts another board in place of this one, and wires to the pins that take the place
    /// of the old ones. Returns how many wires had to go because there is no such pin.
    pub fn change_board(&mut self, board: Board) -> usize {
        let old = self.board();
        for part in &mut self.components {
            if matches!(part.kind, PartKind::Board(_)) {
                part.kind = PartKind::Board(board);
            }
        }
        let before = self.connections.len();
        self.connections.retain_mut(|wire| {
            [&mut wire.from, &mut wire.to]
                .into_iter()
                .filter(|end| end.component == "board")
                .all(|end| {
                    let pin = old.counterpart(&end.pin, board);
                    end.pin = pin.unwrap_or_default().into();
                    pin.is_some()
                })
        });
        before - self.connections.len()
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for part in &self.components {
            if part.id.is_empty() || !ids.insert(&part.id) {
                return Err("Component IDs must be nonempty and unique".into());
            }
            if !part.position.0.is_finite() || !part.position.1.is_finite() {
                return Err(format!("Invalid position for {}", part.id));
            }
            if part.rotation != Rotation::Upright && !part.kind.is_display() {
                return Err(format!("{} cannot be rotated", part.id));
            }
        }
        if self
            .components
            .iter()
            .filter(|p| matches!(p.kind, PartKind::Board(_)))
            .count()
            != 1
            || !self
                .components
                .iter()
                .any(|p| p.id == "board" && matches!(p.kind, PartKind::Board(_)))
        {
            return Err("Exactly one board instance named board is required".into());
        }
        let mut wires = HashSet::new();
        for connection in &self.connections {
            let mut ends = Vec::new();
            for pin in [&connection.from, &connection.to] {
                let part = self
                    .components
                    .iter()
                    .find(|p| p.id == pin.component)
                    .ok_or_else(|| format!("Unknown component {}", pin.component))?;
                if !part.kind.pins().contains(&pin.pin.as_str()) {
                    return Err(format!("Unknown pin {}.{}", part.id, pin.pin));
                }
                ends.push((&pin.component, &pin.pin));
            }
            if ends[0] == ends[1] {
                return Err("A wire must connect different pins".into());
            }
            ends.sort();
            if !wires.insert(ends) {
                return Err("Duplicate connection".into());
            }
        }
        Ok(())
    }
}

/// GPIO routing for the currently supported LED and active-low push button.
#[derive(Clone, Default, PartialEq)]
pub struct DisplayRoute {
    pub id: String,
    pub scl: u8,
    pub sda: u8,
    pub address: u8,
}
/// A write-only SPI panel. The module has pull resistors on RST and BL, so both are optional.
#[derive(Clone, Default, PartialEq)]
pub struct SpiDisplayRoute {
    pub id: String,
    pub sclk: u8,
    pub mosi: u8,
    pub cs: u8,
    pub dc: u8,
    pub rst: Option<u8>,
    pub bl: Option<u8>,
}
impl SpiDisplayRoute {
    /// Two panels may share any signal except the one that selects them.
    fn check_shared_pins(&self, other: &Self) -> Result<(), String> {
        if self.cs == other.cs {
            return Err("Each LCD needs its own CS pin".into());
        }
        let signals = |lcd: &Self| {
            [
                Some(lcd.sclk),
                Some(lcd.mosi),
                Some(lcd.cs),
                Some(lcd.dc),
                lcd.rst,
                lcd.bl,
            ]
        };
        let (own, others) = (signals(self), signals(other));
        let mixed_up = own.iter().enumerate().any(|(i, pin)| {
            let same = |(j, other): (usize, &Option<u8>)| i != j && pin.is_some() && pin == other;
            others.iter().enumerate().any(same)
        });
        if mixed_up {
            return Err("LCDs can only share a GPIO for the same signal".into());
        }
        Ok(())
    }
}
/// A MIPI DSI panel. The chip has one DSI host, on pads of its own.
#[derive(Clone, Default, PartialEq)]
pub struct DsiDisplayRoute {
    pub id: String,
    /// The SCL and SDA of its backlight controller. Without them it stays dark.
    pub i2c: Option<(u8, u8)>,
}
/// The touch controller of an LCD. It can be polled, and the module pulls its reset up, so
/// INT and RST are optional.
#[derive(Clone, Debug, PartialEq)]
pub struct TouchRoute {
    /// Of the LCD.
    pub id: String,
    /// The width and height of the panel.
    pub size: (usize, usize),
    pub bus: I2cBus,
    pub int: Option<u8>,
    pub rst: Option<u8>,
}
/// A potentiometer across the supply.
#[derive(Clone, Debug, PartialEq)]
pub struct KnobRoute {
    pub id: String,
    /// The ADC pin on its wiper. A knob may also feed only an external ADC.
    pub pin: Option<u8>,
}
/// What an input of an external ADC measures.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum AnalogSource {
    #[default]
    Ground,
    Supply,
    /// The wiper of the knob with this ID.
    Knob(String),
}
/// The I2C bus a part is on.
#[derive(Clone, Debug, PartialEq)]
pub enum I2cBus {
    Board {
        scl: u8,
        sda: u8,
    },
    /// Behind a channel of the I2C switch with this ID.
    Channel {
        switch: String,
        channel: u8,
    },
}
impl I2cBus {
    fn behind(&self) -> Option<&str> {
        match self {
            Self::Board { .. } => None,
            Self::Channel { switch, .. } => Some(switch),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct SensorRoute {
    pub id: String,
    pub bus: I2cBus,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchRoute {
    pub id: String,
    pub scl: u8,
    pub sda: u8,
    pub address: u8,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AdcRoute {
    pub id: String,
    pub bus: I2cBus,
    pub address: u8,
    pub inputs: [AnalogSource; 4],
}
/// An audio codec: set up over I2C, with its sound on I2S.
#[derive(Clone, Debug, PartialEq)]
pub struct CodecRoute {
    pub id: String,
    pub bus: I2cBus,
    pub address: u8,
    /// Where the chip sends what the codec plays.
    pub dsdin: Option<u8>,
    /// Where the codec sends what its microphone hears.
    pub asdout: Option<u8>,
    /// Turns the amplifier behind the codec on. It always is if this is not wired.
    pub pa: Option<u8>,
}
/// A part that is wired by its signal pins alone.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleRoute {
    pub id: String,
    pub kind: PartKind,
    /// The GPIO on each signal pin that is wired.
    pub pins: Vec<(&'static str, u8)>,
}
#[derive(Clone, Default, PartialEq)]
pub struct Wiring {
    pub board: Board,
    pub lcds: Vec<SpiDisplayRoute>,
    pub dsi: Option<DsiDisplayRoute>,
    pub touches: Vec<TouchRoute>,
    pub displays: Vec<DisplayRoute>,
    pub sensors: Vec<SensorRoute>,
    pub leds: Vec<(String, u8)>,
    pub buttons: Vec<(String, u8)>,
    pub knobs: Vec<KnobRoute>,
    pub adcs: Vec<AdcRoute>,
    pub switches: Vec<SwitchRoute>,
    pub codecs: Vec<CodecRoute>,
    pub modules: Vec<ModuleRoute>,
}
impl Wiring {
    fn add_touch(&mut self, route: TouchRoute) -> Result<(), String> {
        if self.touches.iter().any(|other| other.bus == route.bus) {
            return Err(
                "Two LCDs' touch controllers have the same addresses; put them on separate buses or channels of an I2C switch".into(),
            );
        }
        self.touches.push(route);
        Ok(())
    }
    /// esp-emu lets one part listen to a data pin, so two amplifiers cannot be a stereo pair.
    fn check_sound(&self) -> Result<(), String> {
        let amplifiers = self
            .modules
            .iter()
            .filter(|module| module.kind == PartKind::Max98357a)
            .flat_map(|module| &module.pins)
            .filter_map(|(name, pin)| (*name == "DIN").then_some(*pin));
        let codecs = self.codecs.iter();
        let playing = amplifiers.chain(codecs.clone().filter_map(|codec| codec.dsdin));
        let recording = codecs.filter_map(|codec| codec.asdout);
        let mut used = HashSet::new();
        match playing.chain(recording).find(|pin| !used.insert(*pin)) {
            Some(pin) => Err(format!(
                "Only one amplifier or codec can use the I2S data on GPIO{pin}"
            )),
            None => Ok(()),
        }
    }
}
/// The clock and data pins of a part that is on one I2C bus.
const I2C_PINS: (&str, &str) = ("SCL", "SDA");

impl Layout {
    /// The net each connection belongs to: wires joined at a pin share a number.
    pub fn nets(&self) -> Vec<usize> {
        let mut nets: Vec<usize> = (0..self.connections.len()).collect();
        for (i, wire) in self.connections.iter().enumerate() {
            for (j, other) in self.connections[..i].iter().enumerate() {
                let joined = [&wire.from, &wire.to]
                    .iter()
                    .any(|pin| **pin == other.from || **pin == other.to);
                if joined && nets[i] != nets[j] {
                    let (old, new) = (nets[i].max(nets[j]), nets[i].min(nets[j]));
                    nets.iter_mut()
                        .filter(|net| **net == old)
                        .for_each(|net| *net = new);
                }
            }
        }
        nets
    }
    fn connected_pins(
        &self,
        start: (&str, &str),
        through_resistors: bool,
    ) -> HashSet<(String, String)> {
        let mut net = HashSet::from([(start.0.to_owned(), start.1.to_owned())]);
        loop {
            let before = net.len();
            for wire in &self.connections {
                let a = (wire.from.component.clone(), wire.from.pin.clone());
                let b = (wire.to.component.clone(), wire.to.pin.clone());
                if net.contains(&a) {
                    net.insert(b.clone());
                }
                if net.contains(&b) {
                    net.insert(a);
                }
            }
            if through_resistors {
                for resistor in self
                    .components
                    .iter()
                    .filter(|p| p.kind == PartKind::Resistor)
                {
                    let a = (resistor.id.clone(), "1".into());
                    let b = (resistor.id.clone(), "2".into());
                    if net.contains(&a) {
                        net.insert(b.clone());
                    }
                    if net.contains(&b) {
                        net.insert(a);
                    }
                }
            }
            if before == net.len() {
                return net;
            }
        }
    }
    pub fn wiring(&self) -> Result<Wiring, String> {
        self.validate()?;
        for part in &self.components {
            for pin in part.kind.pins() {
                let net = self.connected_pins((&part.id, pin), false);
                let board_pins: Vec<_> = net
                    .iter()
                    .filter(|(id, _)| {
                        self.components
                            .iter()
                            .any(|c| c.id == *id && matches!(c.kind, PartKind::Board(_)))
                    })
                    .collect();
                if board_pins.len() > 1 {
                    return Err(
                        "A wire net connects multiple board pins; remove the short circuit".into(),
                    );
                }
            }
        }
        for part in &self.components {
            for pin in part.kind.pins() {
                let net = self.connected_pins((&part.id, pin), true);
                if net.iter().filter(|(id, _)| id == "board").count() > 1 {
                    return Err("Resistors between board pins require analog solving; only series LED/button resistors are supported".into());
                }
            }
        }
        let gpio = |id: &str, pin: &str| self.gpio(id, pin);
        let grounded = |id: &str, pin: &str| {
            self.connected_pins((id, pin), true)
                .contains(&("board".into(), "GND".into()))
        };
        let powered = |id: &str| {
            grounded(id, "GND")
                && self
                    .connected_pins((id, "VCC"), false)
                    .contains(&("board".into(), "3V3".into()))
        };
        let mut wiring = Wiring {
            board: self.board(),
            ..Default::default()
        };
        for part in &self.components {
            match part.kind {
                PartKind::Led if grounded(&part.id, "C") => {
                    if let Some(pin) = gpio(&part.id, "A") {
                        wiring.leds.push((part.id.clone(), pin));
                    }
                }
                PartKind::Button if grounded(&part.id, "B") => {
                    if let Some(pin) = gpio(&part.id, "A") {
                        wiring.buttons.push((part.id.clone(), pin));
                    }
                }
                PartKind::Oled if powered(&part.id) => match self.i2c_bus(&part.id, I2C_PINS)? {
                    Some(I2cBus::Board { scl, sda }) => {
                        let address = self.oled_address(&part.id)?;
                        // The chip has one I2C controller, so one bus at a time.
                        if wiring.displays.iter().any(|other| other.address == address) {
                            return Err(format!(
                                "Two OLEDs share address 0x{address:02X}; wire one's ADDR to VCC"
                            ));
                        }
                        wiring.displays.push(DisplayRoute {
                            id: part.id.clone(),
                            scl,
                            sda,
                            address,
                        });
                    }
                    Some(I2cBus::Channel { .. }) => {
                        return Err("An OLED behind an I2C switch is not supported".into());
                    }
                    None => {}
                },
                PartKind::Sht31 if powered(&part.id) => {
                    if let Some(bus) = self.i2c_bus(&part.id, I2C_PINS)? {
                        if wiring.sensors.iter().any(|other| other.bus == bus) {
                            return Err(
                                "Two SHT31s share address 0x44 on one bus; put them on separate channels of an I2C switch".into(),
                            );
                        }
                        wiring.sensors.push(SensorRoute {
                            id: part.id.clone(),
                            bus,
                        });
                    }
                }
                PartKind::Tca9548a if powered(&part.id) => {
                    match self.i2c_bus(&part.id, I2C_PINS)? {
                        Some(I2cBus::Board { scl, sda }) => {
                            let address = self.tca9548a_address(&part.id)?;
                            if wiring.switches.iter().any(|other| {
                                (other.scl, other.sda, other.address) == (scl, sda, address)
                            }) {
                                return Err(format!(
                                    "Two I2C switches share address 0x{address:02X}; wire one's A0, A1 or A2 to VCC"
                                ));
                            }
                            wiring.switches.push(SwitchRoute {
                                id: part.id.clone(),
                                scl,
                                sda,
                                address,
                            });
                        }
                        Some(I2cBus::Channel { .. }) => {
                            return Err("An I2C switch behind another is not supported".into());
                        }
                        None => {}
                    }
                }
                kind if !kind.signals().is_empty() && powered(&part.id) => {
                    let mut pins = vec![];
                    let mut complete = true;
                    for (name, optional) in kind.signals() {
                        match gpio(&part.id, name) {
                            Some(pin) if pins.iter().any(|(_, other)| *other == pin) => {
                                return Err(format!(
                                    "{}: signals must use different GPIOs",
                                    part.id
                                ));
                            }
                            Some(pin) => pins.push((*name, pin)),
                            None => complete &= optional,
                        }
                    }
                    if complete {
                        wiring.modules.push(ModuleRoute {
                            id: part.id.clone(),
                            kind,
                            pins,
                        });
                    }
                }
                PartKind::Knob if powered(&part.id) => {
                    let pin = gpio(&part.id, "SIG");
                    if pin.is_some_and(|pin| !wiring.board.has_adc(pin)) {
                        let gpios = wiring.board.pins().iter().filter(|name| {
                            let gpio = name.strip_prefix("GPIO").and_then(|gpio| gpio.parse().ok());
                            gpio.is_some_and(|gpio| wiring.board.has_adc(gpio))
                        });
                        let gpios: Vec<_> = gpios.copied().collect();
                        return Err(format!("A knob needs an ADC pin: {}", gpios.join(", ")));
                    }
                    self.check_wiper(&part.id)?;
                    wiring.knobs.push(KnobRoute {
                        id: part.id.clone(),
                        pin,
                    });
                }
                PartKind::Ads1115 if powered(&part.id) => {
                    if let Some(bus) = self.i2c_bus(&part.id, I2C_PINS)? {
                        let address = self.ads1115_address(&part.id)?;
                        if wiring
                            .adcs
                            .iter()
                            .any(|adc| adc.bus == bus && adc.address == address)
                        {
                            return Err(format!(
                                "Two ADS1115s share address 0x{address:02X}; wire one's ADDR to VCC, SDA or SCL"
                            ));
                        }
                        let mut inputs = <[AnalogSource; 4]>::default();
                        for (input, pin) in inputs.iter_mut().zip(["A0", "A1", "A2", "A3"]) {
                            *input = self.analog_source(&part.id, pin)?;
                        }
                        wiring.adcs.push(AdcRoute {
                            id: part.id.clone(),
                            bus,
                            address,
                            inputs,
                        });
                    }
                }
                PartKind::Es8311 if powered(&part.id) => {
                    if let Some(route) = self.codec(&part.id)? {
                        if (wiring.codecs.iter())
                            .any(|other| (&other.bus, other.address) == (&route.bus, route.address))
                        {
                            return Err(format!(
                                "Two ES8311s share address 0x{:02X}; wire one's CE to VCC",
                                route.address
                            ));
                        }
                        wiring.codecs.push(route);
                    }
                }
                PartKind::WaveshareLcd35F if powered(&part.id) => {
                    let pin = |name| gpio(&part.id, name);
                    if let (Some(sclk), Some(mosi), Some(cs), Some(dc)) =
                        (pin("SCLK"), pin("MOSI"), pin("CS"), pin("DC"))
                    {
                        let (rst, bl) = (pin("RST"), pin("BL"));
                        let mut used = HashSet::new();
                        if ![Some(sclk), Some(mosi), Some(cs), Some(dc), rst, bl]
                            .into_iter()
                            .flatten()
                            .all(|gpio| used.insert(gpio))
                        {
                            return Err("LCD signals must use different GPIOs".into());
                        }
                        let route = SpiDisplayRoute {
                            id: part.id.clone(),
                            sclk,
                            mosi,
                            cs,
                            dc,
                            rst,
                            bl,
                        };
                        for other in &wiring.lcds {
                            route.check_shared_pins(other)?;
                        }
                        wiring.lcds.push(route);
                    }
                    if let Some(route) = self.touch(&part.id)? {
                        wiring.add_touch(route)?;
                    }
                }
                PartKind::Waveshare5Dsi if powered(&part.id) => {
                    let bus = self.i2c_bus(&part.id, I2C_PINS)?;
                    let i2c = match bus {
                        Some(I2cBus::Board { scl, sda }) => Some((scl, sda)),
                        Some(I2cBus::Channel { .. }) => {
                            return Err("A DSI panel behind an I2C switch is not supported".into());
                        }
                        None => None,
                    };
                    let link = self.connected_pins((&part.id, "DSI"), false);
                    if link.contains(&("board".into(), "DSI".into())) {
                        if wiring.dsi.is_some() {
                            return Err("The chip can drive only one DSI panel".into());
                        }
                        let id = part.id.clone();
                        wiring.dsi = Some(DsiDisplayRoute { id, i2c });
                    }
                    if let Some(bus) = bus {
                        wiring.add_touch(TouchRoute {
                            id: part.id.clone(),
                            size: (dsi_panel::WIDTH, dsi_panel::HEIGHT),
                            bus,
                            int: None,
                            rst: None,
                        })?;
                    }
                }
                _ => {}
            }
        }
        // Nothing can reach a part whose switch is not connected itself.
        let switches = &wiring.switches;
        let reachable = |bus: &I2cBus| {
            bus.behind()
                .is_none_or(|id| switches.iter().any(|switch| switch.id == id))
        };
        wiring.sensors.retain(|sensor| reachable(&sensor.bus));
        wiring.adcs.retain(|adc| reachable(&adc.bus));
        wiring.touches.retain(|touch| reachable(&touch.bus));
        wiring.codecs.retain(|codec| reachable(&codec.bus));
        wiring.check_sound()?;
        Ok(wiring)
    }
    fn gpio(&self, id: &str, pin: &str) -> Option<u8> {
        self.connected_pins((id, pin), true)
            .into_iter()
            .filter(|(part, _)| part == "board")
            .find_map(|(_, pin)| pin.strip_prefix("GPIO")?.parse().ok())
    }
    /// An ES8311, once its bus, its clocks, and one direction of its sound are wired. It can
    /// do without MCLK.
    fn codec(&self, id: &str) -> Result<Option<CodecRoute>, String> {
        let Some(bus) = self.i2c_bus(id, I2C_PINS)? else {
            return Ok(None);
        };
        let pins = ["MCLK", "SCLK", "LRCK", "DSDIN", "ASDOUT", "PA"].map(|pin| self.gpio(id, pin));
        let mut used = HashSet::new();
        if !pins.iter().flatten().all(|pin| used.insert(pin)) {
            return Err(format!("{id}: signals must use different GPIOs"));
        }
        let [_, sclk, lrck, dsdin, asdout, pa] = pins;
        if sclk.is_none() || lrck.is_none() || (dsdin, asdout) == (None, None) {
            return Ok(None);
        }
        Ok(Some(CodecRoute {
            id: id.into(),
            bus,
            address: self.es8311_address(id)?,
            dsdin,
            asdout,
            pa,
        }))
    }
    /// The touch controller of an LCD, once its bus is wired.
    fn touch(&self, id: &str) -> Result<Option<TouchRoute>, String> {
        let Some(bus) = self.i2c_bus(id, ("TP_SCL", "TP_SDA"))? else {
            return Ok(None);
        };
        let (int, rst) = (self.gpio(id, "TP_INT"), self.gpio(id, "TP_RST"));
        let mut used: HashSet<_> = ["SCLK", "MOSI", "CS", "DC", "BL"]
            .into_iter()
            .filter_map(|pin| self.gpio(id, pin))
            .collect();
        let bus_pins = match bus {
            I2cBus::Board { scl, sda } => [Some(scl), Some(sda)],
            I2cBus::Channel { .. } => [None; 2],
        };
        let own = bus_pins.into_iter().chain([int, rst]).flatten();
        // One GPIO may reset both the panel and the controller.
        let panel_reset = self.gpio(id, "RST");
        if !own.clone().all(|gpio| used.insert(gpio))
            || own
                .clone()
                .any(|gpio| Some(gpio) == panel_reset && Some(gpio) != rst)
        {
            return Err(format!("{id}: touch signals must use GPIOs of their own"));
        }
        let panel = st77xx::WAVESHARE_35_LCD_F;
        Ok(Some(TouchRoute {
            id: id.into(),
            size: (panel.width, panel.height),
            bus,
            int,
            rst,
        }))
    }
    /// The bus on a part's clock and data pins, once both are wired.
    fn i2c_bus(&self, id: &str, (scl, sda): (&str, &str)) -> Result<Option<I2cBus>, String> {
        let channel = (
            self.switch_channel(id, scl, "SC")?,
            self.switch_channel(id, sda, "SD")?,
        );
        let gpio = (self.gpio(id, scl), self.gpio(id, sda));
        match (channel, gpio) {
            ((Some(scl), Some(sda)), _) if scl == sda => Ok(Some(I2cBus::Channel {
                switch: scl.0,
                channel: scl.1,
            })),
            ((None, None), (Some(scl), Some(sda))) if scl != sda => {
                Ok(Some(I2cBus::Board { scl, sda }))
            }
            ((None, None), (Some(_), Some(_))) => {
                Err(format!("{id}: {scl} and {sda} must use different GPIOs"))
            }
            ((Some(_), Some(_)), _)
            | ((Some(_), _), (_, Some(_)))
            | ((_, Some(_)), (Some(_), _)) => {
                Err(format!("{id}: {scl} and {sda} are on different buses"))
            }
            _ => Ok(None),
        }
    }
    /// The switch and channel wired to a pin. Resistors do not count, as a channel's
    /// pull-ups would join its two wires.
    fn switch_channel(
        &self,
        id: &str,
        pin: &str,
        prefix: &str,
    ) -> Result<Option<(String, u8)>, String> {
        let net = self.connected_pins((id, pin), false);
        let mut channels = self
            .components
            .iter()
            .filter(|part| part.kind == PartKind::Tca9548a)
            .flat_map(|switch| (0..8).map(move |channel| (switch.id.clone(), channel)))
            .filter(|(switch, channel)| {
                net.contains(&(switch.clone(), format!("{prefix}{channel}")))
            });
        let first = channels.next();
        if channels.next().is_some() {
            return Err("Two I2C switch channels share a wire".into());
        }
        if first.is_some() && net.iter().any(|(part, _)| part == "board") {
            return Err("An I2C switch channel is wired to a board pin".into());
        }
        Ok(first)
    }
    /// Whether an address pin is wired to VCC. Modules pull an unwired one to ground.
    fn address_bit(&self, id: &str, pin: &str) -> Result<bool, String> {
        let net = self.connected_pins((id, pin), true);
        match net.iter().find(|(part, _)| part == "board") {
            Some((_, board_pin)) if board_pin == "3V3" => Ok(true),
            Some((_, board_pin)) if board_pin != "GND" => {
                Err(format!("{id}: {pin} must go to GND or VCC"))
            }
            _ => Ok(false),
        }
    }
    pub fn oled_address(&self, id: &str) -> Result<u8, String> {
        Ok(0x3c | u8::from(self.address_bit(id, "ADDR")?))
    }
    pub fn es8311_address(&self, id: &str) -> Result<u8, String> {
        Ok(0x18 | u8::from(self.address_bit(id, "CE")?))
    }
    fn tca9548a_address(&self, id: &str) -> Result<u8, String> {
        let mut address = 0x70;
        for (bit, pin) in ["A0", "A1", "A2"].into_iter().enumerate() {
            address |= u8::from(self.address_bit(id, pin)?) << bit;
        }
        Ok(address)
    }
    /// The address its ADDR pin selects. Breakout boards pull an unwired one to ground.
    fn ads1115_address(&self, id: &str) -> Result<u8, String> {
        let net = self.connected_pins((id, "ADDR"), true);
        let on = |part: &str, pin: &str| net.contains(&(part.into(), pin.into()));
        if on(id, "SDA") {
            Ok(0x4a)
        } else if on(id, "SCL") {
            Ok(0x4b)
        } else if on("board", "3V3") {
            Ok(0x49)
        } else if on("board", "GND") || !net.iter().any(|(part, _)| part == "board") {
            Ok(0x48)
        } else {
            Err("ADS1115 ADDR must go to GND, VCC, SDA or SCL".into())
        }
    }
    /// Knobs with their wiper on the same net as a pin.
    fn wipers(&self, net: &HashSet<(String, String)>) -> Vec<&str> {
        self.components
            .iter()
            .filter(|part| {
                part.kind == PartKind::Knob && net.contains(&(part.id.clone(), "SIG".into()))
            })
            .map(|part| part.id.as_str())
            .collect()
    }
    fn check_wiper(&self, id: &str) -> Result<(), String> {
        let net = self.connected_pins((id, "SIG"), true);
        if self.wipers(&net).len() > 1 {
            return Err("Two knobs drive the same wire; give each its own ADC input".into());
        }
        if ["3V3", "GND"].map(|pin| net.contains(&("board".into(), pin.into()))) != [false; 2] {
            return Err("A knob's SIG must not be wired to 3V3 or GND".into());
        }
        Ok(())
    }
    /// An input with nothing on it reads as ground.
    fn analog_source(&self, id: &str, pin: &str) -> Result<AnalogSource, String> {
        let net = self.connected_pins((id, pin), true);
        if let Some(knob) = self.wipers(&net).first() {
            return Ok(AnalogSource::Knob((*knob).into()));
        }
        match net.iter().find(|(part, _)| part == "board") {
            Some((_, pin)) if pin == "3V3" => Ok(AnalogSource::Supply),
            Some((_, pin)) if pin != "GND" => Err(format!(
                "ADS1115 inputs can measure a knob, 3V3 or GND, not {pin}"
            )),
            _ => Ok(AnalogSource::Ground),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensor_and_display_share_i2c_pads_at_different_addresses() {
        let mut layout = Layout::default();
        for (id, kind) in [("oled", PartKind::Oled), ("sensor", PartKind::Sht31)] {
            layout.components.push(Component {
                id: id.into(),
                kind,
                position: (0., 0.),
                rotation: Default::default(),
            });
            for (pin, board_pin) in [
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("SDA", "GPIO22"),
                ("SCL", "GPIO23"),
            ] {
                layout.connections.push(Connection {
                    from: PinRef {
                        component: id.into(),
                        pin: pin.into(),
                    },
                    to: PinRef {
                        component: "board".into(),
                        pin: board_pin.into(),
                    },
                });
            }
        }
        let wiring = layout.wiring().unwrap();
        assert_eq!(wiring.displays.len(), 1);
        assert_eq!(wiring.sensors.len(), 1);
        assert_eq!(wiring.sensors[0].bus, I2cBus::Board { scl: 23, sda: 22 });
    }
    #[test]
    fn knob_needs_power_and_an_adc_pin() {
        let wiring = |pins: &[(&str, &str)]| {
            let mut layout = Layout::default();
            layout.components.push(Component {
                id: "knob".into(),
                kind: PartKind::Knob,
                position: (0., 0.),
                rotation: Default::default(),
            });
            for (pin, board_pin) in pins {
                let end = |component: &str, pin: &str| PinRef {
                    component: component.into(),
                    pin: pin.into(),
                };
                layout.connections.push(Connection {
                    from: end("knob", pin),
                    to: end("board", board_pin),
                });
            }
            layout.wiring()
        };
        let power = [("VCC", "3V3"), ("GND", "GND")];
        assert!(wiring(&[("SIG", "GPIO0")]).unwrap().knobs.is_empty());
        assert_eq!(
            wiring(&[power[0], power[1], ("SIG", "GPIO0")])
                .unwrap()
                .knobs,
            [KnobRoute {
                id: "knob".into(),
                pin: Some(0)
            }]
        );
        assert!(wiring(&[power[0], power[1], ("SIG", "GPIO18")]).is_err());
        assert!(wiring(&[power[0], power[1], ("SIG", "3V3")]).is_err());
    }
    /// A board with these parts, all powered, and these wires.
    fn powered_circuit(
        parts: &[(&str, PartKind)],
        wires: &[(&str, &str)],
    ) -> Result<Wiring, String> {
        powered_layout(parts, wires).wiring()
    }
    fn powered_layout(parts: &[(&str, PartKind)], wires: &[(&str, &str)]) -> Layout {
        let end = |name: &str| {
            let (component, pin) = name.split_once('.').unwrap();
            PinRef {
                component: component.into(),
                pin: pin.into(),
            }
        };
        let mut layout = Layout::default();
        layout
            .components
            .retain(|p| matches!(p.kind, PartKind::Board(_)));
        layout.connections.clear();
        for (id, kind) in parts {
            layout.components.push(Component {
                id: (*id).into(),
                kind: *kind,
                position: (0., 0.),
                rotation: Default::default(),
            });
            for (pin, supply) in [("VCC", "board.3V3"), ("GND", "board.GND")] {
                layout.connections.push(Connection {
                    from: end(&format!("{id}.{pin}")),
                    to: end(supply),
                });
            }
        }
        layout
            .connections
            .extend(wires.iter().map(|(from, to)| Connection {
                from: end(from),
                to: end(to),
            }));
        layout
    }
    /// Two knobs, and two ADCs on one bus.
    fn external_adcs(extra: &[(&str, &str)]) -> Result<Wiring, String> {
        let bus = [
            ("adc.SDA", "board.GPIO22"),
            ("adc.SCL", "board.GPIO23"),
            ("adc2.SDA", "board.GPIO22"),
            ("adc2.SCL", "board.GPIO23"),
        ];
        powered_circuit(
            &[
                ("k0", PartKind::Knob),
                ("k1", PartKind::Knob),
                ("adc", PartKind::Ads1115),
                ("adc2", PartKind::Ads1115),
            ],
            &[&bus, extra].concat(),
        )
    }
    /// A switch on the board's bus, two sensors and an OLED.
    fn switched(extra: &[(&str, &str)]) -> Result<Wiring, String> {
        let bus = [("mux.SDA", "board.GPIO22"), ("mux.SCL", "board.GPIO23")];
        powered_circuit(
            &[
                ("t0", PartKind::Sht31),
                ("t1", PartKind::Sht31),
                ("oled", PartKind::Oled),
                ("mux", PartKind::Tca9548a),
            ],
            &[&bus, extra].concat(),
        )
    }
    #[test]
    fn switch_channels_separate_sensors_at_one_address() {
        let wiring = switched(&[
            ("t0.SCL", "mux.SC0"),
            ("t0.SDA", "mux.SD0"),
            ("t1.SCL", "mux.SC7"),
            ("t1.SDA", "mux.SD7"),
            ("mux.A0", "mux.VCC"),
            ("mux.A2", "board.3V3"),
        ])
        .unwrap();
        assert_eq!(wiring.switches[0].address, 0x75);
        let channel = |channel| I2cBus::Channel {
            switch: "mux".into(),
            channel,
        };
        let buses: Vec<_> = wiring.sensors.into_iter().map(|t| t.bus).collect();
        assert_eq!(buses, [channel(0), channel(7)]);
    }
    #[test]
    fn switch_rejects_buses_that_cannot_work() {
        let on = |sensor: &'static str, scl, sda| {
            let pins = match sensor {
                "t0" => ("t0.SCL", "t0.SDA"),
                "t1" => ("t1.SCL", "t1.SDA"),
                _ => ("oled.SCL", "oled.SDA"),
            };
            [(pins.0, scl), (pins.1, sda)]
        };
        let t0 = on("t0", "mux.SC0", "mux.SD0");
        assert!(switched(&t0).is_ok());
        for wires in [
            [t0, on("t1", "mux.SC0", "mux.SD0")].concat(),
            on("t0", "mux.SC0", "mux.SD1").to_vec(),
            on("t0", "mux.SC0", "board.GPIO22").to_vec(),
            on("oled", "mux.SC0", "mux.SD0").to_vec(),
            [&t0[..], &[("mux.SC1", "mux.SC0")]].concat(),
            [&t0[..], &[("mux.SC0", "board.GPIO0")]].concat(),
            vec![("mux.A1", "board.GPIO0")],
        ] {
            assert!(switched(&wires).is_err(), "{wires:?}");
        }
    }
    #[test]
    fn sensors_behind_an_unconnected_switch_are_out_of_reach() {
        let wiring = powered_circuit(
            &[("t0", PartKind::Sht31), ("mux", PartKind::Tca9548a)],
            &[("t0.SCL", "mux.SC0"), ("t0.SDA", "mux.SD0")],
        )
        .unwrap();
        assert!(wiring.sensors.is_empty());
    }
    #[test]
    fn an_lcd_has_touch_once_its_controller_is_wired() {
        let lcd = |extra: &[(&str, &str)]| {
            let panel = [
                ("lcd.SCLK", "board.GPIO19"),
                ("lcd.MOSI", "board.GPIO18"),
                ("lcd.CS", "board.GPIO0"),
                ("lcd.DC", "board.GPIO1"),
                ("lcd.RST", "board.GPIO2"),
            ];
            powered_circuit(
                &[
                    ("lcd", PartKind::WaveshareLcd35F),
                    ("lcd2", PartKind::WaveshareLcd35F),
                ],
                &[&panel, extra].concat(),
            )
        };
        let bus = [
            ("lcd.TP_SDA", "board.GPIO22"),
            ("lcd.TP_SCL", "board.GPIO23"),
        ];
        assert!(lcd(&bus[..1]).unwrap().touches.is_empty());
        // The panel and the controller may share a reset.
        let wired = [&bus[..], &[("lcd.TP_RST", "board.GPIO2")]].concat();
        assert_eq!(
            lcd(&wired).unwrap().touches,
            [TouchRoute {
                id: "lcd".into(),
                size: (320, 480),
                bus: I2cBus::Board { scl: 23, sda: 22 },
                int: None,
                rst: Some(2),
            }]
        );
        for clash in [
            &[("lcd.TP_INT", "board.GPIO2")][..],
            &[("lcd.TP_INT", "board.GPIO1")],
            &[("lcd.TP_INT", "board.GPIO22")],
            &[
                ("lcd2.TP_SDA", "board.GPIO22"),
                ("lcd2.TP_SCL", "board.GPIO23"),
            ],
        ] {
            assert!(lcd(&[&bus, clash].concat()).is_err(), "{clash:?}");
        }
    }
    #[test]
    fn a_dsi_panel_needs_its_link_and_lights_up_over_i2c() {
        let circuit = |wires: &[(&str, &str)]| {
            let kind = PartKind::Waveshare5Dsi;
            let mut layout = powered_layout(&[("p", kind), ("q", kind)], wires);
            layout.components[0].kind = PartKind::Board(Board::WaveshareP4Wifi6);
            layout.wiring()
        };
        let layout = |wires: &[(&str, &str)]| circuit(wires).unwrap();
        assert!(layout(&[]).dsi.is_none());
        let link = ("p.DSI", "board.DSI");
        assert_eq!(layout(&[link]).dsi.unwrap().i2c, None);
        let bus = [("p.SDA", "board.GPIO7"), ("p.SCL", "board.GPIO8")];
        let wired = layout(&[&bus[..], &[link]].concat());
        assert_eq!(wired.dsi.unwrap().i2c, Some((8, 7)));
        assert_eq!(wired.touches[0].size, (720, 1280));
        assert!(circuit(&[link, ("q.DSI", "board.DSI")]).is_err());
    }
    #[test]
    fn external_adc_reads_knobs_without_a_board_pin() {
        let wiring = external_adcs(&[
            ("adc2.ADDR", "adc2.VCC"),
            ("k0.SIG", "adc.A0"),
            ("k1.SIG", "adc.A3"),
            ("k1.SIG", "board.GPIO0"),
            ("adc.A1", "board.3V3"),
            ("adc.A2", "board.GND"),
        ])
        .unwrap();
        assert_eq!(
            wiring.adcs[0].inputs,
            [
                AnalogSource::Knob("k0".into()),
                AnalogSource::Supply,
                AnalogSource::Ground,
                AnalogSource::Knob("k1".into()),
            ]
        );
        let pins: Vec<_> = wiring.knobs.iter().map(|knob| knob.pin).collect();
        assert_eq!(pins, [None, Some(0)]);
    }
    #[test]
    fn external_adc_address_follows_its_addr_pin() {
        for (to, address) in [("adc2.VCC", 0x49), ("adc2.SDA", 0x4a), ("adc2.SCL", 0x4b)] {
            let adcs = external_adcs(&[("adc2.ADDR", to)]).unwrap().adcs;
            assert_eq!([adcs[0].address, adcs[1].address], [0x48, address]);
        }
        assert!(external_adcs(&[]).is_err(), "both at 0x48");
        assert!(external_adcs(&[("adc2.ADDR", "board.GPIO0")]).is_err());
    }
    #[test]
    fn external_adc_rejects_what_it_cannot_measure() {
        let rejected = |wires: &[(&str, &str)]| {
            external_adcs(&[&[("adc2.ADDR", "adc2.VCC")], wires].concat()).is_err()
        };
        assert!(!rejected(&[]));
        assert!(rejected(&[("adc.A0", "board.GPIO0")]));
        assert!(rejected(&[("k0.SIG", "adc.A0"), ("k1.SIG", "adc.A0")]));
    }
    #[test]
    fn lcd_routes_when_powered_and_reset_is_optional() {
        let mut layout = Layout::default();
        layout
            .components
            .retain(|p| matches!(p.kind, PartKind::Board(_)));
        layout.connections.clear();
        layout.components.push(Component {
            id: "lcd".into(),
            kind: PartKind::WaveshareLcd35F,
            position: (0., 0.),
            rotation: Default::default(),
        });
        let wire = |pin: &str, board_pin: &str| Connection {
            from: PinRef {
                component: "lcd".into(),
                pin: pin.into(),
            },
            to: PinRef {
                component: "board".into(),
                pin: board_pin.into(),
            },
        };
        for (pin, board_pin) in [
            ("GND", "GND"),
            ("SCLK", "GPIO19"),
            ("MOSI", "GPIO18"),
            ("CS", "GPIO1"),
            ("DC", "GPIO21"),
            ("BL", "GPIO0"),
        ] {
            layout.connections.push(wire(pin, board_pin));
        }
        assert!(layout.wiring().unwrap().lcds.is_empty());
        layout.connections.push(wire("VCC", "3V3"));
        let lcd = layout.wiring().unwrap().lcds.remove(0);
        assert_eq!((lcd.sclk, lcd.mosi, lcd.cs, lcd.dc), (19, 18, 1, 21));
        assert_eq!((lcd.rst, lcd.bl), (None, Some(0)));
        layout.connections.push(wire("RST", "GPIO21"));
        assert!(layout.wiring().is_err());
    }
    #[test]
    fn modules_need_power_and_their_signals() {
        let encoder = |wires: &[(&str, &str)]| {
            powered_circuit(&[("e", PartKind::Encoder)], wires).map(|wiring| wiring.modules)
        };
        let (clk, dt) = (("e.CLK", "board.GPIO1"), ("e.DT", "board.GPIO2"));
        assert!(encoder(&[clk]).unwrap().is_empty());
        assert_eq!(
            encoder(&[clk, dt]).unwrap()[0].pins,
            [("CLK", 1), ("DT", 2)],
            "the switch is optional"
        );
        assert!(encoder(&[clk, dt, ("e.SW", "board.GPIO1")]).is_err());
    }
    #[test]
    fn another_board_keeps_the_wires_it_has_pins_for() {
        let mut layout = Layout::default();
        // D2 is GPIO2 here and GPIO3 there, and the C6's own GPIO3 is on no header.
        assert_eq!(layout.change_board(Board::XiaoEsp32S3), 1);
        assert_eq!(layout.wiring().unwrap().leds, [("led".into(), 3)]);
        assert_eq!(layout.change_board(Board::Esp32P4FunctionEv), 0);
        assert_eq!(layout.wiring().unwrap().leds, [("led".into(), 3)]);
        assert_eq!(layout.wiring().unwrap().board.chip(), "ESP32-P4");
        // The labels of the DFR1154 are not places on the XIAO header.
        for board in [Board::Dfr1154, Board::XiaoEsp32S3, Board::Dfr1154] {
            assert_eq!(layout.change_board(board), 0);
            assert_eq!(layout.wiring().unwrap().leds, [("led".into(), 3)]);
        }
    }
    #[test]
    fn sound_needs_its_clocks_and_a_data_pin_of_its_own() {
        let amplifier = [
            ("amp.BCLK", "board.GPIO0"),
            ("amp.LRC", "board.GPIO1"),
            ("amp.DIN", "board.GPIO2"),
        ];
        let codec = [
            ("codec.SCL", "board.GPIO23"),
            ("codec.SDA", "board.GPIO22"),
            ("codec.SCLK", "board.GPIO16"),
            ("codec.LRCK", "board.GPIO17"),
            ("codec.DSDIN", "board.GPIO18"),
        ];
        let sound = |wires: &[&[(&str, &str)]]| {
            powered_circuit(
                &[("amp", PartKind::Max98357a), ("codec", PartKind::Es8311)],
                &wires.concat(),
            )
        };
        let wiring = sound(&[&amplifier, &codec, &[("codec.CE", "codec.VCC")]]).unwrap();
        assert_eq!(wiring.modules[0].pins.len(), 3, "SD is optional");
        let codec_route = &wiring.codecs[0];
        assert_eq!((codec_route.address, codec_route.dsdin), (0x19, Some(18)));
        assert_eq!((codec_route.asdout, codec_route.pa), (None, None));

        let unclocked = sound(&[&amplifier[1..], &codec[..3], &codec[4..]]).unwrap();
        assert!(unclocked.modules.is_empty() && unclocked.codecs.is_empty());
        assert!(sound(&[&codec, &[("codec.PA", "board.GPIO18")]]).is_err());
        let same_data = [&amplifier[..2], &[("amp.DIN", "board.GPIO18")]].concat();
        assert!(sound(&[&same_data, &codec]).is_err());
    }
    #[test]
    fn two_oleds_need_different_addresses() {
        let oleds = |extra: &[(&str, &str)]| {
            let bus = [
                ("o1.SDA", "board.GPIO22"),
                ("o1.SCL", "board.GPIO23"),
                ("o2.SDA", "board.GPIO22"),
                ("o2.SCL", "board.GPIO23"),
            ];
            powered_circuit(
                &[("o1", PartKind::Oled), ("o2", PartKind::Oled)],
                &[&bus, extra].concat(),
            )
        };
        assert!(oleds(&[]).is_err());
        assert!(oleds(&[("o2.ADDR", "board.GPIO0")]).is_err());
        let displays = oleds(&[("o2.ADDR", "o2.VCC")]).unwrap().displays;
        let addresses: Vec<_> = displays.iter().map(|oled| oled.address).collect();
        assert_eq!(addresses, [0x3c, 0x3d]);
    }
    #[test]
    fn two_lcds_share_everything_but_chip_select() {
        let lcds = |second: [(&str, &str); 4]| {
            let first = [
                ("l1.SCLK", "board.GPIO19"),
                ("l1.MOSI", "board.GPIO18"),
                ("l1.CS", "board.GPIO1"),
                ("l1.DC", "board.GPIO21"),
            ];
            let kind = PartKind::WaveshareLcd35F;
            powered_circuit(&[("l1", kind), ("l2", kind)], &[first, second].concat())
        };
        let second = |cs, dc| {
            lcds([
                ("l2.SCLK", "board.GPIO19"),
                ("l2.MOSI", "board.GPIO18"),
                ("l2.CS", cs),
                ("l2.DC", dc),
            ])
        };
        assert_eq!(second("board.GPIO2", "board.GPIO21").unwrap().lcds.len(), 2);
        assert!(second("board.GPIO1", "board.GPIO20").is_err());
        assert!(second("board.GPIO2", "board.GPIO1").is_err());
    }
    #[test]
    fn wires_sharing_a_pin_are_one_net() {
        // LED and button both return to GND; their signal wires stay separate.
        assert_eq!(Layout::default().nets(), vec![0, 1, 2, 1]);
    }
    #[test]
    fn series_resistor_preserves_led_routing() {
        let mut layout = Layout::default();
        layout.components.push(Component {
            id: "r1".into(),
            kind: PartKind::Resistor,
            position: (300., 200.),
            rotation: Default::default(),
        });
        let wire = layout
            .connections
            .iter_mut()
            .find(|w| w.to.component == "led" && w.to.pin == "A")
            .unwrap();
        wire.to = PinRef {
            component: "r1".into(),
            pin: "1".into(),
        };
        layout.connections.push(Connection {
            from: PinRef {
                component: "r1".into(),
                pin: "2".into(),
            },
            to: PinRef {
                component: "led".into(),
                pin: "A".into(),
            },
        });
        assert_eq!(layout.wiring().unwrap().leds, vec![("led".into(), 2)]);
        layout.connections.pop();
        assert!(layout.wiring().unwrap().leds.is_empty());
    }
    #[test]
    fn resistive_path_between_board_pins_requires_analog_solver() {
        let mut layout = Layout::default();
        layout.components.push(Component {
            id: "r1".into(),
            kind: PartKind::Resistor,
            position: (0., 0.),
            rotation: Default::default(),
        });
        for (pin, board_pin) in [("1", "GPIO2"), ("2", "GND")] {
            layout.connections.push(Connection {
                from: PinRef {
                    component: "r1".into(),
                    pin: pin.into(),
                },
                to: PinRef {
                    component: "board".into(),
                    pin: board_pin.into(),
                },
            });
        }
        assert!(layout.validate().is_ok());
        assert!(layout.wiring().err().unwrap().contains("analog"));
    }
    #[test]
    fn additional_header_gpio_routes_to_the_emulator() {
        let mut layout = Layout::default();
        for wire in &mut layout.connections {
            for endpoint in [&mut wire.from, &mut wire.to] {
                if endpoint.component == "board" && endpoint.pin == "GPIO2" {
                    endpoint.pin = "GPIO23".into();
                }
            }
        }
        assert_eq!(layout.wiring().unwrap().leds, vec![("led".into(), 23)]);
    }
    #[test]
    fn multiple_leds_can_watch_the_same_gpio() {
        let mut layout = Layout::default();
        layout.components.push(Component {
            id: "led1".into(),
            kind: PartKind::Led,
            position: (600., 200.),
            rotation: Default::default(),
        });
        for (pin, board_pin) in [("A", "GPIO2"), ("C", "GND")] {
            layout.connections.push(Connection {
                from: PinRef {
                    component: "led1".into(),
                    pin: pin.into(),
                },
                to: PinRef {
                    component: "board".into(),
                    pin: board_pin.into(),
                },
            });
        }
        assert_eq!(
            layout.wiring().unwrap().leds,
            vec![("led".into(), 2), ("led1".into(), 2)]
        );
    }
    #[test]
    fn board_only_is_a_valid_disconnected_project() {
        let mut layout = Layout::default();
        layout
            .components
            .retain(|p| matches!(p.kind, PartKind::Board(_)));
        layout.connections.clear();
        let wiring = layout.wiring().unwrap();
        assert!(wiring.leds.is_empty());
        assert!(wiring.buttons.is_empty());
    }
    #[test]
    fn routing_follows_saved_board_connections() {
        let mut layout = Layout::default();
        for wire in &mut layout.connections {
            for endpoint in [&mut wire.from, &mut wire.to] {
                if endpoint.component == "board" {
                    endpoint.pin = match endpoint.pin.as_str() {
                        "GPIO2" => "GPIO3".into(),
                        "GPIO3" => "GPIO2".into(),
                        _ => endpoint.pin.clone(),
                    };
                }
            }
        }
        let wiring = layout.wiring().unwrap();
        assert_eq!(wiring.leds, vec![("led".into(), 3)]);
        assert_eq!(wiring.buttons, vec![("button".into(), 2)]);
    }
    #[test]
    fn missing_ground_disables_led() {
        let mut layout = Layout::default();
        layout
            .connections
            .retain(|w| !(w.from.component == "led" && w.from.pin == "C"));
        assert!(layout.wiring().unwrap().leds.is_empty());
    }
    #[test]
    fn wire_shorting_gpio_to_ground_is_rejected() {
        let mut layout = Layout::default();
        layout.connections.push(Connection {
            from: PinRef {
                component: "board".into(),
                pin: "GPIO2".into(),
            },
            to: PinRef {
                component: "board".into(),
                pin: "GND".into(),
            },
        });
        assert!(layout.wiring().is_err());
    }
}
