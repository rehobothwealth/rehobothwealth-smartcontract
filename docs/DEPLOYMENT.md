# Deployment

## Toolchain

- Rust stable with `wasm32v1-none` target (`rust-toolchain.toml` configures the targets).
- `soroban-sdk` 30.0.0 (pinned in `Cargo.toml` / `Cargo.lock`).
- `stellar-cli` v30.1.0 or newer v30.x. The CLI is required because `soroban-sdk` 30 requires
  `STELLAR_CLI_VERSION` when compiling Wasm; plain `cargo build --target wasm32v1-none` is not
  sufficient for contract builds.
  - Official release:
    `https://github.com/stellar/stellar-cli/releases/download/v30.1.0/stellar-cli-30.1.0-x86_64-unknown-linux-gnu.tar.gz`
  - Verify `stellar --version` reports `stellar 30.1.0` (or compatible v30.x).

## Local Verification

```bash
export PATH="$HOME/.local/bin:$PATH"   # or wherever stellar is installed
source "$HOME/.cargo/env"              # if needed
cargo test --workspace                 # unit + integration tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
scripts/build.sh                       # builds all 12 contracts to Wasm
```

Build output is written to `target/wasm32v1-none/release/*.wasm`. The test utility crate is not a
deployable artifact.

## Testnet Deployment

Never commit private keys, seed phrases, or environment files. Create a funded testnet identity
locally using `stellar-cli`; the identity is stored in the CLI's config directory outside this
repository.

```bash
stellar keys generate rehoboth-deployer --fund --network testnet
export STELLAR_ACCOUNT=rehoboth-deployer
```

Optional testnet deployment environment variables:

| Variable | Default | Purpose |
|---|---|---|
| `STELLAR_ACCOUNT` | required | Existing stellar-cli identity alias |
| `STELLAR_NETWORK` | `testnet` | Must be `testnet` (script rejects others) |
| `STELLAR_TESTNET_RPC_URL` | `https://soroban-testnet.stellar.org` | Testnet RPC endpoint |
| `STELLAR_TESTNET_NETWORK_PASSPHRASE` | `Test SDF Network ; September 2015` | Testnet passphrase |
| `ADMIN_ADDRESS` | deployer public key | Admin address passed to constructors |
| `FEE_RECIPIENT` | admin address | Initial fee recipient |
| `TREASURY_ADDRESS` | admin address | Initial treasury address |
| `OUTPUT_JSON` | `deployments/testnet/contracts.json` | Deployment record output |
| `STELLAR_CONFIG_DIR` | unset | Optional isolated CLI config directory |
| `SKIP_BUILD` | `0` | Set to `1` to skip `scripts/build.sh` |

Run the deployment script:

```bash
scripts/deploy_testnet.sh
```

The script:

1. Refuses any network other than testnet.
2. Builds Wasm with `scripts/build.sh` unless `SKIP_BUILD=1`.
3. Deploys contracts in dependency order with constructor arguments:
   `access_manager`, `asset_registry`, `fee_manager`, `emergency_manager`, `risk_manager`,
   `strategy_registry`, `yield_distributor`, `strategy_executor`, `treasury_manager`.
4. Uploads `investment_vault.wasm` and `vault_share_token.wasm` to obtain Wasm hashes.
5. Deploys `vault_factory` with all dependency addresses and both Wasm hashes.
6. Writes the public deployment record (contract IDs, Wasm hashes, deployer/admin public
   addresses, network metadata) to `deployments/testnet/contracts.json`. No secrets are written.

Then perform bootstrap wiring:

```bash
scripts/initialize_contracts.sh
```

This script is idempotent for role checks and calls:

- grants roles `1..9` to `ROLE_HOLDER` (defaults to the admin address; the admin implicitly has all
  roles already, so in that case only view checks observe existing access). Set `ROLE_HOLDER` to a
  separate address to explicitly grant roles.
- calls `strategy_executor.set_vault_factory(admin, vault_factory)` once if not already set.

Verify read-only state:

```bash
scripts/verify_deployment.sh
```

Optional smoke check variables `SAMPLE_VAULT` and `SAMPLE_ASSET` can be set to also check
`investment_vault.get_asset` when a sample vault has been created.

### Expanded Testnet Verification

After the read-only checks pass, optional expanded verification can exercise role separation, fee
accrual, strategy allocate/recall/harvest, emergency pause controls, and yield distribution on
Stellar Testnet:

```bash
scripts/build_test_adapter.sh
export OPERATOR_ACCOUNT=<separate-funded-testnet-identity>
scripts/verify_extended_testnet.sh
```

