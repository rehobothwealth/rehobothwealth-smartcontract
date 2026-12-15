# Backend Integration Interface (Version 1)

This document specifies how a backend service integrates with the RehobothWealth contracts. Backend
code is not part of this repository. Contract addresses and network metadata must be loaded from
`deployments/<network>/contracts.json`; do not hardcode or invent contract IDs.

## Network Configuration

- Stellar network passphrase and RPC URL must match the target deployment record.
- Testnet deployment records are produced by `scripts/deploy_testnet.sh`.
- Contract IDs are Stellar StrKey contract addresses (`C...`, 56 characters).
- Wasm hashes for factory vault creation are recorded under `wasm_hashes`.

## Contract Set

| Key in `contracts.json` | Contract | Purpose |
|---|---|---|
| `access_manager` | AccessManager | Roles and admin state |
| `asset_registry` | AssetRegistry | Supported assets |
| `fee_manager` | FeeManager | Fee config and quotes |
| `emergency_manager` | EmergencyManager | Emergency/pause/block flags |
| `risk_manager` | RiskManager | Base/effective risk limits |
| `strategy_registry` | StrategyRegistry | Registered strategies |
| `yield_distributor` | YieldDistributor | Reward pools |
| `strategy_executor` | StrategyExecutor | Vault-only strategy execution |
| `treasury_manager` | TreasuryManager | Protocol treasury balances |
| `vault_factory` | VaultFactory | Deploys and registers vaults |

Vault and share-token instances are created by `vault_factory.create_vault`; index
`VaultCreated` events and/or call `get_vault_by_asset` / `get_vaults` to discover them.

## Read APIs for Indexers and API Servers

All view functions are callable via Soroban RPC simulation (`--send=no` with stellar-cli) and can
be exposed by a backend.

### Discovery and configuration

- `VaultFactory.get_vault_count() -> u32`
- `VaultFactory.get_vaults(offset: u32, limit: u32) -> Vec<Address>` (limit clamped to 50)
- `VaultFactory.get_vault_record(vault: Address) -> Option<VaultRecord>`
- `VaultFactory.get_vault_by_asset(asset: Address) -> Option<Address>`
- `VaultFactory.is_registered_vault(vault: Address) -> bool`
- `VaultFactory.get_wasm_hashes() -> (BytesN<32>, BytesN<32>)`
- `AccessManager.get_admin()`, `get_pending_admin()`, `has_role(account, role)`
- `AssetRegistry.get_asset(asset) -> Option<AssetInfo>`, `is_supported(asset) -> bool`
- `FeeManager.get_fee_config() -> FeeConfig`, `quote_management_fee(assets, elapsed_seconds)`,
  `quote_performance_fee(gain)`, `max_management_fee_bps()`, `max_performance_fee_bps()`
- `RiskManager.get_base_limits()`, `get_emergency_override()`, `get_effective_limits()`
- `EmergencyManager.is_emergency_active()`, `is_vault_paused(vault)`, `is_strategy_blocked(id)`,
  `is_deposit_paused(vault)`, `is_strategy_paused(vault, id)`
- `StrategyRegistry.get_strategy(id) -> Option<StrategyInfo>`, `is_strategy_active(id)`,
  `get_strategy_count()`
- `YieldDistributor.get_pool(vault) -> Option<RewardPool>`, `get_claimable(vault, user)`,
  `get_pool_balance(vault)`

### Vault state

`InvestmentVault.get_vault_info() -> VaultInfo` returns:

```text
vault, factory, asset, share_token,
total_assets, idle_assets, total_deployed,
total_shares, share_price, high_water_mark,
last_fee_accrual, active, strategy_count
```

Additional views: `get_asset`, `get_share_token`, `get_total_assets`, `get_total_shares`,
`get_share_price`, `get_user_shares(user)`, `get_user_position(user)`,
`get_strategy_position(strategy_id)`, `get_strategy_ids()`, `get_strategy_count()`, `is_active()`.

Share token views: `total_supply`, `balance(id)`, `allowance(from, spender)`, `decimals`, `name`,
`symbol`, `get_vault()`.

## Transaction APIs

Users authorize their own flows. Backend services must build transactions with Soroban authorization
entries for the user; the user signs. A backend must never hold unrestricted user keys.

