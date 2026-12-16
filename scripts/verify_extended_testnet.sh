#!/usr/bin/env bash
set -euo pipefail

# Expanded testnet verification for RehobothWealth contracts.
#
# Covers:
#   - role separation and admin-only boundaries
#   - management and performance fee accrual
#   - strategy allocate / recall / harvest via the test-only MockStrategyAdapter
#   - emergency pause controls (strategy block, vault pause, global emergency)
#   - yield distributor configure / fund / claim
#
# This script submits real transactions to Stellar Testnet only. It never
# accepts or stores private keys; STELLAR_ACCOUNT and OPERATOR_ACCOUNT must
# already exist as stellar-cli identities. MockStrategyAdapter is a test-only
# contract from packages/test_utils and is not an external DeFi integration.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar-cli v30.x is required" >&2
  exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required" >&2
  exit 1
fi

NETWORK_NAME="${STELLAR_NETWORK:-testnet}"
if [[ "$NETWORK_NAME" != "testnet" ]]; then
  echo "error: extended verification is testnet-only (got STELLAR_NETWORK=$NETWORK_NAME)" >&2
  exit 1
fi

SOURCE="${STELLAR_ACCOUNT:-}"
OPERATOR_ALIAS="${OPERATOR_ACCOUNT:-}"
if [[ -z "$SOURCE" ]]; then
  echo "error: set STELLAR_ACCOUNT to the admin stellar-cli identity" >&2
  exit 1
fi
if [[ -z "$OPERATOR_ALIAS" ]]; then
  echo "error: set OPERATOR_ACCOUNT to a separate stellar-cli identity for role separation" >&2
  exit 1
fi
if [[ "$SOURCE" == "$OPERATOR_ALIAS" ]]; then
  echo "error: OPERATOR_ACCOUNT must differ from STELLAR_ACCOUNT" >&2
  exit 1
fi

DEPLOYMENTS_FILE="${DEPLOYMENTS_FILE:-$ROOT/deployments/testnet/contracts.json}"
RPC_URL="${STELLAR_TESTNET_RPC_URL:-https://soroban-testnet.stellar.org}"
NETWORK_PASSPHRASE="${STELLAR_TESTNET_NETWORK_PASSPHRASE:-Test SDF Network ; September 2015}"

FEE_DEPOSIT="${FEE_DEPOSIT:-2000000000}"          # 200 XLM (7 decimals)
FEE_TRIGGER_DEPOSIT="${FEE_TRIGGER_DEPOSIT:-10000000}" # 1 XLM
FEE_ACCRUAL_WAIT_SECONDS="${FEE_ACCRUAL_WAIT_SECONDS:-15}"
STRATEGY_ALLOCATE_AMOUNT="${STRATEGY_ALLOCATE_AMOUNT:-50000000}" # 5 XLM
STRATEGY_PROFIT_AMOUNT="${STRATEGY_PROFIT_AMOUNT:-10000000}"     # 1 XLM
STRATEGY_RECALL_AMOUNT="${STRATEGY_RECALL_AMOUNT:-20000000}"     # 2 XLM
EMERGENCY_RECALL_AMOUNT="${EMERGENCY_RECALL_AMOUNT:-5000000}"    # 0.5 XLM
YIELD_REWARD_RATE="${YIELD_REWARD_RATE:-100000}"                 # 0.01 XLM / second
YIELD_FUND_AMOUNT="${YIELD_FUND_AMOUNT:-2000000}"                # 0.2 XLM
YIELD_WAIT_SECONDS="${YIELD_WAIT_SECONDS:-8}"

CLI_GLOBAL=()
if [[ -n "${STELLAR_CONFIG_DIR:-}" ]]; then
  CLI_GLOBAL+=(--config-dir "$STELLAR_CONFIG_DIR")
fi
NETWORK_OPTS=(--rpc-url "$RPC_URL" --network-passphrase "$NETWORK_PASSPHRASE")

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

log() { echo "$*"; }
fail() {
  echo "error: $*" >&2
  exit 1
}

if [[ ! -f "$DEPLOYMENTS_FILE" ]]; then
  echo "error: deployment record not found: $DEPLOYMENTS_FILE" >&2
  exit 1
fi

read_json() {
  python3 -c 'import json,sys
with open(sys.argv[1], encoding="utf-8") as f:
    data = json.load(f)
for key in sys.argv[2].split("."):
    data = data[key]
print(data)' "$DEPLOYMENTS_FILE" "$1"
}

json_get() {
  python3 -c 'import json, sys
raw = sys.stdin.read().strip()
if not raw:
    print("")
    raise SystemExit
try:
    value = json.loads(raw)
except Exception:
    print(raw)
    raise SystemExit
key = sys.argv[1] if len(sys.argv) > 1 else ""
if key:
    for part in key.split("."):
        if not isinstance(value, dict):
            value = None
            break
        value = value.get(part)
if value is None:
    print("")
elif isinstance(value, bool):
    print("true" if value else "false")
elif isinstance(value, (dict, list)):
    print(json.dumps(value, separators=(",", ":")))
else:
    print(value)
' "${1:-}"
}

