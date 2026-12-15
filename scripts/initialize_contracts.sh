#!/usr/bin/env bash
set -euo pipefail

# Performs testnet bootstrap wiring after scripts/deploy_testnet.sh:
# - wires StrategyExecutor to the VaultFactory (one-time admin call)
# - grants the operational roles to ROLE_HOLDER (defaults to the admin identity)
# This script is testnet-only and never accepts or stores secret keys.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

NETWORK_NAME="${STELLAR_NETWORK:-testnet}"
if [[ "$NETWORK_NAME" != "testnet" ]]; then
  echo "error: this script only targets testnet" >&2
  exit 1
fi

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
  echo "error: set STELLAR_ACCOUNT to the name of the funded admin identity" >&2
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

ACCESS_MANAGER=$(read_json contracts.access_manager)
STRATEGY_EXECUTOR=$(read_json contracts.strategy_executor)
VAULT_FACTORY=$(read_json contracts.vault_factory)
ADMIN_ADDRESS=$(read_json admin_address)
ROLE_HOLDER="${ROLE_HOLDER:-$ADMIN_ADDRESS}"

invoke() {
  local contract_id="$1"
  shift
  stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    -- "$@"
}

invoke_view() {
  local contract_id="$1"
  shift
  stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    --send=no \
    -- "$@"
}

ROLE_NAMES=(Admin VaultManager StrategyManager RiskManager EmergencyAdmin FeeManager TreasuryManager YieldManager AssetManager Operator)
for role in 1 2 3 4 5 6 7 8 9; do
  has_role_out=$(invoke_view "$ACCESS_MANAGER" has_role --account "$ROLE_HOLDER" --role "$role")
  if printf '%s\n' "$has_role_out" | grep -q 'true'; then
    echo "role ${ROLE_NAMES[$role]} already granted to $ROLE_HOLDER"
  else
    echo "granting role ${ROLE_NAMES[$role]} to $ROLE_HOLDER"
    invoke "$ACCESS_MANAGER" grant_role --caller "$ADMIN_ADDRESS" --role "$role" --account "$ROLE_HOLDER" >/dev/null
  fi
done

factory_out=$(invoke_view "$STRATEGY_EXECUTOR" get_vault_factory)
if printf '%s\n' "$factory_out" | grep -q "$VAULT_FACTORY"; then
  echo "strategy_executor vault factory already set"
else
  echo "wiring strategy_executor vault factory"
  invoke "$STRATEGY_EXECUTOR" set_vault_factory --caller "$ADMIN_ADDRESS" --factory "$VAULT_FACTORY" >/dev/null
fi

echo "Initialization complete for $DEPLOYMENTS_FILE"
