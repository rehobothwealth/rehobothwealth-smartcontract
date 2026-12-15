# Contracts

All contracts are compiled with `soroban-sdk` 30.0.0 to `wasm32v1-none`. Every state-changing entry
point that acts on behalf of an account requires Soroban authorization. "Role X" below means
`AccessManager.has_role(caller, X)` (the admin implicitly has all roles).

## Shared Packages

### `rehoboth-contract-errors`

Defines the stable `Error` enum (codes 1-60), `or_panic!`, and `abort_with!` macros. See
`docs/ERROR_CODES.md`.

### `rehoboth-shared-types`

Constants:

| Constant | Value |
|---|---|
| `SCALE` | `1_000_000_000_000` (1e12) |
| `BPS_DENOMINATOR` | `10_000` |
| `SECONDS_PER_YEAR` | `31_536_000` |
| `MAX_MANAGEMENT_FEE_BPS` | `200` (2%) |
| `MAX_PERFORMANCE_FEE_BPS` | `2_000` (20%) |
| `MAX_DECIMALS` | `18` |
| `MAX_STRATEGY_POSITIONS` | `16` |
| `TTL_THRESHOLD` | `100_000` ledgers |
| `TTL_EXTEND_TO` | `1_000_000` ledgers |

Public types: `Role`, `AssetInfo`, `FeeConfig`, `RiskLimits`, `StrategyInfo`, `VaultRecord`,
`VaultInfo`, `WithdrawalResult`, `RecallResult`, `HarvestResult`, `RewardPool`. Math helpers:
`mul_div_floor` (checked 256-bit floor multiply/divide), `bps_amount`, `checked_add`,
`checked_sub`.

### `rehoboth-interfaces`

Contract client traits generated from `#[contractclient]`: `AccessManagerClient`,
`AssetRegistryClient`, `FeeManagerClient`, `EmergencyManagerClient`, `RiskManagerClient`,
`StrategyRegistryClient`, `StrategyExecutorClient`, `StrategyAdapterClient`,
`VaultFactoryClient`, `InvestmentVaultClient`, `ShareTokenClient`. Also `require_role`,
`require_admin`, and `has_role` helpers used for cross-contract authorization.

### `rehoboth-test-utils`

`MockStrategyAdapter` is a test-only adapter contract. It is compiled as an `rlib` only and is not
part of Wasm deployment artifacts. It implements `deposit`, `withdraw`, `harvest`, `value` behind
executor authorization and exposes test controls (`credit_yield`, `simulate_loss`, `set_frozen`,
`get_principal`, `get_yield`). It is not an investment strategy.

## `access_manager`

Constructor: `__constructor(admin: Address)`.

State: admin, pending admin, explicit role grants.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `get_admin() -> Address` | view | Current admin |
| `get_pending_admin() -> Option<Address>` | view | Pending admin, if any |
| `has_role(account, role) -> bool` | view | Admin is implicitly granted every role; `Admin` cannot be explicitly granted |
| `grant_role(caller, role, account)` | Admin auth + caller is admin | Grants non-admin role; duplicate grant fails with `DuplicateRegistration` |
| `revoke_role(caller, role, account)` | Admin auth + caller is admin | Revokes explicit role; missing role fails with `RoleNotGranted` |
| `renounce_role(account, role)` | `account` auth | Removes own explicit role; `Admin` and missing grants rejected |
| `propose_admin(caller, new_admin)` | Admin auth + caller is admin | Sets pending admin; self-proposal rejected with `SameAdmin` |
| `accept_admin(new_admin)` | `new_admin` auth | Completes transfer only for the pending address |
| `cancel_admin_transfer(caller)` | Admin auth + caller is admin | Clears pending admin |

Events: `AdministratorChanged`, `AdminTransferProposed`, `AdminTransferCancelled`, `RoleGranted`,
`RoleRevoked`.

## `asset_registry`

Constructor: `__constructor(access_manager: Address)`.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `register_asset(caller, asset, symbol, decimals)` | Role `AssetManager` | Verifies `asset.decimals()` matches supplied decimals, symbol length 1-32, decimals <= 18; stores enabled asset |
| `disable_asset(caller, asset)` | Role `AssetManager` | Disables registered asset; already disabled fails with `AssetDisabled` |
| `enable_asset(caller, asset)` | Role `AssetManager` | Re-enables disabled asset; already enabled fails with `InvalidState` |
| `get_asset(asset) -> Option<AssetInfo>` | view | Asset metadata |
| `is_supported(asset) -> bool` | view | True only if registered and enabled |

Events: `AssetRegistered`, `AssetDisabled`, `AssetEnabled`.

## `risk_manager`

