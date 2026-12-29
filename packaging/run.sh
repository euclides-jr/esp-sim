#!/usr/bin/env sh
set -eu
min_version=1.7.0
bundle_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if ! command -v esp-emu >/dev/null 2>&1; then
    echo "esp-emu is required on PATH. Install $min_version or newer." >&2
    exit 1
fi
version=$(esp-emu --version 2>/dev/null | sed -n 's/^esp-emu \([0-9][0-9.]*\).*/\1/p')
oldest=$(printf '%s\n' "$min_version" "${version:-0}" | sort -V | head -n 1)
if [ "$oldest" != "$min_version" ]; then
    echo "esp-emu $min_version or newer is required; found ${version:-an unknown version}." >&2
    exit 1
fi
export ESP_SIM_RESOURCE_DIR="$bundle_root/share/esp-sim"
project_dir=${ESP_SIM_PROJECT_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/esp-sim}
mkdir -p "$project_dir"
if [ ! -f "$project_dir/circuit.json" ]; then
    cp "$ESP_SIM_RESOURCE_DIR/circuit.json" "$project_dir/circuit.json"
fi
cd "$project_dir"
exec "$bundle_root/bin/esp-sim"
