# ESP Simulator for Desktop — Project Plan

## Goal

Build a native desktop circuit simulator for ESP32 firmware, with a visual editing experience inspired by Wokwi and Velxio. Use Rust and GPUI for the app, and Espressif's `esp-emu` as the firmware execution backend. The first demo target is **ESP32-C6**.

## Product shape

The main window has a component catalog on the left, circuit canvas in the center, and properties panel on the right. A bottom panel hosts serial output, diagnostics, and later signal traces. The toolbar provides firmware selection and run, stop, and reset controls.

The canvas supports pan, zoom, selection, rotation, pin labels, and wiring. Components have visual artwork and pin anchors, while their electrical behavior is implemented by separate simulation models. Dynamic visuals include LED glow, button state, and display frames.

## Architecture

```mermaid
flowchart LR
    UI[GPUI app] --> Project[Project document]
    Project --> Runtime[Simulation coordinator]
    Runtime <--> Backend[esp-emu adapter]
    Runtime <--> Parts[Peripheral models]
    Runtime --> Views[LED state, display frames, serial]
    Views --> UI
```

Start with modules in one Cargo crate and split into workspace crates as interfaces stabilize:

- `app`: GPUI window, panels, commands, and persistence.
- `canvas`: drawing, coordinates, hit testing, and wire interactions.
- `project`: versioned document format, components, wires, and firmware paths.
- `catalog`: part metadata, artwork, pins, and configurable properties.
- `simulation`: nets, event scheduling, and peripheral models.
- `backend`: `esp-emu` process lifecycle and protocol adapter.

Keep simulation work off the UI thread. Use timestamped events and virtual time; publish snapshots to the UI at display refresh rates. Model digital nets as high, low, floating, or conflicting. Begin with digital behavior and clear simplifications for LEDs and resistors; consider analog solving later.

## Assets and licensing

