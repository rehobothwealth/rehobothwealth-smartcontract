use soroban_sdk::testutils::{Address as _, Events as _};
use soroban_sdk::{Address, Event, String};

use access_manager::AdministratorChanged;
use asset_registry::{AssetDisabled, AssetRegistered};
use emergency_manager::{EmergencyActivated, EmergencyDeactivated, VaultPaused};
use fee_manager::FeeConfigUpdated;
use integration_tests::fixture::{System, STRATEGY_ID};
use investment_vault::{
    Deposit, FeeCollected, SharesBurned, SharesMinted, Withdrawal,
    YieldRecorded as VaultYieldRecorded,
};
use rehoboth_shared_types::{RiskLimits, SCALE};
use risk_manager::RiskLimitUpdated;
use strategy_executor::StrategyExecuted;
use strategy_registry::{StrategyActivated, StrategyDeactivated, StrategyRegistered};
use vault_factory::{VaultActivated, VaultCreated, VaultDeactivated};
use yield_distributor::{
    RewardClaimed, RewardPoolConfigured, YieldRecorded as DistributorYieldRecorded,
};

fn emitted(s: &System, contract: &Address, expected: &soroban_sdk::xdr::ContractEvent) -> bool {
    s.env
        .events()
        .all()
        .filter_by_contract(contract)
        .events()
        .iter()
        .any(|event| event == expected)
}

#[test]
fn vault_factory_and_lifecycle_events() {
    let s = System::new();

    // VaultCreated: deploy a second vault over a new asset and check its event.
    let other_asset = s
        .env
        .register_stellar_asset_contract_v2(s.admin.clone())
        .address();
    let decimals = soroban_sdk::token::TokenClient::new(&s.env, &other_asset).decimals();
    s.asset_registry.register_asset(
        &s.asset_admin,
        &other_asset,
        &String::from_str(&s.env, "EURC"),
        &decimals,
    );
    let name = String::from_str(&s.env, "Rehoboth EURC Vault");
    let symbol = String::from_str(&s.env, "rwEURC");
    let record = s
        .factory
        .create_vault(&s.vault_manager, &other_asset, &name, &symbol);
    let created = VaultCreated {
        vault: record.vault.clone(),
        asset: other_asset.clone(),
        share_token: record.share_token.clone(),
        name: name.clone(),
        symbol: symbol.clone(),
        created_at: s.env.ledger().timestamp(),
    };
    assert!(emitted(
        &s,
        &s.factory_id,
        &created.to_xdr(&s.env, &s.factory_id)
    ));

    // VaultDeactivated / VaultActivated.
    let now = s.env.ledger().timestamp();
    s.factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &false);
    let deactivated = VaultDeactivated {
        vault: s.vault_address.clone(),
        deactivated_by: s.vault_manager.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.factory_id,
        &deactivated.to_xdr(&s.env, &s.factory_id)
    ));
    s.factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &true);
    let activated = VaultActivated {
        vault: s.vault_address.clone(),
        activated_by: s.vault_manager.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.factory_id,
        &activated.to_xdr(&s.env, &s.factory_id)
    ));

    // VaultPaused from EmergencyManager.
    let reason = String::from_str(&s.env, "incident");
    s.emergency
        .pause_vault(&s.emergency_admin, &s.vault_address, &reason);
    let paused = VaultPaused {
        vault: s.vault_address.clone(),
        paused_by: s.emergency_admin.clone(),
        reason: reason.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.emergency_id,
        &paused.to_xdr(&s.env, &s.emergency_id)
    ));
    s.emergency.unpause_vault(&s.admin, &s.vault_address);
}

