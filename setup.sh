#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export FFXI_CONFIG="$HOME/Library/Application Support/Vana Crystal World/config.json"
export FFXI_NO_MODS=1
bin="$PWD/dist/Vana Crystal World.app/Contents/MacOS/vana-client"
[[ -x "$bin" ]] || { echo "Run bash build.sh first." >&2; exit 1; }
case "${1:-}" in
  preview)
    [[ -f "$FFXI_CONFIG" ]] || { echo "Configure your game folder first." >&2; exit 1; }
    exec "$bin" crystal-preview --out "$PWD/dist/preview.png" ;;
  install) game="$(dirname "$FFXI_CONFIG")/game" ;;
  *) game="${1:?Pass install, preview or the path to FINAL FANTASY XI}" ;;
esac
umask 077
python3 - "$game" "$1" <<'PY'
import json, os, pathlib, sys
config = pathlib.Path(os.environ["FFXI_CONFIG"])
directory = pathlib.Path(sys.argv[1]).expanduser().resolve()
install = sys.argv[2] == "install"
if not install:
    if not (directory / "VTABLE.DAT").is_file() or directory.name != "FINAL FANTASY XI":
        sys.exit("Choose the FINAL FANTASY XI directory containing VTABLE.DAT.")
    directory = directory.parent
config.parent.mkdir(parents=True, exist_ok=True)
if config.exists():
    if json.loads(config.read_text()).get("game_dir") != str(directory):
        sys.exit("Config points elsewhere. Move config.json aside first to preserve your settings.")
else:
    with config.open("x") as f:
        json.dump(dict(game_dir=str(directory), installed=not install, server="127.0.0.1",
                       frame_limit=60, modern_ui=False), f)
print("Using", directory)
PY
if [[ "$1" == install ]]; then
  exec "$bin"
fi
