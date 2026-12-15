# Events

Events use `soroban_sdk::contractevent`. Fields marked `#[topic]` are topic entries; the remaining
fields are event data. Every event is published by the contract listed in the section heading.
Exact event equality is covered by `integration-tests/tests/events.rs`.

## Required Contract Events

### `vault_factory`

| Event | Topics | Data |
|---|---|---|
| `VaultCreated` | `vault: Address`, `asset: Address` | `share_token: Address`, `name: String`, `symbol: String`, `created_at: u64` |
| `VaultActivated` | `vault: Address`, `activated_by: Address` | `timestamp: u64` |
| `VaultDeactivated` | `vault: Address`, `deactivated_by: Address` | `timestamp: u64` |
| `WasmHashesUpdated` | `updated_by: Address` | `vault_wasm_hash: BytesN<32>`, `share_token_wasm_hash: BytesN<32>` |

### `investment_vault`

| Event | Topics | Data |
|---|---|---|
| `Deposit` | `user: Address`, `asset: Address` | `amount: i128`, `shares: i128`, `timestamp: u64` |
| `Withdrawal` | `user: Address`, `asset: Address` | `shares: i128`, `assets_out: i128`, `timestamp: u64` |
| `SharesMinted` | `user: Address` | `shares: i128`, `timestamp: u64` |
| `SharesBurned` | `user: Address` | `shares: i128`, `timestamp: u64` |
| `YieldRecorded` | `strategy_id: u32` | `asset: Address`, `profit: i128`, `value_after: i128`, `timestamp: u64` |
| `FeeCollected` | `fee_kind: u32`, `recipient: Address` | `asset: Address`, `fee_assets: i128`, `shares: i128`, `timestamp: u64` |

`FeeCollected.fee_kind`: `1` = management fee, `2` = performance fee.

### `strategy_registry`

| Event | Topics | Data |
|---|---|---|
| `StrategyRegistered` | `strategy_id: u32`, `adapter: Address` | `name: String`, `asset: Address`, `max_allocation_bps: u32`, `registered_at: u64` |
| `StrategyActivated` | `strategy_id: u32`, `activated_by: Address` | `timestamp: u64` |
| `StrategyDeactivated` | `strategy_id: u32`, `deactivated_by: Address` | `timestamp: u64` |
| `StrategyLimitUpdated` | `strategy_id: u32`, `updated_by: Address` | `max_allocation_bps: u32` |

### `strategy_executor`

| Event | Topics | Data |
|---|---|---|
| `StrategyExecuted` | `vault: Address`, `strategy_id: u32` | `action: u32`, `asset: Address`, `requested_amount: i128`, `actual_amount: i128`, `value_after: i128` |
| `VaultFactorySet` | `factory: Address`, `set_by: Address` | none |

`StrategyExecuted.action`: `1` = allocate, `2` = recall, `3` = harvest. For harvest,
`requested_amount` is `0` and `actual_amount` is the realized profit.

### `yield_distributor`

| Event | Topics | Data |
|---|---|---|
| `RewardPoolConfigured` | `vault: Address` | `reward_asset: Address`, `reward_rate: i128`, `period_end: u64` |
| `RewardRateUpdated` | `vault: Address` | `reward_rate: i128`, `period_end: u64`, `updated_by: Address` |
| `YieldRecorded` | `vault: Address` | `reward_asset: Address`, `amount: i128`, `total_funded: i128`, `timestamp: u64` |
| `RewardClaimed` | `vault: Address`, `user: Address` | `reward_asset: Address`, `amount: i128` |

The distributor `YieldRecorded` event is emitted when a reward pool is funded; it is distinct from
the vault `YieldRecorded` event emitted on strategy harvest.

### `asset_registry`

| Event | Topics | Data |
|---|---|---|
| `AssetRegistered` | `asset: Address` | `symbol: String`, `decimals: u32`, `registered_at: u64` |
| `AssetDisabled` | `asset: Address` | none |
| `AssetEnabled` | `asset: Address` | none |

### `risk_manager`

| Event | Topics | Data |
|---|---|---|
| `RiskLimitUpdated` | `update_kind: u32`, `updated_by: Address` | `limits: RiskLimits` |

`RiskLimitUpdated.update_kind`: `1` = base limits, `2` = emergency override applied, `3` = override
cleared. For kind 2 the emitted limits are the effective merged limits.

### `emergency_manager`

| Event | Topics | Data |
|---|---|---|
| `EmergencyActivated` | `activated_by: Address` | `reason: String`, `timestamp: u64` |
| `EmergencyDeactivated` | `deactivated_by: Address` | `timestamp: u64` |
| `VaultPaused` | `vault: Address`, `paused_by: Address` | `reason: String`, `timestamp: u64` |
| `VaultUnpaused` | `vault: Address`, `unpaused_by: Address` | `timestamp: u64` |
| `StrategyBlocked` | `strategy_id: u32`, `blocked_by: Address` | `reason: String`, `timestamp: u64` |
| `StrategyUnblocked` | `strategy_id: u32`, `unblocked_by: Address` | `timestamp: u64` |

### `access_manager`

| Event | Topics | Data |
|---|---|---|
| `AdministratorChanged` | `new_admin: Address` | `old_admin: Option<Address>` |
| `AdminTransferProposed` | `current_admin: Address` | `proposed_admin: Address` |
| `AdminTransferCancelled` | `admin: Address` | none |
| `RoleGranted` | `account: Address`, `role: u32` | `granted_by: Address` |
| `RoleRevoked` | `account: Address`, `role: u32` | `revoked_by: Address` |

`RoleGranted.role` / `RoleRevoked.role` use the numeric `Role` codes: `0` Admin, `1` VaultManager,
`2` StrategyManager, `3` RiskManager, `4` EmergencyAdmin, `5` FeeManager, `6` TreasuryManager,
`7` YieldManager, `8` AssetManager, `9` Operator.

## Additional Events

### `fee_manager`

| Event | Topics | Data |
|---|---|---|
| `FeeConfigUpdated` | `fee_recipient: Address` | `management_fee_bps: u32`, `performance_fee_bps: u32`, `updated_by: Address` |

### `treasury_manager`

| Event | Topics | Data |
|---|---|---|
| `TreasuryAddressUpdated` | `old_address: Address`, `new_address: Address` | `updated_by: Address` |
| `WithdrawerUpdated` | `account: Address` | `allowed: bool`, `updated_by: Address` |
| `TreasuryWithdrawal` | `asset: Address`, `recipient: Address`, `caller: Address` | `amount: i128`, `timestamp: u64` |

### Test-only: `packages/test_utils`

| Event | Topics | Data |
|---|---|---|
| `AdapterYieldCredited` | `vault: Address` | `amount: i128` |

## Backend Indexing Notes

- Use contract ID + event name + topic fields to index events.
- `timestamp` values are ledger timestamps (`env.ledger().timestamp()`).
- Amounts are `i128` in the asset's smallest units.
- `SharesMinted` / `SharesBurned` accompany `Deposit` / `Withdrawal` respectively.
- For fee accrual triggered by deposits/withdrawals/harvests, `FeeCollected` may appear before the
  triggering user event in the same transaction.
- Event schemas are part of the integration contract; changes require coordinated backend/frontend
  updates.
