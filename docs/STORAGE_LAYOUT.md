# Storage Layout

Storage keys are contract-private enums from `soroban_sdk::contracttype`. Instance storage holds
configuration and TTLs are extended with `(TTL_THRESHOLD, TTL_EXTEND_TO) = (100_000, 1_000_000)`.
Persistent entries are extended when read or written.

## `access_manager`

| Key | Storage | Type |
|---|---|---|
| `Admin` | instance | `Address` |
| `PendingAdmin` | instance | `Address` |
| `Role(Address, u32)` | persistent | `bool` |

## `asset_registry`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `Asset(Address)` | persistent | `AssetInfo` |

## `risk_manager`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `BaseLimits` | instance | `RiskLimits` |
| `EmergencyOverride` | instance | `RiskLimits` |

## `fee_manager`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `FeeConfig` | instance | `FeeConfig` |

## `emergency_manager`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `EmergencyActive` | instance | `bool` |
| `VaultPaused(Address)` | persistent | `bool` |
| `StrategyBlocked(u32)` | persistent | `bool` |

## `strategy_registry`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `NextStrategyId` | instance | `u32` (starts at 1) |
| `Strategy(u32)` | persistent | `StrategyInfo` |
| `AdapterAsset(Address, Address)` | persistent | `u32` (duplicate guard) |

## `strategy_executor`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `RiskManager` | instance | `Address` |
| `EmergencyManager` | instance | `Address` |
| `StrategyRegistry` | instance | `Address` |
| `VaultFactory` | instance | `Address` (one-time set) |

## `yield_distributor`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `Pool(Address)` | persistent | `RewardPool` |
| `UserReward(Address, Address)` | persistent | `i128` (vault, user) |
| `UserRps(Address, Address)` | persistent | `i128` (vault, user) |

## `investment_vault`

| Key | Storage | Type |
|---|---|---|
| `Factory` | instance | `Address` |
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `RiskManager` | instance | `Address` |
| `FeeManager` | instance | `Address` |
| `EmergencyManager` | instance | `Address` |
| `StrategyExecutor` | instance | `Address` |
| `StrategyRegistry` | instance | `Address` |
| `YieldDistributor` | instance | `Address` |
| `ShareToken` | instance | `Address` |
| `Asset` | instance | `Address` |
| `Active` | instance | `bool` |
| `Locked` | instance | `bool` (reentrancy guard) |
| `IdleAssets` | persistent | `i128` |
| `TotalDeployed` | persistent | `i128` |
| `HighWaterMark` | persistent | `i128` (1e12-scaled share price) |
| `LastFeeAccrual` | persistent | `u64` (ledger timestamp) |
| `StrategyIds` | persistent | `Vec<u32>` |
| `StrategyPosition(u32)` | persistent | `i128` |

## `vault_share_token`

| Key | Storage | Type |
|---|---|---|
| `Vault` | instance | `Address` |
| `Name` | instance | `String` |
| `Symbol` | instance | `String` |
| `Decimals` | instance | `u32` |
| `TotalSupply` | persistent | `i128` |
| `Balance(Address)` | persistent | `i128` |

## `vault_factory`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `RiskManager` | instance | `Address` |
| `FeeManager` | instance | `Address` |
| `EmergencyManager` | instance | `Address` |
| `StrategyExecutor` | instance | `Address` |
| `StrategyRegistry` | instance | `Address` |
| `YieldDistributor` | instance | `Address` |
| `VaultWasmHash` | instance | `BytesN<32>` |
| `ShareTokenWasmHash` | instance | `BytesN<32>` |
| `VaultCount` | instance | `u32` |
| `VaultRecord(Address)` | persistent | `VaultRecord` |
| `AssetVault(Address)` | persistent | `Address` |
| `VaultList` | persistent | `Vec<Address>` |

## `treasury_manager`

| Key | Storage | Type |
|---|---|---|
| `AccessManager` | instance | `Address` |
| `AssetRegistry` | instance | `Address` |
| `TreasuryAddress` | instance | `Address` |
| `Withdrawer(Address)` | persistent | `bool` |