assert_eq() {
  local label="$1" expected="$2" actual="$3"
  if [[ "$actual" != "$expected" ]]; then
    fail "$label: expected '$expected', got '$actual'"
  fi
  echo "ok: $label = $expected"
}

assert_event() {
  local label="$1" event_name="$2" haystack="$3"
  local event_symbol
  event_symbol=$(printf '%s' "$event_name" | sed -E 's/([a-z0-9])([A-Z])/\1_\2/g' | tr '[:upper:]' '[:lower:]')
  if [[ "$haystack" == *"$event_name"* || "$haystack" == *"$event_symbol"* ]]; then
    echo "ok: $label"
  else
    fail "$label: expected event '$event_name' ('$event_symbol') in emitted logs"
  fi
}

assert_gt() {
  local label="$1" actual="$2" threshold="$3"
  if ! python3 -c 'import sys; sys.exit(0 if int(sys.argv[1]) > int(sys.argv[2]) else 1)' "$actual" "$threshold"; then
    fail "$label: expected $actual > $threshold"
  fi
  echo "ok: $label = $actual (> $threshold)"
}

view() {
  local contract_id="$1"
  shift
  local err out rc
  err="$TMP_DIR/view.err"
  : > "$err"
  set +e
  out=$(stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    --send=no \
    -- "$@" 2>"$err")
  rc=$?
  set -e
  if [[ $rc -ne 0 ]]; then
    echo "error: view failed: $*" >&2
    tail -n 80 "$err" >&2
    exit 1
  fi
  printf '%s' "$out"
}

TX_OUT=""
LAST_TX=""
LAST_EVENTS=""

