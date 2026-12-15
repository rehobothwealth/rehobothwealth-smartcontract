#![no_std]

use soroban_sdk::{contract, contractevent, contractimpl, contracttype, Address, Env};

use rehoboth_contract_errors::{abort_with, or_panic, Error};
use rehoboth_interfaces::require_role;
use rehoboth_shared_types::{
    mul_div_floor, FeeConfig, Role, BPS_DENOMINATOR, MAX_MANAGEMENT_FEE_BPS,
    MAX_PERFORMANCE_FEE_BPS, SECONDS_PER_YEAR, TTL_EXTEND_TO, TTL_THRESHOLD,
};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    FeeConfig,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeConfigUpdated {
    #[topic]
    pub fee_recipient: Address,
    pub management_fee_bps: u32,
    pub performance_fee_bps: u32,
    pub updated_by: Address,
}

#[contract]
pub struct FeeManager;

#[contractimpl]
impl FeeManager {
    pub fn __constructor(env: Env, access_manager: Address, initial_fee_recipient: Address) {
        if initial_fee_recipient == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }
        env.storage()
            .instance()
            .set(&DataKey::AccessManager, &access_manager);
        env.storage().instance().set(
            &DataKey::FeeConfig,
            &FeeConfig {
                management_fee_bps: 0,
                performance_fee_bps: 0,
                fee_recipient: initial_fee_recipient,
            },
        );
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn set_fee_config(
        env: Env,
        caller: Address,
        management_fee_bps: u32,
        performance_fee_bps: u32,
        fee_recipient: Address,
    ) -> FeeConfig {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::FeeManager);
        if management_fee_bps > MAX_MANAGEMENT_FEE_BPS
            || performance_fee_bps > MAX_PERFORMANCE_FEE_BPS
        {
            abort_with!(&env, Error::FeeTooHigh);
        }
        if fee_recipient == env.current_contract_address() {
            abort_with!(&env, Error::InvalidRecipient);
        }
        let config = FeeConfig {
            management_fee_bps,
            performance_fee_bps,
            fee_recipient: fee_recipient.clone(),
        };
        env.storage().instance().set(&DataKey::FeeConfig, &config);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        FeeConfigUpdated {
            fee_recipient,
            management_fee_bps,
            performance_fee_bps,
            updated_by: caller,
        }
        .publish(&env);
        config
    }

    pub fn set_fee_recipient(env: Env, caller: Address, fee_recipient: Address) -> FeeConfig {
        let config = Self::get_fee_config(env.clone());
        Self::set_fee_config(
            env,
            caller,
            config.management_fee_bps,
            config.performance_fee_bps,
            fee_recipient,
        )
    }

    pub fn get_fee_config(env: Env) -> FeeConfig {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::FeeConfig)
            .unwrap_or_else(|| abort_with!(&env, Error::NotInitialized))
    }

    pub fn max_management_fee_bps(_env: Env) -> u32 {
        MAX_MANAGEMENT_FEE_BPS
    }

    pub fn max_performance_fee_bps(_env: Env) -> u32 {
        MAX_PERFORMANCE_FEE_BPS
    }

    /// Annual management fee accrued over `elapsed_seconds`, rounded down.
    pub fn quote_management_fee(env: Env, assets: i128, elapsed_seconds: u64) -> i128 {
        if assets < 0 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if assets == 0 || elapsed_seconds == 0 {
            return 0;
        }
        let config = Self::get_fee_config(env.clone());
        if config.management_fee_bps == 0 {
            return 0;
        }
        let annual = or_panic!(
            &env,
            mul_div_floor(
                &env,
                assets,
                config.management_fee_bps as i128,
                BPS_DENOMINATOR as i128
            )
        );
        if annual == 0 {
            return 0;
        }
        or_panic!(
            &env,
            mul_div_floor(
                &env,
                annual,
                elapsed_seconds as i128,
                SECONDS_PER_YEAR as i128
            )
        )
    }

    /// Performance fee on a realized gain, rounded down. Non-positive gains
    /// produce no fee.
    pub fn quote_performance_fee(env: Env, gain: i128) -> i128 {
        if gain <= 0 {
            return 0;
        }
        let config = Self::get_fee_config(env.clone());
        if config.performance_fee_bps == 0 {
            return 0;
        }
        or_panic!(
            &env,
            mul_div_floor(
                &env,
                gain,
                config.performance_fee_bps as i128,
                BPS_DENOMINATOR as i128
            )
        )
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

    fn setup() -> (Env, FeeManagerClient<'static>, Address, Address, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let fee_admin = Address::generate(&env);
        access.grant_role(&admin, &Role::FeeManager, &fee_admin);
        let recipient = Address::generate(&env);
        let id = env.register(FeeManager, (access_id.clone(), recipient.clone()));
        let client = FeeManagerClient::new(&env, &id);
        (env, client, admin, fee_admin, recipient)
    }

    #[test]
    fn default_config_has_zero_fees() {
        let (_env, client, _admin, _fee_admin, recipient) = setup();
        let config = client.get_fee_config();
        assert_eq!(config.management_fee_bps, 0);
        assert_eq!(config.performance_fee_bps, 0);
        assert_eq!(config.fee_recipient, recipient);
        assert_eq!(client.quote_management_fee(&1_000_000, &31_536_000), 0);
        assert_eq!(client.quote_performance_fee(&1_000), 0);
    }

    #[test]
    fn set_config_and_quote() {
        let (env, client, _admin, fee_admin, recipient) = setup();
        let config = client.set_fee_config(&fee_admin, &200, &2_000, &recipient);
        assert_eq!(config.management_fee_bps, 200);
        assert_eq!(config.performance_fee_bps, 2_000);

        // 2% annual management fee on 1_000_000 for one year = 20_000.
        assert_eq!(client.quote_management_fee(&1_000_000, &31_536_000), 20_000);
        // Half a year = 10_000.
        assert_eq!(client.quote_management_fee(&1_000_000, &15_768_000), 10_000);
        // 20% performance fee on 1_000 gain = 200.
        assert_eq!(client.quote_performance_fee(&1_000), 200);
        // No fee on losses.
        assert_eq!(client.quote_performance_fee(&-500), 0);

        let new_recipient = Address::generate(&env);
        let updated = client.set_fee_recipient(&fee_admin, &new_recipient);
        assert_eq!(updated.fee_recipient, new_recipient);
        assert_eq!(updated.management_fee_bps, 200);
    }

    #[test]
    fn fee_caps_enforced() {
        let (_env, client, _admin, fee_admin, recipient) = setup();
        let res = client.try_set_fee_config(&fee_admin, &201, &0, &recipient);
        assert_eq!(res, Err(Ok(Error::FeeTooHigh.into())));
        let res = client.try_set_fee_config(&fee_admin, &0, &2_001, &recipient);
        assert_eq!(res, Err(Ok(Error::FeeTooHigh.into())));
    }

    #[test]
    fn unauthorized_cannot_set_config() {
        let (env, client, _admin, _fee_admin, recipient) = setup();
        let stranger = Address::generate(&env);
        let res = client.try_set_fee_config(&stranger, &100, &100, &recipient);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    }

    #[test]
    fn fee_manager_contract_cannot_be_recipient() {
        let (env, client, _admin, fee_admin, _recipient) = setup();
        let self_addr = client.address.clone();
        let res = client.try_set_fee_recipient(&fee_admin, &self_addr);
        assert_eq!(res, Err(Ok(Error::InvalidRecipient.into())));
        let _ = env;
    }

    #[test]
    fn caps_are_exposed() {
        let (_env, client, _admin, _fee_admin, _recipient) = setup();
        assert_eq!(client.max_management_fee_bps(), 200);
        assert_eq!(client.max_performance_fee_bps(), 2_000);
    }
}
