# RehobothWealth Smart Contracts

Modular Soroban smart-contract infrastructure for the RehobothWealth investment vault protocol on
Stellar, built with `soroban-sdk` 30.0.0 and the official `stellar-cli` v30.1.0.

This repository contains **only smart contracts, shared Rust packages, tests, scripts, deployment
records, and documentation**. The backend and frontend are separate systems and are not part of
this repository.

## Current Status

| Item | Evidence |
| --- | --- |
| Contracts | 12 Soroban contracts in `contracts/` plus 4 shared packages in `packages/` |
| Formatting / lint | `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass |
| Tests | `cargo test --workspace --locked`: 61 unit + 62 integration = **123 passed, 0 failed** |
| Release build | `scripts/build.sh`: 12 optimized contract Wasm artifacts produced |
| Testnet | Deployed, initialized, and verified (read-only checks plus expanded role separation, fee accrual, strategy, emergency, and yield distribution checks); see `deployments/testnet/contracts.json` and `docs/TESTNET_VERIFICATION.md` |
| Independent audit | **Not audited** |
| External protocol integrations | **None operational** (no Blend/DEX integration; adapter interface defined only) |
| Mainnet | **Not deployed** and not automated |
| Backend / frontend | Not built in this repository |

Testnet deployment record (actual deployment on 2026-12-15 UTC):

- Deployment record: `deployments/testnet/contracts.json`
- Evidence, contract IDs, Wasm hashes, and smoke-test transactions:
  `docs/TESTNET_VERIFICATION.md`

## Workspace Layout

```text
contracts/
  access_manager/        Role-based access control and two-step admin transfer
  asset_registry/        Registered/enabled asset allowlist
  vault_factory/         Deterministic vault and share-token deployment
  vault_share_token/     Non-transferable SEP-41-shaped vault share token
  investment_vault/      Deposits, withdrawals, fees, strategy accounting
  strategy_registry/     Strategy registry and activation state
  strategy_executor/     Vault-authorized strategy allocate/recall/harvest
  yield_distributor/     Reward pool funding, accrual, and claims
  risk_manager/          Deposit/strategy limits and risk validation
  emergency_manager/     Protocol/vault pause controls
  fee_manager/           Management and performance fee configuration
  treasury_manager/      Treasury address and controlled withdrawals
packages/
  interfaces/            Shared client traits/interfaces
  shared_types/          Shared types and protocol constants
  contract_errors/       Stable contract error codes
  test_utils/            Test-only helpers and mock strategy adapter
integration-tests/       Cross-contract integration, security, event, and invariant tests
scripts/                 Build, test, testnet deploy/initialize/verify scripts
deployments/             Public deployment records only (no secrets)
docs/                    Architecture, contract, event, error, security, and integration docs
.github/workflows/       CI for build, tests, dependency audit, and manual testnet deployment
```

## Build and Test

Requirements:

- Rust stable toolchain with the `wasm32v1-none` target (see `rust-toolchain.toml`)
- `stellar-cli` v30.1.0 for contract builds and deployment

```bash
source "$HOME/.cargo/env"
export PATH="$HOME/.local/bin:$PATH"

./scripts/test.sh     # fmt check, strict clippy, workspace tests
./scripts/build.sh    # optimized contract Wasm via stellar contract build --locked
```

Build outputs are written to `target/wasm32v1-none/release/*.wasm` (12 contract artifacts).
`packages/test_utils` is an `rlib` and is not built as a deployable Wasm.

## Testnet Deployment

The deployment scripts are testnet-only and refuse any network other than `testnet`. They never
store or accept private keys in repository files; the signer must already exist as a
`stellar-cli` identity.

```bash
export STELLAR_ACCOUNT=<funded-testnet-identity>
./scripts/deploy_testnet.sh
./scripts/initialize_contracts.sh
./scripts/verify_deployment.sh
```

Optional expanded verification (real testnet transactions; uses the test-only `MockStrategyAdapter`
from `packages/test_utils`, not an external DeFi integration):

```bash
./scripts/build_test_adapter.sh
export OPERATOR_ACCOUNT=<separate-funded-testnet-identity>
./scripts/verify_extended_testnet.sh
```

Only public addresses, contract IDs, Wasm hashes, and network metadata are written to
`deployments/testnet/contracts.json`. Mainnet deployment is intentionally not automated and
requires an independent audit, explicit written approval, and a separate release procedure.

## Documentation

- `docs/ARCHITECTURE.md` — components, flows, and design constraints
- `docs/CONTRACTS.md` — contract APIs, authorization, behavior, and invariants
- `docs/STORAGE_LAYOUT.md` — storage keys and TTL policy
- `docs/EVENTS.md` — event topics, data layouts, and backend indexing notes
- `docs/ERROR_CODES.md` — stable error codes 1–60
- `docs/SECURITY.md` — implemented controls and non-goals (not audited)
- `docs/THREAT_MODEL.md` — actors, trust boundaries, threats, residual risks
- `docs/RESIDUAL_RISKS.md` — disclosed unresolved risks and limitations
- `docs/AI_SECURITY_BOUNDARY.md` — AI advisory-only boundary and user custody
- `docs/INTEGRATIONS.md` — strategy adapter interface and integration requirements
- `docs/DEPLOYMENT.md` — toolchain, deployment procedure, constructor wiring, mainnet policy
- `docs/TESTING.md` — test commands, inventories, and limitations
- `docs/TESTNET_VERIFICATION.md` — actual testnet deployment evidence
- `docs/BACKEND_INTERFACE.md` — backend integration specification
- `docs/FRONTEND_INTERFACE.md` — frontend integration specification

## Security Disclosures

- These contracts have **not** been independently audited. Do not treat test results or a testnet
  deployment as an audit.
- No external DeFi protocol integration is operational or verified against a live target
  deployment. `MockStrategyAdapter` exists only for tests and testnet verification; it is not a
  production adapter or an external protocol integration.
- Users retain asset control through non-transferable shares and permissionless withdrawal paths;
  the smart contracts are the final authority. AI components must never receive unrestricted
  on-chain authority or private keys.
- Never commit private keys, seed phrases, or `.env` files. See `SECURITY.md` and
  `CONTRIBUTING.md`.
