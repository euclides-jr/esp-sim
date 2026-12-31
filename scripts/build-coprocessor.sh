#!/usr/bin/env bash
# Builds the ESP32-C6 firmware behind the Wi-Fi of the ESP32-P4 board into assets/parts.
# Needs git, podman, and the network.
set -euo pipefail
version=v2.13.1
idf=docker.io/espressif/idf:v5.5.2
assets=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../assets/parts" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
git clone --quiet --depth 1 --branch "$version" --recurse-submodules --shallow-submodules \
  https://github.com/espressif/esp-hosted-mcu "$work/src"
# The emulator needs the symbols, but not the debug information.
podman run --rm -v "$work/src:/src:Z" -w /src/slave "$idf" bash -c '
  set -e
  git config --global --add safe.directory "*"
  idf.py set-target esp32c6
  idf.py build
  idf.py merge-bin -o esp-hosted-c6.bin
  riscv32-esp-elf-strip --strip-debug -o build/esp-hosted-c6.elf build/network_adapter.elf'
cd "$assets"
install -m 644 "$work"/src/slave/build/esp-hosted-c6.{bin,elf} .
sha256sum esp-hosted-c6.{bin,elf}
