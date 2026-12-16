#!/usr/bin/env bash
set -euo pipefail

# Read-only verification of a testnet deployment record produced by
# scripts/deploy_testnet.sh. No transactions are signed or submitted.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar-cli v30.x is required" >&2
  exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required to read the deployment record" >&2
  exit 1
fi

SOURCE="${STELLAR_ACCOUNT:-}"
if [[ -z "$SOURCE" ]]; then
  echo "error: set STELLAR_ACCOUNT to an existing stellar-cli identity" >&2
  exit 1
fi

DEPLOYMENTS_FILE="${DEPLOYMENTS_FILE:-$ROOT/deployments/testnet/contracts.json}"
RPC_URL="${STELLAR_TESTNET_RPC_URL:-https://soroban-testnet.stellar.org}"
NETWORK_PASSPHRASE="${STELLAR_TESTNET_NETWORK_PASSPHRASE:-Test SDF Network ; September 2015}"

CLI_GLOBAL=()
if [[ -n "${STELLAR_CONFIG_DIR:-}" ]]; then
  CLI_GLOBAL+=(--config-dir "$STELLAR_CONFIG_DIR")
fi
NETWORK_OPTS=(--rpc-url "$RPC_URL" --network-passphrase "$NETWORK_PASSPHRASE")

read_json() {
  python3 -c 'import json,sys
with open(sys.argv[1], encoding="utf-8") as f:
    data=json.load(f)
for key in sys.argv[2].split("."):
    data=data[key]
print(data)' "$DEPLOYMENTS_FILE" "$1"
}

if [[ ! -f "$DEPLOYMENTS_FILE" ]]; then
  echo "error: deployment record not found: $DEPLOYMENTS_FILE" >&2
  exit 1
fi

view() {
  local contract_id="$1"
  shift
  stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    --send=no \
    -- "$@" 2>/dev/null
}

ACCESS_MANAGER=$(read_json contracts.access_manager)
ASSET_REGISTRY=$(read_json contracts.asset_registry)
FEE_MANAGER=$(read_json contracts.fee_manager)
EMERGENCY_MANAGER=$(read_json contracts.emergency_manager)
RISK_MANAGER=$(read_json contracts.risk_manager)
STRATEGY_REGISTRY=$(read_json contracts.strategy_registry)
YIELD_DISTRIBUTOR=$(read_json contracts.yield_distributor)
STRATEGY_EXECUTOR=$(read_json contracts.strategy_executor)
TREASURY_MANAGER=$(read_json contracts.treasury_manager)
VAULT_FACTORY=$(read_json contracts.vault_factory)
ADMIN_ADDRESS=$(read_json admin_address)
VAULT_HASH=$(read_json wasm_hashes.investment_vault)
SHARE_HASH=$(read_json wasm_hashes.vault_share_token)

fail=0
check_contains() {
  local label="$1" expected="$2" actual="$3"
  if ! printf '%s\n' "$actual" | grep -q "$expected"; then
    echo "FAIL: $label (expected to contain $expected; got: $actual)" >&2
    fail=1
  else
    echo "ok: $label"
  fi
}

check_contains "access_manager.get_admin" "$ADMIN_ADDRESS" "$(view "$ACCESS_MANAGER" get_admin)"
check_contains "fee_manager.get_fee_config" "$ADMIN_ADDRESS" "$(view "$FEE_MANAGER" get_fee_config)"
check_contains "emergency_manager.is_emergency_active" "false" "$(view "$EMERGENCY_MANAGER" is_emergency_active)"
check_contains "risk_manager.get_base_limits" "max_strategy_exposure_bps" "$(view "$RISK_MANAGER" get_base_limits)"
strategy_count=$(view "$STRATEGY_REGISTRY" get_strategy_count | tr -d '"[:space:]')
if [[ "$strategy_count" =~ ^[0-9]+$ ]]; then
  echo "ok: strategy_registry.get_strategy_count ($strategy_count)"
else
  echo "FAIL: strategy_registry.get_strategy_count (expected numeric count; got: $strategy_count)" >&2
  fail=1
fi
check_contains "yield_distributor.get_pool_balance" "0" "$(view "$YIELD_DISTRIBUTOR" get_pool_balance --vault "$VAULT_FACTORY")"
check_contains "strategy_executor.get_vault_factory" "$VAULT_FACTORY" "$(view "$STRATEGY_EXECUTOR" get_vault_factory)"
check_contains "treasury_manager.get_treasury_address" "$ADMIN_ADDRESS" "$(view "$TREASURY_MANAGER" get_treasury_address)"
factory_view=$(view "$VAULT_FACTORY" get_wasm_hashes)
check_contains "vault_factory.get_wasm_hashes vault hash" "$VAULT_HASH" "$factory_view"
check_contains "vault_factory.get_wasm_hashes share hash" "$SHARE_HASH" "$factory_view"
check_contains "asset_registry.is_supported" "false" "$(view "$ASSET_REGISTRY" is_supported --asset "$VAULT_FACTORY")"

if [[ -n "${SAMPLE_VAULT:-}" ]]; then
  check_contains "investment_vault.get_asset" "${SAMPLE_ASSET:-}" "$(view "$SAMPLE_VAULT" get_asset)"
fi

if [[ "$fail" -ne 0 ]]; then
  echo "Verification failed." >&2
  exit 1
fi
echo "All read-only contract checks passed."
