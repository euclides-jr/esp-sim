# GT911 touch controller

A part for esp-emu, written to Espressif's
[Virtual Parts guide](https://github.com/espressif/esp-emulator/blob/v1.7.0/docs/guides/PARTS.md).
It works in any esp-emu board file, not only in this app:

```json
{ "parts": { "touch": { "module": "gt911.wasm", "pins": { "SCL": 9, "SDA": 8, "INT": 18, "RST": 21 } } } }
```

| Pin | |
|---|---|
| `SCL`, `SDA` | I2C |
| `INT` | optional: low for 1 ms at each measurement |
| `RST` | optional: active low |

As on the real chip, INT chooses the address when RST goes high: low is 0x5D, high is 0x14.
A pin that nothing drives reads high. Without a reset, or without INT, it is 0x5D.

The panel has 320×480 pixels unless `"params": { "width": "720", "height": "1280" }` says otherwise.

| Input | |
|---|---|
| `down:X,Y` | puts a finger on the panel |
| `move:X,Y` | moves it |
| `up` | lifts it |

While a finger is down there is a measurement every 10 ms, but only once firmware has cleared
the status register (0x814E) of the last one. A tap is therefore never lost, however short.
`state` shows `address`, `touched`, `x` and `y`.

Not modeled: more than one finger, gestures, keys, sleep and other commands (0x8040), the time
a reset takes, and any effect of the configuration, which can be written and read back.

```sh
cargo test                       # here
../../scripts/build-parts.sh     # puts gt911.wasm into assets/parts
```