invoke_tx() {
  local source="$1"
  local contract_id="$2"
  shift 2
  local err out rc
  err="$TMP_DIR/tx.err"
  : > "$err"
  set +e
  out=$(stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$source" \
    "${NETWORK_OPTS[@]}" \
    -- "$@" 2>"$err")
  rc=$?
  set -e
  if [[ $rc -ne 0 ]]; then
    echo "error: transaction invoke failed: $*" >&2
    tail -n 100 "$err" >&2
    exit 1
  fi
  TX_OUT="$out"
  LAST_TX=$(grep -oE 'Signing transaction: [0-9a-f]{64}' "$err" | tail -n 1 | awk '{print $3}' || true)
  if [[ -z "$LAST_TX" ]]; then
    LAST_TX=$(grep -oE '/tx/[0-9a-f]{64}' "$err" | tail -n 1 | sed 's#.*/tx/##' || true)
  fi
  LAST_EVENTS=$(grep -E 'Success - Event:' "$err" || true)
}

log_tx() {
  local label="$1"
  echo "tx: $label -> ${LAST_TX:-unknown}"
  if [[ -n "$LAST_EVENTS" ]]; then
    while IFS= read -r line; do
      if [[ "$line" =~ Event:\ ([A-Za-z0-9_]+)\ \(([a-z0-9_]+)\) ]]; then
        echo "  event: ${BASH_REMATCH[2]}"
      elif [[ "$line" =~ Event:\ \[\{\"symbol\":\"([a-z0-9_]+)\" ]]; then
        echo "  event: ${BASH_REMATCH[1]}"
      else
        echo "  event: $(printf '%s' "$line" | sed 's/^.*Event: //' | cut -c1-100)"
      fi
    done <<< "$LAST_EVENTS"
  fi
}

expect_sim_failure() {
  local label="$1"
  local expected_code="$2"
  local source="$3"
  local contract_id="$4"
  shift 4
  local err out rc
  err="$TMP_DIR/expected_failure.err"
  : > "$err"
  set +e
  out=$(stellar "${CLI_GLOBAL[@]}" contract invoke \
    --contract-id "$contract_id" \
    --source-account "$source" \
    "${NETWORK_OPTS[@]}" \
    --send=no \
    -- "$@" 2>"$err")
  rc=$?
  set -e
  if [[ $rc -eq 0 ]]; then
    fail "$label: expected failure but simulation succeeded (output: $out)"
  fi
  if ! grep -qF "Error(Contract, #${expected_code})" "$err"; then
    echo "--- simulation stderr ---" >&2
    tail -n 80 "$err" >&2
    fail "$label: expected contract error #$expected_code"
  fi
  echo "ok: $label rejected with contract error #$expected_code"
}

deploy_test_adapter() {
  local err out rc
  err="$TMP_DIR/deploy.err"
  : > "$err"
  set +e
  out=$(stellar "${CLI_GLOBAL[@]}" contract deploy \
    --wasm "$TEST_ADAPTER_WASM" \
    --source-account "$SOURCE" \
    "${NETWORK_OPTS[@]}" \
    -- \
      --executor "$STRATEGY_EXECUTOR" \
      --asset "$ASSET" \
      --admin "$ADMIN" 2>"$err")
  rc=$?
  set -e
  if [[ $rc -ne 0 ]]; then
    echo "error: test adapter deployment failed" >&2
    tail -n 100 "$err" >&2
    exit 1
  fi
  LAST_TX=$(grep -oE 'Signing transaction: [0-9a-f]{64}' "$err" | tail -n 1 | awk '{print $3}' || true)
  if [[ -z "$LAST_TX" ]]; then
    LAST_TX=$(grep -oE '/tx/[0-9a-f]{64}' "$err" | tail -n 1 | sed 's#.*/tx/##' || true)
  fi
  LAST_EVENTS=""
  TX_OUT=$(printf '%s\n' "$out" | grep -oE 'C[A-Z2-7]{55}' | tail -n 1 || true)
  if [[ -z "$TX_OUT" ]]; then
    fail "could not parse test adapter contract ID from deploy output"
  fi
}

ACCESS_MANAGER=$(read_json contracts.access_manager)
ASSET_REGISTRY=$(read_json contracts.asset_registry)
FEE_MANAGER=$(read_json contracts.fee_manager)
EMERGENCY_MANAGER=$(read_json contracts.emergency_manager)
RISK_MANAGER=$(read_json contracts.risk_manager)
STRATEGY_REGISTRY=$(read_json contracts.strategy_registry)
YIELD_DISTRIBUTOR=$(read_json contracts.yield_distributor)
STRATEGY_EXECUTOR=$(read_json contracts.strategy_executor)
VAULT_FACTORY=$(read_json contracts.vault_factory)
ADMIN_ADDRESS=$(read_json admin_address)
ORIGINAL_FEE_RECIPIENT=$(read_json fee_recipient)

ADMIN=$(stellar "${CLI_GLOBAL[@]}" keys public-key "$SOURCE" 2>/dev/null | tail -n 1 | tr -d '[:space:]')
OP=$(stellar "${CLI_GLOBAL[@]}" keys public-key "$OPERATOR_ALIAS" 2>/dev/null | tail -n 1 | tr -d '[:space:]')
[[ -n "$ADMIN" ]] || fail "could not resolve public key for STELLAR_ACCOUNT"
[[ -n "$OP" ]] || fail "could not resolve public key for OPERATOR_ACCOUNT"
assert_eq "STELLAR_ACCOUNT public key matches deployment admin" "$ADMIN_ADDRESS" "$ADMIN"
if [[ "$OP" == "$ADMIN" ]]; then
  fail "operator identity must have a different public key from admin"
fi
log "admin: $ADMIN"
log "operator: $OP"
log "network: $NETWORK_NAME ($RPC_URL)"

NATIVE_ASSET_ID=$(stellar "${CLI_GLOBAL[@]}" contract id asset --asset native "${NETWORK_OPTS[@]}" 2>/dev/null \
  | grep -oE 'C[A-Z2-7]{55}' | head -n 1 || true)
ASSET="${TEST_ASSET:-$NATIVE_ASSET_ID}"
[[ -n "$ASSET" ]] || fail "could not derive native XLM asset contract ID"

log "native asset contract: $ASSET"

# ---------------------------------------------------------------------------
# Asset + vault setup (supports both a fresh deployment and the existing one)
# ---------------------------------------------------------------------------
ASSET_INFO=$(view "$ASSET_REGISTRY" get_asset --asset "$ASSET")
if [[ -z "$ASSET_INFO" || "$ASSET_INFO" == "null" ]]; then
  invoke_tx "$SOURCE" "$ASSET_REGISTRY" register_asset \
    --caller "$ADMIN" --asset "$ASSET" --symbol '"XLM"' --decimals 7
  log_tx "register native XLM asset"
  assert_event "AssetRegistered event" "AssetRegistered" "$LAST_EVENTS"
  ASSET_INFO=$(view "$ASSET_REGISTRY" get_asset --asset "$ASSET")
else
  log "native XLM asset already registered"
fi
assert_eq "native asset enabled" "true" "$(printf '%s' "$ASSET_INFO" | json_get enabled)"

VAULT_LOOKUP=$(view "$VAULT_FACTORY" get_vault_by_asset --asset "$ASSET")
VAULT=$(printf '%s' "$VAULT_LOOKUP" | json_get)
if [[ -z "$VAULT" || "$VAULT" == "null" ]]; then
  invoke_tx "$SOURCE" "$VAULT_FACTORY" create_vault \
    --caller "$ADMIN" --asset "$ASSET" --name '"Rehoboth Test Vault"' --symbol '"RWTV"'
  log_tx "create test vault"
  assert_event "VaultCreated event" "VaultCreated" "$LAST_EVENTS"
  CREATED_VAULT="$TX_OUT"
  VAULT=$(printf '%s' "$CREATED_VAULT" | json_get vault)
  SHARE_TOKEN=$(printf '%s' "$CREATED_VAULT" | json_get share_token)
else
  SHARE_TOKEN=$(view "$VAULT" get_share_token | json_get)
fi
[[ "$VAULT" =~ ^C[A-Z2-7]{55}$ ]] || fail "invalid vault address: $VAULT"
[[ "$SHARE_TOKEN" =~ ^C[A-Z2-7]{55}$ ]] || fail "invalid share token address: $SHARE_TOKEN"
VAULT_INFO=$(view "$VAULT" get_vault_info)
assert_eq "vault asset" "$ASSET" "$(printf '%s' "$VAULT_INFO" | json_get asset)"
assert_eq "vault active" "true" "$(printf '%s' "$VAULT_INFO" | json_get active)"
log "vault: $VAULT"
log "share token: $SHARE_TOKEN"

# ---------------------------------------------------------------------------
# Deploy the test-only strategy adapter and register a strategy
# ---------------------------------------------------------------------------
TEST_ADAPTER_WASM="${TEST_ADAPTER_WASM:-$ROOT/target/test-adapter/rehoboth_test_utils.wasm}"
if [[ ! -f "$TEST_ADAPTER_WASM" ]]; then
  log "Building test-only MockStrategyAdapter Wasm..."
  "$ROOT/scripts/build_test_adapter.sh"
fi
[[ -s "$TEST_ADAPTER_WASM" ]] || fail "test adapter Wasm not found: $TEST_ADAPTER_WASM"

log "Deploying test-only MockStrategyAdapter (not an external integration)"
deploy_test_adapter
ADAPTER="$TX_OUT"
log_tx "deploy test-only MockStrategyAdapter"
log "test adapter contract (test-only): $ADAPTER"

invoke_tx "$SOURCE" "$STRATEGY_REGISTRY" register_strategy \
  --caller "$ADMIN" \
  --name '"Rehoboth Test Mock Adapter"' \
  --adapter "$ADAPTER" \
  --asset "$ASSET" \
  --max_allocation_bps 2500
log_tx "register test-only strategy"
assert_event "StrategyRegistered event" "StrategyRegistered" "$LAST_EVENTS"
STRATEGY_ID=$(printf '%s' "$TX_OUT" | json_get id)
[[ "$STRATEGY_ID" =~ ^[0-9]+$ ]] || fail "could not parse registered strategy id: $STRATEGY_ID"
log "strategy id: $STRATEGY_ID"

# ---------------------------------------------------------------------------
# Role separation: unauthorized calls before grants
# ---------------------------------------------------------------------------
assert_eq "admin implicitly holds role 9 (Operator)" "true" \
  "$(view "$ACCESS_MANAGER" has_role --account "$ADMIN" --role 9)"
assert_eq "admin implicitly holds role 0 (Admin)" "true" \
  "$(view "$ACCESS_MANAGER" has_role --account "$ADMIN" --role 0)"
assert_eq "operator initially lacks role 4 (EmergencyAdmin)" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 4)"
assert_eq "operator initially lacks role 9 (Operator)" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 9)"

expect_sim_failure "operator grant_role without admin" 1 "$OPERATOR_ALIAS" "$ACCESS_MANAGER" \
  grant_role --caller "$OP" --role 9 --account "$OP"
expect_sim_failure "operator pause_vault without EmergencyAdmin" 7 "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" \
  pause_vault --caller "$OP" --vault "$VAULT" --reason '"unauthorized role test"'
expect_sim_failure "operator allocate_to_strategy without role" 7 "$OPERATOR_ALIAS" "$VAULT" \
  allocate_to_strategy --caller "$OP" --strategy_id "$STRATEGY_ID" --amount 1000000
expect_sim_failure "operator set_fee_config without FeeManager" 7 "$OPERATOR_ALIAS" "$FEE_MANAGER" \
  set_fee_config --caller "$OP" --management_fee_bps 1 --performance_fee_bps 1 --fee_recipient "$OP"

invoke_tx "$SOURCE" "$ACCESS_MANAGER" grant_role --caller "$ADMIN" --role 4 --account "$OP"
log_tx "grant EmergencyAdmin (role 4) to operator"
assert_event "RoleGranted event (EmergencyAdmin)" "RoleGranted" "$LAST_EVENTS"
invoke_tx "$SOURCE" "$ACCESS_MANAGER" grant_role --caller "$ADMIN" --role 9 --account "$OP"
log_tx "grant Operator (role 9) to operator"
assert_event "RoleGranted event (Operator)" "RoleGranted" "$LAST_EVENTS"

assert_eq "operator now holds role 4 (EmergencyAdmin)" "true" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 4)"
assert_eq "operator now holds role 9 (Operator)" "true" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 9)"
assert_eq "operator still lacks role 1 (VaultManager)" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 1)"
assert_eq "operator still lacks role 0 (Admin)" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 0)"

