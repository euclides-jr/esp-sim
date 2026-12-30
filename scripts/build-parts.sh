#!/usr/bin/env bash
# Builds our own esp-emu parts into assets/parts. Needs the wasm32-unknown-unknown target.
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
target=wasm32-unknown-unknown
for part in "$project_root"/parts/*/; do
  name=$(basename "$part")
  # Panic messages hold source paths; keep the builder's home folder out of them.
  (cd "$part" && RUSTFLAGS="--remap-path-prefix=$project_root=/esp-sim --remap-path-prefix=$HOME=/home" \
    cargo build --release --locked --target "$target")
  install -m 644 "$part/target/$target/release/$name.wasm" "$project_root/assets/parts/$name.wasm"
  (cd "$project_root/assets/parts" && sha256sum "$name.wasm")
done
