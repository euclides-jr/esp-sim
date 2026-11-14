# ESP Studio

Native Rust/GPUI circuit demo for ESP32-C6, using an external esp-emu process.
Linux Wayland is the current desktop target.

## Development

Install Rust stable, the `riscv32imac-unknown-none-elf` target, espflash, and
esp-emu 1.0.0-rc2 with `--cosim-tcp` support. GPUI also needs your distribution's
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
cargo run --bin esp-sim
```

The app loads `circuit.json` from the working directory. Ctrl+S saves; Ctrl+O
reopens it. F5 runs, F6 stops, and F7 restarts the selected firmware. The Firmware
button selects a merged C6 flash image. Middle-drag pans, wheel zooms, and parts
can be dragged. Click two pin markers to wire them; right-click a wire to remove
it. Ctrl+Z/Ctrl+Shift+Z undo/redo edits.

## Linux bundle

```sh
./scripts/package-linux.sh             # optimized bundle
./scripts/package-linux.sh --debug     # faster development bundle
```

The resulting `dist/esp-sim-linux-<architecture>-<profile>.tar.gz` includes the
app, artwork/license files, demo firmware, and a fully wired starter circuit.
Extract it and run `./run.sh`. esp-emu must be installed separately on PATH.
The launcher checks its co-simulation capability. No Rust toolchain is needed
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
- OLED: VCC→3V3, GND→GND, SDA→GPIO22/D4, SCL→GPIO23/D5, address 0x3C.
- SHT31: same power and I2C pins, address 0x44. Its canvas controls adjust
  temperature/humidity; readings are session controls and are not saved.

The demo firmware draws a mountain image, toggles the LED, reads the button,
and prints sensor values in hundredths. GPIO3 is not a XIAO header pin; it is
shown separately for compatibility with the original firmware fixture.

The standalone firmware uses an optional, documented `esp-emu-rc2` compatibility
patch in vendored esp-hal. Hardware builds should use `--no-default-features`.
See `vendor/esp-hal/ESP-SIM-PATCH.md`. Resistors support digital series
connectivity only; voltage/current and LED brightness are not simulated.

Stop any active simulation before running `cargo run --bin peripheral_probe`,
which checks OLED image bytes and sensor readings with the real emulator.
The backend currently uses fixed loopback TCP port 5590, so only one simulation
should run at a time.

Artwork attribution and licenses are included in `assets/wokwi` and
`assets/seeed`. See PLAN.md for progress and AGENTS.md for development guidance.
