# ESP Studio

Native Rust/GPUI circuit demo for ESP32-C6, using an external esp-emu process.
Linux Wayland is the current desktop target.

## Development

Install Rust stable, the `riscv32imac-unknown-none-elf` target, espflash, and
esp-emu 1.7.0 or newer. GPUI also needs your distribution's
Wayland, xkbcommon (including xkbcommon-x11), fontconfig, FreeType, and Vulkan
development/runtime libraries. This repository's `native-libs` symlinks work
around missing xkbcommon development symlinks on the development machine;
installing the development packages is preferable on a new machine.

Build the bundled firmware:

```sh
cd examples/c6-gpio-demo
cargo build --release --locked
espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-gpio-demo target/c6-gpio-demo.bin
cd ../..
cargo run
```

The app loads `circuit.json` from the working directory. Ctrl+S saves, including
knob positions and sensor readings; Ctrl+O reopens it. F5 runs, F6 stops, and F7 resets the chip as a
board's reset button does: flash contents, latched buttons and display pictures stay.
If the firmware file changed since the start, F7 loads the new one instead. F8 pauses
and resumes, F9 pauses and then runs 10 ms at a time, and the Speed button goes through 100, 50, 10 and
1 % of real time. Servos, encoders, sensors, knobs, LED strips, and remotes can be added, rewired, and
removed while the firmware runs; other changes stop the simulation. The Firmware
button selects a merged C6 flash image. Middle-drag pans, wheel zooms, and parts
can be dragged. Click two pin markers to wire them; right-click a wire to remove
it. Ctrl+Z/Ctrl+Shift+Z undo/redo edits. Wires route themselves
around parts: each net has its own color (3V3 red, GND gray), a dot marks where a net
branches, and a hop marks wires that cross without connecting. Drag the window edges or corners to resize
it, drag the title bar to move it, and double-click the title bar to maximize or
restore it.

## Linux bundle

```sh
./scripts/package-linux.sh             # optimized bundle
./scripts/package-linux.sh --debug     # faster development bundle
```

The resulting `dist/esp-sim-linux-<architecture>-<profile>.tar.gz` includes the
app, artwork/license files, demo firmware, and a fully wired starter circuit.
Extract it and run `./run.sh`. esp-emu must be installed separately on PATH.
The app checks that it is version 1.7.0 or newer. No Rust toolchain is needed
at runtime; system graphics and shared libraries are still required. The
archive targets the build machine's architecture and compatible Linux systems;
it is not an AppImage or a cross-distribution static binary.

The launcher stores `circuit.json` in `$XDG_DATA_HOME/esp-sim` (normally
`~/.local/share/esp-sim`). An existing circuit is never overwritten. To use a
separate project directory:

```sh
ESP_SIM_PROJECT_DIR=/path/to/project ./run.sh
```

The app finds bundled assets/firmware beside its installed binary. The launcher
also sets `ESP_SIM_RESOURCE_DIR` explicitly. Repository runs continue to use the
source assets and firmware build.

## Demo circuit

- LED on GPIO2 through a 220 Ω series resistor; button on internal GPIO3.
- Second LED and resistor on GPIO21/D3, faded by the LEDC peripheral.
- Knob: VCC→3V3, GND→GND, SIG→GPIO0/D0. Drag it up or down, or scroll on it, to turn it.
- OLED: VCC→3V3, GND→GND, SDA→GPIO22/D4, SCL→GPIO23/D5, address 0x3C.
  A second one can share the pins at 0x3D, with ADDR wired to VCC.
- SHT31: same power and I2C pins, address 0x44, one per bus. Its canvas controls adjust
  temperature/humidity.

The demo firmware draws a mountain image, toggles the LED, reads the button, and
prints the knob's voltage and the sensor values in hundredths. GPIO3 is not a XIAO header pin; it is
shown separately for compatibility with the original firmware fixture.

The firmware uses the published esp-hal, so the same build runs in the simulator and
on hardware. Resistors support digital series connectivity only; voltage and current are not simulated.
LEDs and the LCD backlight dim with the PWM of the LEDC or MCPWM peripherals.

## Waveshare 3.5inch RPi LCD (F)

"Add 3.5 LCD (F)" places the 320×480 IPS panel with its ST7796S controller. Wire
VCC→3V3 and GND→GND, then SCLK, MOSI, CS and DC to any GPIOs. RST is optional (the
module pulls it up). BL must be driven high: the module pulls it low, so an unwired
backlight stays dark.

