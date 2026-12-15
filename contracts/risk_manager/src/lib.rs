#![no_std]
#![allow(clippy::too_many_arguments)]

use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, or_panic, Error};
use rehoboth_interfaces::{require_admin, require_role};
use rehoboth_shared_types::{
    bps_amount, checked_add, mul_div_floor, RiskLimits, Role, BPS_DENOMINATOR, TTL_EXTEND_TO,
    TTL_THRESHOLD,
};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    BaseLimits,
    EmergencyOverride,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskLimitUpdated {
    /// 1 = base limits, 2 = emergency override, 3 = override cleared.
    #[topic]
    pub update_kind: u32,
    #[topic]
    pub updated_by: Address,
    pub limits: RiskLimits,
}

#[contract]
pub struct RiskManager;

#[contractimpl]
impl RiskManager {
    pub fn __constructor(env: Env, access_manager: Address) {
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        let defaults = RiskLimits {
            max_single_deposit: 0,
            max_user_deposit: 0,
            max_vault_total_assets: 0,
            max_single_withdrawal: 0,
            max_single_allocation: 0,
            max_strategy_exposure_bps: 2_500,
            max_total_exposure_bps: 7_500,
            max_slippage_bps: 500,
        };
        env.storage()
            .instance()
            .set(&DataKey::BaseLimits, &defaults);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn set_limits(env: Env, caller: Address, limits: RiskLimits) -> RiskLimits {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::RiskManager);
        or_panic!(&env, limits.validate());
        env.storage().instance().set(&DataKey::BaseLimits, &limits);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        RiskLimitUpdated {
            update_kind: 1,
            updated_by: caller,
            limits: limits.clone(),
        }
        .publish(&env);
        limits
    }

    /// Emergency administrators may only tighten limits. A zero field in the
    /// override means "no override for this field".
    pub fn set_emergency_override(env: Env, caller: Address, limits: RiskLimits) -> RiskLimits {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::EmergencyAdmin);
        or_panic!(&env, limits.validate());

