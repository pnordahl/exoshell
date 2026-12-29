#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
python3 "$ROOT_DIR/tools/qa-sim/lint_fighter.py" --fighter kiln-4
python3 "$ROOT_DIR/tools/art-pipeline/verify_manifest.py" --fighter kiln-4
