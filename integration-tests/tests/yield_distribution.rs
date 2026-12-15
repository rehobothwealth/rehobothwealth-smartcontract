use soroban_sdk::testutils::Address as _;
use soroban_sdk::Address;

use integration_tests::fixture::System;
use rehoboth_contract_errors::Error;

#[test]
fn pool_configuration_requires_role_and_valid_parameters() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let now = s.env.ledger().timestamp();

    let res = s.yield_distributor.try_configure_pool(
        &stranger,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &(now + 1_000),
    );
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.yield_distributor.try_configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &Address::generate(&s.env),
        &10,
        &(now + 1_000),
    );
    assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));

    let res = s.yield_distributor.try_configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &-1,
        &(now + 1_000),
    );
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));

    let res = s.yield_distributor.try_configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &now,
    );
    assert_eq!(res, Err(Ok(Error::InvalidPeriod.into())));

    let pool = s.yield_distributor.configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &(now + 1_000),
    );
    assert_eq!(pool.reward_rate, 10);
    assert_eq!(pool.period_end, now + 1_000);
    assert_eq!(pool.total_funded, 0);
    assert_eq!(pool.total_shares, 0);

    let res = s.yield_distributor.try_configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &(now + 1_000),
    );
    assert_eq!(res, Err(Ok(Error::PoolAlreadyExists.into())));
    assert!(s.yield_distributor.get_pool(&s.vault_address).is_some());
}

#[test]
fn funding_requires_role_and_transfers_rewards() {
    let s = System::new();
    let now = s.env.ledger().timestamp();
    let stranger = Address::generate(&s.env);

    let res = s
        .yield_distributor
        .try_fund_pool(&s.yield_admin, &s.vault_address, &1_000);
    assert_eq!(res, Err(Ok(Error::PoolNotFound.into())));

    s.yield_distributor.configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &(now + 1_000),
    );
    let res = s
        .yield_distributor
        .try_fund_pool(&stranger, &s.vault_address, &1_000);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let res = s
        .yield_distributor
        .try_fund_pool(&s.yield_admin, &s.vault_address, &0);
    assert_eq!(res, Err(Ok(Error::ZeroAmount.into())));

    let pool = s
        .yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &10_000);
    assert_eq!(pool.total_funded, 10_000);
    assert_eq!(
        s.yield_distributor.get_pool_balance(&s.vault_address),
        10_000
    );
    assert_eq!(s.reward_balance(&s.yield_id), 10_000);
    assert_eq!(s.reward_balance(&s.yield_admin), 1_000_000_000 - 10_000);

    let pool = s
        .yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &5_000);
    assert_eq!(pool.total_funded, 15_000);
    assert_eq!(
        s.yield_distributor.get_pool_balance(&s.vault_address),
        15_000
    );
}

#[test]
fn single_depositor_accrues_and_claims_proportional_rewards() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.configure_reward_pool(10, 1_000);
    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &10_000);

    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        0
    );
    s.warp(100);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000
    );

    let claimed = s.yield_distributor.claim(&s.alice, &s.vault_address);
    assert_eq!(claimed, 1_000);
    assert_eq!(s.reward_balance(&s.alice), 1_000);
    assert_eq!(
        s.yield_distributor.get_pool_balance(&s.vault_address),
        9_000
    );

    let pool = s.yield_distributor.get_pool(&s.vault_address).unwrap();
    assert_eq!(pool.total_accrued, 1_000);
    assert_eq!(pool.total_distributed, 1_000);

    let res = s.yield_distributor.try_claim(&s.alice, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::RewardNothingToClaim.into())));

    // Bob never held shares so has nothing to claim.
    let res = s.yield_distributor.try_claim(&s.bob, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::RewardNothingToClaim.into())));
}

#[test]
fn rewards_split_proportionally_and_settle_on_share_changes() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    s.deposit(&s.bob, 1_000_000);
    s.configure_reward_pool(20, 1_000);
    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &20_000);

    s.warp(100);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000
    );
    assert_eq!(
        s.yield_distributor.get_claimable(&s.vault_address, &s.bob),
        1_000
    );

    // Bob exits at t=100; his shares are settled before total_shares shrinks.
    s.vault.withdraw(&s.bob, &1_000_000, &0);
    assert_eq!(
        s.yield_distributor.get_claimable(&s.vault_address, &s.bob),
        1_000
    );
    assert_eq!(s.yield_distributor.claim(&s.bob, &s.vault_address), 1_000);
    assert_eq!(s.reward_balance(&s.bob), 1_000);

    // Alice now owns 100% of shares, so the full 20/sec accrues to her.
    s.warp(100);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000 + 2_000
    );
    let claimed = s.yield_distributor.claim(&s.alice, &s.vault_address);
    assert_eq!(claimed, 3_000);
    assert_eq!(s.reward_balance(&s.alice), 3_000);
    assert_eq!(
        s.yield_distributor.get_pool_balance(&s.vault_address),
        20_000 - 4_000
    );
    let pool = s.yield_distributor.get_pool(&s.vault_address).unwrap();
    assert_eq!(pool.total_distributed, 4_000);
    assert!(pool.total_distributed <= pool.total_accrued);
    assert!(pool.total_accrued <= pool.total_funded);
    assert_eq!(pool.total_shares, 1_000_000);
}