- `STELLAR_ACCOUNT` must be the admin identity recorded as `admin_address` in
  `deployments/testnet/contracts.json`; `OPERATOR_ACCOUNT` must be a different funded `stellar-cli`
  identity.
- The script submits real testnet transactions, including a test-only `MockStrategyAdapter`
  deployment from `packages/test_utils`. `MockStrategyAdapter` is a test double only and is not an
  external protocol integration.
- The script resets temporary fee configuration, emergency flags, and operator roles when it
  finishes. It does not accept or store private keys; both identities stay in the local
  `stellar-cli` configuration.
- Evidence from the executed testnet run is recorded in `docs/TESTNET_VERIFICATION.md`.

`scripts/verify_deployment.sh` checks that `strategy_registry.get_strategy_count` returns a numeric
count; it does not require the count to be zero because expanded verification may register a
test-only strategy.

## Constructor Wiring Order

| Order | Contract | Constructor arguments |
|---:|---|---|
| 1 | `access_manager` | `admin` |
| 2 | `asset_registry` | `access_manager` |
| 3 | `fee_manager` | `access_manager`, `initial_fee_recipient` |
| 4 | `emergency_manager` | `access_manager` |
| 5 | `risk_manager` | `access_manager` |
| 6 | `strategy_registry` | `access_manager`, `asset_registry` |
| 7 | `yield_distributor` | `access_manager`, `asset_registry` |
| 8 | `strategy_executor` | `access_manager`, `asset_registry`, `risk_manager`, `emergency_manager`, `strategy_registry` |
| 9 | `treasury_manager` | `access_manager`, `asset_registry`, `treasury_address` |
| - | upload | `investment_vault` Wasm hash, `vault_share_token` Wasm hash |
| 10 | `vault_factory` | `access_manager`, `asset_registry`, `risk_manager`, `fee_manager`, `emergency_manager`, `strategy_executor`, `strategy_registry`, `yield_distributor`, `vault_wasm_hash`, `share_token_wasm_hash` |
| - | executor wiring | `set_vault_factory(caller=admin, factory=vault_factory)` once |

Vaults are deployed later by calling `vault_factory.create_vault(caller with VaultManager role,
asset, name, symbol)`. The vault constructor receives
`(factory, access_manager, asset_registry, risk_manager, fee_manager, emergency_manager,
strategy_executor, strategy_registry, yield_distributor, share_token, asset)` with `share_token`
deployed first using the predicted vault address.

## Operational Setup (Example)

Using official `stellar-cli` v30 invocation syntax; role enum arguments use numeric codes
(`0` Admin, `1` VaultManager, `2` StrategyManager, `3` RiskManager, `4` EmergencyAdmin, `5`
FeeManager, `6` TreasuryManager, `7` YieldManager, `8` AssetManager, `9` Operator):

```bash
# Register an existing SEP-41 compatible token contract:
stellar contract invoke --contract-id "$ASSET_REGISTRY" --source-account "$STELLAR_ACCOUNT" --network testnet -- \
  register_asset --caller "$ROLE_HOLDER" --asset "$TOKEN_CONTRACT" --symbol '"USDC"' --decimals 7

# Create a vault:
stellar contract invoke --contract-id "$VAULT_FACTORY" --source-account "$STELLAR_ACCOUNT" --network testnet -- \
  create_vault --caller "$ROLE_HOLDER" --asset "$TOKEN_CONTRACT" --name '"Rehoboth USDC Vault"' --symbol '"rwUSDC"'

# Configure fees (within caps 200 / 2000 bps):
stellar contract invoke --contract-id "$FEE_MANAGER" --source-account "$STELLAR_ACCOUNT" --network testnet -- \
  set_fee_config --caller "$ROLE_HOLDER" --management_fee_bps 100 --performance_fee_bps 1000 --fee_recipient "$FEE_RECIPIENT"

# User deposit (user authorizes):
stellar contract invoke --contract-id "$VAULT" --source-account "$USER" --network testnet -- \
  deposit --user "$USER_ADDRESS" --amount 1000000 --min_shares 0
```

Do not use an invented token address. Register only tokens verified on the target network.

## Mainnet Policy

- No mainnet deployment has been performed.
- Mainnet is intentionally absent from `scripts/` and `.github/workflows/`.
- `scripts/deploy_testnet.sh` and `scripts/initialize_contracts.sh` reject networks other than
  `testnet`.
- Mainnet requires explicit approval, an independent security audit, and a separate release
  procedure with key management and verification steps.

## Deployment Records

- `deployments/testnet/contracts.json` is written only from actual testnet deployment results.
- `deployments/mainnet/` contains only a status notice; no mainnet contract IDs are claimed.
- Never fabricate contract IDs or record a deployment that was not actually executed.
