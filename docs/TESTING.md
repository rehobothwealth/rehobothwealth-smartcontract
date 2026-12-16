# Testing

## Commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/build.sh
```

Testnet verification commands (require funded `stellar-cli` identities and real testnet
transactions; never put private keys in repository files):

```bash
scripts/build_test_adapter.sh
scripts/verify_extended_testnet.sh
```

## Test Inventory

### Unit tests (inside contract crates)

61 unit tests across contracts:

| Crate | Tests |
|---|---:|
| `access-manager` | 9 |
| `asset-registry` | 6 |
| `emergency-manager` | 4 |
| `fee-manager` | 6 |
| `risk-manager` | 8 |
| `strategy-executor` | 5 |
| `strategy-registry` | 5 |
| `treasury-manager` | 3 |
| `vault-factory` | 4 |
| `vault-share-token` | 6 |
| `yield-distributor` | 5 |
| `investment-vault` | integration-tested (no inline unit module) |

### Integration tests (`integration-tests/tests/`)

62 integration tests across 9 files:

| File | Tests | Coverage |
|---|---:|---|
| `deposits_withdrawals.rs` | 13 | First/proportional deposits, partial/full withdrawals, strategy recall, slippage, inactive vaults, disabled assets, share price after yield, losses, rounding, user auth, untracked users |
| `vault_lifecycle.rs` | 6 | Factory deployment, metadata, second vault per asset, activate/deactivate, factory-only active flag, role grant and admin transfer |
| `strategy_execution.rs` | 8 | Allocate/recall/harvest, strategy and exposure limits, total exposure cap, inactive/unknown strategies, input validation, recall slippage, permissions, unregistered vault rejection |
| `yield_distribution.rs` | 8 | Pool config validation, funding, single/multi-depositor accrual, proportional split and settlement, funding/period caps, rate updates, missing pool behavior |
| `permissions.rs` | 8 | AccessManager role/admin rules, admin-only functions, asset/fee/risk/strategy roles, share token non-transferability, factory/vault authority, revocation |
| `emergency_scenarios.rs` | 4 | Global emergency blocking deposits/strategy but not exits, vault pause lifecycle, strategy block lifecycle, tightening-only emergency override |
| `security.rs` | 7 | Hostile adapter reentrancy across paths, failed deposit state stability, failed withdrawal rollback, strategy failure rollback, wrong admin acceptance, overflow rejection, lock reset |
| `invariants.rs` | 2 | Accounting and asset conservation invariants across 80 deterministic randomized actions and clean full exit; no withdrawal overpayment |
| `events.rs` | 6 | Exact SDK XDR event equality for all required events and fee/distributor/pool/lifecycle events |

## Test Techniques

- `soroban_sdk::Env` test environment with `mock_all_auths` for happy paths and `mock_auths(&[])`
  to verify authorization is actually required.
- `try_*` client calls assert specific contract errors (`Error::Variant.into()`).
- Events are checked with `env.events().all().filter_by_contract(...)` and `.to_xdr(...)` against
  the declared `#[contractevent]` structs.
- `ReentrantAdapter` in `integration-tests/src/lib.rs` is a hostile strategy adapter used to verify
  reentrancy protection and atomic rollback.
- `MockStrategyAdapter` in `packages/test_utils` simulates principal, yield, and losses.

## Limitations

- These tests are engineering tests, not an independent audit.
- No external protocol (Blend/DEX/etc.) is tested because no such integration is implemented.
- `scripts/verify_extended_testnet.sh` uses the test-only `MockStrategyAdapter` from
  `packages/test_utils`; this does not constitute an external protocol integration.
- Fuzzing is a fixed deterministic action sequence, not a coverage-guided fuzzer.
- Testnet verification is separate and documented in `docs/TESTNET_VERIFICATION.md`.
