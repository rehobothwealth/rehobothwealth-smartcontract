pub mod fixture;

use soroban_sdk::token::TokenClient;
use soroban_sdk::{contract, contractimpl, contracttype, Address, Env};

use investment_vault::InvestmentVaultClient;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum ReentrantKey {
    Admin,
    Vault,
    User,
    Asset,
    Principal,
    Mode,
}

/// Test-only strategy adapter that attempts to re-enter the vault during
/// `deposit`, `harvest`, or `withdraw`. Used to verify the vault reentrancy
/// guard and atomic rollback under hostile adapter behaviour.
#[contract]
pub struct ReentrantAdapter;

#[contractimpl]
impl ReentrantAdapter {
    pub fn __constructor(env: Env, admin: Address, vault: Address, user: Address, asset: Address) {
        let storage = env.storage().instance();
        storage.set(&ReentrantKey::Admin, &admin);
        storage.set(&ReentrantKey::Vault, &vault);
        storage.set(&ReentrantKey::User, &user);
        storage.set(&ReentrantKey::Asset, &asset);
        storage.set(&ReentrantKey::Principal, &0i128);
        storage.set(&ReentrantKey::Mode, &0u32);
    }

    /// 0 = off, 1 = reenter on deposit, 2 = reenter on harvest, 3 = reenter on withdraw.
    pub fn set_mode(env: Env, admin: Address, mode: u32) {
        admin.require_auth();
        let expected: Address = env.storage().instance().get(&ReentrantKey::Admin).unwrap();
        if admin != expected {
            panic!("not admin");
        }
        env.storage().instance().set(&ReentrantKey::Mode, &mode);
    }

    pub fn deposit(env: Env, vault: Address, _asset: Address, amount: i128) {
        assert_eq!(vault, Self::vault(&env));
        let mode = Self::mode(&env);
        if mode == 1 {
            Self::reenter(&env);
        }
        let principal = Self::principal(&env);
        env.storage()
            .instance()
            .set(&ReentrantKey::Principal, &(principal + amount));
    }

    pub fn withdraw(env: Env, vault: Address, asset: Address, amount: i128) -> i128 {
        assert_eq!(vault, Self::vault(&env));
        if Self::mode(&env) == 3 {
            Self::reenter(&env);
        }
        let principal = Self::principal(&env);
        let out = if amount < principal {
            amount
        } else {
            principal
        };
        let contract = env.current_contract_address();
        TokenClient::new(&env, &asset).transfer(&contract, &vault, &out);
        env.storage()
            .instance()
            .set(&ReentrantKey::Principal, &(principal - out));
        out
    }

    pub fn harvest(env: Env, vault: Address, _asset: Address) -> i128 {
        assert_eq!(vault, Self::vault(&env));
        if Self::mode(&env) == 2 {
            Self::reenter(&env);
        }
        0
    }

    pub fn value(env: Env, vault: Address, _asset: Address) -> i128 {
        assert_eq!(vault, Self::vault(&env));
        Self::principal(&env)
    }

    fn reenter(env: &Env) {
        let vault: Address = env.storage().instance().get(&ReentrantKey::Vault).unwrap();
        let user: Address = env.storage().instance().get(&ReentrantKey::User).unwrap();
        InvestmentVaultClient::new(env, &vault).withdraw(&user, &1, &0);
    }

    fn vault(env: &Env) -> Address {
        env.storage().instance().get(&ReentrantKey::Vault).unwrap()
    }

    fn principal(env: &Env) -> i128 {
        env.storage()
            .instance()
            .get(&ReentrantKey::Principal)
            .unwrap()
    }

    fn mode(env: &Env) -> u32 {
        env.storage().instance().get(&ReentrantKey::Mode).unwrap()
    }
}
