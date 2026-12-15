#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is not installed" >&2
  exit 1
fi
if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar-cli v30.x is required (https://github.com/stellar/stellar-cli/releases)" >&2
  exit 1
fi

stellar contract build --locked "$@"
