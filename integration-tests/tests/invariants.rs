use integration_tests::fixture::{System, STRATEGY_ID, USER_FUNDS};
use rehoboth_shared_types::SCALE;

fn assert_vault_invariants(s: &System) {
    let info = s.vault.get_vault_info();
    assert_eq!(info.total_assets, info.idle_assets + info.total_deployed);
    assert_eq!(info.idle_assets, s.token_balance(&s.vault_address));
    assert_eq!(
        info.total_deployed,
        s.vault.get_strategy_position(&STRATEGY_ID)
    );
    assert_eq!(info.total_shares, s.share.total_supply());
    assert_eq!(info.total_shares, s.vault.get_total_shares());
    let user_sum =
        s.share.balance(&s.alice) + s.share.balance(&s.bob) + s.share.balance(&s.fee_recipient);
    assert_eq!(info.total_shares, user_sum);
    assert!(info.total_assets >= 0);
    assert!(info.total_shares >= 0);
    if info.total_shares > 0 {
        assert_eq!(
            info.share_price,
            (info.total_assets * SCALE) / info.total_shares
        );
    } else {
        assert_eq!(info.share_price, 0);
    }

    if let Some(pool) = s.yield_distributor.get_pool(&s.vault_address) {
        assert_eq!(pool.total_shares, info.total_shares);
        assert!(pool.total_accrued <= pool.total_funded);
        assert!(pool.total_distributed <= pool.total_accrued);
        assert_eq!(
            s.yield_distributor.get_pool_balance(&s.vault_address),
            pool.total_funded - pool.total_distributed
        );
    }
}

fn assert_asset_conservation(s: &System, minted_yield: i128) {
    let total = s.token_balance(&s.alice)
        + s.token_balance(&s.bob)
        + s.token_balance(&s.vault_address)
        + s.token_balance(&s.adapter_id)
        + s.token_balance(&s.fee_recipient);
    assert_eq!(total, 2 * USER_FUNDS + minted_yield);
}

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 16
}

