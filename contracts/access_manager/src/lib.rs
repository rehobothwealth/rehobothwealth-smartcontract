#![no_std]

use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_shared_types::{Role, TTL_EXTEND_TO, TTL_THRESHOLD};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    Admin,
    PendingAdmin,
    Role(Address, u32),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdministratorChanged {
    #[topic]
    pub new_admin: Address,
    pub old_admin: Option<Address>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferProposed {
    #[topic]
    pub current_admin: Address,
    pub proposed_admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferCancelled {
    #[topic]
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoleGranted {
    #[topic]
    pub account: Address,
    #[topic]
    pub role: u32,
    pub granted_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoleRevoked {
    #[topic]
    pub account: Address,
    #[topic]
    pub role: u32,
    pub revoked_by: Address,
}

#[contract]
pub struct AccessManager;

#[contractimpl]
impl AccessManager {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        AdministratorChanged {
            new_admin: admin,
            old_admin: None,
        }
        .publish(&env);
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| abort_with!(&env, Error::NotInitialized))
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::PendingAdmin)
    }

    pub fn has_role(env: Env, account: Address, role: Role) -> bool {
        let admin = Self::get_admin(env.clone());
        if account == admin {
            return true;
        }
        if role == Role::Admin {
            return false;
        }
        let key = DataKey::Role(account, role.code());
        let granted = env
            .storage()
            .persistent()
            .get::<_, bool>(&key)
            .unwrap_or(false);
        if granted {
            env.storage()
                .persistent()
                .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
        granted
    }

    pub fn grant_role(env: Env, caller: Address, role: Role, account: Address) {
        Self::require_admin_local(&env, &caller);
        if role == Role::Admin {
            abort_with!(&env, Error::InvalidRole);
        }
        let key = DataKey::Role(account.clone(), role.code());
        if env
            .storage()
            .persistent()
            .get::<_, bool>(&key)
            .unwrap_or(false)
        {
            abort_with!(&env, Error::DuplicateRegistration);
        }
        env.storage().persistent().set(&key, &true);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        RoleGranted {
            account,
            role: role.code(),
            granted_by: caller,
        }
        .publish(&env);
    }

    pub fn revoke_role(env: Env, caller: Address, role: Role, account: Address) {
        Self::require_admin_local(&env, &caller);
        if role == Role::Admin {
            abort_with!(&env, Error::InvalidRole);
        }
        let key = DataKey::Role(account.clone(), role.code());
        if !env
            .storage()
            .persistent()
            .get::<_, bool>(&key)
            .unwrap_or(false)
        {
            abort_with!(&env, Error::RoleNotGranted);
        }
        env.storage().persistent().remove(&key);
        RoleRevoked {
            account,
            role: role.code(),
            revoked_by: caller,
        }
        .publish(&env);
    }

    pub fn renounce_role(env: Env, account: Address, role: Role) {
        account.require_auth();
        if role == Role::Admin {
            abort_with!(&env, Error::InvalidRole);
        }
        let key = DataKey::Role(account.clone(), role.code());
        if !env
            .storage()
            .persistent()
            .get::<_, bool>(&key)
            .unwrap_or(false)
        {
            abort_with!(&env, Error::RoleNotGranted);
        }
        env.storage().persistent().remove(&key);
        RoleRevoked {
            account: account.clone(),
            role: role.code(),
            revoked_by: account,
        }
        .publish(&env);
    }

    pub fn propose_admin(env: Env, caller: Address, new_admin: Address) {
        Self::require_admin_local(&env, &caller);
        if new_admin == caller {
            abort_with!(&env, Error::SameAdmin);
        }
        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        AdminTransferProposed {
            current_admin: caller,
            proposed_admin: new_admin,
        }
        .publish(&env);
    }

    pub fn accept_admin(env: Env, new_admin: Address) {
        new_admin.require_auth();
        let pending: Option<Address> = env.storage().instance().get(&DataKey::PendingAdmin);
        match pending {
            None => abort_with!(&env, Error::NoPendingAdmin),
            Some(p) if p != new_admin => abort_with!(&env, Error::InvalidAdminTransfer),
            Some(_) => {}
        }
        let old_admin = Self::get_admin(env.clone());
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        AdministratorChanged {
            new_admin,
            old_admin: Some(old_admin),
        }
        .publish(&env);
    }

    pub fn cancel_admin_transfer(env: Env, caller: Address) {
        Self::require_admin_local(&env, &caller);
        if env
            .storage()
            .instance()
            .get::<_, Address>(&DataKey::PendingAdmin)
            .is_none()
        {
            abort_with!(&env, Error::NoPendingAdmin);
        }
        env.storage().instance().remove(&DataKey::PendingAdmin);
        AdminTransferCancelled { admin: caller }.publish(&env);
    }

    fn require_admin_local(env: &Env, caller: &Address) {
        caller.require_auth();
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        let admin = Self::get_admin(env.clone());
        if *caller != admin {
            abort_with!(env, Error::Unauthorized);
        }
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;

    fn setup() -> (Env, AccessManagerClient<'static>, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let id = env.register(AccessManager, (admin.clone(),));
        let client = AccessManagerClient::new(&env, &id);
        (env, client, admin)
    }

    #[test]
    fn admin_implicitly_has_all_roles() {
        let (env, client, admin) = setup();
        let user = Address::generate(&env);
        assert_eq!(client.get_admin(), admin);
        assert!(client.has_role(&admin, &Role::Admin));
        assert!(client.has_role(&admin, &Role::RiskManager));
        assert!(!client.has_role(&user, &Role::Operator));
        assert!(!client.has_role(&user, &Role::Admin));
    }

    #[test]
    fn grant_and_revoke_role() {
        let (env, client, admin) = setup();
        let operator = Address::generate(&env);
        client.grant_role(&admin, &Role::Operator, &operator);
        assert!(client.has_role(&operator, &Role::Operator));
        assert!(!client.has_role(&operator, &Role::RiskManager));

        client.revoke_role(&admin, &Role::Operator, &operator);
        assert!(!client.has_role(&operator, &Role::Operator));
    }

    #[test]
    fn cannot_grant_admin_role() {
        let (env, client, admin) = setup();
        let user = Address::generate(&env);
        let res = client.try_grant_role(&admin, &Role::Admin, &user);
        assert_eq!(res, Err(Ok(Error::InvalidRole.into())));
    }

    #[test]
    fn non_admin_cannot_grant_role() {
        let (env, client, admin) = setup();
        let attacker = Address::generate(&env);
        let target = Address::generate(&env);
        let res = client.try_grant_role(&attacker, &Role::Operator, &target);
        assert_eq!(res, Err(Ok(Error::Unauthorized.into())));
        assert!(!client.has_role(&target, &Role::Operator));
        let _ = admin;
    }

    #[test]
    fn duplicate_grant_rejected() {
        let (env, client, admin) = setup();
        let user = Address::generate(&env);
        client.grant_role(&admin, &Role::Operator, &user);
        let res = client.try_grant_role(&admin, &Role::Operator, &user);
        assert_eq!(res, Err(Ok(Error::DuplicateRegistration.into())));
    }

    #[test]
    fn renounce_role_works() {
        let (env, client, admin) = setup();
        let user = Address::generate(&env);
        client.grant_role(&admin, &Role::Operator, &user);
        client.renounce_role(&user, &Role::Operator);
        assert!(!client.has_role(&user, &Role::Operator));
        let res = client.try_renounce_role(&user, &Role::Operator);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    }

    #[test]
    fn two_step_admin_transfer() {
        let (env, client, admin) = setup();
        let new_admin = Address::generate(&env);
        client.propose_admin(&admin, &new_admin);
        assert_eq!(client.get_pending_admin(), Some(new_admin.clone()));

        // Only the proposed admin may accept.
        let other = Address::generate(&env);
        let res = client.try_accept_admin(&other);
        assert_eq!(res, Err(Ok(Error::InvalidAdminTransfer.into())));

        client.accept_admin(&new_admin);
        assert_eq!(client.get_admin(), new_admin);
        assert_eq!(client.get_pending_admin(), None);
        assert!(client.has_role(&new_admin, &Role::Admin));
        assert!(!client.has_role(&admin, &Role::Admin));
    }

    #[test]
    fn cancel_admin_transfer() {
        let (env, client, admin) = setup();
        let new_admin = Address::generate(&env);
        client.propose_admin(&admin, &new_admin);
        client.cancel_admin_transfer(&admin);
        assert_eq!(client.get_pending_admin(), None);
        let res = client.try_accept_admin(&new_admin);
        assert_eq!(res, Err(Ok(Error::NoPendingAdmin.into())));
    }

    #[test]
    fn proposing_same_admin_rejected() {
        let (_env, client, admin) = setup();
        let res = client.try_propose_admin(&admin, &admin);
        assert_eq!(res, Err(Ok(Error::SameAdmin.into())));
    }
}
