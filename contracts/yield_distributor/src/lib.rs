#![no_std]

use soroban_sdk::token::TokenClient;
use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{require_role, AssetRegistryClient, ShareTokenClient};
use rehoboth_shared_types::{
    checked_add, checked_sub, mul_div_floor, RewardPool, Role, SCALE, TTL_EXTEND_TO, TTL_THRESHOLD,
};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    AssetRegistry,
    Pool(Address),
    UserReward(Address, Address),
    UserRps(Address, Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardPoolConfigured {
    #[topic]
    pub vault: Address,
    pub reward_asset: Address,
    pub reward_rate: i128,
    pub period_end: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardRateUpdated {
    #[topic]
    pub vault: Address,
    pub reward_rate: i128,
    pub period_end: u64,
    pub updated_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct YieldRecorded {
    #[topic]
    pub vault: Address,
    pub reward_asset: Address,
    pub amount: i128,
    pub total_funded: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardClaimed {
    #[topic]
    pub vault: Address,
    #[topic]
    pub user: Address,
    pub reward_asset: Address,
    pub amount: i128,
}

#[contract]
pub struct YieldDistributor;

#[contractimpl]
impl YieldDistributor {
    pub fn __constructor(env: Env, access_manager: Address, asset_registry: Address) {
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        env.storage()
            .instance()
            .set(&DataKey::AssetRegistry, &asset_registry);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn configure_pool(
        env: Env,
        caller: Address,
        vault: Address,
        share_token: Address,
        reward_asset: Address,
        reward_rate: i128,
        period_end: u64,
    ) -> RewardPool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::YieldManager);

        if reward_rate < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if vault == env.current_contract_address() || share_token == env.current_contract_address()
        {
            abort_with!(&env, Error::InvalidArgument);
        }
        let asset_registry = Self::asset_registry(&env);
        let info = AssetRegistryClient::new(&env, &asset_registry)
            .get_asset(&reward_asset)
            .unwrap_or_else(|| abort_with!(&env, Error::AssetNotRegistered));
        if !info.enabled {
            abort_with!(&env, Error::AssetDisabled);
        }
        let now = env.ledger().timestamp();
        if period_end <= now {
            abort_with!(&env, Error::InvalidPeriod);
        }
        let pool_key = DataKey::Pool(vault.clone());
        if env.storage().persistent().has(&pool_key) {
            abort_with!(&env, Error::PoolAlreadyExists);
        }

        let initial_shares = ShareTokenClient::new(&env, &share_token).total_supply();
        let pool = RewardPool {
            vault: vault.clone(),
            share_token,
            reward_asset: reward_asset.clone(),
            reward_rate,
            reward_per_share: 0,
            total_shares: initial_shares,
            last_update: now,
            period_end,
            total_funded: 0,
            total_accrued: 0,
            total_distributed: 0,
        };
        Self::write_pool(&env, &pool);
        RewardPoolConfigured {
            vault,
            reward_asset,
            reward_rate,
            period_end,
        }
        .publish(&env);
        pool
    }

    pub fn set_reward_rate(
        env: Env,
        caller: Address,
        vault: Address,
        reward_rate: i128,
        period_end: u64,
    ) -> RewardPool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::YieldManager);
        let now = env.ledger().timestamp();
        if reward_rate < 0 || period_end <= now {
            abort_with!(&env, Error::InvalidPeriod);
        }
        let mut pool = Self::load_pool(&env, &vault);
        Self::accrue(&env, &mut pool, now);
        pool.reward_rate = reward_rate;
        pool.period_end = period_end;
        pool.last_update = now;
        Self::write_pool(&env, &pool);
        RewardRateUpdated {
            vault,
            reward_rate,
            period_end,
            updated_by: caller,
        }
        .publish(&env);
        pool
    }

    pub fn fund_pool(env: Env, caller: Address, vault: Address, amount: i128) -> RewardPool {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::YieldManager);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        let mut pool = Self::load_pool(&env, &vault);
        Self::accrue(&env, &mut pool, env.ledger().timestamp());
        pool.total_funded = match checked_add(pool.total_funded, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        Self::write_pool(&env, &pool);

        TokenClient::new(&env, &pool.reward_asset).transfer(
            &caller,
            env.current_contract_address(),
            &amount,
        );
        YieldRecorded {
            vault,
            reward_asset: pool.reward_asset.clone(),
            amount,
            total_funded: pool.total_funded,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        pool
    }

    /// Called by the vault whenever a user's share balance changes. Settles the
    /// user's rewards at the old balance and updates the pool's total shares.
    pub fn notify_share_change(
        env: Env,
        vault: Address,
        user: Address,
        old_shares: i128,
        new_shares: i128,
    ) {
        vault.require_auth();
        if old_shares < 0 || new_shares < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        let pool_key = DataKey::Pool(vault.clone());
        if !env.storage().persistent().has(&pool_key) {
            return;
        }
        let mut pool = Self::load_pool(&env, &vault);
        Self::accrue(&env, &mut pool, env.ledger().timestamp());

        Self::settle_user(&env, &mut pool, &user, old_shares);

        let after_old = match checked_sub(pool.total_shares, old_shares) {
            Ok(v) => v,
            Err(_) => abort_with!(&env, Error::InvalidState),
        };
        pool.total_shares = match checked_add(after_old, new_shares) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        Self::write_pool(&env, &pool);
    }

    pub fn claim(env: Env, caller: Address, vault: Address) -> i128 {
        caller.require_auth();
        let mut pool = Self::load_pool(&env, &vault);
        Self::accrue(&env, &mut pool, env.ledger().timestamp());

        let shares = ShareTokenClient::new(&env, &pool.share_token).balance(&caller);
        Self::settle_user(&env, &mut pool, &caller, shares);

        let reward_key = DataKey::UserReward(vault.clone(), caller.clone());
        let amount: i128 = env.storage().persistent().get(&reward_key).unwrap_or(0);
        if amount <= 0 {
            abort_with!(&env, Error::RewardNothingToClaim);
        }
        let remaining = match checked_sub(pool.total_funded, pool.total_distributed) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        if amount > remaining {
            abort_with!(&env, Error::InsufficientBalance);
        }
        env.storage().persistent().remove(&reward_key);
        pool.total_distributed = match checked_add(pool.total_distributed, amount) {
            Ok(v) => v,
            Err(e) => abort_with!(&env, e),
        };
        Self::write_pool(&env, &pool);

        TokenClient::new(&env, &pool.reward_asset).transfer(
            &env.current_contract_address(),
            caller.clone(),
            &amount,
        );
        RewardClaimed {
            vault,
            user: caller,
            reward_asset: pool.reward_asset,
            amount,
        }
        .publish(&env);
        amount
    }

    pub fn get_pool(env: Env, vault: Address) -> Option<RewardPool> {
        let key = DataKey::Pool(vault);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key)
        } else {
            None
        }
    }

    pub fn get_claimable(env: Env, vault: Address, user: Address) -> i128 {
        let pool = match Self::get_pool(env.clone(), vault.clone()) {
            Some(p) => p,
            None => return 0,
        };
        let mut projected = pool.clone();
        Self::accrue(&env, &mut projected, env.ledger().timestamp());
        let shares = ShareTokenClient::new(&env, &projected.share_token).balance(&user);
        let stored: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::UserReward(vault.clone(), user.clone()))
            .unwrap_or(0);
        let user_rps: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::UserRps(vault, user))
            .unwrap_or(0);
        let delta = projected.reward_per_share - user_rps;
        if delta <= 0 || shares <= 0 {
            return stored;
        }
        let newly = mul_div_floor(&env, shares, delta, SCALE).unwrap_or_default();
        checked_add(stored, newly).unwrap_or(i128::MAX)
    }

    pub fn get_pool_balance(env: Env, vault: Address) -> i128 {
        match Self::get_pool(env.clone(), vault) {
            Some(pool) => {
                TokenClient::new(&env, &pool.reward_asset).balance(&env.current_contract_address())
            }
            None => 0,
        }
    }

    fn load_pool(env: &Env, vault: &Address) -> RewardPool {
        let key = DataKey::Pool(vault.clone());
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage
                .get(&key)
                .unwrap_or_else(|| abort_with!(env, Error::PoolNotFound))
        } else {
            abort_with!(env, Error::PoolNotFound)
        }
    }

    fn write_pool(env: &Env, pool: &RewardPool) {
        let key = DataKey::Pool(pool.vault.clone());
        env.storage().persistent().set(&key, pool);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn accrue(env: &Env, pool: &mut RewardPool, now: u64) {
        if now <= pool.last_update {
            return;
        }
        let accrual_end = if now < pool.period_end {
            now
        } else {
            pool.period_end
        };
        if accrual_end > pool.last_update && pool.reward_rate > 0 && pool.total_shares > 0 {
            let elapsed = (accrual_end - pool.last_update) as i128;
            let potential = match pool.reward_rate.checked_mul(elapsed) {
                Some(v) => v,
                None => abort_with!(env, Error::MathOverflow),
            };
            let available = match checked_sub(pool.total_funded, pool.total_accrued) {
                Ok(v) if v > 0 => v,
                _ => 0,
            };
            let reward = if potential < available {
                potential
            } else {
                available
            };
            if reward > 0 {
                let delta = match mul_div_floor(env, reward, SCALE, pool.total_shares) {
                    Ok(v) => v,
                    Err(e) => abort_with!(env, e),
                };
                pool.reward_per_share = match checked_add(pool.reward_per_share, delta) {
                    Ok(v) => v,
                    Err(e) => abort_with!(env, e),
                };
                pool.total_accrued = match checked_add(pool.total_accrued, reward) {
                    Ok(v) => v,
                    Err(e) => abort_with!(env, e),
                };
            }
        }
        pool.last_update = now;
    }

    fn settle_user(env: &Env, pool: &mut RewardPool, user: &Address, shares: i128) {
        let reward_key = DataKey::UserReward(pool.vault.clone(), user.clone());
        let rps_key = DataKey::UserRps(pool.vault.clone(), user.clone());
        let stored: i128 = env.storage().persistent().get(&reward_key).unwrap_or(0);
        let user_rps: i128 = env.storage().persistent().get(&rps_key).unwrap_or(0);

        let mut pending = stored;
        if shares > 0 && pool.reward_per_share > user_rps {
            let delta = pool.reward_per_share - user_rps;
            let newly = match mul_div_floor(env, shares, delta, SCALE) {
                Ok(v) => v,
                Err(e) => abort_with!(env, e),
            };
            pending = match checked_add(pending, newly) {
                Ok(v) => v,
                Err(e) => abort_with!(env, e),
            };
        }
        env.storage().persistent().set(&reward_key, &pending);
        env.storage()
            .persistent()
            .extend_ttl(&reward_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .persistent()
            .set(&rps_key, &pool.reward_per_share);
        env.storage()
            .persistent()
            .extend_ttl(&rps_key, TTL_THRESHOLD, TTL_EXTEND_TO);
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
    use soroban_sdk::testutils::{Address as _, Ledger as _};
    use soroban_sdk::token::{StellarAssetClient, TokenClient};
    use soroban_sdk::String;

    use access_manager::{AccessManager, AccessManagerClient};
    use asset_registry::{AssetRegistry, AssetRegistryClient};
    use vault_share_token::{VaultShareToken, VaultShareTokenClient};

    struct Setup {
        env: Env,
        client: YieldDistributorClient<'static>,
        admin: Address,
        yield_manager: Address,
        vault: Address,
        share_token: Address,
        share_client: VaultShareTokenClient<'static>,
        reward_asset: Address,
        reward_admin: Address,
        alice: Address,
        bob: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().with_mut(|l| l.timestamp = 1_000_000);
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let yield_manager = Address::generate(&env);
        let asset_manager = Address::generate(&env);
        access.grant_role(&admin, &Role::YieldManager, &yield_manager);
        access.grant_role(&admin, &Role::AssetManager, &asset_manager);

        let reward_admin = Address::generate(&env);
        let reward_asset = env
            .register_stellar_asset_contract_v2(reward_admin.clone())
            .address();
        StellarAssetClient::new(&env, &reward_asset).mint(&yield_manager, &1_000_000);
        let decimals = TokenClient::new(&env, &reward_asset).decimals();
        let asset_reg_id = env.register(AssetRegistry, (access_id.clone(),));
        let asset_reg = AssetRegistryClient::new(&env, &asset_reg_id);
        let symbol = String::from_str(&env, "RWD");
        asset_reg.register_asset(&asset_manager, &reward_asset, &symbol, &decimals);

        let vault = Address::generate(&env);
        let name = String::from_str(&env, "Rehoboth Vault");
        let share_sym = String::from_str(&env, "rwV");
        let share_token = env.register(VaultShareToken, (vault.clone(), name, share_sym, decimals));
        let share_client = VaultShareTokenClient::new(&env, &share_token);

        let id = env.register(YieldDistributor, (access_id.clone(), asset_reg_id.clone()));
        let client = YieldDistributorClient::new(&env, &id);
        let alice = Address::generate(&env);
        let bob = Address::generate(&env);
        Setup {
            env,
            client,
            admin,
            yield_manager,
            vault,
            share_token,
            share_client,
            reward_asset,
            reward_admin,
            alice,
            bob,
        }
    }

    fn config(s: &Setup) -> RewardPool {
        s.client.configure_pool(
            &s.yield_manager,
            &s.vault,
            &s.share_token,
            &s.reward_asset,
            &1i128,
            &(s.env.ledger().timestamp() + 1_000),
        )
    }

    #[test]
    fn pool_configuration_and_access_control() {
        let s = setup();
        let stranger = Address::generate(&s.env);
        let res = s.client.try_configure_pool(
            &stranger,
            &s.vault,
            &s.share_token,
            &s.reward_asset,
            &1,
            &(s.env.ledger().timestamp() + 100),
        );
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

        let pool = config(&s);
        assert_eq!(pool.vault, s.vault);
        assert_eq!(pool.total_shares, 0);
        assert_eq!(s.client.get_pool(&s.vault), Some(pool));

        let res = s.client.try_configure_pool(
            &s.yield_manager,
            &s.vault,
            &s.share_token,
            &s.reward_asset,
            &1,
            &(s.env.ledger().timestamp() + 100),
        );
        assert_eq!(res, Err(Ok(Error::PoolAlreadyExists.into())));
    }

    #[test]
    fn rewards_accrue_and_claim() {
        let s = setup();
        // Alice holds 600 shares, Bob holds 400 shares.
        s.share_client.mint(&s.alice, &600);
        s.share_client.mint(&s.bob, &400);
        config(&s);
        assert!(!s.client.get_pool(&s.vault.clone()).is_none());

        // Fund 1_000 reward tokens.
        s.client.fund_pool(&s.yield_manager, &s.vault, &1_000);
        let pool = s.client.get_pool(&s.vault).unwrap();
        assert_eq!(pool.total_funded, 1_000);
        assert_eq!(pool.total_shares, 1_000);

        // Advance 500 seconds at 1 token/second => 500 reward tokens distributed.
        s.env.ledger().with_mut(|l| l.timestamp += 500);
        let alice_claimable = s.client.get_claimable(&s.vault, &s.alice);
        assert_eq!(alice_claimable, 300); // 60% of 500
        let bob_claimable = s.client.get_claimable(&s.vault, &s.bob);
        assert_eq!(bob_claimable, 200); // 40% of 500

        let claimed = s.client.claim(&s.alice, &s.vault);
        assert_eq!(claimed, 300);
        assert_eq!(
            TokenClient::new(&s.env, &s.reward_asset).balance(&s.alice),
            300
        );
        assert_eq!(s.client.get_claimable(&s.vault, &s.alice), 0);

        // Claiming again with nothing accrued fails.
        let res = s.client.try_claim(&s.alice, &s.vault);
        assert_eq!(res, Err(Ok(Error::RewardNothingToClaim.into())));

        let claimed_bob = s.client.claim(&s.bob, &s.vault);
        assert_eq!(claimed_bob, 200);
        let pool_after = s.client.get_pool(&s.vault).unwrap();
        assert_eq!(pool_after.total_distributed, 500);
        assert_eq!(pool_after.total_accrued, 500);
        assert!(pool_after.total_distributed <= pool_after.total_accrued);
        assert!(pool_after.total_accrued <= pool_after.total_funded);
    }

    #[test]
    fn share_changes_settle_rewards() {
        let s = setup();
        s.share_client.mint(&s.alice, &1_000);
        config(&s);
        s.client.fund_pool(&s.yield_manager, &s.vault, &1_000);

        // 100 seconds => 100 tokens, all to Alice.
        s.env.ledger().with_mut(|l| l.timestamp += 100);
        // Alice receives 1_000 more shares: notify old=1_000, new=2_000.
        s.share_client.mint(&s.alice, &1_000);
        s.client
            .notify_share_change(&s.vault, &s.alice, &1_000, &2_000);

        let pool = s.client.get_pool(&s.vault).unwrap();
        assert_eq!(pool.total_shares, 2_000);
        assert_eq!(s.client.get_claimable(&s.vault, &s.alice), 100);

        // Another 100 seconds at 2_000 shares; Alice still owns everything.
        s.env.ledger().with_mut(|l| l.timestamp += 100);
        assert_eq!(s.client.get_claimable(&s.vault, &s.alice), 200);

        // Only the vault may notify.
        s.env.ledger().with_mut(|l| l.timestamp += 1);
        s.env.mock_auths(&[]);
        let res = s
            .client
            .try_notify_share_change(&s.alice, &s.alice, &2_000, &0);
        assert!(res.is_err());
    }

    #[test]
    fn rate_changes_and_insufficient_funding() {
        let s = setup();
        s.share_client.mint(&s.alice, &100);
        config(&s);
        // Fund only 10 tokens, rate 1/s: after 1000s only 10 can accrue.
        s.client.fund_pool(&s.yield_manager, &s.vault, &10);
        s.env.ledger().with_mut(|l| l.timestamp += 1_000);
        assert_eq!(s.client.get_claimable(&s.vault, &s.alice), 10);
        assert_eq!(s.client.claim(&s.alice, &s.vault), 10);

        // Rate update requires YieldManager and a future period end.
        s.env.ledger().with_mut(|l| l.timestamp += 10);
        let res = s.client.try_set_reward_rate(
            &s.alice,
            &s.vault,
            &2,
            &(s.env.ledger().timestamp() + 100),
        );
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        let updated = s.client.set_reward_rate(
            &s.yield_manager,
            &s.vault,
            &2,
            &(s.env.ledger().timestamp() + 100),
        );
        assert_eq!(updated.reward_rate, 2);
        let _ = &s.reward_admin;
    }

    #[test]
    fn reward_asset_must_be_supported() {
        let s = setup();
        let unsupported = Address::generate(&s.env);
        let res = s.client.try_configure_pool(
            &s.yield_manager,
            &s.vault,
            &s.share_token,
            &unsupported,
            &1,
            &(s.env.ledger().timestamp() + 100),
        );
        assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));
        let _ = &s.admin;
    }
}
