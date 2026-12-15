use soroban_sdk::String;

use integration_tests::fixture::{System, STRATEGY_ID};
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::RiskLimits;

fn reason(s: &System, text: &str) -> String {
    String::from_str(&s.env, text)
}

#[test]
fn global_emergency_blocks_deposits_and_strategy_actions_but_not_exits() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);

    s.emergency
        .activate_emergency(&s.emergency_admin, &reason(&s, "oracle outage"));
    assert!(s.emergency.is_emergency_active());
    assert!(s.emergency.is_deposit_paused(&s.vault_address));
    assert!(s
        .emergency
        .is_strategy_paused(&s.vault_address, &STRATEGY_ID));

    let res = s.vault.try_deposit(&s.alice, &100_000, &0);
    assert_eq!(res, Err(Ok(Error::VaultPaused.into())));
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &100_000);
    assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));
    let res = s.vault.try_harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));

    // Exits remain available and can recall from the strategy.
    let out = s.vault.withdraw(&s.alice, &1_000_000, &0);
    assert_eq!(out.assets_out, 1_000_000);
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000);

    let res = s
        .emergency
        .try_activate_emergency(&s.emergency_admin, &reason(&s, "again"));
    assert_eq!(res, Err(Ok(Error::EmergencyActive.into())));

    let res = s.emergency.try_deactivate_emergency(&s.emergency_admin);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    s.emergency.deactivate_emergency(&s.admin);
    assert!(!s.emergency.is_emergency_active());

    let res = s.emergency.try_deactivate_emergency(&s.admin);
    assert_eq!(res, Err(Ok(Error::NoEmergencyActive.into())));

    assert_eq!(s.deposit(&s.bob, 200_000), 200_000);
}

#[test]
fn vault_pause_lifecycle() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &100_000);

    s.emergency.pause_vault(
        &s.emergency_admin,
        &s.vault_address,
        &reason(&s, "vault review"),
    );
    assert!(s.emergency.is_vault_paused(&s.vault_address));
    assert!(!s.emergency.is_emergency_active());

    let res = s.vault.try_deposit(&s.alice, &100_000, &0);
    assert_eq!(res, Err(Ok(Error::VaultPaused.into())));
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &10_000);
    assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));

    let res = s.emergency.try_pause_vault(
        &s.emergency_admin,
        &s.vault_address,
        &reason(&s, "duplicate"),
    );
    assert_eq!(res, Err(Ok(Error::VaultPauseAlreadySet.into())));

    let out = s.vault.withdraw(&s.alice, &250_000, &0);
    assert_eq!(out.assets_out, 250_000);

    let res = s
        .emergency
        .try_unpause_vault(&s.emergency_admin, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    s.emergency.unpause_vault(&s.admin, &s.vault_address);
    assert!(!s.emergency.is_vault_paused(&s.vault_address));
    let res = s.emergency.try_unpause_vault(&s.admin, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::VaultNotPaused.into())));

    assert_eq!(s.deposit(&s.alice, 100_000), 100_000);
}

#[test]
fn strategy_block_blocks_allocate_and_harvest_but_allows_recall() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &250_000);

    s.emergency.block_strategy(
        &s.emergency_admin,
        &STRATEGY_ID,
        &reason(&s, "adapter incident"),
    );
    assert!(s.emergency.is_strategy_blocked(&STRATEGY_ID));

    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &1_000);
    assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));
    let res = s.vault.try_harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::StrategyBlocked.into())));

    let res =
        s.emergency
            .try_block_strategy(&s.emergency_admin, &STRATEGY_ID, &reason(&s, "duplicate"));
    assert_eq!(res, Err(Ok(Error::StrategyBlockAlreadySet.into())));

    let received = s
        .vault
        .recall_from_strategy(&s.operator, &STRATEGY_ID, &250_000, &250_000);
    assert_eq!(received, 250_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 0);
    assert_eq!(s.vault.get_vault_info().idle_assets, 1_000_000);

    let res = s
        .emergency
        .try_unblock_strategy(&s.emergency_admin, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    s.emergency.unblock_strategy(&s.admin, &STRATEGY_ID);
    assert!(!s.emergency.is_strategy_blocked(&STRATEGY_ID));
    let res = s.emergency.try_unblock_strategy(&s.admin, &STRATEGY_ID);
    assert_eq!(res, Err(Ok(Error::InvalidState.into())));

    let value = s
        .vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &10_000);
    assert_eq!(value, 10_000);
}

#[test]
fn emergency_override_tightens_limits_and_base_limits_stay_with_risk_admin() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);

    let override_limits = RiskLimits {
        max_single_deposit: 50_000,
        max_user_deposit: 0,
        max_vault_total_assets: 0,
        max_single_withdrawal: 20_000,
        max_single_allocation: 0,
        max_strategy_exposure_bps: 1_000,
        max_total_exposure_bps: 5_000,
        max_slippage_bps: 100,
    };
    s.risk
        .set_emergency_override(&s.emergency_admin, &override_limits);
    assert!(s.risk.get_emergency_override().is_some());

    // Emergency admin cannot change base limits.
    let res = s.risk.try_set_limits(&s.emergency_admin, &override_limits);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.vault.try_deposit(&s.bob, &60_000, &0);
    assert_eq!(res, Err(Ok(Error::DepositLimitExceeded.into())));
    assert_eq!(s.deposit(&s.bob, 40_000), 40_000);

    let res = s.vault.try_withdraw(&s.alice, &50_000, &0);
    assert_eq!(res, Err(Ok(Error::WithdrawalLimitExceeded.into())));
    let out = s.vault.withdraw(&s.alice, &10_000, &0);
    assert_eq!(out.assets_out, 10_000);

    // Strategy exposure override 10% blocks an allocation that base limits
    // (25%) would allow.
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &20_000);
    assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));

    s.risk.clear_emergency_override(&s.admin);
    assert!(s.risk.get_emergency_override().is_none());
    assert_eq!(s.deposit(&s.alice, 60_000), 60_000);
    let out = s.vault.withdraw(&s.alice, &50_000, &0);
    assert_eq!(out.assets_out, 50_000);
}
