#!/usr/bin/env sh
set -eu
bundle_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export ESP_SIM_RESOURCE_DIR="$bundle_root/share/esp-sim"
project_dir=${ESP_SIM_PROJECT_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/esp-sim}
mkdir -p "$project_dir"
if [ ! -f "$project_dir/circuit.json" ]; then
    cp "$ESP_SIM_RESOURCE_DIR/circuit.json" "$project_dir/circuit.json"
fi
cd "$project_dir"
exec "$bundle_root/bin/esp-sim"
