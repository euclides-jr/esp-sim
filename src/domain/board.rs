//! The boards a circuit can be built around, and the chip on each.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Board {
    #[default]
    XiaoEsp32C6,
    XiaoEsp32S3,
    Esp32P4FunctionEv,
    WaveshareP4Wifi6,
    Esp32S31FunctionCore,
    Dfr1154,
}
/// The XIAO header, by the labels printed on it.
const XIAO_LABELS: [&str; 13] = [
    "D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10", "GND", "3V3",
];
impl Board {
    pub const ALL: [Self; 6] = [
        Self::XiaoEsp32C6,
        Self::XiaoEsp32S3,
        Self::Esp32P4FunctionEv,
        Self::WaveshareP4Wifi6,
        Self::Esp32S31FunctionCore,
        Self::Dfr1154,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::XiaoEsp32C6 => "XIAO ESP32C6",
            Self::XiaoEsp32S3 => "XIAO ESP32S3",
            Self::Esp32P4FunctionEv => "ESP32-P4 Function EV",
            Self::WaveshareP4Wifi6 => "Waveshare P4-WIFI6",
            Self::Esp32S31FunctionCore => "ESP32-S31 CoreBoard-1",
            Self::Dfr1154 => "DFRobot DFR1154",
        }
    }
    pub fn chip(self) -> &'static str {
        match self {
            Self::XiaoEsp32C6 => "ESP32-C6",
            Self::XiaoEsp32S3 | Self::Dfr1154 => "ESP32-S3",
            Self::Esp32P4FunctionEv | Self::WaveshareP4Wifi6 => "ESP32-P4",
            Self::Esp32S31FunctionCore => "ESP32-S31",
        }
    }
    /// The first ones are on the left. A signal that is on several pins of the header, as
    /// GND is, is one pin here.
    pub fn pins(self) -> &'static [&'static str] {
        match self {
            // In the order of `XIAO_LABELS`. GPIO3 is not on the header; only the chip has it.
            // https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/#pin-map
            Self::XiaoEsp32C6 => &[
                "GPIO0", "GPIO1", "GPIO2", "GPIO21", "GPIO22", "GPIO23", "GPIO16", "GPIO17",
                "GPIO19", "GPIO20", "GPIO18", "GND", "3V3", "GPIO3",
            ],
            // https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/
            Self::XiaoEsp32S3 => &[
                "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO43", "GPIO44", "GPIO7",
                "GPIO8", "GPIO9", "GND", "3V3",
            ],
            // Header J1 and the DSI connector, without the pins that need a resistor moved: GPIO0, GPIO1, and GPIO45.
            // https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32p4/esp32-p4-function-ev-board/user_guide.html
            Self::Esp32P4FunctionEv => &[
                "3V3", "GPIO7", "GPIO8", "GPIO23", "GPIO21", "GPIO20", "GPIO6", "GPIO3", "GPIO2",
                "GPIO33", "GPIO26", "GPIO48", "GPIO53", "GPIO47", // The right side.
                "GND", "GPIO37", "GPIO38", "GPIO22", "GPIO5", "GPIO4", "GPIO36", "GPIO32",
                "GPIO54", "GPIO46", "GPIO27", "DSI",
            ],
            // The header and the DISPLAY connector, then the pins of the audio codec, which
            // are not on the header. Its amplifier is on GPIO53.
            // https://www.waveshare.com/wiki/ESP32-P4-WIFI6-DEV-KIT
            Self::WaveshareP4Wifi6 => &[
                "DSI", "3V3", "GPIO7", "GPIO8", "GPIO23", "GPIO21", "GPIO20", "GPIO6", "GPIO3",
                "GPIO2", "GPIO0", "GPIO24", "GPIO33", "GPIO26", "GPIO48", "GPIO53",
                "GPIO47", // The right side.
                "GND", "GPIO37", "GPIO38", "GPIO22", "GPIO5", "GPIO4", "GPIO1", "GPIO36", "GPIO32",
                "GPIO25", "GPIO54", "GPIO46", "GPIO27", "GPIO45", "GPIO13", "GPIO12", "GPIO10",
                "GPIO9", "GPIO11",
            ],
            // Header J2.
            // https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s31/esp32-s31-function-coreboard-1/user_guide.html
            Self::Esp32S31FunctionCore => &[
                "GPIO58", "GPIO61", "GPIO2", "GPIO0", "GPIO49", "GPIO47", "GPIO45", "GPIO43",
                "GPIO40", "GPIO39", "GPIO37", "GPIO35", "GPIO21", "GPIO23", "GPIO25",
                "3V3", // The right side.
                "GPIO59", "GPIO60", "GND", "GPIO3", "GPIO1", "GPIO48", "GPIO46", "GPIO44",
                "GPIO42", "GPIO38", "GPIO36", "GPIO20", "GPIO22", "GPIO24", "GPIO4",
            ],
            // The Gravity connector, whose + is an output since V1.1 of the board, the BOOT
            // button, the LED, and the amplifier, then the CAM connector in its own order.
            // https://wiki.dfrobot.com/dfr1154/ and P2 in the schematic linked there.
            Self::Dfr1154 => &[
                "3V3", "GND", "GPIO43", "GPIO44", "GPIO0", "GPIO3", "GPIO45", "GPIO46",
                "GPIO42", // The right side.
                "GPIO8", "GPIO9", "GPIO1", "GPIO2", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO15",
                "GPIO14", "GPIO16", "GPIO17", "GPIO18", "GPIO21",
            ],
        }
    }
    /// The XIAO boards share an outline and header.
    pub fn is_xiao(self) -> bool {
        matches!(self, Self::XiaoEsp32C6 | Self::XiaoEsp32S3)
    }
    /// How many of the pins are on the left.
    pub fn left_pins(self) -> usize {
        match self {
            Self::XiaoEsp32C6 | Self::XiaoEsp32S3 => 7,
            Self::Esp32P4FunctionEv => 14,
            Self::WaveshareP4Wifi6 => 17,
            Self::Esp32S31FunctionCore => 16,
            Self::Dfr1154 => 9,
        }
    }
    /// How many pins the longer side has.
    pub fn rows(self) -> usize {
        self.left_pins().max(self.pins().len() - self.left_pins())
    }
    /// Whether its USB connector is the chip's own serial port instead of UART0.
    pub fn logs_over_usb(self) -> bool {
        matches!(self, Self::Dfr1154 | Self::WaveshareP4Wifi6)
    }
    /// The GPIO that resets its ESP32-C6, if that gives the board its Wi-Fi over SDIO.
    pub fn wifi_reset(self) -> Option<u8> {
        (self == Self::WaveshareP4Wifi6).then_some(54)
    }
    /// What the board has printed next to a pin, if that is not its GPIO.
    pub fn label(self, pin: &str) -> Option<&'static str> {
        if self == Self::Dfr1154 {
            return match pin {
                "GPIO43" => Some("TX"),
                "GPIO44" => Some("RX"),
                "GPIO0" => Some("BOOT"),
                "GPIO3" => Some("LED"),
                "GPIO45" => Some("BCLK"),
                "GPIO46" => Some("LRC"),
                "GPIO42" => Some("DIN"),
                _ => None,
            };
        }
        if self == Self::WaveshareP4Wifi6 {
            return match pin {
                "GPIO7" => Some("SDA"),
                "GPIO8" => Some("SCL"),
                "GPIO37" => Some("TXD"),
                "GPIO38" => Some("RXD"),
                "GPIO53" => Some("PA"),
                "GPIO13" => Some("MCLK"),
                "GPIO12" => Some("SCLK"),
                "GPIO10" => Some("LRCK"),
                "GPIO9" => Some("DSDIN"),
                "GPIO11" => Some("ASDOUT"),
                _ => None,
            };
        }
        if !self.is_xiao() {
            return None;
        }
        let index = self.pins().iter().position(|other| *other == pin)?;
        XIAO_LABELS.get(index).copied()
    }
    /// Whether the chip can measure a voltage on this GPIO.
    pub fn has_adc(self, gpio: u8) -> bool {
        match self {
            Self::XiaoEsp32C6 => gpio <= 6,
            Self::XiaoEsp32S3 | Self::Dfr1154 => (1..=20).contains(&gpio),
            Self::Esp32P4FunctionEv | Self::WaveshareP4Wifi6 => {
                (16..=23).contains(&gpio) || (49..=54).contains(&gpio)
            }
            Self::Esp32S31FunctionCore => (42..=57).contains(&gpio),
        }
    }
    /// The pin of another board that takes this one's place: the one at the same position
    /// if both have the same header, otherwise the one with the same name.
    pub fn counterpart(self, pin: &str, other: Self) -> Option<&'static str> {
        let same_header = self.is_xiao() && other.is_xiao();
        let same = |name: &&&'static str| match (self.label(pin), other.label(name)) {
            (Some(label), Some(other)) if same_header => label == other,
            // Off the header here, so nothing on that header takes its place.
            (None, Some(_)) if same_header => false,
            _ => **name == pin,
        };
        other.pins().iter().find(same).copied()
    }
}