#[test]
fn deposit_and_withdrawal_events() {
    let s = System::new();
    let now = s.env.ledger().timestamp();
    let shares = s.deposit(&s.alice, 250_000);
    assert_eq!(shares, 250_000);

    let deposit = Deposit {
        user: s.alice.clone(),
        asset: s.asset.clone(),
        amount: 250_000,
        shares,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &deposit.to_xdr(&s.env, &s.vault_address)
    ));
    let minted = SharesMinted {
        user: s.alice.clone(),
        shares,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &minted.to_xdr(&s.env, &s.vault_address)
    ));

    let out = s.vault.withdraw(&s.alice, &100_000, &0);
    assert_eq!(out.assets_out, 100_000);
    let withdrawal = Withdrawal {
        user: s.alice.clone(),
        asset: s.asset.clone(),
        shares: 100_000,
        assets_out: 100_000,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &withdrawal.to_xdr(&s.env, &s.vault_address)
    ));
    let burned = SharesBurned {
        user: s.alice.clone(),
        shares: 100_000,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &burned.to_xdr(&s.env, &s.vault_address)
    ));
}

#[test]
fn strategy_registry_and_executor_events() {
    let s = System::new();
    let adapter2 = s.env.register(
        rehoboth_test_utils::MockStrategyAdapter,
        (s.executor_id.clone(), s.asset.clone(), s.admin.clone()),
    );
    let name = String::from_str(&s.env, "Second Strategy");
    let record = s.strategy_registry.register_strategy(
        &s.strategy_manager,
        &name,
        &adapter2,
        &s.asset,
        &3_000u32,
    );
    let registered = StrategyRegistered {
        strategy_id: record.id,
        adapter: adapter2.clone(),
        name: name.clone(),
        asset: s.asset.clone(),
        max_allocation_bps: 3_000,
        registered_at: s.env.ledger().timestamp(),
    };
    assert!(emitted(
        &s,
        &s.strategy_registry_id,
        &registered.to_xdr(&s.env, &s.strategy_registry_id)
    ));
    let now = s.env.ledger().timestamp();
    s.strategy_registry
        .set_strategy_active(&s.strategy_manager, &record.id, &false);
    let deactivated = StrategyDeactivated {
        strategy_id: record.id,
        deactivated_by: s.strategy_manager.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.strategy_registry_id,
        &deactivated.to_xdr(&s.env, &s.strategy_registry_id)
    ));
    s.strategy_registry
        .set_strategy_active(&s.strategy_manager, &record.id, &true);
    let activated = StrategyActivated {
        strategy_id: record.id,
        activated_by: s.strategy_manager.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.strategy_registry_id,
        &activated.to_xdr(&s.env, &s.strategy_registry_id)
    ));

    // StrategyExecuted: allocate, recall, harvest.
    s.deposit(&s.alice, 1_000_000);
    s.vault
        .allocate_to_strategy(&s.operator, &STRATEGY_ID, &200_000);
    let alloc_event = StrategyExecuted {
        vault: s.vault_address.clone(),
        strategy_id: STRATEGY_ID,
        action: 1,
        asset: s.asset.clone(),
        requested_amount: 200_000,
        actual_amount: 200_000,
        value_after: 200_000,
    };
    assert!(emitted(
        &s,
        &s.executor_id,
        &alloc_event.to_xdr(&s.env, &s.executor_id)
    ));

    s.vault
        .recall_from_strategy(&s.operator, &STRATEGY_ID, &50_000, &50_000);
    let recall_event = StrategyExecuted {
        vault: s.vault_address.clone(),
        strategy_id: STRATEGY_ID,
        action: 2,
        asset: s.asset.clone(),
        requested_amount: 50_000,
        actual_amount: 50_000,
        value_after: 150_000,
    };
    assert!(emitted(
        &s,
        &s.executor_id,
        &recall_event.to_xdr(&s.env, &s.executor_id)
    ));

    s.credit_strategy_yield(&s.vault_address, 10_000);
    s.vault.harvest_strategy(&s.operator, &STRATEGY_ID);
    let harvest_event = StrategyExecuted {
        vault: s.vault_address.clone(),
        strategy_id: STRATEGY_ID,
        action: 3,
        asset: s.asset.clone(),
        requested_amount: 0,
        actual_amount: 10_000,
        value_after: 150_000,
    };
    assert!(emitted(
        &s,
        &s.executor_id,
        &harvest_event.to_xdr(&s.env, &s.executor_id)
    ));
    let yield_event = VaultYieldRecorded {
        strategy_id: STRATEGY_ID,
        asset: s.asset.clone(),
        profit: 10_000,
        value_after: 150_000,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &yield_event.to_xdr(&s.env, &s.vault_address)
    ));
}