Constructor: `__constructor(access_manager: Address)`. Default base limits: amount fields `0`
(unlimited), `max_strategy_exposure_bps = 2_500`, `max_total_exposure_bps = 7_500`,
`max_slippage_bps = 500`.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `set_limits(caller, limits)` | Role `RiskManager` | Validates and stores base limits; emits `RiskLimitUpdated` kind 1 |
| `set_emergency_override(caller, limits)` | Role `EmergencyAdmin` | Accepts only limits that tighten base limits per field; zero override fields mean no override; emits kind 2 with effective limits |
| `clear_emergency_override(caller)` | Admin | Removes override; fails with `NoEmergencyActive` if none; emits kind 3 |
| `get_base_limits() -> RiskLimits` | view | Stored base limits |
| `get_emergency_override() -> Option<RiskLimits>` | view | Stored override |
| `get_effective_limits() -> RiskLimits` | view | Base merged with override |
| `validate_deposit(vault, user, asset, amount, user_value, vault_total)` | cross-contract | Enforces amount limits and per-user/vault totals |
| `validate_withdrawal(vault, user, asset, amount, user_value, vault_total)` | cross-contract | Enforces positivity, user/vault bounds, and single withdrawal limit |
| `validate_strategy_allocation(...)` | cross-contract | Enforces single allocation, per-strategy exposure bps, and total exposure bps |
| `validate_slippage(actual_out, min_out)` | cross-contract | Fails with `SlippageExceeded` when `actual_out < min_out` |

Event: `RiskLimitUpdated` (`update_kind`: 1 base, 2 override, 3 cleared).

## `fee_manager`

Constructor: `__constructor(access_manager: Address, initial_fee_recipient: Address)`. Initial
fees are zero.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `set_fee_config(caller, management_bps, performance_bps, recipient)` | Role `FeeManager` | Enforces caps 200 / 2_000 bps; recipient cannot be the fee manager contract |
| `set_fee_recipient(caller, recipient)` | Role `FeeManager` | Updates recipient through `set_fee_config` |
| `get_fee_config() -> FeeConfig` | view | Current config |
| `max_management_fee_bps() -> u32` | view | `200` |
| `max_performance_fee_bps() -> u32` | view | `2_000` |
| `quote_management_fee(assets, elapsed_seconds) -> i128` | view | `floor(floor(assets * bps / 10_000) * elapsed / 31_536_000)` |
| `quote_performance_fee(gain) -> i128` | view | `floor(gain * bps / 10_000)`; non-positive gains return 0 |

Event: `FeeConfigUpdated`.

Fee accrual in `InvestmentVault`:

- Management fee accrues on deposit, withdraw, and harvest from the last accrual timestamp. Fee
  shares are minted to `fee_recipient`: `fee_shares = floor(total_shares * fee_assets / (total_assets -
  fee_assets))`, capped so a single accrual never exceeds half of total assets. Requires
  `total_assets > 0` and `total_shares > 0`.
- Performance fee applies on harvest profit above the high-water mark. The high-water mark is
  initialized on the first deposit as `floor(total_assets * SCALE / total_shares)` and updated to
  the pre-performance-fee share price after a profitable harvest. Fee assets are converted to
  shares with the same formula and minted to `fee_recipient`.
- `FeeCollected.fee_kind`: `1` management, `2` performance.

## `emergency_manager`

Constructor: `__constructor(access_manager: Address)`.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `activate_emergency(caller, reason)` | Role `EmergencyAdmin` | Sets global emergency; duplicate fails with `EmergencyActive` |
| `deactivate_emergency(caller)` | Admin | Clears global emergency; missing fails with `NoEmergencyActive` |
| `pause_vault(caller, vault, reason)` | Role `EmergencyAdmin` | Sets per-vault pause; duplicate fails with `VaultPauseAlreadySet` |
| `unpause_vault(caller, vault)` | Admin | Clears per-vault pause; missing fails with `VaultNotPaused` |
| `block_strategy(caller, strategy_id, reason)` | Role `EmergencyAdmin` | Sets strategy block; duplicate fails with `StrategyBlockAlreadySet` |
| `unblock_strategy(caller, strategy_id)` | Admin | Clears strategy block; missing fails with `InvalidState` |
| `is_emergency_active() -> bool` | view | Global flag |
| `is_vault_paused(vault) -> bool` | view | Vault pause flag |
| `is_strategy_blocked(strategy_id) -> bool` | view | Strategy block flag |
| `is_deposit_paused(vault) -> bool` | view | Emergency active OR vault paused |
| `is_strategy_paused(vault, strategy_id) -> bool` | view | Emergency active, vault paused, OR strategy blocked |

Events: `EmergencyActivated`, `EmergencyDeactivated`, `VaultPaused`, `VaultUnpaused`,
`StrategyBlocked`, `StrategyUnblocked`.

## `strategy_registry`

