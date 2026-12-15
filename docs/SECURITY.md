# Security

## Audit Status

These contracts have **not** been independently audited. No audit report exists for this
repository. The tests in `integration-tests/` and unit tests inside contract crates provide
engineering verification only and are not a substitute for a professional security audit.

## Security Controls Implemented

### Authorization

- Every account-acting entry point calls Soroban `require_auth` for the acting address:
  `deposit`, `withdraw` (user), `claim` (caller), `renounce_role` / `accept_admin`, share
  `mint` / `burn_from_vault` (bound vault), vault `set_active` (factory), and treasury `withdraw`
  (caller).
- Service actions check roles through `AccessManager` using cross-contract `has_role`.
- `AccessManager` admin implicitly holds all roles; `Admin` cannot be granted or renounced as a
  normal role. Admin transfer is two-step (`propose_admin`, `accept_admin`) with `cancel`.
- `VaultFactory` is the only address allowed to flip a vault's active flag.
- `StrategyExecutor` requires vault authorization and checks the caller vault is registered in the
  configured factory; direct calls from arbitrary addresses fail with `UnauthorizedVault`.

### Accounting and Invariants

- Vault total assets = idle assets + total deployed across strategies.
- Strategy positions are tracked per strategy ID; `total_deployed` is updated by replacing the old
  position with the reported adapter `value` after each operation.
- Share supply is controlled by the bound non-transferable share token; only the vault can mint and
  burn.
- All user-facing calculations use checked 256-bit intermediate arithmetic with floor rounding
  toward the vault, preventing withdrawal overpayment.
- Asset conservation and accounting invariants are asserted across deterministic randomized action
  sequences in `integration-tests/tests/invariants.rs`.

### Reentrancy and Failure Atomicity

- `InvestmentVault` uses a persistent boolean lock around deposit/withdraw/allocate/recall/harvest
  flows; reentry returns `Reentrancy`.
- Withdrawals apply effect updates before token transfer.
- A hostile test adapter (`ReentrantAdapter`) attempts to reenter `withdraw` during allocation,
  harvest, and withdrawal; tests verify the lock blocks it and the transaction rolls back without
  accounting changes.
- Failed deposits, withdrawals, and strategy actions are covered by integration tests asserting
  state and token balances are unchanged.

### Access and Lifecycle Controls

- Assets must be registered and enabled; registration verifies token decimals.
- Strategy caps are bounded by 10_000 bps and exposure limits are enforced by `RiskManager`.
- Emergency admin can only tighten risk limits; loosening overrides fail with
  `EmergencyOverrideInvalid`. Clearing overrides and deactivating emergency pauses requires admin.
- Withdrawals and recalls remain available during deactivation, pauses, and global emergencies.
- The share token disables transfers, approvals, and public burns with `TransferDisabled`.

### Storage Hygiene

- Instance storage holds configuration and always bumps TTLs.
- Persistent keys for balances, pools, roles, positions, and records extend TTLs on access or write.
- `rust-toolchain.toml` pins the toolchain family and `Cargo.lock` pins dependency versions.

## Non-Goals / Not Provided

- No external protocol integrations are operational in this repository.
- No upgrade or migration proxy is implemented; contract Wasm is immutable after deployment and
  factory hash changes only affect future vault deployments.
- No off-chain keeper, backend, frontend, oracle, or AI authority exists on-chain.
- No mainnet deployment automation exists.

## Deployment Security

- Deployment scripts target testnet only and explicitly reject other networks.
- No private keys are accepted on the command line or stored in this repository; scripts use
  existing `stellar-cli` identities.
- Mainnet deployment requires explicit approval, an independent audit, and a separate release
  procedure not included in this repository's automation.
