#![no_std]

use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env, String};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{require_admin, require_role};
use rehoboth_shared_types::{Role, TTL_EXTEND_TO, TTL_THRESHOLD};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    EmergencyActive,
    VaultPaused(Address),
    StrategyBlocked(u32),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmergencyActivated {
    #[topic]
    pub activated_by: Address,
    pub reason: String,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmergencyDeactivated {
    #[topic]
    pub deactivated_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultPaused {
    #[topic]
    pub vault: Address,
    #[topic]
    pub paused_by: Address,
    pub reason: String,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultUnpaused {
    #[topic]
    pub vault: Address,
    #[topic]
    pub unpaused_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyBlocked {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub blocked_by: Address,
    pub reason: String,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyUnblocked {
    #[topic]
    pub strategy_id: u32,
    #[topic]
    pub unblocked_by: Address,
    pub timestamp: u64,
}

#[contract]
pub struct EmergencyManager;

#[contractimpl]
impl EmergencyManager {
    pub fn __constructor(env: Env, access_manager: Address) {
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn activate_emergency(env: Env, caller: Address, reason: String) -> bool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::EmergencyAdmin);
        if Self::is_emergency_active(env.clone()) {
            abort_with!(&env, Error::EmergencyActive);
        }
        env.storage()
            .instance()
            .set(&DataKey::EmergencyActive, &true);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        EmergencyActivated {
            activated_by: caller,
            reason,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn deactivate_emergency(env: Env, caller: Address) -> bool {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        if !Self::is_emergency_active(env.clone()) {
            abort_with!(&env, Error::NoEmergencyActive);
        }
        env.storage()
            .instance()
            .set(&DataKey::EmergencyActive, &false);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        EmergencyDeactivated {
            deactivated_by: caller,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn pause_vault(env: Env, caller: Address, vault: Address, reason: String) -> bool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::EmergencyAdmin);
        let key = DataKey::VaultPaused(vault.clone());
        if Self::flag(&env, &key) {
            abort_with!(&env, Error::VaultPauseAlreadySet);
        }
        env.storage().persistent().set(&key, &true);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        VaultPaused {
            vault,
            paused_by: caller,
            reason,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn unpause_vault(env: Env, caller: Address, vault: Address) -> bool {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        let key = DataKey::VaultPaused(vault.clone());
        if !Self::flag(&env, &key) {
            abort_with!(&env, Error::VaultNotPaused);
        }
        env.storage().persistent().remove(&key);
        VaultUnpaused {
            vault,
            unpaused_by: caller,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn block_strategy(env: Env, caller: Address, strategy_id: u32, reason: String) -> bool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::EmergencyAdmin);
        let key = DataKey::StrategyBlocked(strategy_id);
        if Self::flag(&env, &key) {
            abort_with!(&env, Error::StrategyBlockAlreadySet);
        }
        env.storage().persistent().set(&key, &true);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        StrategyBlocked {
            strategy_id,
            blocked_by: caller,
            reason,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn unblock_strategy(env: Env, caller: Address, strategy_id: u32) -> bool {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        let key = DataKey::StrategyBlocked(strategy_id);
        if !Self::flag(&env, &key) {
            abort_with!(&env, Error::InvalidState);
        }
        env.storage().persistent().remove(&key);
        StrategyUnblocked {
            strategy_id,
            unblocked_by: caller,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        true
    }

    pub fn is_emergency_active(env: Env) -> bool {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::EmergencyActive)
            .unwrap_or(false)
    }

    pub fn is_vault_paused(env: Env, vault: Address) -> bool {
        Self::flag(&env, &DataKey::VaultPaused(vault))
    }

    pub fn is_strategy_blocked(env: Env, strategy_id: u32) -> bool {
        Self::flag(&env, &DataKey::StrategyBlocked(strategy_id))
    }

    /// Deposits are paused by a global emergency or a vault pause.
    pub fn is_deposit_paused(env: Env, vault: Address) -> bool {
        Self::is_emergency_active(env.clone()) || Self::is_vault_paused(env, vault)
    }

    /// Strategy actions are paused by a global emergency, a vault pause, or a
    /// strategy-specific block.
    pub fn is_strategy_paused(env: Env, vault: Address, strategy_id: u32) -> bool {
        Self::is_emergency_active(env.clone())
            || Self::is_vault_paused(env.clone(), vault)
            || Self::is_strategy_blocked(env, strategy_id)
    }

    fn flag(env: &Env, key: &DataKey) -> bool {
        let storage = env.storage().persistent();
        if storage.has(key) {
            storage.extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(key).unwrap_or(false)
        } else {
            false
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
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;

    use access_manager::{AccessManager, AccessManagerClient};

    struct Setup {
        env: Env,
        client: EmergencyManagerClient<'static>,
        admin: Address,
        emergency_admin: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let emergency_admin = Address::generate(&env);
        access.grant_role(&admin, &Role::EmergencyAdmin, &emergency_admin);
        let id = env.register(EmergencyManager, (access_id.clone(),));
        let client = EmergencyManagerClient::new(&env, &id);
        Setup {
            env,
            client,
            admin,
            emergency_admin,
        }
    }

    #[test]
    fn global_emergency_lifecycle() {
        let s = setup();
        assert!(!s.client.is_emergency_active());
        let reason = String::from_str(&s.env, "oracle anomaly");
        s.client.activate_emergency(&s.emergency_admin, &reason);
        assert!(s.client.is_emergency_active());

        let res = s.client.try_activate_emergency(&s.emergency_admin, &reason);
        assert_eq!(res, Err(Ok(Error::EmergencyActive.into())));

        let vault = Address::generate(&s.env);
        assert!(s.client.is_deposit_paused(&vault));
        assert!(s.client.is_strategy_paused(&vault, &1));

        // Emergency admin cannot deactivate; admin can.
        let res = s.client.try_deactivate_emergency(&s.emergency_admin);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        s.client.deactivate_emergency(&s.admin);
        assert!(!s.client.is_emergency_active());
        assert!(!s.client.is_deposit_paused(&vault));

        let res = s.client.try_deactivate_emergency(&s.admin);
        assert_eq!(res, Err(Ok(Error::NoEmergencyActive.into())));
    }

    #[test]
    fn vault_pause_lifecycle() {
        let s = setup();
        let vault = Address::generate(&s.env);
        let reason = String::from_str(&s.env, "vault incident");
        s.client.pause_vault(&s.emergency_admin, &vault, &reason);
        assert!(s.client.is_vault_paused(&vault));
        assert!(s.client.is_deposit_paused(&vault));
        assert!(s.client.is_strategy_paused(&vault, &7));

        let res = s
            .client
            .try_pause_vault(&s.emergency_admin, &vault, &reason);
        assert_eq!(res, Err(Ok(Error::VaultPauseAlreadySet.into())));

        let res = s.client.try_unpause_vault(&s.emergency_admin, &vault);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        s.client.unpause_vault(&s.admin, &vault);
        assert!(!s.client.is_vault_paused(&vault));

        let res = s.client.try_unpause_vault(&s.admin, &vault);
        assert_eq!(res, Err(Ok(Error::VaultNotPaused.into())));
    }

    #[test]
    fn strategy_block_lifecycle() {
        let s = setup();
        let vault = Address::generate(&s.env);
        let reason = String::from_str(&s.env, "suspicious adapter");
        s.client.block_strategy(&s.emergency_admin, &9, &reason);
        assert!(s.client.is_strategy_blocked(&9));
        assert!(s.client.is_strategy_paused(&vault, &9));
        assert!(!s.client.is_deposit_paused(&vault));

        let res = s.client.try_block_strategy(&s.emergency_admin, &9, &reason);
        assert_eq!(res, Err(Ok(Error::StrategyBlockAlreadySet.into())));

        let res = s.client.try_unblock_strategy(&s.emergency_admin, &9);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        s.client.unblock_strategy(&s.admin, &9);
        assert!(!s.client.is_strategy_blocked(&9));
    }

    #[test]
    fn unauthorized_cannot_activate() {
        let s = setup();
        let stranger = Address::generate(&s.env);
        let reason = String::from_str(&s.env, "nope");
        let res = s.client.try_activate_emergency(&stranger, &reason);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        let vault = Address::generate(&s.env);
        let res = s.client.try_pause_vault(&stranger, &vault, &reason);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    }
}
