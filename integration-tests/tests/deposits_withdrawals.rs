use soroban_sdk::testutils::Address as _;
use soroban_sdk::Address;

use integration_tests::fixture::{System, STRATEGY_ID};
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::SCALE;

fn approx_price(expected_assets: i128, expected_shares: i128) -> i128 {
    // Floor math with SCALE precision.
    (expected_assets * SCALE) / expected_shares
}

#[test]
fn first_deposit_mints_shares_one_to_one() {
    let s = System::new();
    let shares = s.deposit(&s.alice, 1_000_000);
    assert_eq!(shares, 1_000_000);
    assert_eq!(s.share.balance(&s.alice), 1_000_000);
    assert_eq!(s.share.total_supply(), 1_000_000);
    assert_eq!(s.vault.get_total_assets(), 1_000_000);
    assert_eq!(s.vault.get_share_price(), SCALE);
    assert_eq!(s.vault.get_user_position(&s.alice), 1_000_000);
    assert_eq!(s.token_balance(&s.vault_address), 1_000_000);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 - 1_000_000);
    let info = s.vault.get_vault_info();
    assert!(info.active);
    assert_eq!(info.idle_assets, 1_000_000);
    assert_eq!(info.total_deployed, 0);
    assert_eq!(info.high_water_mark, SCALE);
}

#[test]
fn second_depositor_mints_proportional_shares() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    let bob_shares = s.deposit(&s.bob, 500_000);
    assert_eq!(bob_shares, 500_000);
    assert_eq!(s.share.total_supply(), 1_500_000);
    assert_eq!(s.vault.get_total_assets(), 1_500_000);
    assert_eq!(s.vault.get_share_price(), SCALE);
    assert_eq!(s.vault.get_user_position(&s.alice), 1_000_000);
    assert_eq!(s.vault.get_user_position(&s.bob), 500_000);
}

#[test]
fn partial_and_full_withdrawals() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);

    let first = s.vault.withdraw(&s.alice, &400_000, &400_000);
    assert_eq!(first.shares_burned, 400_000);
    assert_eq!(first.assets_out, 400_000);
    assert_eq!(s.share.balance(&s.alice), 600_000);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 - 600_000);
    assert_eq!(s.vault.get_total_assets(), 600_000);
    assert_eq!(s.token_balance(&s.vault_address), 600_000);

    let rest = s.vault.withdraw(&s.alice, &600_000, &0);
    assert_eq!(rest.assets_out, 600_000);
    assert_eq!(s.share.balance(&s.alice), 0);
    assert_eq!(s.share.total_supply(), 0);
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.token_balance(&s.vault_address), 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000);
}

#[test]
fn withdrawal_recalls_liquidity_from_strategy() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 200_000);
    assert_eq!(s.vault.get_total_assets(), 1_000_000);

    let result = s.vault.withdraw(&s.alice, &900_000, &0);
    assert_eq!(result.assets_out, 900_000);
    assert_eq!(s.vault.get_strategy_position(&STRATEGY_ID), 100_000);
    assert_eq!(s.vault.get_vault_info().total_deployed, 100_000);
    assert_eq!(s.vault.get_total_assets(), 100_000);
    assert_eq!(s.vault.get_user_position(&s.alice), 100_000);
    assert_eq!(s.token_balance(&s.vault_address), 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 - 100_000);
}

#[test]
fn min_shares_and_min_assets_out_are_enforced() {
    let s = System::new();
    let res = s.vault.try_deposit(&s.alice, &100_000, &100_001);
    assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    assert_eq!(s.share.total_supply(), 0);

    s.deposit(&s.alice, 200_000);
    let res = s.vault.try_withdraw(&s.alice, &100_000, &100_001);
    assert_eq!(res, Err(Ok(Error::SlippageExceeded.into())));
    assert_eq!(s.share.balance(&s.alice), 200_000);
    assert_eq!(s.vault.get_total_assets(), 200_000);
}

#[test]
fn zero_and_invalid_amounts_rejected() {
    let s = System::new();
    let res = s.vault.try_deposit(&s.alice, &0, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    let res = s.vault.try_deposit(&s.alice, &100, &-1);
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
    s.deposit(&s.alice, 100_000);
    let res = s.vault.try_withdraw(&s.alice, &0, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));
    let res = s.vault.try_withdraw(&s.alice, &100, &-1);
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
    let res = s.vault.try_withdraw(&s.alice, &100_001, &0);
    assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
}

