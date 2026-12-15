#![no_std]

use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env, String};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{require_role, AssetRegistryClient};
use rehoboth_shared_types::{Role, StrategyInfo, BPS_DENOMINATOR, TTL_EXTEND_TO, TTL_THRESHOLD};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    AssetRegistry,
    NextStrategyId,
    Strategy(u32),
    AdapterAsset(Address, Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyRegistered {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub adapter: Address,
    pub name: String,
    pub asset: Address,
    pub max_allocation_bps: u32,
    pub registered_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyActivated {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub activated_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyDeactivated {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub deactivated_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyLimitUpdated {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub updated_by: Address,
    pub max_allocation_bps: u32,
}

#[contract]
pub struct StrategyRegistry;

#[contractimpl]
impl StrategyRegistry {
    pub fn __constructor(env: Env, access_manager: Address, asset_registry: Address) {
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        env.storage()
            .instance()
            .set(&DataKey::AssetRegistry, &asset_registry);
        env.storage()
            .instance()
            .set(&DataKey::NextStrategyId, &1u32);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn register_strategy(
        env: Env,
        caller: Address,
        name: String,
        adapter: Address,
        asset: Address,
        max_allocation_bps: u32,
    ) -> StrategyInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::StrategyManager);

        if name.is_empty() || name.len() > 64 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if max_allocation_bps > BPS_DENOMINATOR {
            abort_with!(&env, Error::InvalidLimit);
        }
        if adapter == env.current_contract_address() || adapter == asset {
            abort_with!(&env, Error::InvalidArgument);
        }

        let asset_registry = Self::asset_registry(&env);
        let asset_info = AssetRegistryClient::new(&env, &asset_registry)
            .get_asset(&asset)
            .unwrap_or_else(|| abort_with!(&env, Error::AssetNotRegistered));
        if !asset_info.enabled {
            abort_with!(&env, Error::AssetDisabled);
        }

        let pair_key = DataKey::AdapterAsset(adapter.clone(), asset.clone());
        if env.storage().persistent().has(&pair_key) {
            abort_with!(&env, Error::StrategyAlreadyRegistered);
        }

        let id: u32 = env
            .storage()
            .instance()
            .get(&DataKey::NextStrategyId)
            .unwrap_or(1);
        let info = StrategyInfo {
            id,
            name,
            adapter,
            asset,
            max_allocation_bps,
            active: true,
            created_at: env.ledger().timestamp(),
        };

        let strategy_key = DataKey::Strategy(id);
        env.storage().persistent().set(&strategy_key, &info);
        env.storage()
            .persistent()
            .extend_ttl(&strategy_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage().persistent().set(&pair_key, &id);
        env.storage()
            .persistent()
            .extend_ttl(&pair_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        env.storage()
            .instance()
            .set(&DataKey::NextStrategyId, &(id + 1));
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);

        StrategyRegistered {
            strategy_id: info.id,
            adapter: info.adapter.clone(),
            name: info.name.clone(),
            asset: info.asset.clone(),
            max_allocation_bps: info.max_allocation_bps,
            registered_at: info.created_at,
        }
        .publish(&env);
        info
    }

    pub fn set_strategy_active(
        env: Env,
        caller: Address,
        strategy_id: u32,
        active: bool,
    ) -> StrategyInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::StrategyManager);
        let mut info = Self::get_strategy_internal(&env, strategy_id);
        if info.active == active {
            abort_with!(&env, Error::InvalidState);
        }
        info.active = active;
        Self::write_strategy(&env, &info);
        let timestamp = env.ledger().timestamp();
        if active {
            StrategyActivated {
                strategy_id,
                activated_by: caller,
                timestamp,
            }
            .publish(&env);
        } else {
            StrategyDeactivated {
                strategy_id,
                deactivated_by: caller,
                timestamp,
            }
            .publish(&env);
        }
        info
    }

    pub fn update_max_allocation(
        env: Env,
        caller: Address,
        strategy_id: u32,
        max_allocation_bps: u32,
    ) -> StrategyInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::StrategyManager);
        if max_allocation_bps > BPS_DENOMINATOR {
            abort_with!(&env, Error::InvalidLimit);
        }
        let mut info = Self::get_strategy_internal(&env, strategy_id);
        info.max_allocation_bps = max_allocation_bps;
        Self::write_strategy(&env, &info);
        StrategyLimitUpdated {
            strategy_id,
            updated_by: caller,
            max_allocation_bps,
        }
        .publish(&env);
        info
    }

    pub fn get_strategy(env: Env, strategy_id: u32) -> Option<StrategyInfo> {
        let key = DataKey::Strategy(strategy_id);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key)
        } else {
            None
        }
    }

    pub fn is_strategy_active(env: Env, strategy_id: u32) -> bool {
        Self::get_strategy(env, strategy_id)
            .map(|info| info.active)
            .unwrap_or(false)
    }

    pub fn get_strategy_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::NextStrategyId)
            .unwrap_or(1)
            - 1
    }

    fn get_strategy_internal(env: &Env, strategy_id: u32) -> StrategyInfo {
        Self::get_strategy(env.clone(), strategy_id)
            .unwrap_or_else(|| abort_with!(env, Error::StrategyNotFound))
    }

    fn write_strategy(env: &Env, info: &StrategyInfo) {
        let key = DataKey::Strategy(info.id);
        env.storage().persistent().set(&key, info);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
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
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::token;

    use access_manager::{AccessManager, AccessManagerClient};
    use asset_registry::{AssetRegistry, AssetRegistryClient};

    struct Setup {
        env: Env,
        client: StrategyRegistryClient<'static>,
        registry_client: AssetRegistryClient<'static>,
        admin: Address,
        strategy_manager: Address,
        asset_manager: Address,
        asset: Address,
        adapter: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let strategy_manager = Address::generate(&env);
        let asset_manager = Address::generate(&env);
        access.grant_role(&admin, &Role::StrategyManager, &strategy_manager);
        access.grant_role(&admin, &Role::AssetManager, &asset_manager);

        let asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let token_admin = token::StellarAssetClient::new(&env, &asset);
        let _ = token_admin;
        let decimals = token::TokenClient::new(&env, &asset).decimals();

        let asset_reg_id = env.register(AssetRegistry, (access_id.clone(),));
        let registry_client = AssetRegistryClient::new(&env, &asset_reg_id);
        let symbol = String::from_str(&env, "USDC");
        registry_client.register_asset(&asset_manager, &asset, &symbol, &decimals);

        let id = env.register(StrategyRegistry, (access_id.clone(), asset_reg_id.clone()));
        let client = StrategyRegistryClient::new(&env, &id);
        let adapter = Address::generate(&env);
        Setup {
            env,
            client,
            registry_client,
            admin,
            strategy_manager,
            asset_manager,
            asset,
            adapter,
        }
    }

    fn name(s: &Setup) -> String {
        String::from_str(&s.env, "Blend USDC Lending")
    }

    #[test]
    fn register_and_query_strategy() {
        let s = setup();
        let info = s.client.register_strategy(
            &s.strategy_manager,
            &name(&s),
            &s.adapter,
            &s.asset,
            &2_000,
        );
        assert_eq!(info.id, 1);
        assert!(info.active);
        assert_eq!(info.adapter, s.adapter);
        assert_eq!(s.client.get_strategy_count(), 1);
        assert_eq!(s.client.get_strategy(&1), Some(info));
        assert!(s.client.is_strategy_active(&1));
        assert_eq!(s.client.get_strategy(&99), None);
    }

    #[test]
    fn duplicate_adapter_asset_rejected() {
        let s = setup();
        s.client
            .register_strategy(&s.strategy_manager, &name(&s), &s.adapter, &s.asset, &2_000);
        let res = s.client.try_register_strategy(
            &s.strategy_manager,
            &name(&s),
            &s.adapter,
            &s.asset,
            &1_000,
        );
        assert_eq!(res, Err(Ok(Error::StrategyAlreadyRegistered.into())));
        // Different adapter for the same asset is allowed.
        let other_adapter = Address::generate(&s.env);
        let info = s.client.register_strategy(
            &s.strategy_manager,
            &name(&s),
            &other_adapter,
            &s.asset,
            &1_000,
        );
        assert_eq!(info.id, 2);
    }

    #[test]
    fn asset_must_be_supported_and_enabled() {
        let s = setup();
        let unknown = Address::generate(&s.env);
        let res = s.client.try_register_strategy(
            &s.strategy_manager,
            &name(&s),
            &s.adapter,
            &unknown,
            &1_000,
        );
        assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));

        s.registry_client.disable_asset(&s.asset_manager, &s.asset);
        let res = s.client.try_register_strategy(
            &s.strategy_manager,
            &name(&s),
            &s.adapter,
            &s.asset,
            &1_000,
        );
        assert_eq!(res, Err(Ok(Error::AssetDisabled.into())));
    }

    #[test]
    fn validation_and_authorization() {
        let s = setup();
        let stranger = Address::generate(&s.env);
        let res =
            s.client
                .try_register_strategy(&stranger, &name(&s), &s.adapter, &s.asset, &1_000);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

        let res = s.client.try_register_strategy(
            &s.strategy_manager,
            &name(&s),
            &s.adapter,
            &s.asset,
            &10_001,
        );
        assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));

        let empty = String::from_str(&s.env, "");
        let res = s.client.try_register_strategy(
            &s.strategy_manager,
            &empty,
            &s.adapter,
            &s.asset,
            &1_000,
        );
        assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
    }

    #[test]
    fn activate_deactivate_and_update() {
        let s = setup();
        s.client
            .register_strategy(&s.strategy_manager, &name(&s), &s.adapter, &s.asset, &2_000);
        let info = s
            .client
            .set_strategy_active(&s.strategy_manager, &1, &false);
        assert!(!info.active);
        assert!(!s.client.is_strategy_active(&1));

        let res = s
            .client
            .try_set_strategy_active(&s.strategy_manager, &1, &false);
        assert_eq!(res, Err(Ok(Error::InvalidState.into())));

        let info = s.client.set_strategy_active(&s.strategy_manager, &1, &true);
        assert!(info.active);

        let info = s
            .client
            .update_max_allocation(&s.strategy_manager, &1, &3_000);
        assert_eq!(info.max_allocation_bps, 3_000);
        let res = s
            .client
            .try_update_max_allocation(&s.strategy_manager, &1, &10_001);
        assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));

        let res = s
            .client
            .try_set_strategy_active(&s.strategy_manager, &99, &false);
        assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));
        let _ = (&s.admin, &s.asset_manager);
    }
}
