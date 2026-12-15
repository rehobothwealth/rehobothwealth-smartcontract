#![no_std]
#![allow(clippy::too_many_arguments)]

use soroban_sdk::token::TokenClient;
use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{
    require_admin, AssetRegistryClient, EmergencyManagerClient, RiskManagerClient,
    StrategyAdapterClient, StrategyRegistryClient, VaultFactoryClient,
};
use rehoboth_shared_types::{
    bps_amount, checked_add, HarvestResult, RecallResult, StrategyInfo, TTL_EXTEND_TO,
    TTL_THRESHOLD,
};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    AssetRegistry,
    RiskManager,
    EmergencyManager,
    StrategyRegistry,
    VaultFactory,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyExecuted {
    #[topic]
    pub vault: Address,
    #[topic]
    pub strategy_id: u32,
    /// 1 = allocate, 2 = recall, 3 = harvest.
    pub action: u32,
    pub asset: Address,
    pub requested_amount: i128,
    pub actual_amount: i128,
    pub value_after: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultFactorySet {
    #[topic]
    pub factory: Address,
    #[topic]
    pub set_by: Address,
}

#[contract]
pub struct StrategyExecutor;

#[contractimpl]
impl StrategyExecutor {
    pub fn __constructor(
        env: Env,
        access_manager: Address,
        asset_registry: Address,
        risk_manager: Address,
        emergency_manager: Address,
        strategy_registry: Address,
    ) {
        let storage = env.storage().instance();
        storage.set(&DataKey::AccessManager, &access_manager);
        storage.set(&DataKey::AssetRegistry, &asset_registry);
        storage.set(&DataKey::RiskManager, &risk_manager);
        storage.set(&DataKey::EmergencyManager, &emergency_manager);
        storage.set(&DataKey::StrategyRegistry, &strategy_registry);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    /// One-time wiring of the VaultFactory that is trusted to authorize vaults.
    pub fn set_vault_factory(env: Env, caller: Address, factory: Address) {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        if factory == env.current_contract_address() {
            abort_with!(&env, Error::InvalidArgument);
        }
        if env.storage().instance().has(&DataKey::VaultFactory) {
            abort_with!(&env, Error::InvalidState);
        }
        env.storage()
            .instance()
            .set(&DataKey::VaultFactory, &factory);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        VaultFactorySet {
            factory,
            set_by: caller,
        }
        .publish(&env);
    }

    pub fn get_vault_factory(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage().instance().get(&DataKey::VaultFactory)
    }

    pub fn allocate(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
        current_strategy_position: i128,
        current_total_exposure: i128,
        vault_total_assets: i128,
    ) -> i128 {
        vault.require_auth();
        Self::ensure_registered_vault(&env, &vault);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if current_strategy_position < 0 || current_total_exposure < 0 || vault_total_assets < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        Self::require_asset_enabled(&env, &asset);
        if Self::is_strategy_paused(&env, &vault, strategy_id) {
            abort_with!(&env, Error::StrategyBlocked);
        }

        let info = Self::load_strategy(&env, strategy_id);
        if !info.active {
            abort_with!(&env, Error::StrategyInactive);
        }
        if info.asset != asset {
            abort_with!(&env, Error::InvalidAsset);
        }

        let strategy_exposure_after = match checked_add(current_strategy_position, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        let total_exposure_after = match checked_add(current_total_exposure, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        let strategy_cap = match bps_amount(&env, vault_total_assets, info.max_allocation_bps) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        if strategy_exposure_after > strategy_cap {
            abort_with!(&env, Error::StrategyLimitExceeded);
        }

        let risk_manager = Self::risk_manager(&env);
        RiskManagerClient::new(&env, &risk_manager).validate_strategy_allocation(
            &vault,
            &strategy_id,
            &asset,
            &amount,
            &vault_total_assets,
            &strategy_exposure_after,
            &total_exposure_after,
        );

        TokenClient::new(&env, &asset).transfer(&vault, info.adapter.clone(), &amount);
        StrategyAdapterClient::new(&env, &info.adapter).deposit(&vault, &asset, &amount);
        let value_after = StrategyAdapterClient::new(&env, &info.adapter).value(&vault, &asset);
        if value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }

        StrategyExecuted {
            vault,
            strategy_id,
            action: 1,
            asset,
            requested_amount: amount,
            actual_amount: amount,
            value_after,
        }
        .publish(&env);
        value_after
    }

    /// Recalls assets from a strategy. Emergency pauses intentionally do not
    /// block recalls so that user withdrawals can always be served.
    pub fn recall(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
    ) -> RecallResult {
        vault.require_auth();
        Self::ensure_registered_vault(&env, &vault);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        let info = Self::load_strategy(&env, strategy_id);
        if info.asset != asset {
            abort_with!(&env, Error::InvalidAsset);
        }

        let actual_received =
            StrategyAdapterClient::new(&env, &info.adapter).withdraw(&vault, &asset, &amount);
        if actual_received < 0 {
            abort_with!(&env, Error::InvalidState);
        }
        let value_after = StrategyAdapterClient::new(&env, &info.adapter).value(&vault, &asset);
        if value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }

        StrategyExecuted {
            vault,
            strategy_id,
            action: 2,
            asset,
            requested_amount: amount,
            actual_amount: actual_received,
            value_after,
        }
        .publish(&env);
        RecallResult {
            actual_received,
            value_after,
        }
    }

    pub fn harvest(env: Env, vault: Address, strategy_id: u32, asset: Address) -> HarvestResult {
        vault.require_auth();
        Self::ensure_registered_vault(&env, &vault);
        if Self::is_strategy_paused(&env, &vault, strategy_id) {
            abort_with!(&env, Error::StrategyBlocked);
        }
        let info = Self::load_strategy(&env, strategy_id);
        if info.asset != asset {
            abort_with!(&env, Error::InvalidAsset);
        }

        let profit = StrategyAdapterClient::new(&env, &info.adapter).harvest(&vault, &asset);
        if profit < 0 {
            abort_with!(&env, Error::InvalidState);
        }
        let value_after = StrategyAdapterClient::new(&env, &info.adapter).value(&vault, &asset);
        if value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }

        StrategyExecuted {
            vault,
            strategy_id,
            action: 3,
            asset,
            requested_amount: 0,
            actual_amount: profit,
            value_after,
        }
        .publish(&env);
        HarvestResult {
            profit,
            value_after,
        }
    }

    fn load_strategy(env: &Env, strategy_id: u32) -> StrategyInfo {
        let registry = Self::strategy_registry(env);
        StrategyRegistryClient::new(env, &registry)
            .get_strategy(&strategy_id)
            .unwrap_or_else(|| abort_with!(env, Error::StrategyNotFound))
    }

    fn ensure_registered_vault(env: &Env, vault: &Address) {
        let factory: Address = env
            .storage()
            .instance()
            .get(&DataKey::VaultFactory)
            .unwrap_or_else(|| abort_with!(env, Error::VaultFactoryNotSet));
        if !VaultFactoryClient::new(env, &factory).is_registered_vault(vault) {
            abort_with!(env, Error::UnauthorizedVault);
        }
    }

    fn require_asset_enabled(env: &Env, asset: &Address) {
        let registry = Self::asset_registry(env);
        let info = AssetRegistryClient::new(env, &registry)
            .get_asset(asset)
            .unwrap_or_else(|| abort_with!(env, Error::AssetNotRegistered));
        if !info.enabled {
            abort_with!(env, Error::AssetDisabled);
        }
    }

    fn is_strategy_paused(env: &Env, vault: &Address, strategy_id: u32) -> bool {
        let emergency = Self::emergency_manager(env);
        EmergencyManagerClient::new(env, &emergency).is_strategy_paused(vault, &strategy_id)
    }

    fn access_manager(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::AccessManager)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn asset_registry(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::AssetRegistry)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn risk_manager(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::RiskManager)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn emergency_manager(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::EmergencyManager)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn strategy_registry(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::StrategyRegistry)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::token::{StellarAssetClient, TokenClient};
    use soroban_sdk::String;

    use access_manager::{AccessManager, AccessManagerClient};
    use asset_registry::{AssetRegistry, AssetRegistryClient};
    use emergency_manager::{EmergencyManager, EmergencyManagerClient};
    use rehoboth_shared_types::Role;
    use rehoboth_test_utils::{MockStrategyAdapter, MockStrategyAdapterClient};
    use risk_manager::{RiskManager, RiskManagerClient};
    use strategy_registry::{StrategyRegistry, StrategyRegistryClient};

    #[contract]
    pub struct TestVaultFactory;

    #[contractimpl]
    impl TestVaultFactory {
        pub fn is_registered_vault(_env: Env, _vault: Address) -> bool {
            true
        }
    }

    struct Setup {
        env: Env,
        client: StrategyExecutorClient<'static>,
        admin: Address,
        emergency_admin: Address,
        vault: Address,
        asset: Address,
        adapter: MockStrategyAdapterClient<'static>,
        adapter_id: Address,
        emergency: EmergencyManagerClient<'static>,
        strategy_manager: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let risk_admin = Address::generate(&env);
        let emergency_admin = Address::generate(&env);
        let strategy_manager = Address::generate(&env);
        let asset_manager = Address::generate(&env);
        access.grant_role(&admin, &Role::RiskManager, &risk_admin);
        access.grant_role(&admin, &Role::EmergencyAdmin, &emergency_admin);
        access.grant_role(&admin, &Role::StrategyManager, &strategy_manager);
        access.grant_role(&admin, &Role::AssetManager, &asset_manager);

        let asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let decimals = TokenClient::new(&env, &asset).decimals();
        let asset_reg_id = env.register(AssetRegistry, (access_id.clone(),));
        let asset_reg = AssetRegistryClient::new(&env, &asset_reg_id);
        let symbol = String::from_str(&env, "USDC");
        asset_reg.register_asset(&asset_manager, &asset, &symbol, &decimals);

        let risk_id = env.register(RiskManager, (access_id.clone(),));
        let risk_client = RiskManagerClient::new(&env, &risk_id);
        let emergency_id = env.register(EmergencyManager, (access_id.clone(),));
        let emergency = EmergencyManagerClient::new(&env, &emergency_id);
        let strategy_reg_id =
            env.register(StrategyRegistry, (access_id.clone(), asset_reg_id.clone()));
        let strategy_reg = StrategyRegistryClient::new(&env, &strategy_reg_id);

        let executor_id = env.register(
            StrategyExecutor,
            (
                access_id.clone(),
                asset_reg_id.clone(),
                risk_id.clone(),
                emergency_id.clone(),
                strategy_reg_id.clone(),
            ),
        );
        let client = StrategyExecutorClient::new(&env, &executor_id);

        let factory_id = env.register(TestVaultFactory, ());
        client.set_vault_factory(&admin, &factory_id);

        let vault = Address::generate(&env);
        StellarAssetClient::new(&env, &asset).mint(&vault, &100_000);

        let adapter_id = env.register(
            MockStrategyAdapter,
            (executor_id.clone(), asset.clone(), admin.clone()),
        );
        let adapter = MockStrategyAdapterClient::new(&env, &adapter_id);
        let name = String::from_str(&env, "Mock Strategy");
        strategy_reg.register_strategy(&strategy_manager, &name, &adapter_id, &asset, &2_000);
        let _ = (risk_client, emergency_admin.clone());
        Setup {
            env,
            client,
            admin,
            emergency_admin,
            vault,
            asset,
            adapter,
            adapter_id,
            emergency,
            strategy_manager,
        }
    }

    #[test]
    fn allocate_recall_harvest_flow() {
        let s = setup();
        let value = s
            .client
            .allocate(&s.vault, &1, &s.asset, &2_000, &0, &0, &100_000);
        assert_eq!(value, 2_000);
        assert_eq!(s.adapter.get_principal(&s.vault), 2_000);
        assert_eq!(
            TokenClient::new(&s.env, &s.asset).balance(&s.adapter_id),
            2_000
        );

        // Credit 250 of simulated yield.
        StellarAssetClient::new(&s.env, &s.asset).mint(&s.admin, &250);
        TokenClient::new(&s.env, &s.asset).transfer(&s.admin, s.adapter_id.clone(), &250);
        let credited = s.adapter.credit_yield(&s.admin, &s.vault, &s.asset);
        assert_eq!(credited, 250);
        assert_eq!(s.adapter.value(&s.vault, &s.asset), 2_250);

        let harvest = s.client.harvest(&s.vault, &1, &s.asset);
        assert_eq!(harvest.profit, 250);
        assert_eq!(harvest.value_after, 2_000);
        assert_eq!(TokenClient::new(&s.env, &s.asset).balance(&s.vault), 98_250);

        let recall = s.client.recall(&s.vault, &1, &s.asset, &1_500);
        assert_eq!(recall.actual_received, 1_500);
        assert_eq!(recall.value_after, 500);
        assert_eq!(s.adapter.get_principal(&s.vault), 500);
        assert_eq!(TokenClient::new(&s.env, &s.asset).balance(&s.vault), 99_750);
    }

    #[test]
    fn allocation_respects_strategy_and_risk_caps() {
        let s = setup();
        // Strategy cap is 20% of 100_000 = 20_000.
        let res = s
            .client
            .try_allocate(&s.vault, &1, &s.asset, &20_001, &0, &0, &100_000);
        assert_eq!(res, Err(Ok(Error::StrategyLimitExceeded.into())));

        // Default risk manager total exposure cap is 75%: 75% of 10_000 = 7_500.
        let res = s
            .client
            .try_allocate(&s.vault, &1, &s.asset, &2_000, &0, &6_000, &10_000);
        assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));
    }

    #[test]
    fn inactive_and_mismatched_assets_rejected() {
        let s = setup();
        let other_asset = s
            .env
            .register_stellar_asset_contract_v2(s.admin.clone())
            .address();
        let res = s
            .client
            .try_allocate(&s.vault, &1, &other_asset, &100, &0, &0, &100_000);
        assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));

        let res = s
            .client
            .try_allocate(&s.vault, &99, &s.asset, &100, &0, &0, &100_000);
        assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));

        let delegate = Address::generate(&s.env);
        let _ = &delegate;
        let _ = &s.strategy_manager;
    }

    #[test]
    fn emergency_blocks_allocation_but_not_recall() {
        let s = setup();
        s.client
            .allocate(&s.vault, &1, &s.asset, &2_000, &0, &0, &100_000);
        let reason = String::from_str(&s.env, "emergency");
        s.emergency.activate_emergency(&s.emergency_admin, &reason);
        let res = s
            .client
            .try_allocate(&s.vault, &1, &s.asset, &100, &2_000, &2_000, &100_000);
        assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));
        let res = s.client.try_harvest(&s.vault, &1, &s.asset);
        assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));
        // Recall remains available during an emergency.
        let recall = s.client.recall(&s.vault, &1, &s.asset, &500);
        assert_eq!(recall.actual_received, 500);
    }

    #[test]
    fn factory_wiring_is_one_time() {
        let s = setup();
        let other = Address::generate(&s.env);
        let res = s.client.try_set_vault_factory(&s.admin, &other);
        assert_eq!(res, Err(Ok(Error::InvalidState.into())));
        let stranger = Address::generate(&s.env);
        let res = s.client.try_set_vault_factory(&stranger, &other);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    }
}
