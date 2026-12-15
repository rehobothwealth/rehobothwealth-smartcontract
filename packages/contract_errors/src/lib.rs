#![no_std]

use soroban_sdk::contracterror;

/// Shared error codes used by every RehobothWealth contract.
///
/// Codes are stable and form part of the backend/frontend integration contract.
/// See `docs/ERROR_CODES.md`.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    Unauthorized = 1,
    InvalidArgument = 2,
    ZeroAmount = 3,
    MathOverflow = 4,
    NotInitialized = 5,
    AlreadyInitialized = 6,
    RoleNotGranted = 7,
    NoPendingAdmin = 8,
    InvalidAdminTransfer = 9,
    SameAdmin = 10,
    InvalidRole = 11,
    AssetAlreadyRegistered = 12,
    AssetNotRegistered = 13,
    AssetDisabled = 14,
    InvalidAsset = 15,
    VaultAlreadyRegistered = 16,
    VaultNotFound = 17,
    VaultInactive = 18,
    VaultPaused = 19,
    DepositLimitExceeded = 20,
    WithdrawalLimitExceeded = 21,
    UserLimitExceeded = 22,
    ExposureLimitExceeded = 23,
    StrategyLimitExceeded = 24,
    SlippageExceeded = 25,
    StrategyAlreadyRegistered = 26,
    StrategyNotFound = 27,
    StrategyInactive = 28,
    StrategyBlocked = 29,
    InvalidLimit = 30,
    FeeTooHigh = 31,
    InvalidFeeConfig = 32,
    EmergencyActive = 33,
    NoEmergencyActive = 34,
    VaultNotPaused = 35,
    InsufficientShares = 36,
    InsufficientLiquidity = 37,
    InsufficientBalance = 38,
    TransferDisabled = 39,
    UnsupportedOperation = 40,
    RewardNothingToClaim = 41,
    PoolAlreadyExists = 42,
    PoolNotFound = 43,
    InvalidPeriod = 44,
    Reentrancy = 45,
    UnauthorizedVault = 46,
    InvalidWasmHash = 47,
    InvalidSharePrice = 48,
    InvalidRecipient = 49,
    TreasuryUnauthorized = 50,
    VaultFactoryNotSet = 51,
    EmergencyOverrideInvalid = 52,
    MaxPositionsExceeded = 53,
    InvalidDecimals = 54,
    InvalidSymbol = 55,
    VaultPauseAlreadySet = 56,
    StrategyBlockAlreadySet = 57,
    InvalidState = 58,
    NoFeesAccrued = 59,
    DuplicateRegistration = 60,
}

/// Unwraps a `Result` or aborts the contract with the contained contract error.
#[macro_export]
macro_rules! or_panic {
    ($env:expr, $res:expr) => {
        match $res {
            ::core::result::Result::Ok(value) => value,
            ::core::result::Result::Err(err) => {
                soroban_sdk::panic_with_error!($env, err);
            }
        }
    };
}

/// Aborts the contract with the supplied contract error.
#[macro_export]
macro_rules! abort_with {
    ($env:expr, $err:expr) => {{
        soroban_sdk::panic_with_error!($env, $err);
    }};
}
