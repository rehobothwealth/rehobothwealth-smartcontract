use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, String};

use integration_tests::fixture::{System, STRATEGY_ID};
use integration_tests::{ReentrantAdapter, ReentrantAdapterClient};
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::RiskLimits;

fn wide_limits() -> RiskLimits {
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
fn hostile_adapter_reentrancy_is_blocked_and_rolled_back() {
    let s = System::new();
    let adapter_id = s.env.register(
        ReentrantAdapter,
        (
            s.admin.clone(),
            s.vault_address.clone(),
            s.alice.clone(),
            s.asset.clone(),
        ),
    );
    let record = s.strategy_registry.register_strategy(
        &s.strategy_manager,
        &String::from_str(&s.env, "Reentrant Adapter"),
        &adapter_id,
        &s.asset,
        &4_000u32,
    );
    let reentrant_id = record.id;

    s.deposit(&s.alice, 1_000_000);
    s.risk.set_limits(&s.risk_admin, &wide_limits());
    let reentrant = ReentrantAdapterClient::new(&s.env, &adapter_id);

    // Mode 1: reenter during adapter deposit (called by allocation).
    reentrant.set_mode(&s.admin, &1);
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &reentrant_id, &100_000);
    assert!(res.is_err());
    assert_eq!(s.vault.get_strategy_position(&reentrant_id), 0);
    assert_eq!(s.vault.get_vault_info().idle_assets, 1_000_000);
    assert_eq!(s.token_balance(&adapter_id), 0);
    assert_eq!(s.share.balance(&s.alice), 1_000_000);

    // Allocate normally first, then enable harvest/withdraw reentrancy.
    reentrant.set_mode(&s.admin, &0);
    s.vault
        .allocate_to_strategy(&s.operator, &reentrant_id, &400_000);
    assert_eq!(s.vault.get_strategy_position(&reentrant_id), 400_000);
    assert_eq!(s.token_balance(&adapter_id), 400_000);

    // Mode 2: reenter during harvest.
    reentrant.set_mode(&s.admin, &2);
    let res = s.vault.try_harvest_strategy(&s.operator, &reentrant_id);
    assert!(res.is_err());
    assert_eq!(s.vault.get_strategy_position(&reentrant_id), 400_000);
    assert_eq!(s.vault.get_total_assets(), 1_000_000);

    // Mode 3: reenter during withdrawal-triggered recall.
    reentrant.set_mode(&s.admin, &3);
    let res = s.vault.try_withdraw(&s.alice, &1_000_000, &0);
    assert!(res.is_err());
    assert_eq!(s.share.balance(&s.alice), 1_000_000);
    assert_eq!(s.vault.get_strategy_position(&reentrant_id), 400_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 600_000);
    assert_eq!(s.vault.get_total_assets(), 1_000_000);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 - 1_000_000);

    // Disabling reentrancy restores normal operation.
    reentrant.set_mode(&s.admin, &0);
    let out = s.vault.withdraw(&s.alice, &1_000_000, &0);
    assert_eq!(out.assets_out, 1_000_000);
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000);
}

#[test]
fn failed_deposit_does_not_change_state() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);

    // Risk limit rejection after all calculations must roll back completely.
    let mut limits = wide_limits();
    limits.max_single_deposit = 50_000;
    s.risk.set_limits(&s.risk_admin, &limits);
    let res = s.vault.try_deposit(&s.bob, &60_000, &0);
    assert_eq!(res, Err(Ok(Error::DepositLimitExceeded.into())));
    assert_eq!(s.share.balance(&s.bob), 0);
    assert_eq!(s.share.total_supply(), 100_000);
    assert_eq!(s.vault.get_total_assets(), 100_000);
    assert_eq!(s.token_balance(&s.bob), 1_000_000_000);
    assert_eq!(s.token_balance(&s.vault_address), 100_000);

    // Token transfer failure (insufficient funds) leaves no minted shares.
    s.risk.set_limits(&s.risk_admin, &wide_limits());
    let res = s.vault.try_deposit(&s.bob, &1_000_000_001, &0);
    assert!(res.is_err());
    assert_eq!(s.share.balance(&s.bob), 0);
    assert_eq!(s.share.total_supply(), 100_000);
    assert_eq!(s.vault.get_total_assets(), 100_000);

    // Insufficient shares on withdrawal leaves accounting untouched.
    let res = s.vault.try_withdraw(&s.bob, &1, &0);
    assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
    let res = s.vault.try_withdraw(&s.alice, &100_001, &0);
    assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
    assert_eq!(s.vault.get_total_assets(), 100_000);
}

#[test]
fn failed_withdrawal_keeps_shares_and_strategy_position() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);

    // min_assets_out is above the redemption value; recall side effects roll back.
    let res = s.vault.try_withdraw(&s.alice, &1_000_000, &1_000_001);
    assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    assert_eq!(s.share.balance(&s.alice), 1_000_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 200_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 800_000);
    assert_eq!(s.token_balance(&s.adapter_id), 200_000);

    // Lock is not left set after the failure.
    let ok = s.vault.withdraw(&s.alice, &10_000, &0);
    assert_eq!(ok.assets_out, 10_000);
    assert_eq!(s.share.balance(&s.alice), 990_000);
}

#[test]
fn strategy_failures_roll_back_vault_accounting() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);

    // Failed allocation keeps idle/deployed positions and token balances.
    // 200k existing + 60k = 260k exceeds the 25% risk strategy exposure limit
    // while staying under the 40% per-strategy registry cap.
    let res = s
        .vault
        .try_allocate_to_strategy(&s.operator, &STRATEGY_ID, &60_000);
    assert_eq!(res, Err(Ok(Error::ExposureLimitExceeded.into())));
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 200_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 800_000);
    assert_eq!(s.token_balance(&s.adapter_id), 200_000);
    assert_eq!(s.token_balance(&s.vault_address), 800_000);

    // Failed recall (slippage) keeps state.
    let res = s
        .vault
        .try_recall_from_strategy(&s.operator, &STRATEGY_ID, &100_000, &150_000);
    assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 200_000);
    assert_eq!(s.token_balance(&s.vault_address), 800_000);
    assert_eq!(s.token_balance(&s.adapter_id), 200_000);
}

#[test]
fn admin_transfer_cannot_be_accepted_by_wrong_account() {
    let s = System::new();
    let new_admin = Address::generate(&s.env);
    let attacker = Address::generate(&s.env);
    s.access.propose_admin(&s.admin, &new_admin);
    let res = s.access.try_accept_admin(&attacker);
    assert_eq!(res, Err(Ok(Error::InvalidAdminTransfer.into())));
    assert_eq!(s.access.get_admin(), s.admin);
    assert_eq!(s.access.get_pending_admin(), Some(new_admin.clone()));
    s.access.accept_admin(&new_admin);
    assert_eq!(s.access.get_admin(), new_admin);
}

#[test]
fn huge_deposit_overflow_rejected_without_state_change() {
    let s = System::new();
    let huge = i128::MAX / 2;
    let res = s.vault.try_deposit(&s.alice, &huge, &0);
    assert!(res.is_err());
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.share.total_supply(), 0);
    assert_eq!(s.share.balance(&s.alice), 0);
}

#[test]
fn vault_lock_resets_after_errors() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);
    let res = s.vault.try_deposit(&s.alice, &0, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    let res = s.vault.try_withdraw(&s.alice, &100_001, &0);
    assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
    assert_eq!(s.deposit(&s.bob, 50_000), 50_000);
    let out = s.vault.withdraw(&s.alice, &50_000, &0);
    assert_eq!(out.assets_out, 50_000);
}