Use [Wokwi Elements](https://github.com/wokwi/wokwi-elements) as the first artwork source. It is MIT licensed and provides presentation rather than simulation behavior. Adapt its SVGs for native rendering; its web components are not directly GPUI widgets.

Use [Fritzing Parts](https://github.com/fritzing/fritzing-parts) as a secondary source for SVG artwork and part metadata. Review the applicable license for each asset before importing it.

Track each imported asset's upstream URL, revision, license, attribution, and modifications. Keep artwork, pin geometry, and simulation model identifiers distinct. Avoid copying Velxio application code without accounting for its AGPLv3 or commercial licensing terms.

## Milestones

### 1. Backend feasibility spike

Use **ESP32-C6** firmware as the demo target. Initial documentation review indicates that the backend has the required integration points:

- Run a merged ESP-IDF flash image with `esp-emu --chip esp32c6 --firmware <image>`.
- `--cosim-tcp` exposes a framed protobuf protocol for host devices to watch GPIO transitions, drive pins, and participate in bus transactions. Bind to loopback for the desktop app.
- `--control-tcp` supports reset and virtual-part interaction; UART console output is available from the process, and UART input can be injected.
- Virtual parts can be provided as sandboxed WASM or implemented by the desktop app over co-simulation. The latter is the likely MVP route so UI component models remain native.
- GPIO, UART, I²C, SPI, ADC, PWM-related peripherals are listed for C6. The emulator also has example I²C/SPI parts, though the bundled board examples are not a substitute for proving our C6 workflow.

**Completed experiment:** build the small esp-hal C6 firmware sample in `examples/c6-gpio-demo`, which toggles one GPIO, reads a button GPIO, and prints state changes on UART0. Run it under `esp-emu`; connect the Rust co-simulation probe that observes the LED pin and drives/releases the button pin. Verify reset and serial capture. Save the exact emulator command, pin mapping, protocol messages, and logs here before starting the GPUI canvas.

The integration boundary should be a backend process adapter plus a co-simulation client: firmware image and chip config in; process status, console bytes, pin events, and device input commands out. Use the repository's `proto/esp_cosim.proto` and framing implementation as the source of truth rather than hand-maintaining message definitions. Keep the TCP listener on loopback.

Feasibility was first verified with esp-emu 1.0.0-rc2 (1.7.0 is now the minimum) and esp-hal 1.2.2. The Rust sample builds with esp-generate's project structure and is packaged by espflash. Force esp-println to UART for visible serial output.

### 2. GPUI canvas prototype

Create the app shell and canvas. Load one ESP32-C6 board asset and an LED; implement pan, zoom, selection, pin hit testing, and wires.

### 3. First working circuit

Load C6 firmware, run it through the backend, and show a wired external LED blinking. Display serial output and support stop and reset.

### 4. Project editing

Add save/load, component properties, undo/redo, connection validation, and clear error messages.

### 5. Peripheral expansion

Add a button and resistor, followed by an SSD1306 OLED and an I²C sensor when supported by the backend interface.

### 6. Desktop packaging

First package and document the app for Linux. Validate backend availability and GPUI behavior separately for each additional desktop OS.

## MVP acceptance criteria

A user can open a saved ESP32-C6 circuit, load firmware, watch a wired LED blink, press a simulated button that the firmware reads, inspect serial output, and save and reopen the project.

## Backend references

- [esp-emu README](https://github.com/espressif/esp-emulator): supported chips, CLI, peripheral coverage, and release platforms. Current listed native release targets include Linux x86_64/ARM64 and macOS Apple Silicon; Windows packaging remains an open platform question.
- [Virtual parts guide](https://github.com/espressif/esp-emulator/blob/main/docs/guides/PARTS.md): component models, board JSON, input commands, and example parts.
- [Host interfaces guide](https://github.com/espressif/esp-emulator/blob/main/docs/guides/HOST-INTERFACES.md): UART/control channels and the co-simulation TCP protocol.
- [Protocol definition](https://github.com/espressif/esp-emulator/tree/main/proto): protobuf schema used by the co-simulation adapter.

## Verified C6 backend spike

Validated with esp-emu 1.7.0 and esp-hal 1.2.2: firmware boots, UART prints `C6_DEMO_READY`, the Rust TCP probe observes GPIO2 toggles, and scheduled GPIO3 inputs produce `BUTTON:pressed` and `BUTTON:released`. Force `esp-println` to UART; its automatic transport otherwise hides app output in this setup. Build from the example directory so Cargo loads its target configuration.

```sh
cd examples/c6-gpio-demo
cargo build --release
espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-gpio-demo target/c6-gpio-demo.bin
esp-emu --chip esp32c6 --firmware target/c6-gpio-demo.bin --cosim-tcp 127.0.0.1:5590
```

In another terminal at the repository root, run `cargo run --bin cosim_probe`.

## Implementation status

- Milestones 1 and 3: working C6 desktop demo; user-confirmed firmware execution, blinking LED, button input, serial output, and emulator controls.
- Milestone 2: artwork, pin anchors, mouse dragging, pan/zoom, instance-based component rendering, and interactive wiring work. Wire removal uses a context menu.
- Milestone 4: save/load, automatic startup loading, firmware persistence, undo/redo work. Schema v2 now stores component instances with IDs, kinds, positions, and explicit pin connections. Version 1 layouts migrate on load. Validation rejects invalid component references, pin names, duplicate IDs/wires, self-connections, and non-finite positions.
- Milestone 5: multiple LEDs/buttons, series resistors, SSD1306 OLED, and SHT31 sensor implemented. Peripheral behavior remains deliberately scoped as documented below.
- Milestone 6: Linux preview packaging implemented. An aarch64 debug tarball was built and launched from a relocated directory on Wayland; other architectures, distributions, and OSes remain unverified.

### Current generalization boundary

Saved connections now drive displayed wires and LED/button runtime GPIO routing. Nets are traced through pin connections; missing GPIO/ground disables a part, and shorted board pins prevent Run. The GPIO selected by a circuit still has to match what firmware configures. Changes take effect when starting/resetting simulation.

The presentation now renders the component collection through kind-specific artwork views, with instance IDs for selection and movement. Validation requires one board instance named `board`; LEDs and buttons can be created and removed. Multiple LED/button instances, generic component rendering, and interactive wiring work; a broader digital/electrical net model remains. All eleven XIAO digital header GPIOs plus GND and 3V3 are now available. D3 correctly maps to GPIO21. GPIO3 remains a separately labeled internal chip terminal for compatibility with the original demo.

Pin hit testing and interactive wire creation/removal are implemented: select two pins to connect or right-click a wire and choose Remove wire. Edits are validated and undoable; simulation stops before applying changes. Multiple LED/button instances now have independent IDs, routing, and state. The catalog adds unwired LEDs/buttons; Remove selected part removes the part and its connections, with undo/redo. LED fan-out is supported and buttons sharing a GPIO combine their pressed state. A fixed 220-ohm series resistor is implemented with Wokwi artwork and persistent pin connections. Digital routing traces series resistors without calculating voltage/current or brightness; resistive networks joining board pins are explicitly rejected as requiring an analog solver. OLED and sensor I2C co-simulation are implemented; the next priorities are reliability, broader multi-component support, catalog expansion, and chip bring-up below.

## Parts run by esp-emu

The knob is Espressif's own `potentiometer.wasm` (`assets/parts`). `src/infrastructure/parts.rs` turns such components into a board file for `--cosim-board` and operates them over `--control-tcp`; everything else stays on the co-simulation socket, side by side on one chip. If the knob's SIG is on a GPIO, it must be an ADC pin, which the domain checks because esp-emu refuses to start otherwise. Knob positions and sensor readings are saved with their component (`turned`, `reading`), but are not part of undo.

The ADS1115 (`ads1115.wasm`) shows how such parts are wired to one another. The domain says what each ADC input measures (`AnalogSource`), and `parts.rs` turns a shared wire into a board-file `net` wire: on the knob's GPIO if it has one, otherwise on a number from 64. Only parts esp-emu runs can share these nets, not parts on the co-simulation socket. `cargo run --bin adc_probe` checks this with `examples/c6-adc-demo`.

Parts that need only their signal pins (servo, encoder, DHT22, LED strip, infrared receiver) share one path: `PartKind::signals` lists the pins, `Wiring::modules` carries them, and `parts.rs` picks the module. `Simulator::operate` passes on what the user does (`Action`), and `controls.rs` asks for the state of those that show something (`Shown`) 30 times a second. `cargo run --bin parts_probe` checks all five with `examples/c6-parts-demo`.

`Board` in `src/domain/board.rs` holds what differs between boards: chip, header pins, labels, and ADC pins. `Layout::change_board` moves the wires to the pins that take the place of the old ones. `cargo run --bin chips_probe` runs `examples/chips-demo` on the three other chips at once.

`Simulator::rewire` makes a running circuit follow an edit: `Parts::replace` compares the parts with those that run and plugs only the changed ones, and answers false if anything else changed, so that the UI stops the simulation. `clock.rs` pauses, steps, and slows the chip by holding its clock (`TimeClaim`) on a connection of its own, which exists only while the speed is not normal. `cargo run --bin control_probe` checks both.

Every SHT31 is Espressif's `sht31.wasm`, so that it also works behind a TCA9548A (`tca9548a.wasm`). `I2cBus` in the domain says whether a part is on the board's bus or behind a switch channel, and each channel in use becomes two part-only nets. `cargo run --bin switch_probe` checks two sensors at one address with `examples/c6-switch-demo`.

The MAX98357A and ES8311 (`max98357a.wasm`, `es8311.wasm`) take I2S sound. They need no clock pins, so the domain checks those and `parts.rs` leaves them out; `Wiring::check_sound` keeps each data pin to one part, as esp-emu does. `src/infrastructure/sound.rs` has esp-emu record each speaker into a pipe (`--part-wav`), learns the sample rate from its message log, and hands the sound to `pacat`. `cargo run --bin audio_probe` checks them with `examples/s3-audio-demo`.

Touch of the LCD (F) is our own part, `parts/gt911`, written to Espressif's guide because esp-emu has none for this chip. New chips and modules should be made this way: the model is tested without the emulator, and works in any board file. `TouchRoute` in the domain is the LCD's second connection, beside its SPI route on the co-simulation socket. `Studio::touch` turns the pointer into a pixel, back through the display's rotation, and `controls.rs` skips places a moving finger has already left. `cargo run --bin touch_probe` checks it with `examples/s3-lcd-demo`.

The next parts to add this way are listed under [Remaining steps](#remaining-steps).

## SSD1306 OLED integration

Add OLED from the catalog, connect VCC to 3V3 and GND to GND, then SDA to GPIO22/D4 and SCL to GPIO23/D5. Restart simulation with the rebuilt bundled demo firmware. It sends a static mountain-and-sun image while continuing the LED/button loop. The display supports SSD1306 display power, inverse mode, address windows, page addressing, horizontal and vertical writes. Scrolling, orientation remap, and readback are not implemented. ADDR selects address 0x3C (open or GND) or 0x3D (VCC), so a circuit can have two. The canvas module outline is a native GPUI visualization.

The firmware uses the published esp-hal 1.2.2. An earlier vendored patch worked around an I2C defect in esp-emu 1.0.0-rc2 (SR.RESP_REC stayed clear); esp-emu fixed it in 1.2.0, and the patch was removed when the minimum became 1.7.0. The application adapter sends normal protocol ACK/data replies.


End-to-end verification: `cargo run --bin oled_probe` launches esp-emu with the bundled firmware, registers a display on GPIO22/23, and requires nonblank framebuffer updates, an exact match to the embedded image, and the firmware's OLED frame marker within six seconds.

## SHT31 sensor

Add SHT31; wire VCC→3V3, GND→GND, SDA→GPIO22/D4 and SCL→GPIO23/D5. It can share these pins with the OLED because it uses address 0x44 (OLED: 0x3C). Only one fits on a bus, as this address is fixed; more go behind an I2C switch. The model is Espressif's `sht31.wasm`, which implements single-shot measurement commands, status read, reset/clear, and Sensirion CRC-8. Conversion is immediate; heating, alerts, and periodic mode are not simulated.

Canvas T−/T+ and RH−/RH+ controls update readings consumed by firmware. Initial readings are 22.5°C and 45% RH. Readings are saved with the circuit. The rebuilt demo prints temperature and humidity in hundredths on UART after verifying both CRCs.

`cargo run --bin peripheral_probe` verifies OLED image bytes and that the real C6 firmware reads a 30°C/60% sample over the same I2C bus. `cargo run --bin oled_probe` remains an OLED-only check. Model reference: https://admin.sensirion.com/media/documents/213E6A3B/63A5A569/Datasheet_SHT3x_DIS.pdf . Sensor module artwork is a native GPUI representation.

## Waveshare 3.5inch RPi LCD (F)

`src/domain/st77xx.rs` models the ST77xx command set and frame memory; a `Panel` constant describes how one module's glass is bonded (size, BGR, inversion, mirroring), so another ST77xx module needs its own constant, part kind, and artwork. `src/infrastructure/lcd.rs` maps esp-emu SPI transfers onto it. D/C is read from the pin levels carried by each transfer. The claim names clock and MOSI pads as well as CS, because HALs that drive CS as a plain GPIO cannot be routed by CS alone. Frames are limited to about 30 per second.

Command 2 registers stay locked until F0h C3h/96h, and COLMOD powers up as 18-bit, per the ST7796S datasheet. Panel bonding was inferred from Waveshare's two demos and has not been compared with a physical module. Supply is accepted on 3V3 as in Waveshare's ESP32-S3 wiring table; the XIAO 5V pin is not modeled.

`cargo run --bin lcd_probe` runs the `mipidsi` ST7796 driver from the `test-card` binary in `examples/s3-lcd-demo` in the emulator and checks orientation, colors, and ongoing updates.

Several panels can share every signal except CS. A transfer names only a chip-select slot, not a pin, so each panel has its own co-simulation connection (`lcd::attach`), and esp-emu sends it the transfers of the CS pin it claimed. `cargo run --bin displays_probe` checks two LCDs and two OLEDs with the `four-displays` binary, which drives CS as a GPIO; chip selects driven by the SPI controller are not tested with several panels.

## Wire routing

`src/presentation/wire_router.rs` is pure geometry: part rectangles and pins in, polylines and junctions out. Each wire is an A* search over 10-unit lanes plus one lane per pin, as in JointJS's manhattan router. As in libavoid, bends, crossings, and sharing a lane with another net have a price; a net may join its own wires cheaply, which forms branches. Wires are then rerouted around each other for two more passes (one pass in total while dragging). Junctions follow KiCad: a dot only where three or more branches of a net meet. No code was copied from these projects. Parts are expensive rather than impassable, so overlapping parts still get wires.

`src/presentation/part_shape.rs` holds part sizes and pins. Keep pins on an edge with labels inside, so wires never cross a part or its text. Routes are derived from the layout and are not saved; users cannot yet place bends by hand.

## Linux packaging

`scripts/package-linux.sh` builds an optimized app and firmware, then packages binaries, assets and attribution, firmware, a complete starter circuit, and `run.sh` into a Linux architecture-specific tarball. `--debug` makes a development bundle. esp-emu is an external runtime dependency; the app checks its version at every start. Resources resolve beside the installed binary (or via ESP_SIM_RESOURCE_DIR); presentation receives its asset path from the composition root.

The launcher defaults to a project directory under XDG_DATA_HOME/esp-sim and never overwrites an existing circuit. ESP_SIM_PROJECT_DIR selects another directory. A relocated aarch64 debug archive was extracted under /tmp and started on Wayland; startup circuit copying, resources, and process startup were checked. The x86_64 release bundle was run on Fedora 45 with GNOME from a path with a space and a fresh profile, also without esp-emu and with firmware for another chip. Other distributions and an aarch64 release bundle still need verification. See README.md for prerequisites and commands.

## Remaining steps

The rest is what is below and the smaller gaps. The sections under "Next development phase" hold the wider goals and acceptance criteria.

1. **Real hardware:** none of the example firmware has been run on a board here; this needs a XIAO ESP32C6 or ESP32S3 plugged in. Compare LCD colors and orientation first, which takes the S3.

Smaller known gaps:

- On the ESP32-S3, P4, and S31 only GPIO, buttons, LEDs, I2C (SHT31), and attaching knobs to every ADC pin are tested, in the emulator only; on the S3 also LCDs, OLEDs, and PWM (`examples/s3-lcd-demo`). The other parts are untested there, and no firmware reads the ADC. LCDs are no longer tested on the C6.
- The DSI panel ignores mirroring (MADCTL), and has only been compared with its driver, not with a photo of the glass. `dsi_probe` needs the p4-dev-kit project, because published esp-hal firmware with interrupts does not run on the P4 in esp-emu 1.7.0.
- Only the Waveshare P4 board has Wi-Fi (`coprocessor.rs`), tested with the p4-dev-kit project alone (`wifi_probe`). The Function EV board has the same ESP32-C6 on the same pins, but not here yet. Pausing holds the P4 and not the C6, so connections may time out. Bluetooth is untested.
- The P4 and S31 boards are drawn without artwork and without their 5 V pins.
- The ES8311's microphone hears only silence or a tone; esp-emu could feed it a WAV file (`--part-wav-in`). Sound is played on Linux only, and only at the first sample rate firmware uses, which is all esp-emu records. An amplifier's SD pin wired to 3V3 or GND counts as open. `examples/s3-audio-demo` has not run on hardware.
- The DFR1154 has only its connectors, BOOT, LED, and amplifier pins. Its light sensor (LTR-308 on GPIO8/9) does not answer, and there is no 5 V supply to wire an LCD to.
- Turning a knob pauses when the pointer leaves the window.
- Wires cannot be bent by hand.
- LEDs, buttons, OLEDs, LCDs, and parts wired to one another (a knob on an ADS1115, anything behind an I2C switch) still need a new start when they change. The first four share the co-simulation connection, which esp-emu would let register again.
- The title bar has no minimize or close button, and only GNOME has been tested.
- LCD readback and hardware scrolling are not simulated. Touch has one finger, no gestures, and ignores the configuration firmware writes; its coordinates have not been compared with a physical module in every orientation.
- The SHT31 has no ADDR pin, so it is always at 0x44. OLEDs and further switches do not work behind an I2C switch.
- Knob positions, sensor readings, and 3V3 on an ADS1115 input reach the parts just after the start, so firmware that reads at once can see a default value first.
- An ADS1115 input cannot measure a GPIO output, a button, or a resistor divider.
- PWM brightness of an LED is tested with LEDC only, not MCPWM.
- esp-hal 1.2.2 runs LEDC on the C6 at twice the asked frequency (it calculates with 40 MHz, the register selects 80 MHz). The servo example uses MCPWM instead.
- Servos and LED strips are drawn at 3V3 because the board has no 5 V pin. The servo turns at once, the strip has no DOUT, and holding a key of the remote does not repeat it.
- `examples/c6-gpio-demo` has one existing clippy warning (`chunks_exact`).

## Next development phase

### 7. Reliability and release readiness — immediate priority

- Done: a missing or old esp-emu, a failed start, and a crash stop the simulation and show the reason in the serial monitor. Still to do: malformed protocol frames.
- Done: F7 is a real chip reset, stopping reaps esp-emu, and on Linux esp-emu also stops if the app crashes or is killed. `lifecycle_probe` covers this. Still to do: the same cleanup on other systems.
- Keep Run/Stop/Reset idempotent, cancel startup retries and workers on stop, close sockets, reap processes, and prevent stale events or GPIO claims from surviving a session change.
- Per-session ports are done: esp-emu picks one and the adapter reads it from its log. Define reconnect behavior explicitly; do not resume with stale pin or peripheral state.
- Serial retention is bounded and events are handled in batches. Check that event queues are bounded too, and keep display updates coalesced so bus traffic cannot stall the UI or grow memory without limit.
- Add automated project migration/round-trip, connection validation, multi-component routing, bus peripheral, and emulator lifecycle checks. Maintain focused end-to-end firmware probes.
- Verify optimized Linux release packaging, relocated resource loading, fresh-profile startup, dependency checks, and existing-project preservation. Validate x86_64 and aarch64 builds separately and document tested distributions.
- Pin the tested backend/toolchain and check newer esp-emu versions; 1.7.0 is the current minimum.

Acceptance: repeated run/stop/reset and failure scenarios leave no orphan processes or stale UI state; automated checks pass; an optimized bundle launches and runs the complete demo outside the source checkout on each claimed platform.

### 8. Broader multi-component circuits

Existing multiple LED/button support is the baseline, not the end of this milestone.

- Verify multiple independently blinking LEDs on different GPIOs, LED fan-out, multiple buttons, shared GPIO inputs, and mixed LED/resistor/button/display/sensor projects.
- Keep state, routing, edits, undo/redo, and persistence keyed by component instance ID. Removing or rewiring one part must not change another part's state unintentionally.
- Support multiple I2C devices of the same type through configurable addresses where the real hardware supports them. Reject address collisions on the same bus; distinguish devices on separate buses using explicit bus/pad routing.
- Persist meaningful component properties: LED color, resistor value, device address, display configuration, and sensor/environment defaults. Keep transient runtime state separate from project configuration.
- Expand digital net rules for floating inputs, pull-ups/pull-downs, open-drain buses, and output contention. Identify unsupported analog circuits explicitly rather than silently treating them as ideal digital wiring.
- Add stress projects and probes covering many instances and simultaneous GPIO/I2C activity, including reset and save/reopen behavior.

Acceptance: several LEDs and other supported parts operate together from real firmware, retain independent properties after save/reopen, and produce clear diagnostics for unsupported or conflicting connections.

### 9. Component catalog expansion

- Replace the growing list of Add buttons with searchable categories, metadata, pin descriptions, editable defaults, and supported-chip/protocol information.
- Prioritize RGB LEDs and common switches/inputs, then SSD1306 variants and additional I2C sensors. Add SPI displays, rotary encoders, PWM servos, and serial devices as their backend paths are proven.
- For every new component, provide a behavior model, pin schema, property schema, artwork/anchors, attribution/license record, sample circuit, and a firmware-driven verification case.
- Keep presentation assets independent from simulation behavior. Prefer reusable open-source artwork with recorded revisions and licenses; use native visuals when appropriate.
- Show supported operations and limitations in component documentation. Do not advertise a catalog entry as functional merely because artwork exists.

Acceptance: new parts are registered through a consistent catalog/model interface, can be placed and wired without special cases in the main view, and have verified behavior with firmware.

### 10. Additional chips: ESP32-S3, ESP32-S31, ESP32-P4

Retain ESP32-C6 as the regression baseline. Track each requested chip independently; backend-advertised chip support does not establish app-level readiness.

| Target | Status | Proof |
| --- | --- | --- |
| ESP32-S3 | Done in the emulator; not on hardware | `chips_probe`: boot, UART, LED, button, SHT31, reset, save and reopen |
| ESP32-S31 | Done in the emulator; not on hardware | `chips_probe`: boot, UART, LED, button, SHT31, reset, save and reopen |
| ESP32-P4 | Done in the emulator; not on hardware | `chips_probe`: boot, UART, LED, button, SHT31, reset, save and reopen |

- Introduce chip and board definitions containing chip identity, physical pin mappings, capabilities, firmware expectations, and artwork. Keep board header labels distinct from SoC GPIO numbers.
- Persist board/chip selection in projects with migration defaults for existing C6 projects. Pass the selected chip to the backend instead of hardcoding it.
- Select compatible boards and firmware through the UI; validate GPIO availability and protocol capabilities per board/chip.
- Provide separate firmware examples, sample circuits, and repeatable smoke probes for S3, S31, and P4. Verify compiler targets, image layout, ROM/revision needs, serial transport, and co-simulation behavior rather than assuming C6 settings transfer.
- Keep chip-specific setup in infrastructure/board definitions and firmware fixtures, while reusing domain models and component renderers.
- Enable each target only after its tests pass. Record unsupported features and version requirements. Multiple simulated boards/SoCs in one project are a separate future feature, not implied by adding chip selection.

Acceptance per chip: a desktop project loads compatible firmware, boots, blinks at least one external LED, reads an input, communicates with a supported peripheral, and survives reset and save/reopen using its own verified pin map.

### Delivery order

[Remaining steps](#remaining-steps) has the current order. In general: expand multi-component properties and bus routing next, then grow the catalog on those interfaces. Bring up S3, S31, and P4 as separate verified increments; do not block useful C6 improvements on all three targets being ready. Verify release bundles after each major expansion.
