#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
python3 "$ROOT_DIR/tools/qa-sim/lint_fighter.py" --fighter sister-null
python3 "$ROOT_DIR/tools/art-pipeline/verify_manifest.py" --fighter sister-null