        let base = Self::base_limits_internal(&env);
        if !Self::override_is_tighter(&base, &limits) {
            abort_with!(&env, Error::EmergencyOverrideInvalid);
        }
        env.storage()
            .instance()
            .set(&DataKey::EmergencyOverride, &limits);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        let effective = Self::merge(&base, Some(&limits));
        RiskLimitUpdated {
            update_kind: 2,
            updated_by: caller,
            limits: effective.clone(),
        }
        .publish(&env);
        effective
    }

    pub fn clear_emergency_override(env: Env, caller: Address) -> RiskLimits {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        if !env.storage().instance().has(&DataKey::EmergencyOverride) {
            abort_with!(&env, Error::NoEmergencyActive);
        }
        env.storage().instance().remove(&DataKey::EmergencyOverride);
        let base = Self::base_limits_internal(&env);
        RiskLimitUpdated {
            update_kind: 3,
            updated_by: caller,
            limits: base.clone(),
        }
        .publish(&env);
        base
    }

    pub fn get_base_limits(env: Env) -> RiskLimits {
        Self::base_limits_internal(&env)
    }

    pub fn get_emergency_override(env: Env) -> Option<RiskLimits> {
        env.storage().instance().get(&DataKey::EmergencyOverride)
    }

    pub fn get_effective_limits(env: Env) -> RiskLimits {
        let base = Self::base_limits_internal(&env);
        let override_limits = env.storage().instance().get(&DataKey::EmergencyOverride);
        Self::merge(&base, override_limits.as_ref())
    }

    pub fn validate_deposit(
        env: Env,
        vault: Address,
        user: Address,
        asset: Address,
        amount: i128,
        user_current_value: i128,
        vault_total_assets: i128,
    ) {
        let _ = (vault, user, asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if user_current_value < 0 || vault_total_assets < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        let limits = Self::get_effective_limits(env.clone());
        if limits.max_single_deposit > 0 && amount > limits.max_single_deposit {
            abort_with!(&env, Error::DepositLimitExceeded);
        }
        let new_user_value = or_panic!(&env, checked_add(user_current_value, amount));
        if limits.max_user_deposit > 0 && new_user_value > limits.max_user_deposit {
            abort_with!(&env, Error::UserLimitExceeded);
        }
        let new_vault_assets = or_panic!(&env, checked_add(vault_total_assets, amount));
        if limits.max_vault_total_assets > 0 && new_vault_assets > limits.max_vault_total_assets {
            abort_with!(&env, Error::DepositLimitExceeded);
        }
    }

    pub fn validate_withdrawal(
        env: Env,
        vault: Address,
        user: Address,
        asset: Address,
        amount: i128,
        user_current_value: i128,
        vault_total_assets: i128,
    ) {
        let _ = (vault, user, asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if user_current_value < 0 || vault_total_assets < 0 || amount > user_current_value {
            abort_with!(&env, Error::WithdrawalLimitExceeded);
        }
        if amount > vault_total_assets {
            abort_with!(&env, Error::WithdrawalLimitExceeded);
        }
        let limits = Self::get_effective_limits(env.clone());
        if limits.max_single_withdrawal > 0 && amount > limits.max_single_withdrawal {
            abort_with!(&env, Error::WithdrawalLimitExceeded);
        }
    }

    pub fn validate_strategy_allocation(
        env: Env,
        vault: Address,
        strategy_id: u32,
        asset: Address,
        amount: i128,
        vault_total_assets: i128,
        strategy_exposure_after: i128,
        total_exposure_after: i128,
    ) {
        let _ = (vault, strategy_id, asset);
        if amount <= 0 {
            abort_with!(&env, Error::ZeroAmount);
        }
        if vault_total_assets < 0 || strategy_exposure_after < 0 || total_exposure_after < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        let limits = Self::get_effective_limits(env.clone());
        if limits.max_single_allocation > 0 && amount > limits.max_single_allocation {
            abort_with!(&env, Error::StrategyLimitExceeded);
        }
        let max_strategy_exposure = or_panic!(
            &env,
            bps_amount(&env, vault_total_assets, limits.max_strategy_exposure_bps)
        );
        if strategy_exposure_after > max_strategy_exposure {
            abort_with!(&env, Error::ExposureLimitExceeded);
        }
        let max_total_exposure = or_panic!(
            &env,
            bps_amount(&env, vault_total_assets, limits.max_total_exposure_bps)
        );
        if total_exposure_after > max_total_exposure {
            abort_with!(&env, Error::ExposureLimitExceeded);
        }
    }

    pub fn validate_slippage(env: Env, actual_out: i128, min_out: i128) {
        if actual_out < 0 || min_out < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if actual_out < min_out {
            abort_with!(&env, Error::SlippageExceeded);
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

    fn base_limits_internal(env: &Env) -> RiskLimits {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::BaseLimits)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn override_is_tighter(base: &RiskLimits, ov: &RiskLimits) -> bool {
        let mut any = false;
        macro_rules! check_amount {
            ($field:ident) => {
                if ov.$field != 0 {
                    any = true;
                    if base.$field != 0 && ov.$field > base.$field {
                        return false;
                    }
                }
            };
        }
        macro_rules! check_bps {
            ($field:ident) => {
                if ov.$field != 0 {
                    any = true;
                    if ov.$field > base.$field {
                        return false;
                    }
                }
            };
        }
        check_amount!(max_single_deposit);
        check_amount!(max_user_deposit);
        check_amount!(max_vault_total_assets);
        check_amount!(max_single_withdrawal);
        check_amount!(max_single_allocation);
        check_bps!(max_strategy_exposure_bps);
        check_bps!(max_total_exposure_bps);
        check_bps!(max_slippage_bps);
        any
    }

    fn merge(base: &RiskLimits, ov: Option<&RiskLimits>) -> RiskLimits {
        match ov {
            None => base.clone(),
            Some(o) => RiskLimits {
                max_single_deposit: Self::merge_amount(
                    base.max_single_deposit,
                    o.max_single_deposit,
                ),
                max_user_deposit: Self::merge_amount(base.max_user_deposit, o.max_user_deposit),
                max_vault_total_assets: Self::merge_amount(
                    base.max_vault_total_assets,
                    o.max_vault_total_assets,
                ),
                max_single_withdrawal: Self::merge_amount(
                    base.max_single_withdrawal,
                    o.max_single_withdrawal,
                ),
                max_single_allocation: Self::merge_amount(
                    base.max_single_allocation,
                    o.max_single_allocation,
                ),
                max_strategy_exposure_bps: Self::merge_bps(
                    base.max_strategy_exposure_bps,
                    o.max_strategy_exposure_bps,
                ),
                max_total_exposure_bps: Self::merge_bps(
                    base.max_total_exposure_bps,
                    o.max_total_exposure_bps,
                ),
                max_slippage_bps: Self::merge_bps(base.max_slippage_bps, o.max_slippage_bps),
            },
        }
    }

    fn merge_amount(base: i128, ov: i128) -> i128 {
        if ov == 0 || (base != 0 && base < ov) {
            base
        } else {
            ov
        }
    }

    fn merge_bps(base: u32, ov: u32) -> u32 {
        if ov == 0 || ov >= base {
            base
        } else {
            ov
        }
    }
}

// Keep the compiler aware that the basis-point helper is used by tests and
// future integrations even when only internal helpers reference it.
#[allow(dead_code)]
fn _assert_bps_math(env: &Env) -> Result<i128, Error> {
    mul_div_floor(env, 1, BPS_DENOMINATOR as i128, BPS_DENOMINATOR as i128)
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;

    use access_manager::{AccessManager, AccessManagerClient};

    struct Setup {
        env: Env,
        client: RiskManagerClient<'static>,
        admin: Address,
        risk_admin: Address,
        emergency_admin: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let risk_admin = Address::generate(&env);
        let emergency_admin = Address::generate(&env);
        access.grant_role(&admin, &Role::RiskManager, &risk_admin);
        access.grant_role(&admin, &Role::EmergencyAdmin, &emergency_admin);
        let id = env.register(RiskManager, (access_id.clone(),));
        let client = RiskManagerClient::new(&env, &id);
        Setup {
            env,
            client,
            admin,
            risk_admin,
            emergency_admin,
        }
    }

    fn limits() -> RiskLimits {
        RiskLimits {
            max_single_deposit: 10_000,
            max_user_deposit: 15_000,
            max_vault_total_assets: 50_000,
            max_single_withdrawal: 5_000,
            max_single_allocation: 4_000,
            max_strategy_exposure_bps: 3_000,
            max_total_exposure_bps: 8_000,
            max_slippage_bps: 300,
        }
    }

    #[test]
    fn defaults_are_conservative() {
        let s = setup();
        let l = s.client.get_effective_limits();
        assert_eq!(l.max_strategy_exposure_bps, 2_500);
        assert_eq!(l.max_total_exposure_bps, 7_500);
        assert_eq!(l.max_slippage_bps, 500);
        assert_eq!(l.max_single_deposit, 0);
    }

    #[test]
    fn set_limits_requires_role() {
        let s = setup();
        let stranger = Address::generate(&s.env);
        let res = s.client.try_set_limits(&stranger, &limits());
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        let stored = s.client.set_limits(&s.risk_admin, &limits());
        assert_eq!(stored, limits());
        assert_eq!(s.client.get_base_limits(), limits());
    }

    #[test]
    fn invalid_limits_rejected() {
        let s = setup();
        let mut bad = limits();
        bad.max_strategy_exposure_bps = 10_001;
        let res = s.client.try_set_limits(&s.risk_admin, &bad);
        assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));
        let mut bad = limits();
        bad.max_single_deposit = -1;
        let res = s.client.try_set_limits(&s.risk_admin, &bad);
        assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));
    }

    #[test]
    fn deposit_limits_enforced() {
        let s = setup();
        s.client.set_limits(&s.risk_admin, &limits());
        let vault = Address::generate(&s.env);
        let user = Address::generate(&s.env);
        let asset = Address::generate(&s.env);

        // Single deposit above 10_000.
        let res = s
            .client
            .try_validate_deposit(&vault, &user, &asset, &10_001, &0, &0);
        assert_eq!(res, Err(Ok(Error::DepositLimitExceeded.into())));

        // User aggregate above 15_000.
        let res = s
            .client
            .try_validate_deposit(&vault, &user, &asset, &6_000, &10_000, &0);
        assert_eq!(res, Err(Ok(Error::UserLimitExceeded.into())));

        // Vault aggregate above 50_000.
        let res = s
            .client
            .try_validate_deposit(&vault, &user, &asset, &5_000, &0, &46_000);
        assert_eq!(res, Err(Ok(Error::DepositLimitExceeded.into())));

        // Valid deposit.
        s.client
            .validate_deposit(&vault, &user, &asset, &5_000, &0, &0);
    }

    #[test]
    fn withdrawal_limits_enforced() {
        let s = setup();
        s.client.set_limits(&s.risk_admin, &limits());
        let vault = Address::generate(&s.env);
        let user = Address::generate(&s.env);
        let asset = Address::generate(&s.env);
        let res = s
            .client
            .try_validate_withdrawal(&vault, &user, &asset, &5_001, &10_000, &10_000);
        assert_eq!(res, Err(Ok(Error::WithdrawalLimitExceeded.into())));
        let res = s
            .client
            .try_validate_withdrawal(&vault, &user, &asset, &4_000, &3_000, &10_000);
        assert_eq!(res, Err(Ok(Error::WithdrawalLimitExceeded.into())));
        s.client
            .validate_withdrawal(&vault, &user, &asset, &4_000, &10_000, &10_000);
    }

    #[test]
    fn strategy_exposure_enforced() {
        let s = setup();
        s.client.set_limits(&s.risk_admin, &limits());
        let vault = Address::generate(&s.env);
        let asset = Address::generate(&s.env);

        // 30% of 10_000 = 3_000 per strategy.
        let res = s
            .client
            .try_validate_strategy_allocation(&vault, &1, &asset, &3_001, &10_000, &3_001, &3_001);
        assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));

        // 80% total exposure cap.
        let res = s
            .client
            .try_validate_strategy_allocation(&vault, &1, &asset, &1_000, &10_000, &1_000, &8_001);
        assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));

        // Single allocation cap 4_000.
        let res = s
            .client
            .try_validate_strategy_allocation(&vault, &1, &asset, &4_001, &100_000, &4_001, &4_001);
        assert_eq!(res, Err(Ok(Error::StrategyLimitExceeded.into())));

        s.client
            .validate_strategy_allocation(&vault, &1, &asset, &3_000, &10_000, &3_000, &8_000);
    }

    #[test]
    fn slippage_enforced() {
        let s = setup();
        s.client.validate_slippage(&100, &100);
        let res = s.client.try_validate_slippage(&99, &100);
        assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    }

    #[test]
    fn emergency_override_only_tightens() {
        let s = setup();
        s.client.set_limits(&s.risk_admin, &limits());

        let mut tighter = limits();
        tighter.max_single_deposit = 1_000;
        tighter.max_strategy_exposure_bps = 1_000;
        let effective = s
            .client
            .set_emergency_override(&s.emergency_admin, &tighter);
        assert_eq!(effective.max_single_deposit, 1_000);
        assert_eq!(effective.max_strategy_exposure_bps, 1_000);
        assert_eq!(effective.max_vault_total_assets, 50_000);

        // Attempt to loosen a limit is rejected.
        let mut looser = limits();
        looser.max_single_deposit = 20_000;
        let res = s
            .client
            .try_set_emergency_override(&s.emergency_admin, &looser);
        assert_eq!(res, Err(Ok(Error::EmergencyOverrideInvalid.into())));

        // Empty override rejected.
        let empty = RiskLimits {
            max_single_deposit: 0,
            max_user_deposit: 0,
            max_vault_total_assets: 0,
            max_single_withdrawal: 0,
            max_single_allocation: 0,
            max_strategy_exposure_bps: 0,
            max_total_exposure_bps: 0,
            max_slippage_bps: 0,
        };
        let res = s
            .client
            .try_set_emergency_override(&s.emergency_admin, &empty);
        assert_eq!(res, Err(Ok(Error::EmergencyOverrideInvalid.into())));

        // Only admin may clear the override.
        let res = s.client.try_clear_emergency_override(&s.emergency_admin);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        let cleared = s.client.clear_emergency_override(&s.admin);
        assert_eq!(cleared, limits());
        assert_eq!(s.client.get_emergency_override(), None);
    }
}