Constructor: `__constructor(access_manager: Address, asset_registry: Address)`.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `register_strategy(caller, name, adapter, asset, max_allocation_bps)` | Role `StrategyManager` | Name length 1-64, cap <= 10_000, adapter not self or asset, asset registered and enabled, unique `(adapter, asset)`; assigns incrementing ID |
| `set_strategy_active(caller, strategy_id, active)` | Role `StrategyManager` | Toggles active; no-op change fails with `InvalidState` |
| `update_max_allocation(caller, strategy_id, max_allocation_bps)` | Role `StrategyManager` | Cap <= 10_000 |
| `get_strategy(strategy_id) -> Option<StrategyInfo>` | view | Strategy metadata |
| `is_strategy_active(strategy_id) -> bool` | view | False if missing or inactive |
| `get_strategy_count() -> u32` | view | Number of strategies registered (IDs start at 1) |

Events: `StrategyRegistered`, `StrategyActivated`, `StrategyDeactivated`, `StrategyLimitUpdated`.

## `strategy_executor`

Constructor: `__constructor(access_manager, asset_registry, risk_manager, emergency_manager,
strategy_registry)`.

One-time wiring: `set_vault_factory(caller, factory)` (Admin only; second call fails with
`InvalidState`). `get_vault_factory() -> Option<Address>`.

Vault-only functions (require `vault.require_auth()` and a vault registered in the configured
factory):

| Function | Behavior |
|---|---|
| `allocate(vault, strategy_id, asset, amount, current_position, current_total, vault_total)` | Checks vault registered, asset enabled, emergency/strategy block, strategy active and asset match; checks strategy cap and risk limits; transfers asset vault -> adapter; calls adapter `deposit` then `value`; emits `StrategyExecuted` action 1 |
| `recall(vault, strategy_id, asset, amount)` | Calls adapter `withdraw` and `value`; emits action 2. Not blocked by emergency pauses |
| `harvest(vault, strategy_id, asset)` | Blocked by emergency/strategy pause; calls adapter `harvest` and `value`; emits action 3 |

`StrategyExecuted.action`: `1` allocate, `2` recall, `3` harvest.

## `yield_distributor`

Constructor: `__constructor(access_manager: Address, asset_registry: Address)`.

Reward pools accrue `reward_rate` tokens per second per pool (time-based, not per-share rate),
distributed pro-rata by share balance using a 1e12-scaled reward-per-share accumulator. Accrual is
capped by `reward_rate * elapsed`, remaining `total_funded - total_accrued`, and `period_end`.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `configure_pool(caller, vault, share_token, reward_asset, reward_rate, period_end)` | Role `YieldManager` | One pool per vault; rate >= 0; period end in future; reward asset registered and enabled; captures initial share supply |
| `set_reward_rate(caller, vault, reward_rate, period_end)` | Role `YieldManager` | Accrues at old rate, validates rate >= 0 and period end in future |
| `fund_pool(caller, vault, amount)` | Role `YieldManager` | Accrues, adds to `total_funded`, transfers reward tokens caller -> distributor |
| `notify_share_change(vault, user, old_shares, new_shares)` | `vault.require_auth()` | No-op if no pool; accrues and settles user at old shares, updates pool total shares |
| `claim(caller, vault)` | `caller` auth | Accrues, settles at current shares, requires pending > 0, checks `total_funded - total_distributed`, transfers rewards, updates `total_distributed` |
| `get_pool(vault) -> Option<RewardPool>` | view | Pool state |
| `get_claimable(vault, user) -> i128` | view | Simulated pending amount |
| `get_pool_balance(vault) -> i128` | view | Distributor's balance of the pool reward asset, or 0 if no pool |

Events: `RewardPoolConfigured`, `RewardRateUpdated`, `YieldRecorded` (distributor pool funding
event), `RewardClaimed`.

## `investment_vault`

Constructor: `__constructor(factory, access_manager, asset_registry, risk_manager, fee_manager,
emergency_manager, strategy_executor, strategy_registry, yield_distributor, share_token, asset)`.
Deployed by the factory; constructor rejects self-references and `share_token == asset`.

User functions:

| Function | Authorization | Behavior |
|---|---|---|
| `deposit(user, amount, min_shares) -> i128` | `user` auth | Requires active vault, no deposit pause, enabled asset, positive amount; accrues management fee; floor share calculation; risk checks; notifies distributor; mints shares; transfers asset; emits `Deposit`, `SharesMinted` |
| `withdraw(user, shares, min_assets_out) -> WithdrawalResult` | `user` auth | Allowed while paused/inactive/emergency; accrues management fee; recalls from strategies if needed; recomputes assets out; slippage and risk checks; notifies distributor; burns shares; transfers assets; emits `Withdrawal`, `SharesBurned` |

Strategy functions (Role `StrategyManager` or `Operator`):

