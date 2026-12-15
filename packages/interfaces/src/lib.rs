#![no_std]
#![allow(clippy::too_many_arguments)]

use soroban_sdk::{contractclient, Address, Env, String};

use rehoboth_contract_errors::Error;
use rehoboth_shared_types::{
    AssetInfo, FeeConfig, HarvestResult, RecallResult, RiskLimits, Role, StrategyInfo, VaultRecord,
};

/// Cross-contract interface for the AccessManager.
#[contractclient(name = "AccessManagerClient")]
pub trait AccessManagerInterface {
    fn has_role(env: Env, account: Address, role: Role) -> bool;
    fn get_admin(env: Env) -> Address;
}

/// Cross-contract interface for the AssetRegistry.
#[contractclient(name = "AssetRegistryClient")]
pub trait AssetRegistryInterface {
    fn get_asset(env: Env, asset: Address) -> Option<AssetInfo>;
    fn is_supported(env: Env, asset: Address) -> bool;
}

/// Cross-contract interface for the FeeManager.
#[contractclient(name = "FeeManagerClient")]
pub trait FeeManagerInterface {
    fn get_fee_config(env: Env) -> FeeConfig;
    fn quote_management_fee(env: Env, assets: i128, elapsed_seconds: u64) -> i128;
    fn quote_performance_fee(env: Env, gain: i128) -> i128;
}

/// Cross-contract interface for the EmergencyManager.
#[contractclient(name = "EmergencyManagerClient")]
pub trait EmergencyManagerInterface {
    fn is_emergency_active(env: Env) -> bool;
    fn is_vault_paused(env: Env, vault: Address) -> bool;
    fn is_strategy_blocked(env: Env, strategy_id: u32) -> bool;
    fn is_deposit_paused(env: Env, vault: Address) -> bool;
    fn is_strategy_paused(env: Env, vault: Address, strategy_id: u32) -> bool;
}

/// Cross-contract interface for the RiskManager.
#[contractclient(name = "RiskManagerClient")]
pub trait RiskManagerInterface {
    fn validate_deposit(
        env: Env,
        vault: Address,
        user: Address,
        asset: Address,
        amount: i128,
        user_current_value: i128,
        vault_total_assets: i128,
    );
    fn validate_withdrawal(
        env: Env,
        vault: Address,
        user: Address,
        asset: Address,
        amount: i128,
        user_current_value: i128,
        vault_total_assets: i128,
    );
    fn validate_strategy_allocation(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
        vault_total_assets: i128,
        strategy_exposure_after: i128,
        total_exposure_after: i128,
    );
    fn validate_slippage(env: Env, actual_out: i128, min_out: i128);
    fn get_effective_limits(env: Env) -> RiskLimits;
}

/// Cross-contract interface for the StrategyRegistry.
#[contractclient(name = "StrategyRegistryClient")]
pub trait StrategyRegistryInterface {
    fn get_strategy(env: Env, strategy_id: u32) -> Option<StrategyInfo>;
}

/// Cross-contract interface for the StrategyExecutor.
#[contractclient(name = "StrategyExecutorClient")]
pub trait StrategyExecutorInterface {
    fn allocate(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
        current_strategy_position: i128,
        current_total_exposure: i128,
        vault_total_assets: i128,
    ) -> i128;
    fn recall(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
    ) -> RecallResult;
    fn harvest(env: Env, vault: Address, strategy_id: u32, asset: Address) -> HarvestResult;
}

/// Cross-contract interface for an approved strategy adapter.
#[contractclient(name = "StrategyAdapterClient")]
pub trait StrategyAdapterInterface {
    fn deposit(env: Env, vault: Address, asset: Address, amount: i128);
    fn withdraw(env: Env, vault: Address, asset: Address, amount: i128) -> i128;
    fn harvest(env: Env, vault: Address, asset: Address) -> i128;
    fn value(env: Env, vault: Address, asset: Address) -> i128;
}

/// Cross-contract interface for the VaultFactory.
#[contractclient(name = "VaultFactoryClient")]
pub trait VaultFactoryInterface {
    fn is_registered_vault(env: Env, vault: Address) -> bool;
    fn get_vault_record(env: Env, vault: Address) -> Option<VaultRecord>;
}

/// Cross-contract interface exposed by an InvestmentVault to its factory.
#[contractclient(name = "InvestmentVaultClient")]
pub trait InvestmentVaultInterface {
    fn set_active(env: Env, active: bool);
}

/// Cross-contract interface for the VaultShareToken.
#[contractclient(name = "ShareTokenClient")]
pub trait ShareTokenInterface {
    fn total_supply(env: Env) -> i128;
    fn balance(env: Env, id: Address) -> i128;
    fn decimals(env: Env) -> u32;
    fn name(env: Env) -> String;
    fn symbol(env: Env) -> String;
    fn mint(env: Env, to: Address, amount: i128);
    fn burn_from_vault(env: Env, from: Address, amount: i128);
}

/// Cross-contract interface for the YieldDistributor.
#[contractclient(name = "YieldDistributorClient")]
pub trait YieldDistributorInterface {
    fn notify_share_change(
        env: Env,
        vault: Address,
        user: Address,
        old_shares: i128,
        new_shares: i128,
    );
}

/// Returns whether `account` holds `role` (the admin implicitly holds every
/// non-admin role).
pub fn has_role(env: &Env, access_manager: &Address, account: &Address, role: Role) -> bool {
    AccessManagerClient::new(env, access_manager).has_role(account, &role)
}

/// Panics with `RoleNotGranted` unless `account` holds `role`. Does not
/// perform a `require_auth` call.
pub fn assert_role(env: &Env, access_manager: &Address, account: &Address, role: Role) {
    if !has_role(env, access_manager, account, role) {
        soroban_sdk::panic_with_error!(env, Error::RoleNotGranted);
    }
}

/// Requires authorization from `account` and verifies that `account` holds
/// `role`.
pub fn require_role(env: &Env, access_manager: &Address, account: &Address, role: Role) {
    account.require_auth();
    assert_role(env, access_manager, account, role);
}

/// Requires authorization from `account` and verifies administrator rights.
pub fn require_admin(env: &Env, access_manager: &Address, account: &Address) {
    require_role(env, access_manager, account, Role::Admin);
}
