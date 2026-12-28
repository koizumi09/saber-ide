#!/usr/bin/env bash
set -euo pipefail

# Launch the GPUI Saber IDE.
# Usage:
#   ./gpui/run.sh [project-path] [-- app-args...]

GPUI_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$GPUI_DIR/.." && pwd)"
BIN="$GPUI_DIR/target/debug/saber-ide-gpui"

build=0
if [[ "${1:-}" == "--build" ]]; then
  build=1
  shift
fi
if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  sed -n '3,7p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

if [[ $build -eq 1 ]]; then
  echo "Building saber-ide-gpui..." >&2
fi
# Cargo does an incremental no-op when sources are unchanged, so always ensure
# the binary matches the checkout before launching.
(cd "$GPUI_DIR" && cargo build -p saber-app --bin saber-ide-gpui)

# The GPUI app speaks to the Rust Saber CLI when available.
unset SABER_FOUNDRY_PYTHONPATH
if [[ -z "${SABER_CLI:-}" ]]; then
  for candidate in \
    "$REPO_DIR/../saber-foundry/target/release/saber" \
    "$REPO_DIR/../saber-foundry/target/debug/saber"; do
    if [[ -x "$candidate" ]]; then
      export SABER_CLI="$candidate"
      break
    fi
  done
fi

exec "$BIN" "$@"