| Function | Behavior |
|---|---|
| `allocate_to_strategy(caller, strategy_id, amount) -> i128` | Requires active vault, idle liquidity >= amount, max 16 strategy positions, known strategy; authorizes nested token transfer and calls executor; updates idle/deployed/position; returns adapter value after |
| `recall_from_strategy(caller, strategy_id, amount, min_received) -> i128` | Requires known strategy and amount <= recorded position; calls executor recall; enforces `min_received` via risk manager; updates accounting |
| `harvest_strategy(caller, strategy_id) -> i128` | Requires active vault and known strategy; accrues management fee; calls executor harvest; updates position/idle; applies performance fee; emits `YieldRecorded` |

Lifecycle and views:

- `set_active(active)` requires factory authorization only.
- `is_active()`, `get_asset()`, `get_share_token()`, `get_total_assets()`, `get_total_shares()`,
  `get_share_price()`, `get_user_shares(user)`, `get_user_position(user)`,
  `get_strategy_position(strategy_id)`, `get_strategy_ids()`, `get_strategy_count()`,
  `get_vault_info() -> VaultInfo`.

Accounting invariants:

- `total_assets = idle_assets + total_deployed`.
- `total_deployed = sum of recorded strategy positions`.
- `total_shares = share_token.total_supply = sum of user balances`.
- Share price = `floor(total_assets * SCALE / total_shares)` when shares exist, else 0.
- Strategy IDs remain recorded after a position is reduced to zero.

Events: `Deposit`, `Withdrawal`, `SharesMinted`, `SharesBurned`, `YieldRecorded`, `FeeCollected`.

## `vault_share_token`

Constructor: `__constructor(vault, name, symbol, decimals)`. Name 1-64 chars, symbol 1-16 chars,
decimals <= 18, vault cannot be self.

SEP-41-shaped non-transferable token:

- `total_supply()`, `balance(id)`, `allowance(from, spender)` (always 0), `decimals()`, `name()`,
  `symbol()`, `get_vault()`.
- `mint(to, amount)` and `burn_from_vault(from, amount)` require the bound vault's authorization.
- `transfer`, `transfer_from`, `approve`, `burn`, `burn_from` abort with `TransferDisabled`.
- No `transfer` event is emitted for disabled operations; mint/burn state changes are covered by
  vault events.

## `vault_factory`

Constructor: `__constructor(access_manager, asset_registry, risk_manager, fee_manager,
emergency_manager, strategy_executor, strategy_registry, yield_distributor, vault_wasm_hash,
share_token_wasm_hash)`. Hashes are validated as non-zero.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `set_wasm_hashes(caller, vault_hash, token_hash)` | Admin | Updates deployment hashes; validates non-zero |
| `get_wasm_hashes() -> (BytesN<32>, BytesN<32>)` | view | Current hashes |
| `create_vault(caller, asset, name, symbol) -> VaultRecord` | Role `VaultManager` | Requires registered/enabled asset, no existing vault for asset, valid name/symbol; deploys share token then vault with deterministic salts; registers vault; emits `VaultCreated` |
| `set_vault_active(caller, vault, active)` | Role `VaultManager` | Calls vault `set_active` with factory authority; duplicate state fails with `InvalidState`; emits `VaultActivated`/`VaultDeactivated` |
| `get_vault_record(vault) -> Option<VaultRecord>` | view | Vault registry record |
| `is_registered_vault(vault) -> bool` | view | True iff registered |
| `get_vault_by_asset(asset) -> Option<Address>` | view | Vault for an asset |
| `get_vault_count() -> u32` | view | Number of vaults |
| `get_vaults(offset, limit) -> Vec<Address>` | view | Paged list, limit clamped to 50 |

Events: `VaultCreated`, `VaultActivated`, `VaultDeactivated`, `WasmHashesUpdated`.

## `treasury_manager`

Constructor: `__constructor(access_manager, asset_registry, treasury_address)`. Holds only
protocol-owned treasury balances; user vault funds never pass through it.

Functions:

| Function | Authorization | Behavior |
|---|---|---|
| `set_treasury_address(caller, new_address)` | Role `TreasuryManager` | Updates treasury address, cannot be self |
| `set_withdrawer(caller, account, allowed)` | Role `TreasuryManager` | Adds/removes explicit withdrawer |
| `withdraw(caller, asset, recipient, amount)` | `caller` auth and (`caller == treasury` OR `TreasuryManager` role OR registered withdrawer) | Requires positive amount, recipient not self, registered/enabled asset, sufficient balance; transfers treasury tokens |
| `get_treasury_address()`, `is_withdrawer(account)`, `get_balance(asset)` | view | State |

Events: `TreasuryAddressUpdated`, `WithdrawerUpdated`, `TreasuryWithdrawal`.
