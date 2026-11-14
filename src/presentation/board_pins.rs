// Header mapping: https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/#pin-map
// Connector centers: assets/seeed/xiao-esp32c6.svg; rotate clockwise with the artwork.
pub(super) fn position(origin: (f32, f32), pin: &str) -> (f32, f32) {
    if pin == "GPIO3" {
        return (origin.0 + 240., origin.1 + 345.);
    }
    let (x, y) = match pin {
        "GPIO0" => (56.431179, 98.0784),
        "GPIO1" => (58.944271, 98.095695),
        "GPIO2" => (61.474659, 98.074944),
        "GPIO21" => (64.011963, 98.0784),
        "GPIO22" => (66.55619, 98.08532),
        "GPIO23" => (69.065826, 98.0784),
        "GPIO16" => (71.592758, 98.088181),
        "GPIO17" => (71.580101, 82.814407),
        "GPIO19" => (69.072739, 82.824196),
        "GPIO20" => (66.553314, 82.821327),
        "GPIO18" => (64.028656, 82.809517),
        "3V3" => (61.510921, 82.82563),
        "GND" => (58.985424, 82.821922),
        _ => unreachable!("validated XIAO pin"),
    };
    let scale = 240. / 23.395663;
    (
        origin.0 + 30. + (18.098331 - (y - 81.406195)) * scale,
        origin.1 + 30. + (x - 51.506439) * scale,
    )
}
pub(super) fn label(pin: &str) -> String {
    match pin {
        "GPIO0" => "D0 / GPIO0".into(),
        "GPIO1" => "D1 / GPIO1".into(),
        "GPIO2" => "D2 / GPIO2".into(),
        "GPIO21" => "D3 / GPIO21".into(),
        "GPIO22" => "D4 / GPIO22".into(),
        "GPIO23" => "D5 / GPIO23".into(),
        "GPIO16" => "D6 / GPIO16".into(),
        "GPIO17" => "D7 / GPIO17".into(),
        "GPIO19" => "D8 / GPIO19".into(),
        "GPIO20" => "D9 / GPIO20".into(),
        "GPIO18" => "D10 / GPIO18".into(),
        "3V3" => "3V3".into(),
        "GND" => "GND".into(),
        "GPIO3" => "GPIO3 (internal)".into(),
        _ => pin.into(),
    }
}