#[test]
fn inactive_vault_blocks_deposits_but_allows_withdrawals() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);
    s.factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &false);
    assert!(!s.vault.is_active());

    let res = s.vault.try_deposit(&s.alice, &100_000, &0);
    assert_eq!(res, Err(Ok(Error::VaultInactive.into())));

    let result = s.vault.withdraw(&s.alice, &250_000, &0);
    assert_eq!(result.assets_out, 250_000);
    assert_eq!(s.share.balance(&s.alice), 250_000);

    s.factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &true);
    assert_eq!(s.deposit(&s.alice, 100_000), 100_000);
}

#[test]
fn disabled_asset_blocks_deposits_but_not_withdrawals() {
    let s = System::new();
    s.deposit(&s.alice, 300_000);
    s.asset_registry.disable_asset(&s.asset_admin, &s.asset);

    let res = s.vault.try_deposit(&s.alice, &100_000, &0);
    assert_eq!(res, Err(Ok(Error::AssetDisabled.into())));

    let out = s.vault.withdraw(&s.alice, &300_000, &0);
    assert_eq!(out.assets_out, 300_000);

    s.asset_registry.enable_asset(&s.asset_admin, &s.asset);
    assert_eq!(s.deposit(&s.alice, 100_000), 100_000);
}

#[test]
fn share_price_updates_after_harvested_yield() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    let credited = s.credit_strategy_yield(&s.vault_address, 20_000);
    assert_eq!(credited, 20_000);
    let profit = s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(profit, 20_000);
    assert_eq!(s.vault.get_total_assets(), 1_020_000);
    assert_eq!(s.vault.get_vault_info().total_deployed, 200_000);
    assert_eq!(s.vault.get_vault_info().idle_assets, 820_000);

    let expected_price = approx_price(1_020_000, 1_000_000);
    assert_eq!(s.vault.get_share_price(), expected_price);

    let bob_shares = s.deposit(&s.bob, 1_020_000);
    assert_eq!(bob_shares, 1_000_000);
    assert_eq!(s.vault.get_share_price(), expected_price);
    assert_eq!(s.vault.get_user_position(&s.bob), 1_020_000);

    let bob_out = s.vault.withdraw(&s.bob, &1_000_000, &0);
    assert_eq!(bob_out.assets_out, 1_020_000);
    assert_eq!(s.token_balance(&s.bob), 1_000_000_000);
}

#[test]
fn strategy_loss_is_shared_pro_rata() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    let lost = s
        .adapter
        .simulate_loss(&s.admin, &s.vault_address, &s.asset, &100_000, &s.bob);
    assert_eq!(lost, 100_000);

    // First withdrawal recalls from the strategy and reconciles the loss.
    let out = s.vault.withdraw(&s.alice, &1_000_000, &0);
    // Total assets are 900_000 after the strategy loss is realized.
    assert_eq!(out.assets_out, 900_000);
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.vault.get_vault_info().total_deployed, 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 - 100_000);
    assert_eq!(s.token_balance(&s.bob), 1_000_000_000 + 100_000);
}

#[test]
fn rounding_never_overpays_withdrawals() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    s.credit_strategy_yield(&s.vault_address, 1);
    s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);
    assert_eq!(s.vault.get_total_assets(), 1_000_001);

    let small = s.vault.withdraw(&s.alice, &3, &0);
    assert_eq!(small.assets_out, 3);
    assert_eq!(s.vault.get_total_assets(), 1_000_001 - 3);

    let rest = s.vault.withdraw(&s.alice, &999_997, &0);
    assert_eq!(rest.assets_out, 999_998);
    assert_eq!(s.vault.get_total_assets(), 0);
    assert_eq!(s.token_balance(&s.alice), 1_000_000_000 + 1);
}

#[test]
fn deposit_and_withdraw_require_user_authorization() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);
    s.env.mock_auths(&[]);
    let res = s.vault.try_deposit(&s.alice, &50_000, &0);
    assert!(res.is_err());
    let res = s.vault.try_withdraw(&s.alice, &50_000, &0);
    assert!(res.is_err());
    assert_eq!(s.share.balance(&s.alice), 100_000);
}

#[test]
fn untracked_address_cannot_withdraw_other_users_funds() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);
    let stranger = Address::generate(&s.env);
    let res = s.vault.try_withdraw(&stranger, &100_000, &0);
    assert_eq!(res, Err(Ok(Error::InsufficientShares.into())));
}
