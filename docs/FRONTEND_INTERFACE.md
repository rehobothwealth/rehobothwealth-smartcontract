# Frontend Integration Interface (Version 1)

This document specifies the data and transaction shapes a frontend wallet/client needs. Frontend
code is not part of this repository. Contract IDs must come from the deployment record
(`deployments/testnet/contracts.json`); never invent or hardcode unverified addresses.

## Core User Flows

### Connect and discover

1. Connect a Stellar wallet and configure the network from the deployment record (RPC URL and
   network passphrase).
2. Read `VaultFactory.get_vault_count`, `get_vaults(offset, limit)`, and `get_vault_record(vault)`
   to list vaults and their `asset`, `share_token`, `name`, `symbol`, `active` fields.
3. For a selected vault read `InvestmentVault.get_vault_info()` and token metadata
   (`decimals`, `symbol`) from the asset contract / `AssetRegistry.get_asset`.
4. Read `EmergencyManager.is_deposit_paused(vault)` and `is_vault_paused(vault)` to explain deposit
   availability. Withdrawals remain available when paused or during an emergency.

### Deposit

- Call `InvestmentVault.deposit(user, amount, min_shares)` with the user's wallet authorization.
- Convert user-entered token amount to smallest units using asset decimals.
- `min_shares` provides slippage protection; compute with a user-selected tolerance from current
  `get_share_price` / preview, or use `0` only when the user explicitly accepts it.
- Display expected shares, resulting share balance, and any risk/fee notes. Deposits may fail with
  `VaultInactive`, `VaultPaused`, `AssetDisabled`, `DepositLimitExceeded`, `UserLimitExceeded`,
  `SlippageExceeded`, or `InvalidSharePrice`.

### Withdraw

- Call `InvestmentVault.withdraw(user, shares, min_assets_out)` with user authorization.
- `shares` is in share-token units; `get_user_shares(user)` and `get_user_position(user)` provide
  current balance and pro-rata asset value.
- `min_assets_out` protects against strategy recall value changes/slippage.
- Display assets out from the simulated transaction before signing.
- Withdrawals can fail with `InsufficientShares`, `InsufficientLiquidity`, `SlippageExceeded`,
  `WithdrawalLimitExceeded`, or `InvalidState` (for example zero assets).

### Rewards

- Read `YieldDistributor.get_pool(vault)` and `get_claimable(vault, user)`.
- Call `YieldDistributor.claim(caller, vault)` with the user's authorization.
- Show `RewardNothingToClaim` as an empty-state, not an unexpected error.

### Shares

- Shares are **non-transferable**. Do not offer transfer, approval, or DEX trading flows for the
  share token. Display share balance via `VaultShareToken.balance(user)` (or vault
  `get_user_shares`).
- On-chain errors `TransferDisabled` should be handled gracefully if a wallet attempts these calls.

### Admin / Operations (only if frontend supports role-gated tooling)

- Role-gated actions require the wallet to hold the relevant `AccessManager` role (or be admin).
- Use simulation and clear confirmation before submitting: role grants (`grant_role`/`revoke_role`
  with numeric role codes), asset registration, vault creation/activation, fee config, risk limits,
  strategy registration, emergency pause/activate/block, unpause/deactivate/clear override
  (admin-only), and treasury actions.
- Never present AI suggestions as automatically executed privileged operations; require explicit
  human confirmation.

## Authorization and Transaction Building

- Build Soroban transactions with `require_auth` entries for the connected wallet address.
- Use simulation to obtain footprints, resource fees, and return/error results before asking the
  user to sign.
- Handle contract errors from `docs/ERROR_CODES.md`; show specific messages for user-facing codes
  (limits, slippage, pause, asset disabled, insufficient shares/liquidity, nothing to claim).
- Use `send=no` simulation for previews and read-only calls.

## Display Data

- `total_assets`, `idle_assets`, `total_deployed`, `total_shares`, `share_price`,
  `high_water_mark`, `last_fee_accrual`, `active`, `strategy_count` from `VaultInfo`.
- `share_price` and `high_water_mark` are scaled by `1e12` (`SCALE`). Format as decimal with asset
  decimals where appropriate.
- Fee config via `FeeManager.get_fee_config()`; caps are 200 bps management, 2000 bps performance.
- Risk limits via `RiskManager.get_effective_limits()`; basis-point fields use denominator 10_000.
- Strategy details via `StrategyRegistry.get_strategy(id)`; vault positions via
  `InvestmentVault.get_strategy_position(id)` and `get_strategy_ids()`.

## Safety and UX Requirements

- Show whether a vault is active and whether deposits are paused, but keep withdrawal access
  prominent when exits are still available.
- Present slippage controls for deposits/withdrawals.
- Do not imply guaranteed yield or principal protection.
- Do not store private keys/seed phrases in browser storage or send them to backend services.
- Do not claim external protocol integrations or audited status in UI copy; both are absent.
- Display testnet/production status from the configured deployment record and warn when using
  testnet assets.