# ---------------------------------------------------------------------------
# Fee accrual: management fee (and later performance fee on harvest)
# ---------------------------------------------------------------------------
ASSETS_BEFORE_FEE_DEPOSIT=$(view "$VAULT" get_total_assets | json_get)
ADMIN_SHARES_BEFORE_FEE_DEPOSIT=$(view "$VAULT" get_user_shares --user "$ADMIN" | json_get)
invoke_tx "$SOURCE" "$VAULT" deposit \
  --user "$ADMIN" --amount "$FEE_DEPOSIT" --min_shares 1
log_tx "management-fee base deposit ($FEE_DEPOSIT stroops)"
assert_event "Deposit event" "Deposit" "$LAST_EVENTS"
ASSETS_AFTER_FEE_DEPOSIT=$(view "$VAULT" get_total_assets | json_get)
ADMIN_SHARES_AFTER_FEE_DEPOSIT=$(view "$VAULT" get_user_shares --user "$ADMIN" | json_get)
assert_eq "total assets after fee base deposit" \
  "$((ASSETS_BEFORE_FEE_DEPOSIT + FEE_DEPOSIT))" "$ASSETS_AFTER_FEE_DEPOSIT"
assert_gt "admin shares increased by deposit" "$ADMIN_SHARES_AFTER_FEE_DEPOSIT" "$ADMIN_SHARES_BEFORE_FEE_DEPOSIT"

