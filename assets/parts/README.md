# esp-emu parts

Component models that esp-emu runs itself, as WebAssembly. Unmodified files from Espressif's
[esp-emulator 1.7.0](https://github.com/espressif/esp-emulator/releases/tag/v1.7.0) release,
`esp-emu-1.7.0-examples.tar.gz`. License: Apache-2.0; see LICENSE.

| File | Part | Source | SHA-256 |
|---|---|---|---|
| `ads1115.wasm` | 4-channel ADC on I2C | [examples/parts/ads1115](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/ads1115) | `f274f3e02020735bb4ee642b6c86697d81d622532f6cd9a161ade0fe05b9525d` |
| `sht31.wasm` | temperature and humidity sensor | [examples/parts/sht31](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/sht31) | `a6c57b7a4d93a2e5d175e9887947bb9e5b7b02f6f21e9b026c1f24335bd336fc` |
| `tca9548a.wasm` | 8-channel I2C switch | [examples/parts/tca9548a](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/tca9548a) | `3db7a771e24dfbb67a9f64d547d40feae8b4f65f8ba40a1e42003fe2ff4a52dc` |
| `potentiometer.wasm` | knob on an ADC pin | [examples/parts/potentiometer](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/potentiometer) | `255623d2e233f18f3aa7cfa206e0811bdb98c2e740929a8f86c3ffcaea2b3a93` |
