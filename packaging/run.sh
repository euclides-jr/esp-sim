#!/usr/bin/env sh
set -eu
bundle_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if ! command -v esp-emu >/dev/null 2>&1; then
    echo "esp-emu is required on PATH. Install 1.0.0-rc2 or newer with --cosim-tcp support." >&2
    exit 1
fi
backend_help=$(esp-emu --help 2>&1)
case "$backend_help" in
  *--cosim-tcp*) ;;
  *) echo "This esp-emu build lacks --cosim-tcp. Update esp-emu before running the demo." >&2; exit 1 ;;
esac
export ESP_SIM_RESOURCE_DIR="$bundle_root/share/esp-sim"
project_dir=${ESP_SIM_PROJECT_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/esp-sim}
mkdir -p "$project_dir"
if [ ! -f "$project_dir/circuit.json" ]; then
    cp "$ESP_SIM_RESOURCE_DIR/circuit.json" "$project_dir/circuit.json"
fi
cd "$project_dir"
exec "$bundle_root/bin/esp-sim"