invoke_tx "$SOURCE" "$FEE_MANAGER" set_fee_config \
  --caller "$ADMIN" \
  --management_fee_bps 200 \
  --performance_fee_bps 2000 \
  --fee_recipient "$OP"
log_tx "set fee config (management 200 bps, performance 2000 bps, recipient operator)"
assert_event "FeeConfigUpdated event" "FeeConfigUpdated" "$LAST_EVENTS"
FEE_CONFIG=$(view "$FEE_MANAGER" get_fee_config)
assert_eq "management_fee_bps" "200" "$(printf '%s' "$FEE_CONFIG" | json_get management_fee_bps)"
assert_eq "performance_fee_bps" "2000" "$(printf '%s' "$FEE_CONFIG" | json_get performance_fee_bps)"
assert_eq "fee_recipient is operator" "$OP" "$(printf '%s' "$FEE_CONFIG" | json_get fee_recipient)"

OP_SHARES_BEFORE_MGMT_FEE=$(view "$SHARE_TOKEN" balance --id "$OP" | json_get)
log "waiting ${FEE_ACCRUAL_WAIT_SECONDS}s for management fee accrual..."
sleep "$FEE_ACCRUAL_WAIT_SECONDS"
invoke_tx "$SOURCE" "$VAULT" deposit \
  --user "$ADMIN" --amount "$FEE_TRIGGER_DEPOSIT" --min_shares 1
log_tx "deposit triggering management fee accrual"
assert_event "Deposit event on fee trigger" "Deposit" "$LAST_EVENTS"
assert_event "FeeCollected event on management fee" "FeeCollected" "$LAST_EVENTS"
assert_event "management fee_kind 1" "fee_kind: 1" "$LAST_EVENTS"
OP_SHARES_AFTER_MGMT_FEE=$(view "$SHARE_TOKEN" balance --id "$OP" | json_get)
assert_gt "operator received management fee shares" "$OP_SHARES_AFTER_MGMT_FEE" "$OP_SHARES_BEFORE_MGMT_FEE"

# ---------------------------------------------------------------------------
# Strategy allocate / yield credit / harvest / recall via operator role
# ---------------------------------------------------------------------------
invoke_tx "$OPERATOR_ALIAS" "$VAULT" allocate_to_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" --amount "$STRATEGY_ALLOCATE_AMOUNT"
log_tx "operator allocate_to_strategy ($STRATEGY_ALLOCATE_AMOUNT stroops)"
assert_event "StrategyExecuted event on allocate" "StrategyExecuted" "$LAST_EVENTS"
assert_eq "allocate returned value_after" "$STRATEGY_ALLOCATE_AMOUNT" "$(printf '%s' "$TX_OUT" | json_get)"
assert_eq "vault strategy position after allocate" "$STRATEGY_ALLOCATE_AMOUNT" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
assert_eq "adapter principal after allocate" "$STRATEGY_ALLOCATE_AMOUNT" \
  "$(view "$ADAPTER" get_principal --vault "$VAULT" | json_get)"

invoke_tx "$SOURCE" "$ASSET" transfer \
  --from "$ADMIN" --to "$ADAPTER" --amount "$STRATEGY_PROFIT_AMOUNT"
log_tx "transfer simulated yield tokens to test adapter"
invoke_tx "$SOURCE" "$ADAPTER" credit_yield \
  --caller "$ADMIN" --vault "$VAULT" --asset "$ASSET"
log_tx "credit_yield on test adapter"
assert_event "AdapterYieldCredited event" "AdapterYieldCredited" "$LAST_EVENTS"
assert_eq "credited yield amount" "$STRATEGY_PROFIT_AMOUNT" "$(printf '%s' "$TX_OUT" | json_get)"
assert_eq "adapter tracked yield" "$STRATEGY_PROFIT_AMOUNT" \
  "$(view "$ADAPTER" get_yield --vault "$VAULT" | json_get)"

OP_SHARES_BEFORE_HARVEST=$(view "$SHARE_TOKEN" balance --id "$OP" | json_get)
ASSETS_BEFORE_HARVEST=$(view "$VAULT" get_total_assets | json_get)
invoke_tx "$OPERATOR_ALIAS" "$VAULT" harvest_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID"
log_tx "operator harvest_strategy"
assert_event "StrategyExecuted event on harvest" "StrategyExecuted" "$LAST_EVENTS"
assert_event "YieldRecorded event on harvest" "YieldRecorded" "$LAST_EVENTS"
assert_event "FeeCollected event on harvest" "FeeCollected" "$LAST_EVENTS"
assert_event "performance fee_kind 2" "fee_kind: 2" "$LAST_EVENTS"
assert_eq "harvest returned profit" "$STRATEGY_PROFIT_AMOUNT" "$(printf '%s' "$TX_OUT" | json_get)"
ASSETS_AFTER_HARVEST=$(view "$VAULT" get_total_assets | json_get)
assert_eq "total assets after harvest" \
  "$((ASSETS_BEFORE_HARVEST + STRATEGY_PROFIT_AMOUNT))" "$ASSETS_AFTER_HARVEST"