| Operation | Contract call | Auth |
|---|---|---|
| Deposit | `InvestmentVault.deposit(user, amount, min_shares)` | `user` |
| Withdraw | `InvestmentVault.withdraw(user, shares, min_assets_out)` | `user` |
| Claim rewards | `YieldDistributor.claim(caller, vault)` | `caller` |
| Deploy new vault | `VaultFactory.create_vault(caller, asset, name, symbol)` | `VaultManager` role |
| Activate/deactivate vault | `VaultFactory.set_vault_active(caller, vault, active)` | `VaultManager` role |
| Allocate/recall/harvest | `InvestmentVault.allocate_to_strategy`, `recall_from_strategy`, `harvest_strategy` | `StrategyManager` or `Operator` |
| Register asset | `AssetRegistry.register_asset(caller, asset, symbol, decimals)` | `AssetManager` role |
| Configure fees | `FeeManager.set_fee_config(caller, mgmt_bps, perf_bps, recipient)` | `FeeManager` role |
| Set risk limits | `RiskManager.set_limits(caller, limits)` | `RiskManager` role |
| Emergency actions | `EmergencyManager.activate_emergency` / `pause_vault` / `block_strategy` | `EmergencyAdmin` role |
| Emergency recovery | `EmergencyManager.deactivate_emergency` / `unpause_vault` / `unblock_strategy`, `RiskManager.clear_emergency_override` | Admin |
| Treasury withdrawal | `TreasuryManager.withdraw(caller, asset, recipient, amount)` | `caller` auth + treasury/role/withdrawer |

For deposit/withdraw transactions, submit `amount`/`shares` as `i128` in the asset's smallest units
and `min_shares`/`min_assets_out` as slippage protection. Always simulate before signing; surface
slippage and limit errors to the user.

## Event Indexing

Event schemas and topic/data fields are specified in `docs/EVENTS.md`. Index at least:

- `VaultCreated`, `VaultActivated`, `VaultDeactivated`
- `Deposit`, `Withdrawal`, `SharesMinted`, `SharesBurned`
- `StrategyRegistered`, `StrategyActivated`, `StrategyDeactivated`, `StrategyExecuted`
- `YieldRecorded` (both vault and yield distributor instances)
- `RewardPoolConfigured`, `RewardRateUpdated`, `RewardClaimed`
- `FeeCollected`, `FeeConfigUpdated`
- `AssetRegistered`, `AssetDisabled`, `AssetEnabled`
- `RiskLimitUpdated`
- `EmergencyActivated`, `EmergencyDeactivated`, `VaultPaused`, `VaultUnpaused`,
  `StrategyBlocked`, `StrategyUnblocked`
- `AdministratorChanged`, `AdminTransferProposed`, `AdminTransferCancelled`, `RoleGranted`,
  `RoleRevoked`
- `TreasuryAddressUpdated`, `WithdrawerUpdated`, `TreasuryWithdrawal`

Index by `(contract_id, event_type, topics)` and use ledger sequence/close time for ordering. Do
not derive balances solely from events without reconciliation against view calls or token balances.

## Error Contract

Map contract error codes from `docs/ERROR_CODES.md` to stable backend error codes/responses. Do not
renumber shared error codes. Separate simulation/signing/RPC errors from contract errors.

## Data Representation

- Amounts and shares: signed 128-bit integers (`i128`) in smallest token units.
- Basis points: `u32` with denominator `10_000`; hard fee caps `200` (management) and `2_000`
  (performance).
- Share price and high-water mark: `SCALE = 1_000_000_000_000` fixed point.
- Timestamps: ledger seconds (`u64`).
- Roles: numeric `0..=9` as defined in `docs/CONTRACTS.md` / `shared_types`.
- Addresses: Soroban `Address` (account `G...` or contract `C...`).

## Security Requirements for Backend

- Never store user private keys or seed phrases.
- Never attempt to bypass user authorization by impersonating users; sign only with service-owned
  keys within their granted roles.
- Treat AI-generated suggestions as untrusted input; apply human review and on-chain limits.
- Verify deployment records and network passphrases before submitting transactions.
- Do not log secrets or signed transaction envelopes containing sensitive material.
