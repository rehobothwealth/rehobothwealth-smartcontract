#![no_std]

use soroban_sdk::token::TokenInterface;
use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, MuxedAddress, String};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_shared_types::{checked_add, checked_sub, MAX_DECIMALS, TTL_EXTEND_TO, TTL_THRESHOLD};

/// Non-transferable vault share token (SEP-41 shape with transfers disabled).
/// Only the vault bound at construction may mint and burn shares.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    Vault,
    Name,
    Symbol,
    Decimals,
    TotalSupply,
    Balance(Address),
}

#[contract]
pub struct VaultShareToken;

#[contractimpl]
impl VaultShareToken {
    pub fn __constructor(env: Env, vault: Address, name: String, symbol: String, decimals: u32) {
        if name.is_empty()
            || name.len() > 64
            || symbol.is_empty()
            || symbol.len() > 16
            || decimals > MAX_DECIMALS
        {
            abort_with!(&env, Error::InvalidArgument);
        }
        if vault == env.current_contract_address() {
            abort_with!(&env, Error::InvalidArgument);
        }
        let storage = env.storage().instance();
        storage.set(&DataKey::Vault, &vault);
        storage.set(&DataKey::Name, &name);
        storage.set(&DataKey::Symbol, &symbol);
        storage.set(&DataKey::Decimals, &decimals);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn total_supply(env: Env) -> i128 {
        Self::total_supply_internal(&env)
    }

    pub fn get_vault(env: Env) -> Address {
        Self::vault(&env)
    }

    /// Mints shares to `to`. Only callable by the bound vault, which is
    /// responsible for collateral accounting.
    pub fn mint(env: Env, to: Address, amount: i128) {
        let vault = Self::vault(&env);
        vault.require_auth();
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if to == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }
        let supply = Self::total_supply_internal(&env);
        let new_supply = match checked_add(supply, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        let balance = Self::balance_internal(&env, &to);
        let new_balance = match checked_add(balance, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        Self::write_supply(&env, new_supply);
        Self::write_balance(&env, &to, new_balance);
    }

    /// Burns shares held by `from`. Only callable by the bound vault, after it
    /// has reserved the corresponding assets for withdrawal.
    pub fn burn_from_vault(env: Env, from: Address, amount: i128) {
        let vault = Self::vault(&env);
        vault.require_auth();
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        let balance = Self::balance_internal(&env, &from);
        if balance < amount {
            abort_with!(&env, Error::InsufficientShares);
        }
        let supply = Self::total_supply_internal(&env);
        let new_supply = match checked_sub(supply, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        let new_balance = balance - amount;
        Self::write_supply(&env, new_supply);
        Self::write_balance(&env, &from, new_balance);
    }

    fn vault(env: &Env) -> Address {
        Self::bump_instance(env);
        env.storage()
            .instance()
            .get(&DataKey::Vault)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn total_supply_internal(env: &Env) -> i128 {
        let key = DataKey::TotalSupply;
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key).unwrap_or(0)
        } else {
            0
        }
    }

    fn balance_internal(env: &Env, id: &Address) -> i128 {
        let key = DataKey::Balance(id.clone());
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key).unwrap_or(0)
        } else {
            0
        }
    }

    fn write_supply(env: &Env, value: i128) {
        let key = DataKey::TotalSupply;
        env.storage().persistent().set(&key, &value);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn write_balance(env: &Env, id: &Address, value: i128) {
        let key = DataKey::Balance(id.clone());
        if value == 0 {
            env.storage().persistent().remove(&key);
        } else {
            env.storage().persistent().set(&key, &value);
            env.storage()
                .persistent()
                .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
    }

    fn bump_instance(env: &Env) {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }
}

#[contractimpl(contracttrait)]
impl TokenInterface for VaultShareToken {
    fn allowance(env: Env, from: Address, spender: Address) -> i128 {
        let _ = (from, spender);
        Self::bump_instance(&env);
        0
    }

    fn approve(env: Env, from: Address, spender: Address, amount: i128, live_until_ledger: u32) {
        let _ = (from, spender, amount, live_until_ledger);
        abort_with!(&env, Error::TransferDisabled);
    }

    fn balance(env: Env, id: Address) -> i128 {
        Self::balance_internal(&env, &id)
    }

    fn transfer(env: Env, from: Address, to: MuxedAddress, amount: i128) {
        let _ = (from, to, amount);
        abort_with!(&env, Error::TransferDisabled);
    }

    fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        let _ = (spender, from, to, amount);
        abort_with!(&env, Error::TransferDisabled);
    }

    fn burn(env: Env, from: Address, amount: i128) {
        let _ = (from, amount);
        abort_with!(&env, Error::TransferDisabled);
    }

    fn burn_from(env: Env, spender: Address, from: Address, amount: i128) {
        let _ = (spender, from, amount);
        abort_with!(&env, Error::TransferDisabled);
    }

    fn decimals(env: Env) -> u32 {
        Self::bump_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or_else(|| abort_with!(&env, Error::NotInitialized))
    }

    fn name(env: Env) -> String {
        Self::bump_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::Name)
            .unwrap_or_else(|| abort_with!(&env, Error::NotInitialized))
    }