assert_eq "adapter yield after harvest" "0" "$(view "$ADAPTER" get_yield --vault "$VAULT" | json_get)"
OP_SHARES_AFTER_HARVEST=$(view "$SHARE_TOKEN" balance --id "$OP" | json_get)
assert_gt "operator received performance fee shares" "$OP_SHARES_AFTER_HARVEST" "$OP_SHARES_BEFORE_HARVEST"

invoke_tx "$OPERATOR_ALIAS" "$VAULT" recall_from_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" \
  --amount "$STRATEGY_RECALL_AMOUNT" --min_received "$STRATEGY_RECALL_AMOUNT"
log_tx "operator recall_from_strategy ($STRATEGY_RECALL_AMOUNT stroops)"
assert_event "StrategyExecuted event on recall" "StrategyExecuted" "$LAST_EVENTS"
assert_eq "recall returned actual_received" "$STRATEGY_RECALL_AMOUNT" "$(printf '%s' "$TX_OUT" | json_get)"
EXPECTED_POSITION=$((STRATEGY_ALLOCATE_AMOUNT - STRATEGY_RECALL_AMOUNT))
assert_eq "vault strategy position after recall" "$EXPECTED_POSITION" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
assert_eq "adapter principal after recall" "$EXPECTED_POSITION" \
  "$(view "$ADAPTER" get_principal --vault "$VAULT" | json_get)"

# ---------------------------------------------------------------------------
# Emergency controls: per-strategy block, vault pause, global emergency
# ---------------------------------------------------------------------------
invoke_tx "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" block_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" --reason '"extended verification strategy block"'
log_tx "operator block_strategy"
assert_event "StrategyBlocked event" "StrategyBlocked" "$LAST_EVENTS"
assert_eq "is_strategy_blocked after block" "true" \
  "$(view "$EMERGENCY_MANAGER" is_strategy_blocked --strategy_id "$STRATEGY_ID")"
assert_eq "is_strategy_paused after block" "true" \
  "$(view "$EMERGENCY_MANAGER" is_strategy_paused --vault "$VAULT" --strategy_id "$STRATEGY_ID")"
expect_sim_failure "allocate while strategy blocked" 29 "$OPERATOR_ALIAS" "$VAULT" \
  allocate_to_strategy --caller "$OP" --strategy_id "$STRATEGY_ID" --amount 1000000
invoke_tx "$OPERATOR_ALIAS" "$VAULT" recall_from_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" \
  --amount "$EMERGENCY_RECALL_AMOUNT" --min_received "$EMERGENCY_RECALL_AMOUNT"
log_tx "recall while strategy blocked (allowed)"
assert_event "StrategyExecuted event on emergency recall" "StrategyExecuted" "$LAST_EVENTS"
EXPECTED_POSITION=$((EXPECTED_POSITION - EMERGENCY_RECALL_AMOUNT))
assert_eq "position after blocked-strategy recall" "$EXPECTED_POSITION" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
invoke_tx "$SOURCE" "$EMERGENCY_MANAGER" unblock_strategy --caller "$ADMIN" --strategy_id "$STRATEGY_ID"
log_tx "admin unblock_strategy"
assert_event "StrategyUnblocked event" "StrategyUnblocked" "$LAST_EVENTS"
assert_eq "is_strategy_blocked after unblock" "false" \
  "$(view "$EMERGENCY_MANAGER" is_strategy_blocked --strategy_id "$STRATEGY_ID")"

invoke_tx "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" pause_vault \
  --caller "$OP" --vault "$VAULT" --reason '"extended verification vault pause"'
log_tx "operator pause_vault"
assert_event "VaultPaused event" "VaultPaused" "$LAST_EVENTS"
assert_eq "is_vault_paused after pause" "true" \
  "$(view "$EMERGENCY_MANAGER" is_vault_paused --vault "$VAULT")"
assert_eq "is_deposit_paused after vault pause" "true" \
  "$(view "$EMERGENCY_MANAGER" is_deposit_paused --vault "$VAULT")"
expect_sim_failure "deposit while vault paused" 19 "$SOURCE" "$VAULT" \
  deposit --user "$ADMIN" --amount 1000000 --min_shares 1
invoke_tx "$OPERATOR_ALIAS" "$VAULT" recall_from_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" \
  --amount "$EMERGENCY_RECALL_AMOUNT" --min_received "$EMERGENCY_RECALL_AMOUNT"
log_tx "recall while vault paused (allowed)"
EXPECTED_POSITION=$((EXPECTED_POSITION - EMERGENCY_RECALL_AMOUNT))
assert_eq "position after paused-vault recall" "$EXPECTED_POSITION" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
invoke_tx "$SOURCE" "$EMERGENCY_MANAGER" unpause_vault --caller "$ADMIN" --vault "$VAULT"
log_tx "admin unpause_vault"
assert_event "VaultUnpaused event" "VaultUnpaused" "$LAST_EVENTS"
assert_eq "is_vault_paused after unpause" "false" \
  "$(view "$EMERGENCY_MANAGER" is_vault_paused --vault "$VAULT")"