#[test]
fn fee_manager_and_fee_collected_events() {
    let s = System::new();
    s.fee
        .set_fee_config(&s.fee_admin, &200, &1_000, &s.fee_recipient);
    let fee_config = FeeConfigUpdated {
        fee_recipient: s.fee_recipient.clone(),
        management_fee_bps: 200,
        performance_fee_bps: 1_000,
        updated_by: s.fee_admin.clone(),
    };
    assert!(emitted(
        &s,
        &s.fee_id,
        &fee_config.to_xdr(&s.env, &s.fee_id)
    ));

    // Management fee accrual: 1M assets for one year at 200 bps = 20_000.
    s.set_fees(100, 0);
    s.deposit(&s.alice, 1_000_000);
    let warp_seconds = 31_536_000u64;
    s.warp(warp_seconds);
    let fee_assets = s.fee.quote_management_fee(&1_000_000, &warp_seconds);
    assert_eq!(fee_assets, 10_000);
    let fee_shares = (1_000_000 * fee_assets) / (1_000_000 - fee_assets);
    assert_eq!(fee_shares, 10_101);

    // The next state-changing call accrues and mints the management fee.
    s.deposit(&s.bob, 100_000);
    let collected = FeeCollected {
        fee_kind: 1,
        recipient: s.fee_recipient.clone(),
        asset: s.asset.clone(),
        fee_assets,
        shares: fee_shares,
        timestamp: s.env.ledger().timestamp(),
    };
    assert!(emitted(
        &s,
        &s.vault_address,
        &collected.to_xdr(&s.env, &s.vault_address)
    ));
    assert_eq!(s.share.balance(&s.fee_recipient), fee_shares);

    // Performance fee accrual: 1,000 bps on a 20_000 gain = 2_000 assets.
    let p = System::new();
    p.set_fees(0, 1_000);
    p.deposit(&p.alice, 1_000_000);
    p.vault
        .allocate_to_strategy(&p.operator, &STRATEGY_ID, &200_000);
    p.credit_strategy_yield(&p.vault_address, 20_000);
    p.vault.harvest_strategy(&p.operator, &STRATEGY_ID);
    let performance_fee_assets = 2_000i128;
    let performance_shares =
        (1_000_000 * performance_fee_assets) / (1_020_000 - performance_fee_assets);
    assert_eq!(performance_shares, 1_964);
    let collected_perf = FeeCollected {
        fee_kind: 2,
        recipient: p.fee_recipient.clone(),
        asset: p.asset.clone(),
        fee_assets: performance_fee_assets,
        shares: performance_shares,
        timestamp: p.env.ledger().timestamp(),
    };
    assert!(emitted(
        &p,
        &p.vault_address,
        &collected_perf.to_xdr(&p.env, &p.vault_address)
    ));
    assert_eq!(p.share.balance(&p.fee_recipient), performance_shares);
    let info = p.vault.get_vault_info();
    assert_eq!(info.high_water_mark, (1_020_000 * SCALE) / 1_000_000);
}