    fn symbol(env: Env) -> String {
        Self::bump_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::Symbol)
            .unwrap_or_else(|| abort_with!(&env, Error::NotInitialized))
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;

    struct Setup {
        env: Env,
        client: VaultShareTokenClient<'static>,
        vault: Address,
        alice: Address,
        bob: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let vault = Address::generate(&env);
        let alice = Address::generate(&env);
        let bob = Address::generate(&env);
        let name = String::from_str(&env, "Rehoboth USDC Vault");
        let symbol = String::from_str(&env, "rwUSDC");
        let id = env.register(VaultShareToken, (vault.clone(), name, symbol, 7u32));
        let client = VaultShareTokenClient::new(&env, &id);
        Setup {
            env,
            client,
            vault,
            alice,
            bob,
        }
    }

    #[test]
    fn metadata() {
        let s = setup();
        assert_eq!(s.client.decimals(), 7);
        assert_eq!(
            s.client.name(),
            String::from_str(&s.env, "Rehoboth USDC Vault")
        );
        assert_eq!(s.client.symbol(), String::from_str(&s.env, "rwUSDC"));
        assert_eq!(s.client.get_vault(), s.vault);
        assert_eq!(s.client.total_supply(), 0);
        assert_eq!(s.client.balance(&s.alice), 0);
    }

    #[test]
    fn mint_and_burn_by_vault() {
        let s = setup();
        s.client.mint(&s.alice, &1_000);
        assert_eq!(s.client.total_supply(), 1_000);
        assert_eq!(s.client.balance(&s.alice), 1_000);
        s.client.mint(&s.alice, &500);
        assert_eq!(s.client.balance(&s.alice), 1_500);
        assert_eq!(s.client.total_supply(), 1_500);

        s.client.burn_from_vault(&s.alice, &700);
        assert_eq!(s.client.balance(&s.alice), 800);
        assert_eq!(s.client.total_supply(), 800);

        s.client.burn_from_vault(&s.alice, &800);
        assert_eq!(s.client.balance(&s.alice), 0);
        assert_eq!(s.client.total_supply(), 0);
    }

    #[test]
    fn burn_more_than_balance_rejected() {
        let s = setup();
        s.client.mint(&s.alice, &100);
        let res = s.client.try_burn_from_vault(&s.alice, &101);
        assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
    }

    #[test]
    fn zero_amounts_rejected() {
        let s = setup();
        let res = s.client.try_mint(&s.alice, &0);
        assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
        let res = s.client.try_burn_from_vault(&s.alice, &0);
        assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    }

    #[test]
    fn transfers_and_allowances_disabled() {
        let s = setup();
        s.client.mint(&s.alice, &1_000);
        let res = s.client.try_transfer(&s.alice, &s.bob, &10);
        assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
        let res = s.client.try_transfer_from(&s.alice, &s.alice, &s.bob, &10);
        assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
        let res = s.client.try_approve(&s.alice, &s.bob, &10, &100u32);
        assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
        let res = s.client.try_burn(&s.alice, &10);
        assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
        let res = s.client.try_burn_from(&s.alice, &s.alice, &10);
        assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
        assert_eq!(s.client.allowance(&s.alice, &s.bob), 0);
        assert_eq!(s.client.balance(&s.alice), 1_000);
    }

    #[test]
    fn mint_requires_vault_auth() {
        let s = setup();
        // With no mocked auth, calling mint directly must require the vault's auth.
        s.env.mock_auths(&[]);
        let res = s.client.try_mint(&s.alice, &10);
        assert!(res.is_err());
        let _ = s.vault.clone();
    }
}
