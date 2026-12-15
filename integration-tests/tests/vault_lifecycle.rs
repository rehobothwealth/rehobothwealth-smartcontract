use soroban_sdk::testutils::Address as _;
use soroban_sdk::token::TokenClient;
use soroban_sdk::{Address, String};

use integration_tests::fixture::System;
use rehoboth_contract_errors::Error;
use rehoboth_shared_types::Role;

#[test]
fn factory_deploys_and_registers_vault() {
    let s = System::new();
    assert_eq!(s.factory.get_vault_count(), 1);
    assert!(s.factory.is_registered_vault(&s.vault_address));
    assert_eq!(
        s.factory.get_vault_by_asset(&s.asset),
        Some(s.vault_address.clone())
    );
    let record = s
        .factory
        .get_vault_record(&s.vault_address)
        .expect("vault record");
    assert_eq!(record.vault, s.vault_address);
    assert_eq!(record.share_token, s.share_token_address);
    assert_eq!(record.asset, s.asset);
    assert_eq!(record.name, String::from_str(&s.env, "Rehoboth USDC Vault"));
    assert_eq!(record.symbol, String::from_str(&s.env, "rwUSDC"));
    assert!(record.active);
    assert_eq!(record.created_at, s.env.ledger().timestamp());

    let vaults = s.factory.get_vaults(&0, &10);
    assert_eq!(vaults.len(), 1);
    assert_eq!(vaults.get(0), Some(s.vault_address.clone()));

    let info = s.vault.get_vault_info();
    assert_eq!(info.vault, s.vault_address);
    assert_eq!(info.factory, s.factory_id);
    assert_eq!(info.asset, s.asset);
    assert_eq!(info.share_token, s.share_token_address);
    assert!(info.active);
    assert_eq!(info.total_assets, 0);
    assert_eq!(info.total_shares, 0);

    let token = TokenClient::new(&s.env, &s.share_token_address);
    assert_eq!(
        token.decimals(),
        TokenClient::new(&s.env, &s.asset).decimals()
    );
    assert_eq!(
        token.name(),
        String::from_str(&s.env, "Rehoboth USDC Vault")
    );
    assert_eq!(token.symbol(), String::from_str(&s.env, "rwUSDC"));
    assert_eq!(token.balance(&s.alice), 0);
}

#[test]
fn second_vault_requires_a_different_asset() {
    let s = System::new();
    let res = s.factory.try_create_vault(
        &s.vault_manager,
        &s.asset,
        &String::from_str(&s.env, "Duplicate"),
        &String::from_str(&s.env, "DUP"),
    );
    assert_eq!(res, Err(Ok(Error::VaultAlreadyRegistered.into())));

    let other_asset = s
        .env
        .register_stellar_asset_contract_v2(s.admin.clone())
        .address();
    let decimals = TokenClient::new(&s.env, &other_asset).decimals();
    s.asset_registry.register_asset(
        &s.asset_admin,
        &other_asset,
        &String::from_str(&s.env, "EURC"),
        &decimals,
    );
    let record = s.factory.create_vault(
        &s.vault_manager,
        &other_asset,
        &String::from_str(&s.env, "Rehoboth EURC Vault"),
        &String::from_str(&s.env, "rwEURC"),
    );
    assert_eq!(s.factory.get_vault_count(), 2);
    assert_eq!(
        s.factory.get_vault_by_asset(&other_asset),
        Some(record.vault.clone())
    );
    let info = s
        .factory
        .get_vault_record(&record.vault)
        .expect("second record");
    assert_eq!(info.asset, other_asset);
    assert!(info.active);
}

#[test]
fn factory_activate_deactivate_lifecycle() {
    let s = System::new();
    s.deposit(&s.alice, 200_000);

    let deactivated = s
        .factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &false);
    assert!(!deactivated.active);
    assert!(!s.vault.is_active());
    assert!(!s.factory.get_vault_record(&s.vault_address).unwrap().active);
    assert!(s.factory.is_registered_vault(&s.vault_address));

    let res = s.vault.try_deposit(&s.alice, &10_000, &0);
    assert_eq!(res, Err(Ok(Error::VaultInactive.into())));
    let res = s.vault.try_allocate_to_strategy(&s.operator, &1, &10_000);
    assert_eq!(res, Err(Ok(Error::VaultInactive.into())));

    // Deactivation never blocks exits.
    let out = s.vault.withdraw(&s.alice, &100_000, &0);
    assert_eq!(out.assets_out, 100_000);

    let res = s
        .factory
        .try_set_vault_active(&s.vault_manager, &s.vault_address, &false);
    assert_eq!(res, Err(Ok(Error::InvalidState.into())));

    let activated = s
        .factory
        .set_vault_active(&s.vault_manager, &s.vault_address, &true);
    assert!(activated.active);
    assert!(s.vault.is_active());
    assert_eq!(s.deposit(&s.alice, 50_000), 50_000);
}

#[test]
fn factory_set_vault_active_requires_role_and_known_vault() {
    let s = System::new();
    let stranger = Address::generate(&s.env);
    let res = s
        .factory
        .try_set_vault_active(&stranger, &s.vault_address, &false);
    assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

    let missing = Address::generate(&s.env);
    let res = s
        .factory
        .try_set_vault_active(&s.vault_manager, &missing, &false);
    assert_eq!(res, Err(Ok(Error::VaultNotFound.into())));
}

#[test]
fn only_factory_can_change_vault_active_flag() {
    let s = System::new();
    s.env.mock_auths(&[]);
    let res = s.vault.try_set_active(&false);
    assert!(res.is_err());
    s.env.mock_all_auths();
    assert!(s.vault.is_active());
}

#[test]
fn role_grants_and_admin_transfer_work_end_to_end() {
    let s = System::new();
    assert!(s.access.has_role(&s.vault_manager, &Role::VaultManager));
    assert_eq!(s.access.get_admin(), s.admin);

    let new_admin = Address::generate(&s.env);
    s.access.propose_admin(&s.admin, &new_admin);
    assert_eq!(s.access.get_pending_admin(), Some(new_admin.clone()));
    s.access.accept_admin(&new_admin);
    assert_eq!(s.access.get_admin(), new_admin);
    assert_eq!(s.access.get_pending_admin(), None);
    assert!(!s.access.has_role(&s.admin, &Role::Admin));
    assert!(s.access.has_role(&new_admin, &Role::Admin));
}
