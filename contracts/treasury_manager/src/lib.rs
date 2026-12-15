#![no_std]

use soroban_sdk::token::TokenClient;
use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{require_role, AssetRegistryClient};
use rehoboth_shared_types::{Role, TTL_EXTEND_TO, TTL_THRESHOLD};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    AssetRegistry,
    TreasuryAddress,
    Withdrawer(Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryAddressUpdated {
    #[topic]
    pub old_address: Address,
    #[topic]
    pub new_address: Address,
    pub updated_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawerUpdated {
    #[topic]
    pub account: Address,
    pub allowed: bool,
    pub updated_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryWithdrawal {
    #[topic]
    pub asset: Address,
    #[topic]
    pub recipient: Address,
    #[topic]
    pub caller: Address,
    pub amount: i128,
    pub timestamp: u64,
}

/// Holds protocol-owned treasury balances only. User vault funds never live in
/// or move through this contract.
#[contract]
pub struct TreasuryManager;

#[contractimpl]
impl TreasuryManager {
    pub fn __constructor(
        env: Env,
        access_manager: Address,
        asset_registry: Address,
        treasury_address: Address,
    ) {
        if treasury_address == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }
        let storage = env.storage().instance();
        storage.set(&DataKey::AccessManager, &access_manager);
        storage.set(&DataKey::AssetRegistry, &asset_registry);
        storage.set(&DataKey::TreasuryAddress, &treasury_address);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn set_treasury_address(env: Env, caller: Address, new_address: Address) -> Address {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::TreasuryManager);
        if new_address == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }
        let old_address = Self::treasury_address(&env);
        env.storage()
            .instance()
            .set(&DataKey::TreasuryAddress, &new_address);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        TreasuryAddressUpdated {
            old_address,
            new_address: new_address.clone(),
            updated_by: caller,
        }
        .publish(&env);
        new_address
    }

    pub fn set_withdrawer(env: Env, caller: Address, account: Address, allowed: bool) -> bool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::TreasuryManager);
        let key = DataKey::Withdrawer(account.clone());
        if allowed {
            env.storage().persistent().set(&key, &true);
            env.storage()
                .persistent()
                .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        } else {
            env.storage().persistent().remove(&key);
        }
        WithdrawerUpdated {
            account,
            allowed,
            updated_by: caller,
        }
        .publish(&env);
        allowed
    }

    pub fn withdraw(
        env: Env,
        caller: Address,
        asset: Address,
        recipient: Address,
        amount: i128,
    ) -> i128 {
        caller.require_auth();
        let access_manager = Self::access_manager(&env);
        let treasury = Self::treasury_address(&env);
        let is_role =
            rehoboth_interfaces::has_role(&env, &access_manager, &caller, Role::TreasuryManager);
        let is_withdrawer = Self::is_withdrawer(env.clone(), caller.clone());
        if caller != treasury && !is_role && !is_withdrawer {
            abort_with!(&env, Error::Unauthorized);
        }
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if recipient == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }

        let asset_registry = Self::asset_registry(&env);
        let info = AssetRegistryClient::new(&env, &asset_registry)
            .get_asset(&asset)
            .unwrap_or_else(|| abort_with!(&env, Error::AssetNotRegistered));
        if !info.enabled {
            abort_with!(&env, Error::AssetDisabled);
        }

        let contract = env.current_contract_address();
        let token = TokenClient::new(&env, &asset);
        if token.balance(&contract) < amount {
            abort_with!(&env, Error::InsufficientBalance);
        }
        token.transfer(&contract, recipient.clone(), &amount);
        TreasuryWithdrawal {
            asset,
            recipient,
            caller,
            amount,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        amount
    }

    pub fn get_treasury_address(env: Env) -> Address {
        Self::treasury_address(&env)
    }

    pub fn is_withdrawer(env: Env, account: Address) -> bool {
        let key = DataKey::Withdrawer(account);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key).unwrap_or(false)
        } else {
            false
        }
    }

    pub fn get_balance(env: Env, asset: Address) -> i128 {
        TokenClient::new(&env, &asset).balance(&env.current_contract_address())
    }

    fn treasury_address(env: &Env) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::TreasuryAddress)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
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
    use soroban_sdk::token::{StellarAssetClient, TokenClient};
    use soroban_sdk::String;

    use access_manager::{AccessManager, AccessManagerClient};
    use asset_registry::{AssetRegistry, AssetRegistryClient};

    struct Setup {
        env: Env,
        client: TreasuryManagerClient<'static>,
        treasury_id: Address,
        admin: Address,
        treasury_manager: Address,
        asset_manager: Address,
        asset: Address,
        treasury: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let treasury_manager = Address::generate(&env);
        let asset_manager = Address::generate(&env);
        access.grant_role(&admin, &Role::TreasuryManager, &treasury_manager);
        access.grant_role(&admin, &Role::AssetManager, &asset_manager);

        let asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let decimals = TokenClient::new(&env, &asset).decimals();
        let asset_reg_id = env.register(AssetRegistry, (access_id.clone(),));
        let asset_reg = AssetRegistryClient::new(&env, &asset_reg_id);
        let symbol = String::from_str(&env, "USDC");
        asset_reg.register_asset(&asset_manager, &asset, &symbol, &decimals);

        let treasury = Address::generate(&env);
        let treasury_id = env.register(
            TreasuryManager,
            (access_id.clone(), asset_reg_id.clone(), treasury.clone()),
        );
        let client = TreasuryManagerClient::new(&env, &treasury_id);
        StellarAssetClient::new(&env, &asset).mint(&treasury_id, &10_000);
        Setup {
            env,
            client,
            treasury_id,
            admin,
            treasury_manager,
            asset_manager,
            asset,
            treasury,
        }
    }

    #[test]
    fn role_can_withdraw_and_configuration_works() {
        let s = setup();
        assert_eq!(s.client.get_treasury_address(), s.treasury);
        assert_eq!(s.client.get_balance(&s.asset), 10_000);
        let recipient = Address::generate(&s.env);
        let amount = s
            .client
            .withdraw(&s.treasury_manager, &s.asset, &recipient, &2_500);
        assert_eq!(amount, 2_500);
        assert_eq!(
            TokenClient::new(&s.env, &s.asset).balance(&recipient),
            2_500
        );
        assert_eq!(s.client.get_balance(&s.asset), 7_500);

        let new_treasury = Address::generate(&s.env);
        let updated = s
            .client
            .set_treasury_address(&s.treasury_manager, &new_treasury);
        assert_eq!(updated, new_treasury);
        assert_eq!(s.client.get_treasury_address(), new_treasury);
    }

    #[test]
    fn withdrawer_allowlist_and_authorization() {
        let s = setup();
        let keeper = Address::generate(&s.env);
        let stranger = Address::generate(&s.env);
        let recipient = Address::generate(&s.env);

        let res = s.client.try_withdraw(&stranger, &s.asset, &recipient, &100);
        assert_eq!(res, Err(Ok(Error::Unauthorized.into())));

        s.client.set_withdrawer(&s.treasury_manager, &keeper, &true);
        assert!(s.client.is_withdrawer(&keeper));
        s.client.withdraw(&keeper, &s.asset, &recipient, &100);
        assert_eq!(TokenClient::new(&s.env, &s.asset).balance(&recipient), 100);

        s.client
            .set_withdrawer(&s.treasury_manager, &keeper, &false);
        assert!(!s.client.is_withdrawer(&keeper));
        let res = s.client.try_withdraw(&keeper, &s.asset, &recipient, &100);
        assert_eq!(res, Err(Ok(Error::Unauthorized.into())));
    }

    #[test]
    fn treasury_address_can_withdraw_and_validation() {
        let s = setup();
        let recipient = Address::generate(&s.env);
        s.client.withdraw(&s.treasury, &s.asset, &recipient, &500);
        assert_eq!(TokenClient::new(&s.env, &s.asset).balance(&recipient), 500);

        let res = s
            .client
            .try_set_treasury_address(&s.treasury_manager, &s.treasury_id);
        assert_eq!(res, Err(Ok(Error::InvalidRecipient.into())));

        let res = s.client.try_set_withdrawer(&s.treasury, &s.treasury, &true);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

        let res = s
            .client
            .try_withdraw(&s.treasury_manager, &s.asset, &s.treasury_id, &100);
        assert_eq!(res, Err(Ok(Error::InvalidRecipient.into())));

        let res = s
            .client
            .try_withdraw(&s.treasury_manager, &s.asset, &recipient, &1_000_000);
        assert_eq!(res, Err(Ok(Error::InsufficientBalance.into())));

        let unsupported = Address::generate(&s.env);
        let res = s
            .client
            .try_withdraw(&s.treasury_manager, &unsupported, &recipient, &10);
        assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));
        let _ = (&s.admin, &s.asset_manager);
    }
}
