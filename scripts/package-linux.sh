#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd "$project_root"
profile=release
case "${1:-}" in
  --debug) profile=debug ;;
  "") ;;
  *) echo "Usage: $0 [--debug]" >&2; exit 2 ;;
esac
if [[ $(uname -s) != Linux ]]; then echo "This script packages Linux builds only." >&2; exit 1; fi
(
  cd examples/c6-gpio-demo
  cargo build --release --locked
  espflash save-image --chip esp32c6 --merge target/riscv32imac-unknown-none-elf/release/c6-gpio-demo target/c6-gpio-demo.bin
)
if [[ $profile == release ]]; then cargo build --release --locked --bin esp-sim; else cargo build --locked --bin esp-sim; fi
bundle="dist/esp-sim-linux-$(uname -m)-$profile"
rm -rf "$bundle"
mkdir -p "$bundle/bin" "$bundle/share/esp-sim"
cp "target/$profile/esp-sim" "$bundle/bin/esp-sim"
cp -R assets "$bundle/share/esp-sim/"
cp examples/c6-gpio-demo/target/c6-gpio-demo.bin "$bundle/share/esp-sim/demo.bin"
cp packaging/demo-circuit.json "$bundle/share/esp-sim/circuit.json"
cp packaging/run.sh "$bundle/run.sh"
cp README.md "$bundle/README.md"
chmod +x "$bundle/run.sh"
ldd "$bundle/bin/esp-sim" > "$bundle/shared-libraries.txt"
tar -C dist -czf "$bundle.tar.gz" "$(basename "$bundle")"
echo "Bundle: $project_root/$bundle.tar.gz"
echo "Launch: $project_root/$bundle/run.sh"
