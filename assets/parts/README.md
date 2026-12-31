# esp-emu parts

Component models that esp-emu runs itself, as WebAssembly.

## From Espressif

Unmodified files from Espressif's
[esp-emulator 1.7.0](https://github.com/espressif/esp-emulator/releases/tag/v1.7.0) release,
`esp-emu-1.7.0-examples.tar.gz`. License: Apache-2.0; see LICENSE.

| File | Part | Source | SHA-256 |
|---|---|---|---|
| `ads1115.wasm` | 4-channel ADC on I2C | [examples/parts/ads1115](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/ads1115) | `f274f3e02020735bb4ee642b6c86697d81d622532f6cd9a161ade0fe05b9525d` |
| `dht22.wasm` | temperature and humidity sensor on one wire | [examples/parts/dht22](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/dht22) | `d0f8dd10b99b39398595cf53dae6cc4b05da7f7231fa540db8d6ac5a21e90407` |
| `es8311.wasm` | audio codec on I2C and I2S | [examples/parts/es8311](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/es8311) | `d1b7c93ee6b29f29facf6c27b7ed05dcabd8c8c2d52af44460a4474bfa58c3cb` |
| `ky040.wasm` | rotary encoder | [examples/parts/ky040](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/ky040) | `3c93258b6c19b6c73e24e6e88857f256b616c85ab0703aae41d4e205764c6d6e` |
| `max98357a.wasm` | I2S amplifier | [examples/parts/max98357a](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/max98357a) | `5a985536a13da57e6025bd9f1525b159852cea45a74fff368e6aeca825ffe031` |
| `sg90.wasm` | servo | [examples/parts/sg90](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/sg90) | `49ad33efea748dccd22c05b7572297a510bd4b361c3e8d28ea8fcae327c648eb` |
| `vs1838b.wasm` | infrared remote and receiver | [examples/parts/vs1838b](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/vs1838b) | `7bdcd32d195af18e596477d1dd5a41a9d3902edbf80628073e4738e61e11857c` |
| `ws2812.wasm` | LED strip | [examples/parts/ws2812](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/ws2812) | `32a6ff963ae22012a86ceb2ca9ffaaebdfbeff5005609ae8c873afdd7b8688c6` |
| `sht31.wasm` | temperature and humidity sensor | [examples/parts/sht31](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/sht31) | `a6c57b7a4d93a2e5d175e9887947bb9e5b7b02f6f21e9b026c1f24335bd336fc` |
| `tca9548a.wasm` | 8-channel I2C switch | [examples/parts/tca9548a](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/tca9548a) | `3db7a771e24dfbb67a9f64d547d40feae8b4f65f8ba40a1e42003fe2ff4a52dc` |
| `potentiometer.wasm` | knob on an ADC pin | [examples/parts/potentiometer](https://github.com/espressif/esp-emulator/tree/v1.7.0/examples/parts/potentiometer) | `255623d2e233f18f3aa7cfa206e0811bdb98c2e740929a8f86c3ffcaea2b3a93` |

## ESP32-C6 firmware

Not a part: what the ESP32-C6 on the ESP32-P4 board runs, for its Wi-Fi. Espressif's
[ESP-Hosted 2.13.1](https://github.com/espressif/esp-hosted-mcu/tree/v2.13.1/slave), Apache-2.0,
unmodified and with its default settings, built with ESP-IDF 5.5.2, whose Wi-Fi libraries are
closed source. `scripts/build-coprocessor.sh` builds it again; the checksums then differ.

| File | Contents | SHA-256 |
|---|---|---|
| `esp-hosted-c6.bin` | merged flash image | `4b736b137cd49985a5fae7726ebbfd58b1acdb008e92128b52f12ec6c8435d95` |
| `esp-hosted-c6.elf` | its symbols, which esp-emu needs | `320a4dfa56c7e2b23725789ab7178e973bcf91b384e2762b113c3fce54cbd511` |

## Our own

Written with Espressif's part SDK (`esp-part` 1.7.0, Apache-2.0), which is compiled in. After a
change, run `scripts/build-parts.sh` and update the checksum it prints.

| File | Part | Source | SHA-256 |
|---|---|---|---|
| `gt911.wasm` | touch controller on I2C | `parts/gt911` | `2f428ad48066b77662212d406a8d5754dba175106f0309db82e50e866601dc6a` |
