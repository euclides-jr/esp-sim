#!/usr/bin/env bash
# Builds the demo for each chip named, or for all: ./build.sh esp32s3 esp32p4 esp32s31
# The ESP32-S3 needs Espressif's Rust toolchain (espup install).
set -euo pipefail
cd "$(dirname "$0")"

for chip in "${@:-esp32s3 esp32p4 esp32s31}"; do
    for chip in $chip; do
        toolchain=stable
        target=riscv32imafc-unknown-none-elf
        if [[ $chip == esp32s3 ]]; then
            toolchain=esp
            target=xtensa-esp32s3-none-elf
            [[ -r ~/export-esp.sh ]] && source ~/export-esp.sh
        fi
        # A folder of its own, because two chips share a target.
        cargo "+$toolchain" build --release --locked --features "$chip" \
            --target "$target" --target-dir "target/$chip"
        espflash save-image --chip "$chip" --merge \
            "target/$chip/$target/release/chips-demo" "target/chips-demo-$chip.bin"
    done
done