For touch, wire TP_SDA and TP_SCL to two more GPIOs; TP_INT and TP_RST are optional, and
TP_RST may share the panel's RST. While firmware runs, the mouse is then a finger on the
glass: click to tap, hold, or drag. When stopped, or without these wires, dragging the glass
moves the part. The GT911 controller has address 0x5D if firmware holds TP_INT low when the
reset ends, or if TP_INT or TP_RST is not wired, and 0x14 if TP_INT is high. It knows one
finger and no gestures; see `parts/gt911`.

`examples/s3-lcd-demo` runs a small Slint stopwatch (`ui/app.slint`) through the
`mipidsi` driver on a XIAO ESP32S3 and includes a wired circuit (BL=D0, CS=D1, RST=D2, DC=D3, SCLK=D8, MOSI=D10, TP_SDA=D4, TP_SCL=D5, TP_INT=D7, TP_RST=D2, push button D9→GND). Press the button on its
screen, or hold the canvas button with the left mouse button; right-click latches that one down. A press starts
or stops the stopwatch and a one-second hold resets it. Building it needs Espressif's Rust
toolchain (`espup install`):

```sh
cd examples/s3-lcd-demo
. ~/export-esp.sh
cargo build --release --locked
espflash save-image --chip esp32s3 --merge target/xtensa-esp32s3-none-elf/release/s3-lcd-demo target/s3-lcd-demo.bin
espflash save-image --chip esp32s3 --merge target/xtensa-esp32s3-none-elf/release/test-card target/test-card.bin
../../target/debug/esp-sim   # after `cargo build --bin esp-sim` in the repository root
```

Write to the panel with write-only SPI (see `src/lcd.rs`). Full-duplex writes, such as
esp-hal's `Spi::write`, also read, and the emulator pauses for an answer to each one:
this app ran at about half of real time that way.

Firmware that waits by spinning, as `Delay` does, also slows the emulator down: at the
ESP32-S3's 240 MHz to about 60 % of real time. The stopwatch sleeps until a timer interrupt
instead (`src/ticker.rs`); `test-card` does not.

As on the real panel, firmware must select BGR order and inverted colors, and flip
horizontally (MADCTL MX, or SS in register B6h after unlocking it); otherwise colors
or orientation look wrong. Display readback, hardware scrolling,
partial/idle modes, and gamma are not simulated. `cargo run --bin lcd_probe` checks the picture end to end using the
example's second binary, `test-card`, and `cargo run --bin touch_probe` checks touch with the stopwatch.

Several LCDs can share every signal except CS, which each needs for itself. The third
binary, `four-displays`, drives two LCDs and two OLEDs at once; `cargo run --bin
displays_probe` checks it. Its circuit is wide, so zoom out with the wheel:

```sh
cd examples/s3-lcd-demo
espflash save-image --chip esp32s3 --merge target/xtensa-esp32s3-none-elf/release/four-displays target/four-displays.bin
cd four-displays
../../../target/debug/esp-sim
```

## Waveshare 5-DSI-TOUCH-A

"Add 5 DSI Touch" places the 720×1280 panel with its HX8394 controller, for the MIPI DSI host
of the ESP32-P4. Wire VCC→3V3, GND→GND, and DSI to the DSI pin of a P4 board, which stands for
the whole ribbon cable. SDA and SCL carry the backlight controller (0x45) and the GT911 touch
controller; without them the panel stays dark and feels nothing. On the Waveshare board they
are GPIO7 and GPIO8.

The panel shows a 720×1280 stream in RGB565 or RGB888 on virtual channel 0, once firmware has
taken it out of sleep, turned it on, and set the backlight. A stream of another size is
reported in the log. The other setup commands (voltages, timing, gamma, mirroring) are accepted
and ignored, so a mistake in those only shows on hardware, and reads are answered with zeros. A
chip has one DSI host, so a circuit has one panel.

Firmware built with esp-hal 1.2 hangs at its first interrupt in esp-emu 1.7.0 on the P4, whose
interrupt status registers always read zero there. The P4 dev kit project works around that in
its copy of esp-hal; see `simulator/README.md` there. With that project beside this one and
its firmware built with `simulator/build.sh`, `cargo run --bin dsi_probe` checks the picture,
touch, and a chip reset end to end.

## Rotating a display

