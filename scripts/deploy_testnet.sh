#!/usr/bin/env bash
set -euo pipefail

# Deploys the RehobothWealth contracts to Stellar Testnet only.
# Never pass a secret key on the command line or store one in this repository.
# The signer must already exist as a stellar-cli identity (see docs/DEPLOYMENT.md).

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

NETWORK_NAME="${STELLAR_NETWORK:-testnet}"
if [[ "$NETWORK_NAME" != "testnet" ]]; then
  echo "error: this script only targets testnet; mainnet deployment requires explicit approval and a separate procedure" >&2
  exit 1
fi

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar-cli v30.x is required" >&2
  exit 1
fi

SOURCE="${STELLAR_ACCOUNT:-}"
if [[ -z "$SOURCE" ]]; then
  echo "error: set STELLAR_ACCOUNT to the name of an existing, funded stellar-cli identity" >&2
  exit 1
fi

RPC_URL="${STELLAR_TESTNET_RPC_URL:-https://soroban-testnet.stellar.org}"
NETWORK_PASSPHRASE="${STELLAR_TESTNET_NETWORK_PASSPHRASE:-Test SDF Network ; September 2015}"
WASM_DIR="${WASM_DIR:-$ROOT/target/wasm32v1-none/release}"
OUTPUT_JSON="${OUTPUT_JSON:-$ROOT/deployments/testnet/contracts.json}"

CLI_GLOBAL=()
if [[ -n "${STELLAR_CONFIG_DIR:-}" ]]; then
  CLI_GLOBAL+=(--config-dir "$STELLAR_CONFIG_DIR")
fi
NETWORK_OPTS=(--rpc-url "$RPC_URL" --network-passphrase "$NETWORK_PASSPHRASE")

if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
  "$ROOT/scripts/build.sh"
fi

for name in access_manager asset_registry fee_manager emergency_manager risk_manager \
  strategy_registry yield_distributor strategy_executor treasury_manager \
  investment_vault vault_share_token vault_factory; do
  if [[ ! -f "$WASM_DIR/${name}.wasm" ]]; then
    echo "error: missing $WASM_DIR/${name}.wasm" >&2
    exit 1
  fi
done

SOURCE_PUBLIC_KEY=$(stellar "${CLI_GLOBAL[@]}" keys public-key "$SOURCE")
ADMIN_ADDRESS="${ADMIN_ADDRESS:-$SOURCE_PUBLIC_KEY}"
FEE_RECIPIENT="${FEE_RECIPIENT:-$ADMIN_ADDRESS}"
TREASURY_ADDRESS="${TREASURY_ADDRESS:-$ADMIN_ADDRESS}"

if [[ -z "$ADMIN_ADDRESS" ]]; then
  echo "error: could not resolve admin address" >&2
  exit 1
fi

extract_contract_id() {
  grep -oE 'C[A-Z2-7]{55}' | tail -n 1
}

extract_wasm_hash() {
  grep -oE '[0-9a-fA-F]{64}' | tail -n 1
}

deploy_contract() {
  local name="$1"
  shift
  local output id
  echo "Deploying $name..." >&2
  if ! output=$(stellar "${CLI_GLOBAL[@]}" contract deploy \
    --wasm "$WASM_DIR/${name}.wasm" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    -- "$@"); then
    echo "error: failed to deploy $name" >&2
    exit 1
  fi
  id=$(printf '%s\n' "$output" | extract_contract_id)
  if [[ -z "$id" ]]; then
    echo "error: could not parse contract ID for $name" >&2
    exit 1
  fi
  printf '%s\n' "$id"
}

upload_wasm() {
  local name="$1"
  local output hash
  echo "Uploading $name wasm..." >&2
  if ! output=$(stellar "${CLI_GLOBAL[@]}" contract upload \
    --wasm "$WASM_DIR/${name}.wasm" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}"); then
    echo "error: failed to upload $name wasm" >&2
    exit 1
  fi
  hash=$(printf '%s\n' "$output" | extract_wasm_hash)
  if [[ -z "$hash" ]]; then
    echo "error: could not parse wasm hash for $name" >&2
    exit 1
  fi
  printf '%s\n' "$hash"
}