invoke_tx "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" activate_emergency \
  --caller "$OP" --reason '"extended verification global emergency"'
log_tx "operator activate_emergency"
assert_event "EmergencyActivated event" "EmergencyActivated" "$LAST_EVENTS"
assert_eq "is_emergency_active after activation" "true" \
  "$(view "$EMERGENCY_MANAGER" is_emergency_active)"
assert_eq "is_deposit_paused during global emergency" "true" \
  "$(view "$EMERGENCY_MANAGER" is_deposit_paused --vault "$VAULT")"
assert_eq "is_strategy_paused during global emergency" "true" \
  "$(view "$EMERGENCY_MANAGER" is_strategy_paused --vault "$VAULT" --strategy_id "$STRATEGY_ID")"
expect_sim_failure "deposit during global emergency" 19 "$SOURCE" "$VAULT" \
  deposit --user "$ADMIN" --amount 1000000 --min_shares 1
expect_sim_failure "allocate during global emergency" 29 "$OPERATOR_ALIAS" "$VAULT" \
  allocate_to_strategy --caller "$OP" --strategy_id "$STRATEGY_ID" --amount 1000000
invoke_tx "$OPERATOR_ALIAS" "$VAULT" recall_from_strategy \
  --caller "$OP" --strategy_id "$STRATEGY_ID" \
  --amount "$EMERGENCY_RECALL_AMOUNT" --min_received "$EMERGENCY_RECALL_AMOUNT"
log_tx "recall during global emergency (allowed)"
EXPECTED_POSITION=$((EXPECTED_POSITION - EMERGENCY_RECALL_AMOUNT))
assert_eq "position after global-emergency recall" "$EXPECTED_POSITION" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
expect_sim_failure "operator deactivate_emergency without admin" 7 "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" \
  deactivate_emergency --caller "$OP"
invoke_tx "$SOURCE" "$EMERGENCY_MANAGER" deactivate_emergency --caller "$ADMIN"
log_tx "admin deactivate_emergency"
assert_event "EmergencyDeactivated event" "EmergencyDeactivated" "$LAST_EVENTS"
assert_eq "is_emergency_active after deactivation" "false" \
  "$(view "$EMERGENCY_MANAGER" is_emergency_active)"
assert_eq "is_strategy_paused after deactivation" "false" \
  "$(view "$EMERGENCY_MANAGER" is_strategy_paused --vault "$VAULT" --strategy_id "$STRATEGY_ID")"

# ---------------------------------------------------------------------------
# Yield distribution: configure pool, fund, accrue, claim
# ---------------------------------------------------------------------------
PERIOD_END=$(( $(date -u +%s) + 86400 ))
invoke_tx "$SOURCE" "$YIELD_DISTRIBUTOR" configure_pool \
  --caller "$ADMIN" \
  --vault "$VAULT" \
  --share_token "$SHARE_TOKEN" \
  --reward_asset "$ASSET" \
  --reward_rate "$YIELD_REWARD_RATE" \
  --period_end "$PERIOD_END"
log_tx "configure yield reward pool"
assert_event "RewardPoolConfigured event" "RewardPoolConfigured" "$LAST_EVENTS"
POOL_JSON=$(view "$YIELD_DISTRIBUTOR" get_pool --vault "$VAULT")
[[ -n "$POOL_JSON" && "$POOL_JSON" != "null" ]] || fail "yield pool was not stored"
assert_eq "pool reward_rate" "$YIELD_REWARD_RATE" "$(printf '%s' "$POOL_JSON" | json_get reward_rate)"
assert_eq "pool reward_asset" "$ASSET" "$(printf '%s' "$POOL_JSON" | json_get reward_asset)"

invoke_tx "$SOURCE" "$YIELD_DISTRIBUTOR" fund_pool \
  --caller "$ADMIN" --vault "$VAULT" --amount "$YIELD_FUND_AMOUNT"
log_tx "fund yield reward pool ($YIELD_FUND_AMOUNT stroops)"
assert_event "YieldRecorded event from yield distributor" "YieldRecorded" "$LAST_EVENTS"
assert_eq "pool token balance after funding" "$YIELD_FUND_AMOUNT" \
  "$(view "$YIELD_DISTRIBUTOR" get_pool_balance --vault "$VAULT" | json_get)"

log "waiting ${YIELD_WAIT_SECONDS}s for yield accrual..."
sleep "$YIELD_WAIT_SECONDS"
CLAIMABLE_BEFORE=$(view "$YIELD_DISTRIBUTOR" get_claimable --vault "$VAULT" --user "$ADMIN" | json_get)
assert_gt "admin claimable rewards after accrual" "$CLAIMABLE_BEFORE" 0

invoke_tx "$SOURCE" "$YIELD_DISTRIBUTOR" claim --caller "$ADMIN" --vault "$VAULT"
log_tx "admin claim yield rewards"
assert_event "RewardClaimed event" "RewardClaimed" "$LAST_EVENTS"
CLAIMED=$(printf '%s' "$TX_OUT" | json_get)
assert_gt "claimed reward amount" "$CLAIMED" 0
POOL_BALANCE_AFTER_CLAIM=$(view "$YIELD_DISTRIBUTOR" get_pool_balance --vault "$VAULT" | json_get)
assert_eq "pool balance after claim" "$((YIELD_FUND_AMOUNT - CLAIMED))" "$POOL_BALANCE_AFTER_CLAIM"