Select an LCD, DSI panel, or OLED and press `R`, or click "Rotate" in the properties, to turn it a
quarter clockwise. This turns the module as if by hand: pins, wires, and picture turn
together, and a running simulation goes on. Touch follows the picture. Firmware for a landscape screen therefore has
to draw in landscape itself, as on hardware. The angle is saved with the circuit.

## ADS1115 external ADC

"Add ADS1115" places a four-channel 16-bit ADC. Wire VCC→3V3, GND→GND, and SCL and SDA to
any two GPIOs. ADDR sets the address: open or GND is 0x48, VCC 0x49, SDA 0x4A, SCL 0x4B,
so up to four can share a bus. An input measures a knob wired to it, 3V3 or GND, and
reads 0 V when open. A knob's SIG can go to an input, to an ADC pin of the chip, or to
both. GPIO outputs cannot be measured, and buttons on an input have no effect.

`examples/c6-adc-demo` prints all four inputs whenever one changes. Its circuit has two
knobs, on A0 and A1, and 3V3 on A2:

```sh
cd examples/c6-adc-demo
cargo build --release --locked
espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-adc-demo target/c6-adc-demo.bin
../../target/debug/esp-sim   # after `cargo build --bin esp-sim` in the repository root
```

A conversion takes no time in the simulator, and the comparator (ALERT/RDY pin) is not
simulated. `cargo run --bin adc_probe` checks the readings end to end.

## TCA9548A I2C switch

"Add I2C switch" places an eight-channel switch, for parts that have the same address.
Wire VCC→3V3, GND→GND, and SCL and SDA to any two GPIOs, then a part's SCL and SDA to
SCn and SDn of a channel. The address is 0x70, plus 1, 2 and 4 for A0, A1 and A2 at VCC.
SHT31s and ADS1115s work behind a channel; OLEDs and further switches do not. As on a
real one, every channel starts closed: firmware writes a byte with a bit for each channel
to open. The reset pin is not simulated.

`examples/c6-switch-demo` lists the addresses on each channel, then prints the readings
of two SHT31s, both at 0x44, whenever one changes:

```sh
cd examples/c6-switch-demo
cargo build --release --locked
espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-switch-demo target/c6-switch-demo.bin
../../target/debug/esp-sim   # after `cargo build --bin esp-sim` in the repository root
```

`cargo run --bin switch_probe` checks it end to end.

`cargo run --bin peripheral_probe` checks OLED image bytes and sensor readings with
the real emulator, and `cargo run --bin lifecycle_probe` checks chip reset, two
simulations side by side, and that a killed app leaves no emulator behind. Each simulation gets its own port, so several windows and
probes can run at once.

Artwork attribution and licenses are included in `assets/wokwi` and
`assets/seeed`, and those of the bundled esp-emu parts in `assets/parts`. See PLAN.md for progress and AGENTS.md for development guidance.

## Servo, encoder, DHT22, LED strip, and infrared remote

These need power (VCC→3V3, GND→GND) and their signal pins, each on a GPIO of its own:

| Part | Signals | On the canvas |
| --- | --- | --- |
| Servo SG90 | SIG | The horn turns: a 1 ms pulse is 0°, 2 ms is 180° |
| Rotary encoder KY-040 | CLK, DT, SW (optional) | Drag or scroll the knob, hold Push |
| DHT22 | DATA | T and RH buttons set the air; saved with the project |
| WS2812 strip | DIN | Shows as many pixels as the firmware sends |
| VS1838B with remote | OUT | Click a key to send its NEC code |

They are drawn at 3V3 because the board here has no 5 V pin. On hardware, power a servo
and a strip from 5 V instead.

`examples/c6-parts-demo` uses all five. The encoder turns the servo by 10° a click and Push
centers it; the digits on the remote light that many LEDs; the DHT22 is read every two
seconds:

```sh
cd examples/c6-parts-demo
cargo build --release --locked
espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-parts-demo target/c6-parts-demo.bin
```

Then open its `circuit.json` in ESP Studio and press F5. The end-to-end check is
`cargo run --bin parts_probe`.

## Sound: MAX98357A and ES8311

"Add amplifier" places a MAX98357A. Wire VCC→3V3, GND→GND, and BCLK, LRC, and DIN to the
GPIOs firmware uses for I2S. It shows the pitch and level of what its speaker plays. SD is
optional: a GPIO that is low shuts it down, high plays the left channel, and open plays the
mix of both. GAIN is not simulated, and neither is SD wired straight to 3V3 or GND, which
counts as open.

