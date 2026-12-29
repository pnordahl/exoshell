#!/usr/bin/env bash
set -euo pipefail

# EXOSHELL — One-Command Build & Launch Script (Godot 4.8+ Forward+ Client)
# Builds the `godot-rust` GDExtension (`exoshell-gdext-bridge`) and launches
# the controller-ready EXOSHELL vertical slice client.
#
# Usage:
#   ./scripts/play.sh                  # Build debug GDExtension and open Title/Mode Select
#   ./scripts/play.sh --release        # Build release GDExtension and open Title/Mode Select
#   ./scripts/play.sh -- --quick-start --mode=TRAINING --p1=1 --p2=2 --stage=deck_09_rainfall

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_PROFILE="debug"
EXTRA_ARGS=()

for arg in "$@"; do
  if [[ "$arg" == "--release" ]]; then
    BUILD_PROFILE="release"
  else
    EXTRA_ARGS+=("$arg")
  fi
done

echo "[EXOSHELL] Building godot-rust GDExtension (exoshell-gdext-bridge, profile=$BUILD_PROFILE)..."
if [[ "$BUILD_PROFILE" == "release" ]]; then
  (cd "$ROOT_DIR" && cargo build --release -p exoshell-gdext-bridge)
else
  (cd "$ROOT_DIR" && cargo build -p exoshell-gdext-bridge)
fi

GODOT_BIN="${GODOT_BIN:-}"
if [[ -z "$GODOT_BIN" ]]; then
  for candidate in \
    "$(command -v godot 2>/dev/null || true)" \
    "$(command -v godot4 2>/dev/null || true)" \
    "/Applications/Godot.app/Contents/MacOS/Godot" \
    "/Applications/Godot_4.8.app/Contents/MacOS/Godot"; do
    if [[ -n "$candidate" && -x "$candidate" ]]; then
      GODOT_BIN="$candidate"
      break
    fi
  done
fi

if [[ -z "$GODOT_BIN" ]]; then
  echo "[EXOSHELL] ERROR: Could not locate Godot 4.8+ binary. Set GODOT_BIN=/path/to/Godot." >&2
  exit 1
fi

if [[ ! -f "$ROOT_DIR/client/.godot/extension_list.cfg" ]]; then
  echo "[EXOSHELL] Initializing Godot 4.8 project cache..."
  "$GODOT_BIN" --headless --path "$ROOT_DIR/client" --import >/dev/null
fi

echo "[EXOSHELL] Launching Godot 4.8 Forward+ client via: $GODOT_BIN"
if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
  exec "$GODOT_BIN" --path "$ROOT_DIR/client" "${EXTRA_ARGS[@]}"
else
  exec "$GODOT_BIN" --path "$ROOT_DIR/client"
fi
