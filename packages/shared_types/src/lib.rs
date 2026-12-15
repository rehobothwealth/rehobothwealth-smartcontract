#![no_std]

use soroban_sdk::{contracttype, Address, Env, String, U256};

use rehoboth_contract_errors::Error;

/// Fixed-point scale used for share-price and reward-per-share accumulators.
pub const SCALE: i128 = 1_000_000_000_000;
/// Basis-point denominator.
pub const BPS_DENOMINATOR: u32 = 10_000;
/// Seconds in a 365-day year used for management-fee accrual.
pub const SECONDS_PER_YEAR: u64 = 31_536_000;
/// Hard cap on the annual management fee (2%).
pub const MAX_MANAGEMENT_FEE_BPS: u32 = 200;
/// Hard cap on the performance fee (20%).
pub const MAX_PERFORMANCE_FEE_BPS: u32 = 2_000;
/// Largest supported token decimals.
pub const MAX_DECIMALS: u32 = 18;
/// Maximum number of strategy positions a single vault can hold.
pub const MAX_STRATEGY_POSITIONS: u32 = 16;

/// Soroban storage TTL policy: extend when remaining TTL falls below threshold.
pub const TTL_THRESHOLD: u32 = 100_000;
/// Soroban storage TTL target when extending.
pub const TTL_EXTEND_TO: u32 = 1_000_000;

/// Roles recognised by the AccessManager contract.
///
/// `Admin` is reserved for the contract administrator and cannot be granted
/// through `grant_role`.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Role {
    Admin = 0,
    VaultManager = 1,
    StrategyManager = 2,
    RiskManager = 3,
    EmergencyAdmin = 4,
    FeeManager = 5,
    TreasuryManager = 6,
    YieldManager = 7,
    AssetManager = 8,
    Operator = 9,
}

impl Role {
    pub fn code(self) -> u32 {
        self as u32
    }
}

/// Metadata for a supported asset.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetInfo {
    pub asset: Address,
    pub symbol: String,
    pub decimals: u32,
    pub enabled: bool,
}

/// Fee configuration maintained by the FeeManager.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeConfig {
    pub management_fee_bps: u32,
    pub performance_fee_bps: u32,
    pub fee_recipient: Address,
}

/// On-chain risk limits. A value of `0` on an amount field means "not limited".
/// Basis-point fields are always enforced and must be <= 10_000.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskLimits {
    pub max_single_deposit: i128,
    pub max_user_deposit: i128,
    pub max_vault_total_assets: i128,
    pub max_single_withdrawal: i128,
    pub max_single_allocation: i128,
    pub max_strategy_exposure_bps: u32,
    pub max_total_exposure_bps: u32,
    pub max_slippage_bps: u32,
}

impl RiskLimits {
    pub fn validate(&self) -> Result<(), Error> {
        if self.max_single_deposit < 0
            || self.max_user_deposit < 0
            || self.max_vault_total_assets < 0
            || self.max_single_withdrawal < 0
            || self.max_single_allocation < 0
        {
            return Err(Error::InvalidLimit);
        }
        if self.max_strategy_exposure_bps > BPS_DENOMINATOR
            || self.max_total_exposure_bps > BPS_DENOMINATOR
            || self.max_slippage_bps > BPS_DENOMINATOR
        {
            return Err(Error::InvalidLimit);
        }
        Ok(())
    }
}

/// Metadata for a registered investment strategy.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyInfo {
    pub id: u32,
    pub name: String,
    pub adapter: Address,
    pub asset: Address,
    pub max_allocation_bps: u32,
    pub active: bool,
    pub created_at: u64,
}

/// Vault registry record stored by the VaultFactory.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultRecord {
    pub vault: Address,
    pub share_token: Address,
    pub asset: Address,
    pub name: String,
    pub symbol: String,
    pub active: bool,
    pub created_at: u64,
}

/// Public vault state snapshot.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultInfo {
    pub vault: Address,
    pub factory: Address,
    pub asset: Address,
    pub share_token: Address,
    pub total_assets: i128,
    pub idle_assets: i128,
    pub total_deployed: i128,
    pub total_shares: i128,
    pub share_price: i128,
    pub high_water_mark: i128,
    pub last_fee_accrual: u64,
    pub active: bool,
    pub strategy_count: u32,
}

/// Result of a share redemption.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawalResult {
    pub shares_burned: i128,
    pub assets_out: i128,
}

/// Result of recalling assets from a strategy.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecallResult {
    pub actual_received: i128,
    pub value_after: i128,
}

/// Result of harvesting yield from a strategy.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HarvestResult {
    pub profit: i128,
    pub value_after: i128,
}

/// A reward pool managed by the YieldDistributor. One pool per vault.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardPool {
    pub vault: Address,
    pub share_token: Address,
    pub reward_asset: Address,
    pub reward_rate: i128,
    pub reward_per_share: i128,
    pub total_shares: i128,
    pub last_update: u64,
    pub period_end: u64,
    pub total_funded: i128,
    pub total_accrued: i128,
    pub total_distributed: i128,
}

/// Computes `floor(a * b / c)` using 256-bit intermediate arithmetic and
/// returns `MathOverflow` / `InvalidArgument` on invalid inputs.
pub fn mul_div_floor(env: &Env, a: i128, b: i128, c: i128) -> Result<i128, Error> {
    if a < 0 || b < 0 || c <= 0 {
        return Err(Error::InvalidArgument);
    }
    let product = U256::from_u128(env, a as u128).mul(&U256::from_u128(env, b as u128));
    let quotient = product.div(&U256::from_u128(env, c as u128));
    let value = quotient.to_u128().ok_or(Error::MathOverflow)?;
    i128::try_from(value).map_err(|_| Error::MathOverflow)
}

/// Computes `floor(amount * bps / 10_000)`.
pub fn bps_amount(env: &Env, amount: i128, bps: u32) -> Result<i128, Error> {
    mul_div_floor(env, amount, bps as i128, BPS_DENOMINATOR as i128)
}

/// Checked addition that maps overflow to `MathOverflow`.
pub fn checked_add(a: i128, b: i128) -> Result<i128, Error> {
    if b > 0 && a > i128::MAX - b {
        return Err(Error::MathOverflow);
    }
    if b < 0 && a < i128::MIN - b {
        return Err(Error::MathOverflow);
    }
    Ok(a + b)
}

/// Checked subtraction that maps underflow to `MathOverflow`.
pub fn checked_sub(a: i128, b: i128) -> Result<i128, Error> {
    checked_add(a, -b)
}

/// Checked multiplication that maps overflow to `MathOverflow`.
pub fn checked_mul(a: i128, b: i128) -> Result<i128, Error> {
    a.checked_mul(b).ok_or(Error::MathOverflow)
}
