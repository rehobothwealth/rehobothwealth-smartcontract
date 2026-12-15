#![no_std]

use soroban_sdk::{
    contract, contractevent, contractimpl, contracttype, token, Address, Env, String,
};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::require_role;
use rehoboth_shared_types::{AssetInfo, Role, MAX_DECIMALS, TTL_EXTEND_TO, TTL_THRESHOLD};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    Asset(Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetRegistered {
    #[topic]
    pub asset: Address,
    pub symbol: String,
    pub decimals: u32,
    pub registered_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetDisabled {
    #[topic]
    pub asset: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetEnabled {
    #[topic]
    pub asset: Address,
}

#[contract]
pub struct AssetRegistry;

#[contractimpl]
impl AssetRegistry {
    pub fn __constructor(env: Env, access_manager: Address) {
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn register_asset(
        env: Env,
        caller: Address,
        asset: Address,
        symbol: String,
        decimals: u32,
    ) -> AssetInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::AssetManager);

        if symbol.is_empty() || symbol.len() > 32 {
            abort_with!(&env, Error::InvalidSymbol);
        }
        if decimals > MAX_DECIMALS {
            abort_with!(&env, Error::InvalidDecimals);
        }

        let key = DataKey::Asset(asset.clone());
        if env.storage().persistent().has(&key) {
            abort_with!(&env, Error::AssetAlreadyRegistered);
        }

        // Verify the address exposes the SEP-41-style `decimals` entry point and
        // that callers cannot misreport asset precision.
        let actual_decimals = token::TokenClient::new(&env, &asset).decimals();
        if actual_decimals != decimals {
            abort_with!(&env, Error::InvalidDecimals);
        }

        let info = AssetInfo {
            asset: asset.clone(),
            symbol,
            decimals,
            enabled: true,
        };
        env.storage().persistent().set(&key, &info);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        AssetRegistered {
            asset,
            symbol: info.symbol.clone(),
            decimals,
            registered_at: env.ledger().timestamp(),
        }
        .publish(&env);
        info
    }

    pub fn disable_asset(env: Env, caller: Address, asset: Address) -> AssetInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::AssetManager);
        let key = DataKey::Asset(asset.clone());
        let mut info = Self::get_asset_internal(&env, &key, &asset);
        if !info.enabled {
            abort_with!(&env, Error::AssetDisabled);
        }
        info.enabled = false;
        env.storage().persistent().set(&key, &info);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        AssetDisabled { asset }.publish(&env);
        info
    }

    pub fn enable_asset(env: Env, caller: Address, asset: Address) -> AssetInfo {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::AssetManager);
        let key = DataKey::Asset(asset.clone());
        let mut info = Self::get_asset_internal(&env, &key, &asset);
        if info.enabled {
            abort_with!(&env, Error::InvalidState);
        }
        info.enabled = true;
        env.storage().persistent().set(&key, &info);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        AssetEnabled { asset }.publish(&env);
        info
    }

    pub fn get_asset(env: Env, asset: Address) -> Option<AssetInfo> {
        let key = DataKey::Asset(asset);
        let info: Option<AssetInfo> = env.storage().persistent().get(&key);
        if info.is_some() {
            env.storage()
                .persistent()
                .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
        info
    }

    pub fn is_supported(env: Env, asset: Address) -> bool {
        match Self::get_asset(env, asset) {
            Some(info) => info.enabled,
            None => false,
        }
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

    fn get_asset_internal(env: &Env, key: &DataKey, asset: &Address) -> AssetInfo {
        env.storage().persistent().get(key).unwrap_or_else(|| {
            let _ = asset;
            abort_with!(env, Error::AssetNotRegistered)
        })
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::String;

    use access_manager::{AccessManager, AccessManagerClient};

    fn setup() -> (Env, AssetRegistryClient<'static>, Address, Address, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let manager = Address::generate(&env);
        access.grant_role(&admin, &Role::AssetManager, &manager);
        let registry_id = env.register(AssetRegistry, (access_id.clone(),));
        let client = AssetRegistryClient::new(&env, &registry_id);
        let sac = env.register_stellar_asset_contract_v2(admin.clone());
        (env, client, admin, manager, sac.address())
    }

    #[test]
    fn register_and_query_asset() {
        let (env, client, admin, manager, asset) = setup();
        let _ = admin;
        let symbol = String::from_str(&env, "USDC");
        let info = client.register_asset(&manager, &asset, &symbol, &7);
        assert!(info.enabled);
        assert_eq!(info.decimals, 7);
        assert!(client.is_supported(&asset));
        assert_eq!(client.get_asset(&asset), Some(info));
    }

    #[test]
    fn duplicate_registration_rejected() {
        let (env, client, _admin, manager, asset) = setup();
        let symbol = String::from_str(&env, "USDC");
        client.register_asset(&manager, &asset, &symbol, &7);
        let res = client.try_register_asset(&manager, &asset, &symbol, &7);
        assert_eq!(res, Err(Ok(Error::AssetAlreadyRegistered.into())));
    }

    #[test]
    fn unauthorized_registration_rejected() {
        let (env, client, _admin, _manager, asset) = setup();
        let stranger = Address::generate(&env);
        let symbol = String::from_str(&env, "USDC");
        let res = client.try_register_asset(&stranger, &asset, &symbol, &7);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    }

    #[test]
    fn wrong_decimals_rejected() {
        let (env, client, _admin, manager, asset) = setup();
        let symbol = String::from_str(&env, "USDC");
        let res = client.try_register_asset(&manager, &asset, &symbol, &6);
        assert_eq!(res, Err(Ok(Error::InvalidDecimals.into())));
    }

    #[test]
    fn disable_and_enable_asset() {
        let (env, client, _admin, manager, asset) = setup();
        let symbol = String::from_str(&env, "USDC");
        client.register_asset(&manager, &asset, &symbol, &7);
        client.disable_asset(&manager, &asset);
        assert!(!client.is_supported(&asset));
        let res = client.try_disable_asset(&manager, &asset);
        assert_eq!(res, Err(Ok(Error::AssetDisabled.into())));
        client.enable_asset(&manager, &asset);
        assert!(client.is_supported(&asset));
    }

    #[test]
    fn non_contract_asset_rejected() {
        let (env, client, _admin, manager, _asset) = setup();
        let invalid = Address::generate(&env);
        let symbol = String::from_str(&env, "FAKE");
        // Calling decimals() on a non-contract address fails at the host level.
        let res = client.try_register_asset(&manager, &invalid, &symbol, &7);
        assert!(res.is_err());
    }
}