#[test]
fn accounting_and_conservation_invariants_across_action_sequence() {
    let s = System::new();
    s.set_fees(100, 1_000);
    s.configure_reward_pool(5, 10_000_000);

    let mut state: u64 = 0x1234_5678_9abc_def0;
    let mut minted_yield: i128 = 0;

    assert_vault_invariants(&s);
    assert_eq!(s.deposit(&s.alice, 500_000), 500_000);
    assert_vault_invariants(&s);

    for step in 0..80u32 {
        let action = next(&mut state) % 10;
        let info = s.vault.get_vault_info();
        match action {
            0 | 1 => {
                let user = if action == 0 { &s.alice } else { &s.bob };
                let amount = 10_000 + (next(&mut state) % 150_000) as i128;
                let shares = s.vault.deposit(user, &amount, &0);
                assert!(shares > 0);
            }
            2 | 3 => {
                let user = if action == 2 { &s.alice } else { &s.bob };
                let balance = s.share.balance(user);
                if balance > 0 {
                    let max = if balance < 60_000 { balance } else { 60_000 };
                    let shares = 1 + (next(&mut state) % max as u64) as i128;
                    let out = s.vault.withdraw(user, &shares, &0);
                    assert!(out.assets_out > 0);
                }
            }
            4 => {
                let position = s.vault.get_strategy_position(&STRATEGY_ID);
                let max_exposure = (info.total_assets * 2_500) / 10_000;
                let mut amount = 10_000 + (next(&mut state) % 20_000) as i128;
                if info.idle_assets / 3 < amount {
                    amount = info.idle_assets / 3;
                }
                if amount > 0 && info.idle_assets >= amount && position + amount <= max_exposure {
                    let value = s
                        .vault
                        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &amount);
                    assert!(value >= amount);
                }
            }
            5 => {
                let position = s.vault.get_strategy_position(&STRATEGY_ID);
                if position > 0 {
                    let mut amount = 10_000 + (next(&mut state) % 20_000) as i128;
                    if position < amount {
                        amount = position;
                    }
                    let received =
                        s.vault
                            .recall_from_strategy(&s.operator, &STRATEGY_ID, &amount, &0);
                    assert!(received > 0);
                }
            }
            6 => {
                let position = s.vault.get_strategy_position(&STRATEGY_ID);
                let warp = 1_000 + next(&mut state) % 50_000;
                s.warp(warp);
                if position > 0 {
                    let yield_amount = 1 + (next(&mut state) % 5_000) as i128;
                    let credited = s.credit_strategy_yield(&s.vault_address, yield_amount);
                    minted_yield += yield_amount;
                    assert_eq!(credited, yield_amount);
                    let profit = s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);
                    assert_eq!(profit, yield_amount);
                }
            }
            7 => {
                let user = if next(&mut state).is_multiple_of(2) {
                    &s.alice
                } else {
                    &s.bob
                };
                let claimable = s.yield_distributor.get_claimable(&s.vault_address, user);
                if claimable > 0 {
                    let claimed = s.yield_distributor.claim(user, &s.vault_address);
                    assert_eq!(claimed, claimable);
                }
            }
            8 => {
                let amount = 1_000 + (next(&mut state) % 4_000) as i128;
                s.yield_distributor
                    .fund_pool(&s.yield_admin, &s.vault_address, &amount);
            }
            _ => {
                s.warp(500 + next(&mut state) % 20_000);
            }
        }
        let _ = step;
        assert_vault_invariants(&s);
        assert_asset_conservation(&s, minted_yield);
    }

    // Full exit for every share holder leaves no stranded accounting.
    let alice_shares = s.share.balance(&s.alice);
    if alice_shares > 0 {
        s.vault.withdraw(&s.alice, &alice_shares, &0);
    }
    let bob_shares = s.share.balance(&s.bob);
    if bob_shares > 0 {
        s.vault.withdraw(&s.bob, &bob_shares, &0);
    }
    let fee_shares = s.share.balance(&s.fee_recipient);
    if fee_shares > 0 {
        s.vault.withdraw(&s.fee_recipient, &fee_shares, &0);
    }

    let final_info = s.vault.get_vault_info();
    assert_eq!(final_info.total_shares, 0);
    assert_eq!(final_info.total_assets, 0);
    assert_eq!(final_info.idle_assets, 0);
    assert_eq!(final_info.total_deployed, 0);
    // The strategy remains recorded as a known strategy with a zero position.
    assert_eq!(final_info.strategy_count, 1);
    assert_eq!(s.token_balance(&s.vault_address), 0);
    assert_eq!(s.token_balance(&s.adapter_id), 0);
    assert_vault_invariants(&s);
    assert_asset_conservation(&s, minted_yield);
}

#[test]
fn no_user_can_receive_more_than_vault_holds() {
    let s = System::new();
    s.deposit(&s.alice, 123_457);
    s.deposit(&s.bob, 987_653);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    s.credit_strategy_yield(&s.vault_address, 77_777);
    s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);

    let info = s.vault.get_vault_info();
    let alice_shares = s.share.balance(&s.alice);
    let expected_alice = (alice_shares * info.total_assets) / info.total_shares;
    let out = s.vault.withdraw(&s.alice, &alice_shares, &0);
    assert_eq!(out.assets_out, expected_alice);
    let info_after = s.vault.get_vault_info();
    let bob_shares = s.share.balance(&s.bob);
    assert_eq!(bob_shares, info_after.total_shares);
    let out_bob = s.vault.withdraw(&s.bob, &bob_shares, &0);
    assert_eq!(out_bob.assets_out, info_after.total_assets);
    assert_eq!(out_bob.assets_out, info.total_assets - expected_alice);
    assert_eq!(s.vault.get_total_assets(), 0);
}
