#!/usr/bin/env bash
set -euo pipefail

# Build the test-only MockStrategyAdapter Wasm used by extended testnet
# verification. This is not a production or external DeFi integration.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar-cli v30.x is required" >&2
  exit 1
fi

OUT_DIR="${TEST_ADAPTER_OUT_DIR:-$ROOT/target/test-adapter}"
mkdir -p "$OUT_DIR"

stellar contract build --locked --package rehoboth-test-utils --out-dir "$OUT_DIR"

# The CLI also emits the test-only Wasm into the standard release artifact
# directory. Remove it so scripts/build.sh still produces only the 12
# deployable production contract artifacts.
rm -f "$ROOT/target/wasm32v1-none/release/rehoboth_test_utils.wasm"

WASM="$OUT_DIR/rehoboth_test_utils.wasm"
if [[ ! -s "$WASM" ]]; then
  echo "error: expected test adapter Wasm not found: $WASM" >&2
  exit 1
fi

echo "Test-only strategy adapter Wasm: $WASM"
