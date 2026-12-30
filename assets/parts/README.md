# esp-emu parts

Component models that esp-emu runs itself, as WebAssembly. Unmodified files from Espressif's
[esp-emulator 1.7.0](https://github.com/espressif/esp-emulator/releases/tag/v1.7.0) release,
`esp-emu-1.7.0-examples.tar.gz`. License: Apache-2.0; see LICENSE.

| File | Part | Source | SHA-256 |
|---|---|---|---|
| `ads1115.wasm` | 4-channel ADC on I2C | [examples/parts/ads1115](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/ads1115) | `f274f3e02020735bb4ee642b6c86697d81d622532f6cd9a161ade0fe05b9525d` |
| `potentiometer.wasm` | knob on an ADC pin | [examples/parts/potentiometer](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/potentiometer) | `255623d2e233f18f3aa7cfa206e0811bdb98c2e740929a8f86c3ffcaea2b3a93` |
