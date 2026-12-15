use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, String};

use integration_tests::fixture::{System, STRATEGY_ID};
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::RiskLimits;
use rehoboth_test_utils::MockStrategyAdapter;

fn wide_open_limits() -> RiskLimits {
    RiskLimits {
        max_single_deposit: 0,
        max_user_deposit: 0,
        max_vault_total_assets: 0,
        max_single_withdrawal: 0,
        max_single_allocation: 0,
        max_strategy_exposure_bps: 10_000,
        max_total_exposure_bps: 10_000,
        max_slippage_bps: 500,
    }
}

#[test]
fn allocate_recall_and_harvest_cycle() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);

    let value = s
        .vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    assert_eq!(value, 200_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 200_000);
    let info = s.vault.get_vault_info();
    assert_eq!(info.idle_assets, 800_000);
    assert_eq!(info.total_deployed, 200_000);
    assert_eq!(info.total_assets, 1_000_000);
    assert_eq!(info.strategy_count, 1);
    assert_eq!(s.adapter.get_principal(&s.vault_address), 200_000);
    assert_eq!(s.token_balance(&s.adapter_id), 200_000);
    assert_eq!(s.token_balance(&s.vault_address), 800_000);

    let received =
        s.vault
            .recall_from_strategy(&s.strategy_manager, &STRATEGY_ID, &50_000, &50_000);
    assert_eq!(received, 50_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 150_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 850_000);
    assert_eq!(s.vault.get_vault_info().total_deployed, 150_000);

    s.credit_strategy_yield(&s.vault_address, 10_000);
    assert_eq!(s.adapter.get_yield(&s.vault_address), 10_000);
    let profit = s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(profit, 10_000);
    assert_eq!(s.adapter.get_yield(&s.vault_address), 0);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 150_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 860_000);
    assert_eq!(s.vault.get_total_assets(), 1_010_000);
}

#[test]
fn strategy_allocation_respects_exposure_and_strategy_limits() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);

    // Default risk limit: strategy exposure 25% of vault assets.
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &250_001);
    assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 0);

    let ok = s
        .vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &250_000);
    assert_eq!(ok, 250_000);

    // Raise risk limits; the strategy registry cap (4000 bps = 40%) still binds.
    s.risk.set_limits(&s.risk_admin, &wide_open_limits());
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &150_001);
    assert_eq!(res, Err(Ok(Error::StrategyLimitExceeded.into())));
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 250_000);

    // 4000 bps of 1M = 400k total for the strategy.
    let ok = s
        .vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &150_000);
    assert_eq!(ok, 250_000 + 150_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 400_000);
}

#[test]
fn total_exposure_limit_is_enforced() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);

    let adapter2 = s.env.register(
        MockStrategyAdapter,
        (s.executor_id.clone(), s.asset.clone(), s.admin.clone()),
    );
    // Create a second strategy over the same asset with its own adapter.
    let record = s.strategy_registry.register_strategy(
        &s.strategy_manager,
        &String::from_str(&s.env, "Second Strategy"),
        &adapter2,
        &s.asset,
        &4_000u32,
    );
    let second_id = record.id;
    assert_eq!(second_id, 2);

    let mut limits = wide_open_limits();
    limits.max_strategy_exposure_bps = 4_000;
    limits.max_total_exposure_bps = 5_000;
    s.risk.set_limits(&s.risk_admin, &limits);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &400_000);
    // Total exposure 750k exceeds the 50% aggregate cap.
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &second_id, &350_000);
    assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));
    // Filling the aggregate cap exactly succeeds.
    s.vault
        .allocate_to_strategy(&s.operator, &second_id, &100_000);
    assert_eq!(s.vault.get_vault_info().total_deployed, 500_000);
    // One more unit breaches the aggregate cap (per-strategy cap still headroom).
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &second_id, &1);
    assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));
    assert_eq!(s.vault.get_total_assets(), 1_000_000);
}

#[test]
fn inactive_and_unknown_strategies_rejected() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);

    let res = s.vault.try_allocate_to_strategy(&s.operator, &99, &10_000);
    assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));

    s.strategy_registry
        .set_strategy_active(&s.strategy_manager, &STRATEGY_ID, &false);
    assert!(!s.strategy_registry.is_strategy_active(&STRATEGY_ID));
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &10_000);
    assert_eq!(res, Err(Ok(Error::StrategyInactive.into())));

    s.strategy_registry
        .set_strategy_active(&s.strategy_manager, &STRATEGY_ID, &true);
    let value = s
        .vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &10_000);
    assert_eq!(value, 10_000);
}

#[test]
fn strategy_operations_validate_inputs_and_liquidity() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);

    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &500_001);
    assert_eq!(res, Err(Ok(Error::InsufficientLiquidity.into())));
    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &10, &0);
    assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));
    let res = s.vault.try_harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));

    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &100_000);
    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &0, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &10, &-1);
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &100_001, &0);
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
}

#[test]
fn recall_slippage_is_enforced_atomically() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &100_000);

    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &100_000, &100_001);
    assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 100_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 400_000);
    assert_eq!(s.vault.get_vault_info().total_deployed, 100_000);
    assert_eq!(s.token_balance(&s.adapter_id), 100_000);
}

#[test]
fn strategy_operations_require_authorized_caller() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);
    let stranger = Address::generate(&s.env);

    let res = s
        .vault
        .try_allocate_to_strategy(&stranger, &STRATEGY_ID, &10_000);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    s.vault
        .allocate_to_strategy(&s.strategy_manager, &STRATEGY_ID, &10_000);
    let res = s
        .vault
        .try_recall_from_strategy(&stranger, &STRATEGY_ID, &1_000, &0);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let res = s.vault.try_harvest_strategy(&stranger, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    // Strategy manager (not only operator) can recall and harvest.
    let out = s
        .vault
        .recall_from_strategy(&s.strategy_manager, &STRATEGY_ID, &1_000, &1_000);
    assert_eq!(out, 1_000);
    assert_eq!(
        s.vault.harvest_strategy(&s.strategy_manager, &STRATEGY_ID),
        0
    );
}

#[test]
fn executor_rejects_unregistered_vault_and_direct_calls() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);
    let fake_vault = Address::generate(&s.env);
    let res = s.executor.try_allocate(
        &fake_vault,
        &STRATEGY_ID,
        &s.asset,
        &100_000,
        &0,
        &0,
        &500_000,
    );
    assert_eq!(res, Err(Ok(Error::UnauthorizedVault.into())));

    assert_eq!(s.executor.get_vault_factory(), Some(s.factory_id.clone()));
    let res = s.executor.try_set_vault_factory(&s.admin, &s.factory_id);
    assert_eq!(res, Err(Ok(Error::InvalidState.into())));

    // Without auth entries the vault cannot be impersonated.
    s.env.mock_auths(&[]);
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &10_000);
    assert!(res.is_err());
    s.env.mock_all_auths();
}
