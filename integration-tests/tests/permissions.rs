use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, String};

use integration_tests::fixture::{System, STRATEGY_ID};
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::{RiskLimits, Role};

#[test]
fn role_management_and_admin_transfers_are_protected() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let target = Address::generate(&s.env);

    let res = s.access.try_grant_role(&stranger, &Role::Operator, &target);
    assert_eq!(res, Err(Ok(Error::Unauthorized.into())));

    // Admin cannot renounce the Admin role.
    let res = s.access.try_renounce_role(&s.admin, &Role::Admin);
    assert_eq!(res, Err(Ok(Error::InvalidRole.into())));

    s.access.grant_role(&s.admin, &Role::Operator, &target);
    assert!(s.access.has_role(&target, &Role::Operator));
    s.access.revoke_role(&s.admin, &Role::Operator, &target);
    assert!(!s.access.has_role(&target, &Role::Operator));

    let res = s.access.try_renounce_role(&stranger, &Role::Operator);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    // Pending admin transfer can be cancelled and stays inactive until accepted.
    s.access.propose_admin(&s.admin, &target);
    s.access.cancel_admin_transfer(&s.admin);
    assert_eq!(s.access.get_pending_admin(), None);
    let res = s.access.try_accept_admin(&target);
    assert_eq!(res, Err(Ok(Error::NoPendingAdmin.into())));
    assert_eq!(s.access.get_admin(), s.admin);
}

#[test]
fn admin_only_contracts_reject_non_admins() {
    let s = System::new();
    let stranger = Address::generate(&s.env);

    let res = s.emergency.try_deactivate_emergency(&s.emergency_admin);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.risk.try_clear_emergency_override(&s.emergency_admin);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.executor.try_set_vault_factory(&stranger, &s.factory_id);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
}

#[test]
fn asset_registry_requires_role_and_validates_duplicates() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let res = s.asset_registry.try_disable_asset(&stranger, &s.asset);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.asset_registry.try_register_asset(
        &s.asset_admin,
        &s.asset,
        &String::from_str(&s.env, "DUP"),
        &7,
    );
    assert_eq!(res, Err(Ok(Error::AssetAlreadyRegistered.into())));

    let res = s.asset_registry.try_register_asset(
        &s.asset_admin,
        &Address::generate(&s.env),
        &String::from_str(&s.env, ""),
        &7,
    );
    assert_eq!(res, Err(Ok(Error::InvalidSymbol.into())));

    let info = s.asset_registry.disable_asset(&s.asset_admin, &s.asset);
    assert!(!info.enabled);
    assert!(!s.asset_registry.is_supported(&s.asset));
    let res = s.asset_registry.try_disable_asset(&s.asset_admin, &s.asset);
    assert_eq!(res, Err(Ok(Error::AssetDisabled.into())));
    let info = s.asset_registry.enable_asset(&s.asset_admin, &s.asset);
    assert!(info.enabled);
    let res = s.asset_registry.try_enable_asset(&s.asset_admin, &s.asset);
    assert_eq!(res, Err(Ok(Error::InvalidState.into())));

    let missing = Address::generate(&s.env);
    let res = s.asset_registry.try_disable_asset(&s.asset_admin, &missing);
    assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));
}

#[test]
fn fee_manager_requires_role_and_enforces_caps() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    assert_eq!(s.fee.max_management_fee_bps(), 200);
    assert_eq!(s.fee.max_performance_fee_bps(), 2_000);
    let config = s.fee.get_fee_config();
    assert_eq!(config.management_fee_bps, 0);
    assert_eq!(config.performance_fee_bps, 0);
    assert_eq!(config.fee_recipient, s.fee_recipient);
    assert_eq!(s.fee.quote_management_fee(&1_000_000, &31_536_000), 0);
    assert_eq!(s.fee.quote_performance_fee(&10_000), 0);

    let res = s
        .fee
        .try_set_fee_config(&stranger, &100, &1_000, &s.fee_recipient);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let res = s
        .fee
        .try_set_fee_config(&s.fee_admin, &201, &1_000, &s.fee_recipient);
    assert_eq!(res, Err(Ok(Error::FeeTooHigh.into())));
    let res = s
        .fee
        .try_set_fee_config(&s.fee_admin, &100, &2_001, &s.fee_recipient);
    assert_eq!(res, Err(Ok(Error::FeeTooHigh.into())));

    let updated = s
        .fee
        .set_fee_config(&s.fee_admin, &200, &2_000, &s.fee_recipient);
    assert_eq!(updated.management_fee_bps, 200);
    assert_eq!(updated.performance_fee_bps, 2_000);
    // 2% annual management fee on 1,000,000 for one year.
    assert_eq!(s.fee.quote_management_fee(&1_000_000, &31_536_000), 20_000);
    // 20% performance fee on 10,000 gain.
    assert_eq!(s.fee.quote_performance_fee(&10_000), 2_000);

    let res = s.fee.try_set_fee_recipient(&stranger, &s.treasury);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let updated = s.fee.set_fee_recipient(&s.fee_admin, &s.treasury);
    assert_eq!(updated.fee_recipient, s.treasury);
}