# ---------------------------------------------------------------------------
# Cleanup / restore operational state on the testnet deployment
# ---------------------------------------------------------------------------
REMAINING_POSITION=$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)
if (( REMAINING_POSITION > 0 )); then
  invoke_tx "$OPERATOR_ALIAS" "$VAULT" recall_from_strategy \
    --caller "$OP" --strategy_id "$STRATEGY_ID" \
    --amount "$REMAINING_POSITION" --min_received "$REMAINING_POSITION"
  log_tx "recall remaining strategy position ($REMAINING_POSITION stroops)"
  assert_event "StrategyExecuted event on final recall" "StrategyExecuted" "$LAST_EVENTS"
fi
assert_eq "strategy position after final recall" "0" \
  "$(view "$VAULT" get_strategy_position --strategy_id "$STRATEGY_ID" | json_get)"
assert_eq "adapter principal after final recall" "0" \
  "$(view "$ADAPTER" get_principal --vault "$VAULT" | json_get)"

invoke_tx "$SOURCE" "$FEE_MANAGER" set_fee_config \
  --caller "$ADMIN" \
  --management_fee_bps 0 \
  --performance_fee_bps 0 \
  --fee_recipient "$ORIGINAL_FEE_RECIPIENT"
log_tx "reset fee config to 0/0 and original recipient"
assert_event "FeeConfigUpdated event on reset" "FeeConfigUpdated" "$LAST_EVENTS"
FINAL_FEE_CONFIG=$(view "$FEE_MANAGER" get_fee_config)
assert_eq "final management_fee_bps" "0" "$(printf '%s' "$FINAL_FEE_CONFIG" | json_get management_fee_bps)"
assert_eq "final performance_fee_bps" "0" "$(printf '%s' "$FINAL_FEE_CONFIG" | json_get performance_fee_bps)"
assert_eq "final fee_recipient restored" "$ORIGINAL_FEE_RECIPIENT" \
  "$(printf '%s' "$FINAL_FEE_CONFIG" | json_get fee_recipient)"

for role in 4 9; do
  invoke_tx "$SOURCE" "$ACCESS_MANAGER" revoke_role --caller "$ADMIN" --role "$role" --account "$OP"
  log_tx "revoke operator role $role"
  assert_event "RoleRevoked event for role $role" "RoleRevoked" "$LAST_EVENTS"
done
assert_eq "operator role 4 after revoke" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 4)"
assert_eq "operator role 9 after revoke" "false" \
  "$(view "$ACCESS_MANAGER" has_role --account "$OP" --role 9)"
expect_sim_failure "operator pause_vault after revocation" 7 "$OPERATOR_ALIAS" "$EMERGENCY_MANAGER" \
  pause_vault --caller "$OP" --vault "$VAULT" --reason '"revoked role test"'

ADMIN_SHARES_FINAL=$(view "$VAULT" get_user_shares --user "$ADMIN" | json_get)
if (( ADMIN_SHARES_FINAL > 0 )); then
  invoke_tx "$SOURCE" "$VAULT" withdraw \
    --user "$ADMIN" --shares "$ADMIN_SHARES_FINAL" --min_assets_out 0
  log_tx "withdraw admin shares after verification"
  assert_event "Withdrawal event" "Withdrawal" "$LAST_EVENTS"
  assert_event "SharesBurned event" "SharesBurned" "$LAST_EVENTS"
  assert_eq "admin shares after withdraw" "0" \
    "$(view "$VAULT" get_user_shares --user "$ADMIN" | json_get)"
  TOTAL_SUPPLY_AFTER=$(view "$SHARE_TOKEN" total_supply | json_get)
  POOL_AFTER=$(view "$YIELD_DISTRIBUTOR" get_pool --vault "$VAULT")
  assert_eq "yield pool total_shares synced after withdraw" "$TOTAL_SUPPLY_AFTER" \
    "$(printf '%s' "$POOL_AFTER" | json_get total_shares)"
fi

# Final read-only state summary
FINAL_VAULT_INFO=$(view "$VAULT" get_vault_info)
log "final vault total_assets: $(printf '%s' "$FINAL_VAULT_INFO" | json_get total_assets)"
log "final vault total_shares: $(printf '%s' "$FINAL_VAULT_INFO" | json_get total_shares)"
log "final vault total_deployed: $(printf '%s' "$FINAL_VAULT_INFO" | json_get total_deployed)"
log "final vault strategy_count: $(printf '%s' "$FINAL_VAULT_INFO" | json_get strategy_count)"
log "final global emergency active: $(view "$EMERGENCY_MANAGER" is_emergency_active)"
log "final operator role 4: $(view "$ACCESS_MANAGER" has_role --account "$OP" --role 4)"
log "final operator role 9: $(view "$ACCESS_MANAGER" has_role --account "$OP" --role 9)"
log "test-only adapter contract: $ADAPTER"
log "strategy id: $STRATEGY_ID"

log "All expanded testnet verification checks passed."