ACCESS_MANAGER=$(deploy_contract access_manager --admin "$ADMIN_ADDRESS")
ASSET_REGISTRY=$(deploy_contract asset_registry --access_manager "$ACCESS_MANAGER")
FEE_MANAGER=$(deploy_contract fee_manager --access_manager "$ACCESS_MANAGER" --initial_fee_recipient "$FEE_RECIPIENT")
EMERGENCY_MANAGER=$(deploy_contract emergency_manager --access_manager "$ACCESS_MANAGER")
RISK_MANAGER=$(deploy_contract risk_manager --access_manager "$ACCESS_MANAGER")
STRATEGY_REGISTRY=$(deploy_contract strategy_registry --access_manager "$ACCESS_MANAGER" --asset_registry "$ASSET_REGISTRY")
YIELD_DISTRIBUTOR=$(deploy_contract yield_distributor --access_manager "$ACCESS_MANAGER" --asset_registry "$ASSET_REGISTRY")
STRATEGY_EXECUTOR=$(deploy_contract strategy_executor \
  --access_manager "$ACCESS_MANAGER" \
  --asset_registry "$ASSET_REGISTRY" \
  --risk_manager "$RISK_MANAGER" \
  --emergency_manager "$EMERGENCY_MANAGER" \
  --strategy_registry "$STRATEGY_REGISTRY")
TREASURY_MANAGER=$(deploy_contract treasury_manager \
  --access_manager "$ACCESS_MANAGER" \
  --asset_registry "$ASSET_REGISTRY" \
  --treasury_address "$TREASURY_ADDRESS")

VAULT_WASM_HASH=$(upload_wasm investment_vault)
SHARE_TOKEN_WASM_HASH=$(upload_wasm vault_share_token)

VAULT_FACTORY=$(deploy_contract vault_factory \
  --access_manager "$ACCESS_MANAGER" \
  --asset_registry "$ASSET_REGISTRY" \
  --risk_manager "$RISK_MANAGER" \
  --fee_manager "$FEE_MANAGER" \
  --emergency_manager "$EMERGENCY_MANAGER" \
  --strategy_executor "$STRATEGY_EXECUTOR" \
  --strategy_registry "$STRATEGY_REGISTRY" \
  --yield_distributor "$YIELD_DISTRIBUTOR" \
  --vault_wasm_hash "$VAULT_WASM_HASH" \
  --share_token_wasm_hash "$SHARE_TOKEN_WASM_HASH")

mkdir -p "$(dirname "$OUTPUT_JSON")"
cat > "$OUTPUT_JSON" <<EOF
{
  "network": "testnet",
  "rpc_url": "$RPC_URL",
  "network_passphrase": "$NETWORK_PASSPHRASE",
  "deployed_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "deployer_address": "$SOURCE_PUBLIC_KEY",
  "admin_address": "$ADMIN_ADDRESS",
  "fee_recipient": "$FEE_RECIPIENT",
  "treasury_address": "$TREASURY_ADDRESS",
  "contracts": {
    "access_manager": "$ACCESS_MANAGER",
    "asset_registry": "$ASSET_REGISTRY",
    "fee_manager": "$FEE_MANAGER",
    "emergency_manager": "$EMERGENCY_MANAGER",
    "risk_manager": "$RISK_MANAGER",
    "strategy_registry": "$STRATEGY_REGISTRY",
    "yield_distributor": "$YIELD_DISTRIBUTOR",
    "strategy_executor": "$STRATEGY_EXECUTOR",
    "treasury_manager": "$TREASURY_MANAGER",
    "vault_factory": "$VAULT_FACTORY"
  },
  "wasm_hashes": {
    "investment_vault": "$VAULT_WASM_HASH",
    "vault_share_token": "$SHARE_TOKEN_WASM_HASH"
  }
}
EOF

echo "Deployment record written to $OUTPUT_JSON"
echo "access_manager=$ACCESS_MANAGER"
echo "vault_factory=$VAULT_FACTORY"
echo "Next: scripts/initialize_contracts.sh"