"Add audio codec" places an ES8311, a speaker and a microphone in one. Wire SCL and SDA,
SCLK, LRCK, and DSDIN (what it plays), ASDOUT (what it hears), or both. MCLK is optional
here; whether hardware needs it depends on how firmware sets the codec up. CE sets the
address: open or GND is 0x18, VCC 0x19. PA is the enable pin of the amplifier behind the
codec, on if open. Its three buttons choose what the microphone hears: silence or a tone.

The computer plays what the speakers make, through `pacat` (package `pulseaudio-utils` on
Fedora and Debian; it also works with PipeWire). "Sound on" at the top turns that off. Below full
speed there are gaps in the sound. Adding or rewiring a speaker needs a new start, unlike
the other parts esp-emu runs. If firmware changes the sample rate while it runs, only sound at
the first one is played; the log says so.

Only one part can use each I2S data pin, so two amplifiers cannot form a stereo pair.

`examples/s3-audio-demo` plays a chord on the amplifier, and plays back on the codec what
its microphone hears. Building it needs Espressif's Rust toolchain (`espup install`):

```sh
cd examples/s3-audio-demo
. ~/export-esp.sh
cargo build --release --locked
espflash save-image --chip esp32s3 --merge target/xtensa-esp32s3-none-elf/release/s3-audio-demo target/s3-audio-demo.bin
../../target/debug/esp-sim   # after `cargo build --bin esp-sim` in the repository root
```

`cargo run --bin audio_probe` checks it end to end.

## Other boards and chips

Select the board on the canvas to put another one in its place:

| Board | Chip | Knobs (ADC) on |
| --- | --- | --- |
| XIAO ESP32C6 | ESP32-C6 | GPIO0–GPIO3 |
| XIAO ESP32S3 | ESP32-S3 | GPIO1–GPIO9 |
| ESP32-P4 Function EV Board | ESP32-P4 | GPIO20–GPIO23, GPIO53, GPIO54 |
| Waveshare ESP32-P4-WIFI6-DEV-KIT | ESP32-P4 | GPIO20–GPIO23, GPIO53, GPIO54 |
| ESP32-S31-Function-CoreBoard-1 | ESP32-S31 | GPIO42–GPIO49 |
| DFRobot DFR1154 | ESP32-S3 | GPIO1–GPIO9, GPIO14–GPIO18 |

Wires move to the matching pins: the same place on the header between the two XIAO boards,
the same GPIO otherwise. Wires without a matching pin are removed, and undo brings them
back. Firmware has to be built for the chip, so select one with the Firmware button.

The DFR1154 has its CAM connector on the right, for use as GPIO without the camera, and
Gravity (3V3, GND, TX, RX), BOOT, LED, and the amplifier's BCLK, LRC, and DIN on the left.
These have no part of their own: wire a button from BOOT to GND, an LED to LED, or a
MAX98357A to the last three. The camera, microphone, SD card, infrared light, and light
sensor are not simulated. The log shows its USB port, as on hardware, so
anything firmware prints to UART0 is missing. 3V3 stands in for the separate 5 V supply
a real LCD (F) needs.

The Waveshare P4 board has its DISPLAY connector as the pin DSI, and the pins of its audio
codec on the right, for an ES8311 part; the codec's amplifier is on GPIO53. Its log is that of
the USB port, too. Its camera, SD card, and Ethernet are not simulated.

Its Wi-Fi is: a second esp-emu runs the board's ESP32-C6 with Espressif's ESP-Hosted firmware.
Have the firmware join `ESP-Studio` with the password `esp-studio`. It gets the address 10.0.2.2
and reaches the internet and your local network through this computer, which is 10.0.2.1 to it.
**What it sends there is real.** Nothing can connect to the firmware from outside, and a local
network that itself uses 10.0.2.x is out of reach. With the P4 dev kit project beside this one,
as for the DSI panel, `cargo run --bin wifi_probe` checks joining, also after a chip reset.

`examples/chips-demo` blinks an LED, reads a button, and reads an SHT31 on the last three.
The ESP32-S3 needs Espressif's Rust toolchain (`espup install`); the others use stable Rust:

```sh
examples/chips-demo/build.sh            # or only some: build.sh esp32p4
cd examples/chips-demo/esp32p4
cargo run --manifest-path ../../../Cargo.toml
```

The end-to-end check of all three is `cargo run --bin chips_probe`. These chips have only
been tested in the emulator, with the parts named here; on the ESP32-S3 also with LCDs and
OLEDs, by `examples/s3-lcd-demo`.
