#!/usr/bin/env bash
# Launch two local Godot 4.8+ windows connected via live GGPO/GGRS UDP rollback
# on loopback (127.0.0.1:7000 <-> 127.0.0.1:7001) to playtest Milestone M1 P2P.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_BIN="${GODOT_BIN:-}"

if [[ -z "$GODOT_BIN" ]]; then
  if command -v godot >/dev/null 2>&1; then
    GODOT_BIN="$(command -v godot)"
  elif command -v godot4 >/dev/null 2>&1; then
    GODOT_BIN="$(command -v godot4)"
  elif [[ -x "/Applications/Godot.app/Contents/MacOS/Godot" ]]; then
    GODOT_BIN="/Applications/Godot.app/Contents/MacOS/Godot"
  else
    echo "error: Godot 4.8+ binary not found. Set GODOT_BIN=/path/to/Godot." >&2
    exit 1
  fi
fi

PORT_P1="${1:-7000}"
PORT_P2="${2:-7001}"
INPUT_DELAY="${3:-1}"

echo "Launching EXOSHELL M1 Local UDP Rollback Test:"
echo "  P1 (VEX-09): 127.0.0.1:${PORT_P1} -> 127.0.0.1:${PORT_P2} (delay=${INPUT_DELAY}f)"
echo "  P2 (KILN-4): 127.0.0.1:${PORT_P2} -> 127.0.0.1:${PORT_P1} (delay=${INPUT_DELAY}f)"

"$GODOT_BIN" --path "$ROOT_DIR/client" --position 60,120 --resolution 920x518 -- \
  --p2p-player=0 --bind="127.0.0.1:${PORT_P1}" --remote="127.0.0.1:${PORT_P2}" --delay="${INPUT_DELAY}" &
PID_P1=$!

"$GODOT_BIN" --path "$ROOT_DIR/client" --position 1000,120 --resolution 920x518 -- \
  --p2p-player=1 --bind="127.0.0.1:${PORT_P2}" --remote="127.0.0.1:${PORT_P1}" --delay="${INPUT_DELAY}" &
PID_P2=$!

trap 'kill "$PID_P1" "$PID_P2" 2>/dev/null || true' INT TERM
wait "$PID_P1" "$PID_P2"
