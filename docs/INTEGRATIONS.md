# External Protocol Integrations

## Status

No external protocol integration is operational in this repository.

- No Blend, DEX, lending, or oracle integration is implemented.
- No external contract addresses are hardcoded or invented.
- `packages/test_utils::MockStrategyAdapter` is a test double only and must not be deployed to
  production.
- Stellar Testnet verification in `docs/TESTNET_VERIFICATION.md` deploys `MockStrategyAdapter` as a
  test-only adapter to exercise vault strategy allocate/recall/harvest paths. That deployment is not
  an external protocol integration and provides no evidence for any live DeFi protocol.

## Strategy Adapter Interface

External strategies integrate through the `StrategyAdapterInterface` in
`packages/interfaces/src/lib.rs`:

```rust
pub trait StrategyAdapterInterface {
    fn deposit(env: Env, vault: Address, asset: Address, amount: i128);
    fn withdraw(env: Env, vault: Address, asset: Address, amount: i128) -> i128;
    fn harvest(env: Env, vault: Address, asset: Address) -> i128;
    fn value(env: Env, vault: Address, asset: Address) -> i128;
}
```

Adapter expectations:

- Every function is called by `StrategyExecutor`; adapters must require executor authorization for
  state-changing calls (`deposit`, `withdraw`, `harvest`).
- `deposit` transfers/allocates the specified asset amount received from the vault.
- `withdraw` returns the actual asset amount transferred back to the vault (may be less than
  requested, bounded by available liquidity) and updates adapter state.
- `harvest` realizes profit, transfers realized profit to the vault, and returns the realized profit.
- `value` reports the adapter's accounting value for the vault position; the vault trusts this
  value when updating `total_deployed`.
- Adapters must not assume transfers are available during emergencies; recall must remain possible
  unless the external protocol itself is frozen.

## Implementation Checklist for a Real Protocol Integration

Before any integration can be described as operational:

1. Verify the protocol's official documentation, network addresses, and function signatures for the
   targeted Stellar network and protocol version.
2. Implement an adapter contract against the actual protocol interfaces; do not copy deprecated or
   unverified examples.
3. Add unit tests using the protocol's official test harness or verified mocks.
4. Add integration tests against the actual target deployment (testnet/fork as applicable), with
   recorded evidence.
5. Review asset decimals, rounding, slippage, withdrawal liquidity, and failure modes.
6. Register the adapter and strategy through governance (`StrategyManager`) with conservative
   allocation caps and risk limits.
7. Obtain an independent security audit before mainnet use.

This repository does not claim any protocol integration is operational. References to Blend or DEX
protocols are architectural intent only until implemented and verified against actual deployments.
