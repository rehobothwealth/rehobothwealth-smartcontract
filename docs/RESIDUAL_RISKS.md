# Disclosure of Residual Risks and Open Work

This file lists unresolved risks and intentionally unimplemented items. Nothing here is audited,
and no external protocol integration is claimed operational.

## Not Audited

- No independent security audit has been completed.
- No formal verification or property-based fuzzing tool has been run beyond the deterministic
  randomized action sequence and invariant tests in `integration-tests/`.
- Unit test coverage is concentrated in the contracts; `investment_vault` logic is primarily
  covered through integration tests rather than inline unit tests.

## Product and Accounting Limitations

- Vault shares are non-transferable; there is no secondary transfer or approval behavior by design.
- There is no upgrade migration path for deployed vaults. `VaultFactory` can update Wasm hashes for
  future vaults only.
- Strategy IDs remain recorded after a position reaches zero; there is no removal function, and
  a vault can reach the 16-position limit through historical strategy usage.
- Withdrawals rely on at most two recall passes through strategies. If adapters report delayed
  liquidity or fail to transfer, a withdrawal may fail with `InsufficientLiquidity` or revert.
- Strategy losses are reflected pro-rata when position values are updated; there is no loss
  socialization mechanism beyond proportional share value decline.
- Direct token transfers ("donations") to the vault are not credited in vault accounting and can
  desynchronize raw token balance from `idle_assets`.
- Rounding is floor-based and favors remaining shareholders/vault; dust may remain after full
  exits in some sequences, although tests assert zero stranded accounting for covered sequences.
- Management fee accrual uses ledger timestamps and a 365-day year; it is time-based and capped to
  half of assets per single accrual.
- Performance fee uses a conservative pre-fee high-water mark; fee dilution and fee shares are
  deducted via share minting.
- Reward distribution is time-rate based per pool, not market yield; unclaimed rewards remain in
  the distributor until claimed, and there is no sweep/recovery function for misconfigured pools.
- `AssetRegistry` assumes standard SEP-41-like token behavior (`decimals`, `transfer`, `balance`);
  fee-on-transfer, rebasing, or malicious tokens are not handled.
- `TreasuryManager` is separate from vault funds; there is no automatic fee forwarding into the
  treasury.

## Operational and Governance Risks

- A single admin address holds implicit all-role authority. Production deployment requires a
  multisig / key-management plan and separation of operational roles.
- EmergencyAdmin can only pause/tighten; Admin is required to unpause/clear. Availability depends on
  admin responsiveness.
- Scripts use `stellar-cli` identities stored outside the repository; operators must secure and
  fund those accounts.
- No monitoring, alerting, keeper bot, backend, or frontend exists in this repository.
- Testnet state may reset or expire according to network policies; testnet deployment evidence is
  point-in-time.

## External Integrations

- No Blend, DEX, oracle, or other external protocol adapter is implemented.
- `packages/test_utils::MockStrategyAdapter` is a test-only contract and must never be deployed to
  production.
- Real adapter implementations require protocol-specific review, official documentation
  verification, address verification on the target network, and both unit and integration tests
  against the actual target deployment before any operational claim.

## Mainnet

- Mainnet has not been deployed.
- Mainnet deployment is intentionally absent from automated workflows and scripts. It requires
  explicit approval, a completed independent audit, and a separate release procedure.
