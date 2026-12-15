# Error Codes

All contracts share the `rehoboth_contract_errors::Error` enum (`#[contracterror]`, `u32`).
Codes are stable and form part of the backend/frontend integration contract.

| Code | Name | Meaning |
|---:|---|---|
| 1 | `Unauthorized` | Caller failed contract-local authorization (also used for treasury withdraw authorization) |
| 2 | `InvalidArgument` | Invalid input argument or invalid configuration value |
| 3 | `ZeroAmount` | Amount must be positive |
| 4 | `MathOverflow` | Arithmetic overflow or checked conversion failure |
| 5 | `NotInitialized` | Required contract state/configuration is absent |
| 6 | `AlreadyInitialized` | Initialization attempted twice |
| 7 | `RoleNotGranted` | Caller lacks the required role or explicit role grant is missing |
| 8 | `NoPendingAdmin` | No admin transfer is pending |
| 9 | `InvalidAdminTransfer` | Caller is not the pending admin |
| 10 | `SameAdmin` | Proposed admin equals current admin |
| 11 | `InvalidRole` | Role cannot be granted/renounced (for example `Admin`) or is invalid |
| 12 | `AssetAlreadyRegistered` | Asset is already in the registry |
| 13 | `AssetNotRegistered` | Asset is not in the registry |
| 14 | `AssetDisabled` | Asset is registered but disabled |
| 15 | `InvalidAsset` | Asset does not match the expected strategy/vault asset |
| 16 | `VaultAlreadyRegistered` | A vault already exists for the asset |
| 17 | `VaultNotFound` | Vault is not registered in the factory |
| 18 | `VaultInactive` | Vault is deactivated |
| 19 | `VaultPaused` | Deposits are paused by emergency or vault pause |
| 20 | `DepositLimitExceeded` | Deposit exceeds single or vault total limits |
| 21 | `WithdrawalLimitExceeded` | Withdrawal exceeds limits or user value |
| 22 | `UserLimitExceeded` | Deposit exceeds per-user limit |
| 23 | `ExposureLimitExceeded` | Allocation exceeds strategy or total exposure limit |
| 24 | `StrategyLimitExceeded` | Allocation exceeds single or strategy cap |
| 25 | `SlippageExceeded` | `min_shares` / `min_assets_out` / `min_received` not met |
| 26 | `StrategyAlreadyRegistered` | Adapter/asset pair already registered |
| 27 | `StrategyNotFound` | Strategy ID unknown (or vault has not recorded it) |
| 28 | `StrategyInactive` | Strategy is deactivated |
| 29 | `StrategyBlocked` | Strategy or vault is paused/blocked by emergency manager |
| 30 | `InvalidLimit` | Risk limit or strategy allocation cap invalid |
| 31 | `FeeTooHigh` | Fee exceeds hard cap |
| 32 | `InvalidFeeConfig` | Invalid fee configuration |
| 33 | `EmergencyActive` | Global emergency is already active |
| 34 | `NoEmergencyActive` | No emergency/override exists to clear |
| 35 | `VaultNotPaused` | Vault is not paused |
| 36 | `InsufficientShares` | Share balance too low |
| 37 | `InsufficientLiquidity` | Vault idle liquidity too low |
| 38 | `InsufficientBalance` | Token/account balance too low |
| 39 | `TransferDisabled` | Share transfers/approvals/public burns are disabled |
| 40 | `UnsupportedOperation` | Operation is not supported |
| 41 | `RewardNothingToClaim` | No pending reward to claim |
| 42 | `PoolAlreadyExists` | Reward pool already configured for the vault |
| 43 | `PoolNotFound` | Reward pool not configured for the vault |
| 44 | `InvalidPeriod` | Reward period end is not in the future |
| 45 | `Reentrancy` | Reentrant vault call detected by lock guard |
| 46 | `UnauthorizedVault` | Caller vault is not registered in the factory |
| 47 | `InvalidWasmHash` | Wasm hash is zero/invalid |
| 48 | `InvalidSharePrice` | Share calculation invalid (zero assets with shares or rounds to zero) |
| 49 | `InvalidRecipient` | Recipient address is invalid (for example self) |
| 50 | `TreasuryUnauthorized` | Treasury authorization failure |
| 51 | `VaultFactoryNotSet` | Strategy executor vault factory is not configured |
| 52 | `EmergencyOverrideInvalid` | Emergency override attempts to loosen limits |
| 53 | `MaxPositionsExceeded` | Vault reached max strategy positions (16) |
| 54 | `InvalidDecimals` | Decimals invalid or do not match token contract |
| 55 | `InvalidSymbol` | Symbol invalid or length out of range |
| 56 | `VaultPauseAlreadySet` | Vault pause already set |
| 57 | `StrategyBlockAlreadySet` | Strategy block already set |
| 58 | `InvalidState` | Contract state does not allow the operation |
| 59 | `NoFeesAccrued` | No accrued fee to collect/process |
| 60 | `DuplicateRegistration` | Duplicate registration or role grant |

## Error Handling Notes

- Contract calls that fail return `soroban_sdk::Error` with the contract error code embedded;
  `try_*` client calls surface `Err(Ok(Error::Variant.into()))` for contract errors and host errors
  separately.
- In tests, `Error::TransferDisabled` is returned for share token transfer/approval/public burn
  functions.
- Backend/frontend clients should map numeric codes to stable user-facing messages; new codes may
  be added in future versions without renumbering existing codes.