#[test]
fn yield_distributor_events() {
    let s = System::new();
    s.deposit(&s.alice, 1_000_000);
    let now = s.env.ledger().timestamp();
    let period_end = now + 1_000;
    s.yield_distributor.configure_pool(
        &s.yield_admin,
        &s.vault_address,
        &s.share_token_address,
        &s.reward_asset,
        &10,
        &period_end,
    );
    let configured = RewardPoolConfigured {
        vault: s.vault_address.clone(),
        reward_asset: s.reward_asset.clone(),
        reward_rate: 10,
        period_end,
    };
    assert!(emitted(
        &s,
        &s.yield_id,
        &configured.to_xdr(&s.env, &s.yield_id)
    ));

    s.yield_distributor
        .fund_pool(&s.yield_admin, &s.vault_address, &10_000);
    let funded = DistributorYieldRecorded {
        vault: s.vault_address.clone(),
        reward_asset: s.reward_asset.clone(),
        amount: 10_000,
        total_funded: 10_000,
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.yield_id,
        &funded.to_xdr(&s.env, &s.yield_id)
    ));

    s.warp(100);
    let claimed = s.yield_distributor.claim(&s.alice, &s.vault_address);
    assert_eq!(claimed, 1_000);
    let claim_event = RewardClaimed {
        vault: s.vault_address.clone(),
        user: s.alice.clone(),
        reward_asset: s.reward_asset.clone(),
        amount: 1_000,
    };
    assert!(emitted(
        &s,
        &s.yield_id,
        &claim_event.to_xdr(&s.env, &s.yield_id)
    ));
}

#[test]
fn governance_risk_asset_and_emergency_events() {
    let s = System::new();
    let asset = s
        .env
        .register_stellar_asset_contract_v2(s.admin.clone())
        .address();
    let decimals = soroban_sdk::token::TokenClient::new(&s.env, &asset).decimals();
    let symbol = String::from_str(&s.env, "TUSD");
    s.asset_registry
        .register_asset(&s.asset_admin, &asset, &symbol, &decimals);
    let registered = AssetRegistered {
        asset: asset.clone(),
        symbol,
        decimals,
        registered_at: s.env.ledger().timestamp(),
    };
    assert!(emitted(
        &s,
        &s.asset_registry_id,
        &registered.to_xdr(&s.env, &s.asset_registry_id)
    ));
    s.asset_registry.disable_asset(&s.asset_admin, &asset);
    let disabled = AssetDisabled {
        asset: asset.clone(),
    };
    assert!(emitted(
        &s,
        &s.asset_registry_id,
        &disabled.to_xdr(&s.env, &s.asset_registry_id)
    ));

    let limits: RiskLimits = RiskLimits {
        max_single_deposit: 1_000_000,
        ..System::default_limits()
    };
    s.risk.set_limits(&s.risk_admin, &limits);
    let risk_event = RiskLimitUpdated {
        update_kind: 1,
        updated_by: s.risk_admin.clone(),
        limits: limits.clone(),
    };
    assert!(emitted(
        &s,
        &s.risk_id,
        &risk_event.to_xdr(&s.env, &s.risk_id)
    ));

    let reason = String::from_str(&s.env, "emergency");
    let now = s.env.ledger().timestamp();
    s.emergency.activate_emergency(&s.emergency_admin, &reason);
    let activated = EmergencyActivated {
        activated_by: s.emergency_admin.clone(),
        reason: reason.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.emergency_id,
        &activated.to_xdr(&s.env, &s.emergency_id)
    ));
    s.emergency.deactivate_emergency(&s.admin);
    let deactivated = EmergencyDeactivated {
        deactivated_by: s.admin.clone(),
        timestamp: now,
    };
    assert!(emitted(
        &s,
        &s.emergency_id,
        &deactivated.to_xdr(&s.env, &s.emergency_id)
    ));

    let new_admin = Address::generate(&s.env);
    s.access.propose_admin(&s.admin, &new_admin);
    s.access.accept_admin(&new_admin);
    let admin_changed = AdministratorChanged {
        new_admin: new_admin.clone(),
        old_admin: Some(s.admin.clone()),
    };
    assert!(emitted(
        &s,
        &s.access_id,
        &admin_changed.to_xdr(&s.env, &s.access_id)
    ));
}