#[test]
fn accrual_is_capped_by_funding_and_period_end() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);

    // Rate far exceeds funding: only funded amount can ever be accrued.
    s.configure_reward_pool(1_000, 1_000);
    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &500);
    s.warp(1_000);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        500
    );
    assert_eq!(s.yield_distributor.claim(&s.alice, &s.vault_address), 500);
    assert_eq!(s.yield_distributor.get_pool_balance(&s.vault_address), 0);
    let pool = s.yield_distributor.get_pool(&s.vault_address).unwrap();
    assert_eq!(pool.total_accrued, 500);
    assert_eq!(pool.total_distributed, 500);

    s.warp(10_000);
    let res = s.yield_distributor.try_claim(&s.alice, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::RewardNothingToClaim.into())));
}

#[test]
fn accrual_stops_at_period_end() {
    let s = System::new();
    s.deposit(&s.alice, 500_000);

    // Period is 100 seconds, rate 10/sec -> max 1_000 accrued.
    s.configure_reward_pool(10, 100);
    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &10_000);
    s.warp(500);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000
    );
    assert_eq!(s.yield_distributor.claim(&s.alice, &s.vault_address), 1_000);
    s.warp(500);
    let res = s.yield_distributor.try_claim(&s.alice, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::RewardNothingToClaim.into())));
}

#[test]
fn reward_rate_updates_validate_and_accrue_first() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    let now = s.env.ledger().timestamp();
    let stranger = Address::generate(&s.env);

    let res =
        s.yield_distributor
            .try_set_reward_rate(&stranger, &s.vault_address, &5, &(now + 2_000));
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    s.configure_reward_pool(10, 1_000);
    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &10_000);

    let res = s.yield_distributor.try_set_reward_rate(
        &s.yield_admin,
        &s.vault_address,
        &-1,
        &(now + 2_000),
    );
    assert_eq!(res, Err(Ok(Error::InvalidPeriod.into())));
    let res = s.yield_distributor.try_set_reward_rate(
        &s.yield_admin,
        &s.vault_address,
        &5,
        &s.env.ledger().timestamp(),
    );
    assert_eq!(res, Err(Ok(Error::InvalidPeriod.into())));

    s.warp(100);
    let updated = s.yield_distributor.set_reward_rate(
        &s.yield_admin,
        &s.vault_address,
        &30,
        &(s.env.ledger().timestamp() + 1_000),
    );
    assert_eq!(updated.reward_rate, 30);
    // Rewards at the old rate for the first 100 seconds remain accrued.
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000
    );
    s.warp(100);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        1_000 + 3_000
    );
    assert_eq!(s.yield_distributor.claim(&s.alice, &s.vault_address), 4_000);
}

#[test]
fn unconfigured_pool_views_and_errors() {
    let s = System::new();
    s.deposit(&s.alice, 100_000);
    assert!(s.yield_distributor.get_pool(&s.vault_address).is_none());
    assert_eq!(s.yield_distributor.get_pool_balance(&s.vault_address), 0);
    assert_eq!(
        s.yield_distributor
            .get_claimable(&s.vault_address, &s.alice),
        0
    );
    let res = s.yield_distributor.try_claim(&s.alice, &s.vault_address);
    assert_eq!(res, Err(Ok(Error::PoolNotFound.into())));
    let res = s.yield_distributor.try_set_reward_rate(
        &s.yield_admin,
        &s.vault_address,
        &10,
        &(s.env.ledger().timestamp() + 100),
    );
    assert_eq!(res, Err(Ok(Error::PoolNotFound.into())));

    // Deposits and withdrawals still work while no pool is configured.
    assert_eq!(s.deposit(&s.bob, 50_000), 50_000);
    let out = s.vault.withdraw(&s.bob, &50_000, &0);
    assert_eq!(out.assets_out, 50_000);
}
