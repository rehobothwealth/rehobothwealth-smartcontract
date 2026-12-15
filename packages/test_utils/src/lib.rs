#![no_std]

use soroban_sdk::token::TokenClient;
use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, or_panic, Error};
use rehoboth_shared_types::{checked_add, checked_sub, TTL_EXTEND_TO, TTL_THRESHOLD};

/// Test-only strategy adapter used to exercise StrategyExecutor and
/// InvestmentVault flows without touching external protocols. It is not an
/// investment strategy and must never be deployed to production.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    Executor,
    Asset,
    Admin,
    Principal(Address),
    Yield(Address),
    Frozen(Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdapterYieldCredited {
    #[topic]
    pub vault: Address,
    pub amount: i128,
}

#[contract]
pub struct MockStrategyAdapter;

#[contractimpl]
impl MockStrategyAdapter {
    pub fn __constructor(env: Env, executor: Address, asset: Address, admin: Address) {
        let storage = env.storage().instance();
        storage.set(&DataKey::Executor, &executor);
        storage.set(&DataKey::Asset, &asset);
        storage.set(&DataKey::Admin, &admin);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn deposit(env: Env, vault: Address, asset: Address, amount: i128) {
        Self::require_executor(&env);
        Self::require_asset(&env, &asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        Self::require_not_frozen(&env, &vault);
        let key = DataKey::Principal(vault);
        let current = Self::read_persistent(&env, &key);
        let updated = or_panic!(&env, checked_add(current, amount));
        Self::write_persistent(&env, &key, &updated);
    }

    pub fn withdraw(env: Env, vault: Address, asset: Address, amount: i128) -> i128 {
        Self::require_executor(&env);
        Self::require_asset(&env, &asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        Self::require_not_frozen(&env, &vault);
        let principal_key = DataKey::Principal(vault.clone());
        let principal = Self::read_persistent(&env, &principal_key);
        let actual = if amount < principal {
            amount
        } else {
            principal
        };
        if actual > 0 {
            let updated = or_panic!(&env, checked_sub(principal, actual));
            Self::write_persistent(&env, &principal_key, &updated);
            TokenClient::new(&env, &asset).transfer(
                &env.current_contract_address(),
                vault,
                &actual,
            );
        }
        actual
    }

    pub fn harvest(env: Env, vault: Address, asset: Address) -> i128 {
        Self::require_executor(&env);
        Self::require_asset(&env, &asset);
        Self::require_not_frozen(&env, &vault);
        let yield_key = DataKey::Yield(vault.clone());
        let profit = Self::read_persistent(&env, &yield_key);
        if profit > 0 {
            Self::write_persistent(&env, &yield_key, &0i128);
            TokenClient::new(&env, &asset).transfer(
                &env.current_contract_address(),
                vault,
                &profit,
            );
        }
        profit
    }

    pub fn value(env: Env, vault: Address, asset: Address) -> i128 {
        Self::require_asset(&env, &asset);
        let principal = Self::read_persistent(&env, &DataKey::Principal(vault.clone()));
        let yield_balance = Self::read_persistent(&env, &DataKey::Yield(vault));
        principal + yield_balance
    }

    /// Credits simulated yield. The admin must have transferred `amount` of the
    /// strategy asset to this adapter beforehand.
    pub fn credit_yield(env: Env, caller: Address, vault: Address, asset: Address) -> i128 {
        Self::require_admin(&env, &caller);
        Self::require_asset(&env, &asset);
        // Caller must hold and transfer the reward tokens into the adapter.
        let adapter = env.current_contract_address();
        let balance = TokenClient::new(&env, &asset).balance(&adapter);
        let principal_key = DataKey::Principal(vault.clone());
        let principal = Self::read_persistent(&env, &principal_key);
        let yield_key = DataKey::Yield(vault.clone());
        let current_yield = Self::read_persistent(&env, &yield_key);
        let held = principal + current_yield;
        let profit = if balance > held { balance - held } else { 0 };
        if profit > 0 {
            let updated = or_panic!(&env, checked_add(current_yield, profit));
            Self::write_persistent(&env, &yield_key, &updated);
            AdapterYieldCredited {
                vault,
                amount: profit,
            }
            .publish(&env);
        }
        profit
    }

    /// Removes principal from the adapter to simulate a strategy loss.
    pub fn simulate_loss(
        env: Env,
        caller: Address,
        vault: Address,
        asset: Address,
        amount: i128,
        recipient: Address,
    ) -> i128 {
        Self::require_admin(&env, &caller);
        Self::require_asset(&env, &asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        let principal_key = DataKey::Principal(vault.clone());
        let principal = Self::read_persistent(&env, &principal_key);
        let actual = if amount < principal {
            amount
        } else {
            principal
        };
        if actual > 0 {
            let updated = or_panic!(&env, checked_sub(principal, actual));
            Self::write_persistent(&env, &principal_key, &updated);
            TokenClient::new(&env, &asset).transfer(
                &env.current_contract_address(),
                recipient,
                &actual,
            );
        }
        actual
    }

    pub fn set_frozen(env: Env, caller: Address, vault: Address, frozen: bool) {
        Self::require_admin(&env, &caller);
        Self::write_flag(&env, &DataKey::Frozen(vault), frozen);
    }

    pub fn is_frozen(env: Env, vault: Address) -> bool {
        Self::read_flag(&env, &DataKey::Frozen(vault))
    }

    pub fn get_principal(env: Env, vault: Address) -> i128 {
        Self::read_persistent(&env, &DataKey::Principal(vault))
    }

    pub fn get_yield(env: Env, vault: Address) -> i128 {
        Self::read_persistent(&env, &DataKey::Yield(vault))
    }

    fn require_executor(env: &Env) {
        let executor: Address = env
            .storage()
            .instance()
            .get(&DataKey::Executor)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized));
        executor.require_auth();
    }

    fn require_admin(env: &Env, caller: &Address) {
        caller.require_auth();
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized));
        if *caller != admin {
            abort_with!(env, Error::Unauthorized);
        }
    }

    fn require_asset(env: &Env, asset: &Address) {
        let stored: Address = env
            .storage()
            .instance()
            .get(&DataKey::Asset)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized));
        if *asset != stored {
            abort_with!(env, Error::InvalidAsset);
        }
    }

    fn require_not_frozen(env: &Env, vault: &Address) {
        let frozen = Self::read_flag(env, &DataKey::Frozen(vault.clone()));
        if frozen {
            abort_with!(env, Error::InvalidState);
        }
    }

    fn read_flag(env: &Env, key: &DataKey) -> bool {
        let storage = env.storage().persistent();
        if storage.has(key) {
            storage.extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(key).unwrap_or(false)
        } else {
            false
        }
    }

    fn write_flag(env: &Env, key: &DataKey, value: bool) {
        env.storage().persistent().set(key, &value);
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn read_persistent(env: &Env, key: &DataKey) -> i128 {
        let storage = env.storage().persistent();
        if storage.has(key) {
            storage.extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(key).unwrap_or(0)
        } else {
            0
        }
    }

    fn write_persistent(env: &Env, key: &DataKey, value: &i128) {
        env.storage().persistent().set(key, value);
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
}