#[test]
fn risk_manager_limits_and_emergency_override_permissions() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let base = s.risk.get_base_limits();
    assert_eq!(base, System::default_limits());

    let res = s.risk.try_set_limits(&stranger, &base);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let mut invalid = base.clone();
    invalid.max_strategy_exposure_bps = 10_001;
    let res = s.risk.try_set_limits(&s.risk_admin, &invalid);
    assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));

    let mut updated = base.clone();
    updated.max_single_deposit = 100_000;
    updated.max_strategy_exposure_bps = 1_000;
    s.risk.set_limits(&s.risk_admin, &updated);
    assert_eq!(s.risk.get_effective_limits(), updated);

    // Emergency admin may tighten only.
    let res = s
        .risk
        .try_set_emergency_override(&stranger, &RiskLimits { ..base.clone() });
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let mut looser = RiskLimits {
        max_single_deposit: 200_000,
        max_user_deposit: 0,
        max_vault_total_assets: 0,
        max_single_withdrawal: 0,
        max_single_allocation: 0,
        max_strategy_exposure_bps: 500,
        max_total_exposure_bps: 7_500,
        max_slippage_bps: 500,
    };
    let res = s
        .risk
        .try_set_emergency_override(&s.emergency_admin, &looser);
    assert_eq!(res, Err(Ok(Error::EmergencyOverrideInvalid.into())));

    looser.max_single_deposit = 50_000;
    let effective = s.risk.set_emergency_override(&s.emergency_admin, &looser);
    assert_eq!(effective.max_single_deposit, 50_000);
    assert_eq!(effective.max_strategy_exposure_bps, 500);
    assert_eq!(s.risk.get_base_limits().max_single_deposit, 100_000);
    assert!(s.risk.get_emergency_override().is_some());

    let res = s.risk.try_clear_emergency_override(&s.emergency_admin);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let cleared = s.risk.clear_emergency_override(&s.admin);
    assert_eq!(cleared, updated);
    assert!(s.risk.get_emergency_override().is_none());
    let res = s.risk.try_clear_emergency_override(&s.admin);
    assert_eq!(res, Err(Ok(Error::NoEmergencyActive.into())));
}

#[test]
fn strategy_registry_requires_roles_and_valid_inputs() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let name = String::from_str(&s.env, "Unauthorized");
    let res = s.strategy_registry.try_register_strategy(
        &stranger,
        &name,
        &s.adapter_id,
        &s.asset,
        &1_000u32,
    );
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let res = s.strategy_registry.try_register_strategy(
        &s.strategy_manager,
        &name,
        &s.adapter_id,
        &s.asset,
        &10_001u32,
    );
    assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));
    let res = s.strategy_registry.try_register_strategy(
        &s.strategy_manager,
        &name,
        &s.asset,
        &s.asset,
        &1_000u32,
    );
    assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
    let res = s.strategy_registry.try_register_strategy(
        &s.strategy_manager,
        &name,
        &s.adapter_id,
        &Address::generate(&s.env),
        &1_000u32,
    );
    assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));

    let res = s
        .strategy_registry
        .try_set_strategy_active(&stranger, &STRATEGY_ID, &false);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    let res = s
        .strategy_registry
        .try_set_strategy_active(&s.strategy_manager, &99, &false);
    assert_eq!(res, Err(Ok(Error::StrategyNotFound.into())));
    let res = s.strategy_registry.try_update_max_allocation(
        &s.strategy_manager,
        &STRATEGY_ID,
        &10_001u32,
    );
    assert_eq!(res, Err(Ok(Error::InvalidLimit.into())));

    let updated =
        s.strategy_registry
            .update_max_allocation(&s.strategy_manager, &STRATEGY_ID, &3_000u32);
    assert_eq!(updated.max_allocation_bps, 3_000);
    assert_eq!(s.strategy_registry.get_strategy_count(), 1);
}

#[test]
fn factory_and_vault_share_token_enforce_authority() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let res = s.factory.try_create_vault(
        &stranger,
        &s.asset,
        &String::from_str(&s.env, "Nope"),
        &String::from_str(&s.env, "NOPE"),
    );
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    // Share token transfers/approvals are disabled.
    s.deposit(&s.alice, 100_000);
    let res = s.share.try_transfer(&s.alice, &s.bob, &10);
    assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
    let res = s.share.try_transfer_from(&s.alice, &s.alice, &s.bob, &10);
    assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
    let res = s.share.try_approve(&s.alice, &s.bob, &10, &100u32);
    assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
    let res = s.share.try_burn(&s.alice, &10);
    assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
    let res = s.share.try_burn_from(&s.alice, &s.alice, &10);
    assert_eq!(res, Err(Ok(Error::TransferDisabled.into())));
    assert_eq!(s.share.allowance(&s.alice, &s.bob), 0);
    assert_eq!(s.share.balance(&s.alice), 100_000);

    // Direct share mint/burn requires vault authorization.
    s.env.mock_auths(&[]);
    let res = s.share.try_mint(&s.alice, &10);
    assert!(res.is_err());
    let res = s.share.try_burn_from_vault(&s.alice, &10);
    assert!(res.is_err());
    let res = s.vault.try_set_active(&false);
    assert!(res.is_err());
    let res = s.vault.try_deposit(&s.alice, &10, &0);
    assert!(res.is_err());
    let res = s.vault.try_withdraw(&s.alice, &10, &0);
    assert!(res.is_err());
    s.env.mock_all_auths();
    assert_eq!(s.share.balance(&s.alice), 100_000);
    assert!(s.vault.is_active());
}

#[test]
fn revoked_vault_manager_loses_access() {
    let s = System::new();
    s.access
        .revoke_role(&s.admin, &Role::VaultManager, &s.vault_manager);
    assert!(!s.access.has_role(&s.vault_manager, &Role::VaultManager));
    let res = s
        .factory
        .try_set_vault_active(&s.vault_manager, &s.vault_address, &false);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
    s.access
        .grant_role(&s.admin, &Role::VaultManager, &s.vault_manager);
    assert!(s.access.has_role(&s.vault_manager, &Role::VaultManager));
}
