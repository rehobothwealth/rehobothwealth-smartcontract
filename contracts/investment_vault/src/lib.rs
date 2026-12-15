#![no_std]

use soroban_sdk::auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation};
use soroban_sdk::token::TokenClient;
use soroban_sdk::{
    contract, contractevent, contractimpl, contracttype, vec, Address, Env, IntoVal, Symbol, Vec,
};

use rehoboth_contract_errors::{abort_with, or_panic, Error};
use rehoboth_interfaces::{
    has_role, AssetRegistryClient, EmergencyManagerClient, FeeManagerClient, RiskManagerClient,
    ShareTokenClient, StrategyExecutorClient, StrategyRegistryClient, YieldDistributorClient,
};
use rehoboth_shared_types::{
    checked_add, checked_sub, mul_div_floor, HarvestResult, Role, VaultInfo, WithdrawalResult,
    MAX_STRATEGY_POSITIONS, SCALE, TTL_EXTEND_TO, TTL_THRESHOLD,
};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    Factory,
    AccessManager,
    AssetRegistry,
    RiskManager,
    FeeManager,
    EmergencyManager,
    StrategyExecutor,
    StrategyRegistry,
    YieldDistributor,
    ShareToken,
    Asset,
    Active,
    Locked,
    IdleAssets,
    TotalDeployed,
    HighWaterMark,
    LastFeeAccrual,
    StrategyIds,
    StrategyPosition(u32),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deposit {
    #[topic]
    pub user: Address,
    #[topic]
    pub asset: Address,
    pub amount: i128,
    pub shares: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Withdrawal {
    #[topic]
    pub user: Address,
    #[topic]
    pub asset: Address,
    pub shares: i128,
    pub assets_out: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SharesMinted {
    #[topic]
    pub user: Address,
    pub shares: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SharesBurned {
    #[topic]
    pub user: Address,
    pub shares: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct YieldRecorded {
    #[topic]
    pub strategy_id: u32,
    pub asset: Address,
    pub profit: i128,
    pub value_after: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeCollected {
    /// 1 = management fee, 2 = performance fee.
    #[topic]
    pub fee_kind: u32,
    #[topic]
    pub recipient: Address,
    pub asset: Address,
    pub fee_assets: i128,
    pub shares: i128,
    pub timestamp: u64,
}

#[contract]
pub struct InvestmentVault;

#[contractimpl]
impl InvestmentVault {
    #[allow(clippy::too_many_arguments)]
    pub fn __constructor(
        env: Env,
        factory: Address,
        access_manager: Address,
        asset_registry: Address,
        risk_manager: Address,
        fee_manager: Address,
        emergency_manager: Address,
        strategy_executor: Address,
        strategy_registry: Address,
        yield_distributor: Address,
        share_token: Address,
        asset: Address,
    ) {
        let current = env.current_contract_address();
        if factory == current
            || strategy_executor == current
            || strategy_registry == current
            || yield_distributor == current
            || share_token == current
            || asset == current
            || share_token == asset
        {
            abort_with!(&env, Error::InvalidArgument);
        }
        let instance = env.storage().instance();
        instance.set(&DataKey::Factory, &factory);
        instance.set(&DataKey::AccessManager, &access_manager);
        instance.set(&DataKey::AssetRegistry, &asset_registry);
        instance.set(&DataKey::RiskManager, &risk_manager);
        instance.set(&DataKey::FeeManager, &fee_manager);
        instance.set(&DataKey::EmergencyManager, &emergency_manager);
        instance.set(&DataKey::StrategyExecutor, &strategy_executor);
        instance.set(&DataKey::StrategyRegistry, &strategy_registry);
        instance.set(&DataKey::YieldDistributor, &yield_distributor);
        instance.set(&DataKey::ShareToken, &share_token);
        instance.set(&DataKey::Asset, &asset);
        instance.set(&DataKey::Active, &true);
        instance.set(&DataKey::Locked, &false);
        instance.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);

        let persistent = env.storage().persistent();
        let idle_key = DataKey::IdleAssets;
        persistent.set(&idle_key, &0i128);
        persistent.extend_ttl(&idle_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let deployed_key = DataKey::TotalDeployed;
        persistent.set(&deployed_key, &0i128);
        persistent.extend_ttl(&deployed_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let hwm_key = DataKey::HighWaterMark;
        persistent.set(&hwm_key, &0i128);
        persistent.extend_ttl(&hwm_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let fee_key = DataKey::LastFeeAccrual;
        persistent.set(&fee_key, &env.ledger().timestamp());
        persistent.extend_ttl(&fee_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let ids_key = DataKey::StrategyIds;
        persistent.set(&ids_key, &Vec::<u32>::new(&env));
        persistent.extend_ttl(&ids_key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    // ---------------------------------------------------------------------
    // User flows
    // ---------------------------------------------------------------------

    pub fn deposit(env: Env, user: Address, amount: i128, min_shares: i128) -> i128 {
        user.require_auth();
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if min_shares < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if !Self::is_active_internal(&env) {
            abort_with!(&env, Error::VaultInactive);
        }
        let emergency = Self::emergency_manager(&env);
        if EmergencyManagerClient::new(&env, &emergency)
            .is_deposit_paused(&env.current_contract_address())
        {
            abort_with!(&env, Error::VaultPaused);
        }
        Self::require_asset_enabled(&env);

        Self::lock(&env);
        let mut total_assets = Self::total_assets_internal(&env);
        Self::accrue_management_fee(&env, total_assets);

        let share_token_addr = Self::share_token(&env);
        let share_token = ShareTokenClient::new(&env, &share_token_addr);
        let total_shares = share_token.total_supply();
        if total_shares > 0 && total_assets == 0 {
            abort_with!(&env, Error::InvalidSharePrice);
        }

        let shares = if total_shares == 0 {
            amount
        } else {
            or_panic!(
                &env,
                mul_div_floor(&env, amount, total_shares, total_assets)
            )
        };
        if shares <= 0 {
            abort_with!(&env, Error::InvalidSharePrice);
        }
        if shares < min_shares {
            abort_with!(&env, Error::SlippageExceeded);
        }

        let user_shares = share_token.balance(&user);
        let user_value = if total_shares > 0 {
            or_panic!(
                &env,
                mul_div_floor(&env, user_shares, total_assets, total_shares)
            )
        } else {
            0
        };
        let risk_manager = Self::risk_manager(&env);
        RiskManagerClient::new(&env, &risk_manager).validate_deposit(
            &env.current_contract_address(),
            &user,
            &Self::asset(&env),
            &amount,
            &user_value,
            &total_assets,
        );

        let vault = env.current_contract_address();
        let distributor = Self::yield_distributor(&env);
        let new_user_shares = or_panic!(&env, checked_add(user_shares, shares));
        YieldDistributorClient::new(&env, &distributor).notify_share_change(
            &vault,
            &user,
            &user_shares,
            &new_user_shares,
        );
        share_token.mint(&user, &shares);
        let asset = Self::asset(&env);
        TokenClient::new(&env, &asset).transfer(&user, vault.clone(), &amount);

        let idle = Self::idle_assets_internal(&env);
        let new_idle = or_panic!(&env, checked_add(idle, amount));
        Self::write_persistent_i128(&env, &DataKey::IdleAssets, new_idle);
        total_assets = or_panic!(&env, checked_add(total_assets, amount));

        // Initialize the high-water mark on the first deposit.
        let mut hwm = Self::high_water_mark_internal(&env);
        if hwm == 0 {
            let new_total_shares = or_panic!(&env, checked_add(total_shares, shares));
            if new_total_shares > 0 {
                hwm = or_panic!(
                    &env,
                    mul_div_floor(&env, total_assets, SCALE, new_total_shares)
                );
                Self::write_persistent_i128(&env, &DataKey::HighWaterMark, hwm);
            }
        }

        let now = env.ledger().timestamp();
        Deposit {
            user: user.clone(),
            asset,
            amount,
            shares,
            timestamp: now,
        }
        .publish(&env);
        SharesMinted {
            user,
            shares,
            timestamp: now,
        }
        .publish(&env);
        Self::unlock(&env);
        shares
    }

    pub fn withdraw(
        env: Env,
        user: Address,
        shares: i128,
        min_assets_out: i128,
    ) -> WithdrawalResult {
        user.require_auth();
        if shares <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if min_assets_out < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        // Withdrawals are never blocked by vault deactivation or emergency
        // pauses; users always retain control of their pro-rata assets.
        Self::lock(&env);

        let mut total_assets = Self::total_assets_internal(&env);
        Self::accrue_management_fee(&env, total_assets);

        let vault = env.current_contract_address();
        let share_token_addr = Self::share_token(&env);
        let share_token = ShareTokenClient::new(&env, &share_token_addr);
        let total_shares = share_token.total_supply();
        if total_shares <= 0 {
            abort_with!(&env, Error::InvalidState);
        }
        let user_shares = share_token.balance(&user);
        if shares > user_shares {
            abort_with!(&env, Error::InsufficientShares);
        }

        let mut assets_out = or_panic!(
            &env,
            mul_div_floor(&env, shares, total_assets, total_shares)
        );
        if assets_out <= 0 {
            abort_with!(&env, Error::InvalidState);
        }
        if assets_out < min_assets_out {
            abort_with!(&env, Error::SlippageExceeded);
        }

        let asset = Self::asset(&env);
        let executor = Self::strategy_executor(&env);
        let mut idle = Self::idle_assets_internal(&env);
        let mut deployed = Self::total_deployed_internal(&env);

        // Recall from strategies in up to two passes until idle covers the
        // redemption. Accounting is recomputed after any recall.
        let mut pass = 0;
        while idle < assets_out && pass < 2 {
            let mut shortfall = or_panic!(&env, checked_sub(assets_out, idle));
            let ids = Self::strategy_ids_internal(&env);
            let count = ids.len();
            for i in 0..count {
                if shortfall <= 0 {
                    break;
                }
                let sid = ids.get(i).unwrap();
                let pos = Self::strategy_position_internal(&env, sid);
                if pos <= 0 {
                    continue;
                }
                let request = if shortfall < pos { shortfall } else { pos };
                let res = StrategyExecutorClient::new(&env, &executor)
                    .recall(&vault, &sid, &asset, &request);
                if res.actual_received < 0 || res.value_after < 0 {
                    abort_with!(&env, Error::InvalidState);
                }
                deployed = Self::replace_position(&env, deployed, pos, res.value_after, sid);
                idle = or_panic!(&env, checked_add(idle, res.actual_received));
                shortfall = if assets_out > idle {
                    or_panic!(&env, checked_sub(assets_out, idle))
                } else {
                    0
                };
            }
            total_assets = or_panic!(&env, checked_add(idle, deployed));
            assets_out = or_panic!(
                &env,
                mul_div_floor(&env, shares, total_assets, total_shares)
            );
            if assets_out <= 0 {
                abort_with!(&env, Error::InvalidState);
            }
            pass += 1;
        }

        total_assets = or_panic!(&env, checked_add(idle, deployed));
        if idle < assets_out {
            abort_with!(&env, Error::InsufficientLiquidity);
        }
        if assets_out < min_assets_out {
            abort_with!(&env, Error::SlippageExceeded);
        }

        let user_value = or_panic!(
            &env,
            mul_div_floor(&env, user_shares, total_assets, total_shares)
        );
        let risk_manager = Self::risk_manager(&env);
        RiskManagerClient::new(&env, &risk_manager).validate_withdrawal(
            &vault,
            &user,
            &asset,
            &assets_out,
            &user_value,
            &total_assets,
        );

        // Effects before interactions.
        let new_user_shares = or_panic!(&env, checked_sub(user_shares, shares));
        let distributor = Self::yield_distributor(&env);
        YieldDistributorClient::new(&env, &distributor).notify_share_change(
            &vault,
            &user,
            &user_shares,
            &new_user_shares,
        );
        share_token.burn_from_vault(&user, &shares);
        let new_idle = or_panic!(&env, checked_sub(idle, assets_out));
        Self::write_persistent_i128(&env, &DataKey::IdleAssets, new_idle);
        Self::write_persistent_i128(&env, &DataKey::TotalDeployed, deployed);

        TokenClient::new(&env, &asset).transfer(&vault, user.clone(), &assets_out);

        let now = env.ledger().timestamp();
        Withdrawal {
            user: user.clone(),
            asset,
            shares,
            assets_out,
            timestamp: now,
        }
        .publish(&env);
        SharesBurned {
            user,
            shares,
            timestamp: now,
        }
        .publish(&env);
        Self::unlock(&env);
        WithdrawalResult {
            shares_burned: shares,
            assets_out,
        }
    }

    // ---------------------------------------------------------------------
    // Strategy management
    // ---------------------------------------------------------------------

    pub fn allocate_to_strategy(env: Env, caller: Address, strategy_id: u32, amount: i128) -> i128 {
        Self::require_strategy_operator(&env, &caller);
        if !Self::is_active_internal(&env) {
            abort_with!(&env, Error::VaultInactive);
        }
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        Self::lock(&env);

        let idle = Self::idle_assets_internal(&env);
        if amount > idle {
            abort_with!(&env, Error::InsufficientLiquidity);
        }
        let ids = Self::strategy_ids_internal(&env);
        let existing = ids.contains(strategy_id);
        if !existing && ids.len() >= MAX_STRATEGY_POSITIONS {
            abort_with!(&env, Error::MaxPositionsExceeded);
        }
        let old_position = Self::strategy_position_internal(&env, strategy_id);
        let deployed = Self::total_deployed_internal(&env);
        let vault = env.current_contract_address();
        let asset = Self::asset(&env);
        let total_assets = or_panic!(&env, checked_add(idle, deployed));

        let registry = Self::strategy_registry(&env);
        let strategy = StrategyRegistryClient::new(&env, &registry)
            .get_strategy(&strategy_id)
            .unwrap_or_else(|| abort_with!(&env, Error::StrategyNotFound));
        // The executor forwards `amount` from this vault to the strategy adapter,
        // so the vault must authorize the token transfer sub-invocation.
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: asset.clone(),
                    fn_name: Symbol::new(&env, "transfer"),
                    args: vec![
                        &env,
                        vault.clone().into_val(&env),
                        strategy.adapter.into_val(&env),
                        amount.into_val(&env),
                    ],
                },
                sub_invocations: vec![&env],
            }),
        ]);

        let value_after = StrategyExecutorClient::new(&env, &Self::strategy_executor(&env))
            .allocate(
                &vault,
                &strategy_id,
                &asset,
                &amount,
                &old_position,
                &deployed,
                &total_assets,
            );
        if value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }

        let new_idle = or_panic!(&env, checked_sub(idle, amount));
        let new_deployed =
            Self::replace_position(&env, deployed, old_position, value_after, strategy_id);
        Self::write_persistent_i128(&env, &DataKey::IdleAssets, new_idle);
        Self::write_persistent_i128(&env, &DataKey::TotalDeployed, new_deployed);
        if !existing {
            let mut updated_ids = ids;
            updated_ids.push_back(strategy_id);
            Self::write_strategy_ids(&env, &updated_ids);
        }
        Self::unlock(&env);
        value_after
    }

    pub fn recall_from_strategy(
        env: Env,
        caller: Address,
        strategy_id: u32,
        amount: i128,
        min_received: i128,
    ) -> i128 {
        Self::require_strategy_operator(&env, &caller);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if min_received < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        Self::lock(&env);
        if !Self::strategy_ids_internal(&env).contains(strategy_id) {
            abort_with!(&env, Error::StrategyNotFound);
        }
        let old_position = Self::strategy_position_internal(&env, strategy_id);
        if amount > old_position {
            abort_with!(&env, Error::InvalidArgument);
        }
        let deployed = Self::total_deployed_internal(&env);
        let vault = env.current_contract_address();
        let asset = Self::asset(&env);
        let res = StrategyExecutorClient::new(&env, &Self::strategy_executor(&env)).recall(
            &vault,
            &strategy_id,
            &asset,
            &amount,
        );
        if res.actual_received < 0 || res.value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }
        let risk_manager = Self::risk_manager(&env);
        RiskManagerClient::new(&env, &risk_manager)
            .validate_slippage(&res.actual_received, &min_received);

        let new_deployed =
            Self::replace_position(&env, deployed, old_position, res.value_after, strategy_id);
        let idle = Self::idle_assets_internal(&env);
        let new_idle = or_panic!(&env, checked_add(idle, res.actual_received));
        Self::write_persistent_i128(&env, &DataKey::IdleAssets, new_idle);
        Self::write_persistent_i128(&env, &DataKey::TotalDeployed, new_deployed);
        Self::unlock(&env);
        res.actual_received
    }

    pub fn harvest_strategy(env: Env, caller: Address, strategy_id: u32) -> i128 {
        Self::require_strategy_operator(&env, &caller);
        if !Self::is_active_internal(&env) {
            abort_with!(&env, Error::VaultInactive);
        }
        Self::lock(&env);
        if !Self::strategy_ids_internal(&env).contains(strategy_id) {
            abort_with!(&env, Error::StrategyNotFound);
        }

        let mut total_assets = Self::total_assets_internal(&env);
        Self::accrue_management_fee(&env, total_assets);

        let old_position = Self::strategy_position_internal(&env, strategy_id);
        let mut deployed = Self::total_deployed_internal(&env);
        let vault = env.current_contract_address();
        let asset = Self::asset(&env);
        let res: HarvestResult = StrategyExecutorClient::new(&env, &Self::strategy_executor(&env))
            .harvest(&vault, &strategy_id, &asset);
        if res.profit < 0 || res.value_after < 0 {
            abort_with!(&env, Error::InvalidState);
        }
        deployed =
            Self::replace_position(&env, deployed, old_position, res.value_after, strategy_id);
        let idle = Self::idle_assets_internal(&env);
        let new_idle = or_panic!(&env, checked_add(idle, res.profit));
        total_assets = or_panic!(&env, checked_add(new_idle, deployed));
        Self::write_persistent_i128(&env, &DataKey::IdleAssets, new_idle);
        Self::write_persistent_i128(&env, &DataKey::TotalDeployed, deployed);

        if res.profit > 0 {
            Self::apply_performance_fee(&env, total_assets, res.profit, &asset);
        }

        let now = env.ledger().timestamp();
        YieldRecorded {
            strategy_id,
            asset,
            profit: res.profit,
            value_after: res.value_after,
            timestamp: now,
        }
        .publish(&env);
        Self::unlock(&env);
        res.profit
    }

    // ---------------------------------------------------------------------
    // Lifecycle and views
    // ---------------------------------------------------------------------

    /// Only the factory may change the active flag.
    pub fn set_active(env: Env, active: bool) {
        let factory = Self::factory(&env);
        factory.require_auth();
        env.storage().instance().set(&DataKey::Active, &active);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn is_active(env: Env) -> bool {
        Self::is_active_internal(&env)
    }

    pub fn get_vault_info(env: Env) -> VaultInfo {
        let total_assets = Self::total_assets_internal(&env);
        let share_token = Self::share_token(&env);
        let total_shares = ShareTokenClient::new(&env, &share_token).total_supply();
        let share_price = if total_shares > 0 {
            or_panic!(&env, mul_div_floor(&env, total_assets, SCALE, total_shares))
        } else {
            0
        };
        VaultInfo {
            vault: env.current_contract_address(),
            factory: Self::factory(&env),
            asset: Self::asset(&env),
            share_token,
            total_assets,
            idle_assets: Self::idle_assets_internal(&env),
            total_deployed: Self::total_deployed_internal(&env),
            total_shares,
            share_price,
            high_water_mark: Self::high_water_mark_internal(&env),
            last_fee_accrual: Self::last_fee_accrual_internal(&env),
            active: Self::is_active_internal(&env),
            strategy_count: Self::strategy_ids_internal(&env).len(),
        }
    }

    pub fn get_asset(env: Env) -> Address {
        Self::asset(&env)
    }

    pub fn get_share_token(env: Env) -> Address {
        Self::share_token(&env)
    }

    pub fn get_total_assets(env: Env) -> i128 {
        Self::total_assets_internal(&env)
    }

    pub fn get_total_shares(env: Env) -> i128 {
        ShareTokenClient::new(&env, &Self::share_token(&env)).total_supply()
    }

    pub fn get_share_price(env: Env) -> i128 {
        let total_assets = Self::total_assets_internal(&env);
        let total_shares = ShareTokenClient::new(&env, &Self::share_token(&env)).total_supply();
        if total_shares <= 0 {
            return 0;
        }
        or_panic!(&env, mul_div_floor(&env, total_assets, SCALE, total_shares))
    }

    pub fn get_user_shares(env: Env, user: Address) -> i128 {
        ShareTokenClient::new(&env, &Self::share_token(&env)).balance(&user)
    }

    pub fn get_user_position(env: Env, user: Address) -> i128 {
        let total_assets = Self::total_assets_internal(&env);
        let share_token = Self::share_token(&env);
        let total_shares = ShareTokenClient::new(&env, &share_token).total_supply();
        if total_shares <= 0 {
            return 0;
        }
        let user_shares = ShareTokenClient::new(&env, &share_token).balance(&user);
        or_panic!(
            &env,
            mul_div_floor(&env, user_shares, total_assets, total_shares)
        )
    }

    pub fn get_strategy_position(env: Env, strategy_id: u32) -> i128 {
        Self::strategy_position_internal(&env, strategy_id)
    }

    pub fn get_strategy_ids(env: Env) -> Vec<u32> {
        Self::strategy_ids_internal(&env)
    }

    pub fn get_strategy_count(env: Env) -> u32 {
        Self::strategy_ids_internal(&env).len()
    }

    // ---------------------------------------------------------------------
    // Internal accounting
    // ---------------------------------------------------------------------

    fn replace_position(
        env: &Env,
        deployed: i128,
        old_position: i128,
        new_position: i128,
        strategy_id: u32,
    ) -> i128 {
        if old_position > deployed {
            abort_with!(env, Error::InvalidState);
        }
        let base = or_panic!(env, checked_sub(deployed, old_position));
        let updated = or_panic!(env, checked_add(base, new_position));
        Self::write_strategy_position(env, strategy_id, new_position);
        updated
    }

    fn accrue_management_fee(env: &Env, total_assets: i128) {
        let now = env.ledger().timestamp();
        let last = Self::last_fee_accrual_internal(env);
        let fee_manager = Self::fee_manager(env);
        let share_token_addr = Self::share_token(env);
        let share_token = ShareTokenClient::new(env, &share_token_addr);
        let total_shares = share_token.total_supply();

        // Resolve fee config and quote unconditionally, and always persist the
        // accrual clock below, so the storage footprint does not change if the
        // ledger timestamp advances between simulation and execution.
        let fee_client = FeeManagerClient::new(env, &fee_manager);
        let config = fee_client.get_fee_config();
        let elapsed = now.saturating_sub(last);
        let quoted = fee_client.quote_management_fee(&total_assets, &elapsed);

        let fee_assets = if total_assets > 0 && total_shares > 0 && quoted > 0 {
            // Never allocate more than half of assets as a single fee accrual.
            let half = total_assets / 2;
            if quoted < half {
                quoted
            } else {
                half
            }
        } else {
            0
        };
        if fee_assets > 0 {
            let denom = or_panic!(env, checked_sub(total_assets, fee_assets));
            if denom > 0 {
                let fee_shares =
                    or_panic!(env, mul_div_floor(env, total_shares, fee_assets, denom));
                if fee_shares > 0 {
                    let recipient = config.fee_recipient;
                    let vault = env.current_contract_address();
                    let old_balance = share_token.balance(&recipient);
                    let new_balance = or_panic!(env, checked_add(old_balance, fee_shares));
                    let distributor = Self::yield_distributor(env);
                    YieldDistributorClient::new(env, &distributor).notify_share_change(
                        &vault,
                        &recipient,
                        &old_balance,
                        &new_balance,
                    );
                    share_token.mint(&recipient, &fee_shares);
                    FeeCollected {
                        fee_kind: 1,
                        recipient,
                        asset: Self::asset(env),
                        fee_assets,
                        shares: fee_shares,
                        timestamp: now,
                    }
                    .publish(env);
                }
            }
        }
        Self::write_last_fee_accrual(env, if now > last { now } else { last });
    }

    fn apply_performance_fee(env: &Env, total_assets: i128, profit: i128, asset: &Address) {
        let fee_manager = Self::fee_manager(env);
        let config = FeeManagerClient::new(env, &fee_manager).get_fee_config();
        if config.performance_fee_bps == 0 || profit <= 0 {
            return;
        }
        let share_token_addr = Self::share_token(env);
        let share_token = ShareTokenClient::new(env, &share_token_addr);
        let total_shares = share_token.total_supply();
        if total_shares <= 0 || total_assets <= 0 {
            return;
        }
        let hwm = Self::high_water_mark_internal(env);
        let hurdle = if hwm > 0 {
            or_panic!(env, mul_div_floor(env, total_shares, hwm, SCALE))
        } else {
            0
        };
        let excess = if total_assets > hurdle {
            total_assets - hurdle
        } else {
            0
        };
        let fee_base = if profit < excess { profit } else { excess };
        if fee_base <= 0 {
            return;
        }
        let fee_assets = FeeManagerClient::new(env, &fee_manager).quote_performance_fee(&fee_base);
        if fee_assets <= 0 {
            return;
        }
        // Conservative high-water mark: set to the pre-fee share price so that
        // fee dilution does not lower the performance-fee hurdle.
        let price_before_fee =
            or_panic!(env, mul_div_floor(env, total_assets, SCALE, total_shares));
        if price_before_fee > hwm {
            Self::write_persistent_i128(env, &DataKey::HighWaterMark, price_before_fee);
        }
        let half = total_assets / 2;
        let fee_assets = if fee_assets < half { fee_assets } else { half };
        if fee_assets <= 0 {
            return;
        }
        let denom = or_panic!(env, checked_sub(total_assets, fee_assets));
        if denom <= 0 {
            return;
        }
        let fee_shares = or_panic!(env, mul_div_floor(env, total_shares, fee_assets, denom));
        if fee_shares <= 0 {
            return;
        }
        let recipient = config.fee_recipient;
        let vault = env.current_contract_address();
        let old_balance = share_token.balance(&recipient);
        let new_balance = or_panic!(env, checked_add(old_balance, fee_shares));
        let distributor = Self::yield_distributor(env);
        YieldDistributorClient::new(env, &distributor).notify_share_change(
            &vault,
            &recipient,
            &old_balance,
            &new_balance,
        );
        share_token.mint(&recipient, &fee_shares);
        FeeCollected {
            fee_kind: 2,
            recipient,
            asset: asset.clone(),
            fee_assets,
            shares: fee_shares,
            timestamp: env.ledger().timestamp(),
        }
        .publish(env);
    }

    fn require_asset_enabled(env: &Env) {
        let asset = Self::asset(env);
        let registry = Self::asset_registry(env);
        let info = AssetRegistryClient::new(env, &registry)
            .get_asset(&asset)
            .unwrap_or_else(|| abort_with!(env, Error::AssetNotRegistered));
        if !info.enabled {
            abort_with!(env, Error::AssetDisabled);
        }
    }

    fn require_strategy_operator(env: &Env, caller: &Address) {
        caller.require_auth();
        let access_manager = Self::access_manager(env);
        let authorized = has_role(env, &access_manager, caller, Role::StrategyManager)
            || has_role(env, &access_manager, caller, Role::Operator);
        if !authorized {
            abort_with!(env, Error::RoleNotGranted);
        }
    }

    fn lock(env: &Env) {
        let storage = env.storage().instance();
        if storage.get(&DataKey::Locked).unwrap_or(false) {
            abort_with!(env, Error::Reentrancy);
        }
        storage.set(&DataKey::Locked, &true);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn unlock(env: &Env) {
        env.storage().instance().set(&DataKey::Locked, &false);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn total_assets_internal(env: &Env) -> i128 {
        let idle = Self::idle_assets_internal(env);
        let deployed = Self::total_deployed_internal(env);
        or_panic!(env, checked_add(idle, deployed))
    }

    fn idle_assets_internal(env: &Env) -> i128 {
        Self::read_persistent_i128(env, &DataKey::IdleAssets)
    }

    fn total_deployed_internal(env: &Env) -> i128 {
        Self::read_persistent_i128(env, &DataKey::TotalDeployed)
    }

    fn high_water_mark_internal(env: &Env) -> i128 {
        Self::read_persistent_i128(env, &DataKey::HighWaterMark)
    }

    fn last_fee_accrual_internal(env: &Env) -> u64 {
        let key = DataKey::LastFeeAccrual;
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key).unwrap_or(0)
        } else {
            0
        }
    }

    fn write_last_fee_accrual(env: &Env, value: u64) {
        let key = DataKey::LastFeeAccrual;
        env.storage().persistent().set(&key, &value);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn strategy_position_internal(env: &Env, strategy_id: u32) -> i128 {
        Self::read_persistent_i128(env, &DataKey::StrategyPosition(strategy_id))
    }

    fn write_strategy_position(env: &Env, strategy_id: u32, value: i128) {
        let key = DataKey::StrategyPosition(strategy_id);
        env.storage().persistent().set(&key, &value);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn strategy_ids_internal(env: &Env) -> Vec<u32> {
        let key = DataKey::StrategyIds;
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key).unwrap_or_else(|| Vec::new(env))
        } else {
            Vec::new(env)
        }
    }

    fn write_strategy_ids(env: &Env, ids: &Vec<u32>) {
        let key = DataKey::StrategyIds;
        env.storage().persistent().set(&key, ids);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn read_persistent_i128(env: &Env, key: &DataKey) -> i128 {
        let storage = env.storage().persistent();
        if storage.has(key) {
            storage.extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(key).unwrap_or(0)
        } else {
            0
        }
    }

    fn write_persistent_i128(env: &Env, key: &DataKey, value: i128) {
        env.storage().persistent().set(key, &value);
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn instance_address(env: &Env, key: &DataKey) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(key)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn is_active_internal(env: &Env) -> bool {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::Active)
            .unwrap_or(true)
    }

    fn factory(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::Factory)
    }
    fn access_manager(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::AccessManager)
    }
    fn asset_registry(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::AssetRegistry)
    }
    fn risk_manager(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::RiskManager)
    }
    fn fee_manager(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::FeeManager)
    }
    fn emergency_manager(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::EmergencyManager)
    }
    fn strategy_executor(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::StrategyExecutor)
    }
    fn strategy_registry(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::StrategyRegistry)
    }
    fn yield_distributor(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::YieldDistributor)
    }
    fn share_token(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::ShareToken)
    }
    fn asset(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::Asset)
    }
}
