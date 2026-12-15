#![no_std]

use soroban_sdk::{
    contract, contractevent, contractimpl, contracttype, Address, BytesN, ContractExecutable, Env,
    String, Vec,
};

use rehoboth_contract_errors::{abort_with, Error};
use rehoboth_interfaces::{
    require_admin, require_role, AssetRegistryClient, InvestmentVaultClient,
};
use rehoboth_shared_types::{Role, VaultRecord, TTL_EXTEND_TO, TTL_THRESHOLD};

const MAX_VAULTS_PAGE: u32 = 50;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
enum DataKey {
    AccessManager,
    AssetRegistry,
    RiskManager,
    FeeManager,
    EmergencyManager,
    StrategyExecutor,
    StrategyRegistry,
    YieldDistributor,
    VaultWasmHash,
    ShareTokenWasmHash,
    VaultCount,
    VaultRecord(Address),
    AssetVault(Address),
    VaultList,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultCreated {
    #[topic]
    pub vault: Address,
    #[topic]
    pub asset: Address,
    pub share_token: Address,
    pub name: String,
    pub symbol: String,
    pub created_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultActivated {
    #[topic]
    pub vault: Address,
    #[topic]
    pub activated_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultDeactivated {
    #[topic]
    pub vault: Address,
    #[topic]
    pub deactivated_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WasmHashesUpdated {
    #[topic]
    pub updated_by: Address,
    pub vault_wasm_hash: BytesN<32>,
    pub share_token_wasm_hash: BytesN<32>,
}

#[contract]
pub struct VaultFactory;

#[contractimpl]
impl VaultFactory {
    #[allow(clippy::too_many_arguments)]
    pub fn __constructor(
        env: Env,
        access_manager: Address,
        asset_registry: Address,
        risk_manager: Address,
        fee_manager: Address,
        emergency_manager: Address,
        strategy_executor: Address,
        strategy_registry: Address,
        yield_distributor: Address,
        vault_wasm_hash: BytesN<32>,
        share_token_wasm_hash: BytesN<32>,
    ) {
        Self::validate_hashes(&env, &vault_wasm_hash, &share_token_wasm_hash);
        let storage = env.storage().instance();
        storage.set(&DataKey::AccessManager, &access_manager);
        storage.set(&DataKey::AssetRegistry, &asset_registry);
        storage.set(&DataKey::RiskManager, &risk_manager);
        storage.set(&DataKey::FeeManager, &fee_manager);
        storage.set(&DataKey::EmergencyManager, &emergency_manager);
        storage.set(&DataKey::StrategyExecutor, &strategy_executor);
        storage.set(&DataKey::StrategyRegistry, &strategy_registry);
        storage.set(&DataKey::YieldDistributor, &yield_distributor);
        storage.set(&DataKey::VaultWasmHash, &vault_wasm_hash);
        storage.set(&DataKey::ShareTokenWasmHash, &share_token_wasm_hash);
        storage.set(&DataKey::VaultCount, &0u32);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    pub fn set_wasm_hashes(
        env: Env,
        caller: Address,
        vault_wasm_hash: BytesN<32>,
        share_token_wasm_hash: BytesN<32>,
    ) {
        let access_manager = Self::access_manager(&env);
        require_admin(&env, &access_manager, &caller);
        Self::validate_hashes(&env, &vault_wasm_hash, &share_token_wasm_hash);
        let storage = env.storage().instance();
        storage.set(&DataKey::VaultWasmHash, &vault_wasm_hash);
        storage.set(&DataKey::ShareTokenWasmHash, &share_token_wasm_hash);
        storage.extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        WasmHashesUpdated {
            updated_by: caller,
            vault_wasm_hash,
            share_token_wasm_hash,
        }
        .publish(&env);
    }

    pub fn get_wasm_hashes(env: Env) -> (BytesN<32>, BytesN<32>) {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        (
            Self::get_instance_hash(&env, &DataKey::VaultWasmHash),
            Self::get_instance_hash(&env, &DataKey::ShareTokenWasmHash),
        )
    }

    pub fn create_vault(
        env: Env,
        caller: Address,
        asset: Address,
        name: String,
        symbol: String,
    ) -> VaultRecord {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::VaultManager);

        if name.is_empty() || name.len() > 64 {
            abort_with!(&env, Error::InvalidArgument);
        }
        if symbol.is_empty() || symbol.len() > 16 {
            abort_with!(&env, Error::InvalidSymbol);
        }

        let asset_registry = Self::asset_registry(&env);
        let asset_info = AssetRegistryClient::new(&env, &asset_registry)
            .get_asset(&asset)
            .unwrap_or_else(|| abort_with!(&env, Error::AssetNotRegistered));
        if !asset_info.enabled {
            abort_with!(&env, Error::AssetDisabled);
        }

        let asset_vault_key = DataKey::AssetVault(asset.clone());
        if env.storage().persistent().has(&asset_vault_key) {
            abort_with!(&env, Error::VaultAlreadyRegistered);
        }

        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::VaultCount)
            .unwrap_or(0);
        let index = count
            .checked_add(1)
            .unwrap_or_else(|| abort_with!(&env, Error::MathOverflow));
        let vault_salt = Self::salt(&env, 0x01, index);
        let token_salt = Self::salt(&env, 0x02, index);
        let factory = env.current_contract_address();
        let predicted_vault = env
            .deployer()
            .with_current_contract(vault_salt.clone())
            .deployed_address();

        let share_token_wasm_hash = Self::get_instance_hash(&env, &DataKey::ShareTokenWasmHash);
        let share_token = env
            .deployer()
            .with_current_contract(token_salt)
            .deploy_contract(
                ContractExecutable::Wasm(share_token_wasm_hash),
                (
                    predicted_vault.clone(),
                    name.clone(),
                    symbol.clone(),
                    asset_info.decimals,
                ),
            );

        let vault_wasm_hash = Self::get_instance_hash(&env, &DataKey::VaultWasmHash);
        let vault = env
            .deployer()
            .with_current_contract(vault_salt)
            .deploy_contract(
                ContractExecutable::Wasm(vault_wasm_hash),
                (
                    factory,
                    access_manager,
                    asset_registry,
                    Self::instance_address(&env, &DataKey::RiskManager),
                    Self::instance_address(&env, &DataKey::FeeManager),
                    Self::instance_address(&env, &DataKey::EmergencyManager),
                    Self::instance_address(&env, &DataKey::StrategyExecutor),
                    Self::instance_address(&env, &DataKey::StrategyRegistry),
                    Self::instance_address(&env, &DataKey::YieldDistributor),
                    share_token.clone(),
                    asset.clone(),
                ),
            );
        if vault != predicted_vault {
            abort_with!(&env, Error::InvalidState);
        }

        let now = env.ledger().timestamp();
        let record = VaultRecord {
            vault: vault.clone(),
            share_token: share_token.clone(),
            asset: asset.clone(),
            name: name.clone(),
            symbol: symbol.clone(),
            active: true,
            created_at: now,
        };

        let record_key = DataKey::VaultRecord(vault.clone());
        let persistent = env.storage().persistent();
        persistent.set(&record_key, &record);
        persistent.extend_ttl(&record_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        persistent.set(&asset_vault_key, &vault);
        persistent.extend_ttl(&asset_vault_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        let list_key = DataKey::VaultList;
        let mut vaults: Vec<Address> = if persistent.has(&list_key) {
            persistent.get(&list_key).unwrap_or_else(|| Vec::new(&env))
        } else {
            Vec::new(&env)
        };
        vaults.push_back(vault.clone());
        persistent.set(&list_key, &vaults);
        persistent.extend_ttl(&list_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        env.storage().instance().set(&DataKey::VaultCount, &index);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);

        VaultCreated {
            vault: vault.clone(),
            asset,
            share_token,
            name,
            symbol,
            created_at: now,
        }
        .publish(&env);
        record
    }

    pub fn set_vault_active(
        env: Env,
        caller: Address,
        vault: Address,
        active: bool,
    ) -> VaultRecord {
        let access_manager = Self::access_manager(&env);
        require_role(&env, &access_manager, &caller, Role::VaultManager);
        let mut record = Self::load_record(&env, &vault);
        if record.active == active {
            abort_with!(&env, Error::InvalidState);
        }
        InvestmentVaultClient::new(&env, &vault).set_active(&active);
        record.active = active;
        let key = DataKey::VaultRecord(vault.clone());
        env.storage().persistent().set(&key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);

        let timestamp = env.ledger().timestamp();
        if active {
            VaultActivated {
                vault,
                activated_by: caller,
                timestamp,
            }
            .publish(&env);
        } else {
            VaultDeactivated {
                vault,
                deactivated_by: caller,
                timestamp,
            }
            .publish(&env);
        }
        record
    }

    pub fn get_vault_record(env: Env, vault: Address) -> Option<VaultRecord> {
        let key = DataKey::VaultRecord(vault);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key)
        } else {
            None
        }
    }

    pub fn is_registered_vault(env: Env, vault: Address) -> bool {
        let key = DataKey::VaultRecord(vault);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            true
        } else {
            false
        }
    }

    pub fn get_vault_by_asset(env: Env, asset: Address) -> Option<Address> {
        let key = DataKey::AssetVault(asset);
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage.get(&key)
        } else {
            None
        }
    }

    pub fn get_vault_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(&DataKey::VaultCount)
            .unwrap_or(0)
    }

    /// Returns at most 50 vault addresses per call.
    pub fn get_vaults(env: Env, offset: u32, limit: u32) -> Vec<Address> {
        let mut result = Vec::new(&env);
        if limit == 0 {
            return result;
        }
        let page = if limit > MAX_VAULTS_PAGE {
            MAX_VAULTS_PAGE
        } else {
            limit
        };
        let list_key = DataKey::VaultList;
        let storage = env.storage().persistent();
        if !storage.has(&list_key) {
            return result;
        }
        storage.extend_ttl(&list_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let vaults: Vec<Address> = storage.get(&list_key).unwrap_or_else(|| Vec::new(&env));
        let len = vaults.len();
        if offset >= len {
            return result;
        }
        let end = offset.saturating_add(page).min(len);
        let mut i = offset;
        while i < end {
            if let Some(addr) = vaults.get(i) {
                result.push_back(addr);
            }
            i += 1;
        }
        result
    }

    fn load_record(env: &Env, vault: &Address) -> VaultRecord {
        let key = DataKey::VaultRecord(vault.clone());
        let storage = env.storage().persistent();
        if storage.has(&key) {
            storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
            storage
                .get(&key)
                .unwrap_or_else(|| abort_with!(env, Error::VaultNotFound))
        } else {
            abort_with!(env, Error::VaultNotFound)
        }
    }

    fn salt(env: &Env, domain: u8, index: u32) -> BytesN<32> {
        let mut bytes = [0u8; 32];
        bytes[0] = domain;
        let index_bytes = index.to_be_bytes();
        bytes[28] = index_bytes[0];
        bytes[29] = index_bytes[1];
        bytes[30] = index_bytes[2];
        bytes[31] = index_bytes[3];
        BytesN::from_array(env, &bytes)
    }

    fn validate_hashes(env: &Env, vault_hash: &BytesN<32>, token_hash: &BytesN<32>) {
        let zero = [0u8; 32];
        if vault_hash.to_array() == zero || token_hash.to_array() == zero {
            abort_with!(env, Error::InvalidWasmHash);
        }
        if vault_hash == token_hash {
            abort_with!(env, Error::InvalidWasmHash);
        }
    }

    fn get_instance_hash(env: &Env, key: &DataKey) -> BytesN<32> {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(key)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn instance_address(env: &Env, key: &DataKey) -> Address {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .get(key)
            .unwrap_or_else(|| abort_with!(env, Error::NotInitialized))
    }

    fn access_manager(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::AccessManager)
    }

    fn asset_registry(env: &Env) -> Address {
        Self::instance_address(env, &DataKey::AssetRegistry)
    }
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::token::TokenClient;

    use access_manager::{AccessManager, AccessManagerClient};
    use asset_registry::{AssetRegistry, AssetRegistryClient};
    use investment_vault::InvestmentVault;
    use vault_share_token::VaultShareToken;

    struct Setup {
        env: Env,
        client: VaultFactoryClient<'static>,
        access: AccessManagerClient<'static>,
        asset_registry: AssetRegistryClient<'static>,
        admin: Address,
        vault_manager: Address,
        asset_manager: Address,
        asset: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        let vault_manager = Address::generate(&env);
        let asset_manager = Address::generate(&env);
        access.grant_role(&admin, &Role::VaultManager, &vault_manager);
        access.grant_role(&admin, &Role::AssetManager, &asset_manager);

        let asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let decimals = TokenClient::new(&env, &asset).decimals();
        let asset_reg_id = env.register(AssetRegistry, (access_id.clone(),));
        let asset_registry = AssetRegistryClient::new(&env, &asset_reg_id);
        let symbol = String::from_str(&env, "USDC");
        asset_registry.register_asset(&asset_manager, &asset, &symbol, &decimals);

        let risk = Address::generate(&env);
        let fee = Address::generate(&env);
        let emergency = Address::generate(&env);
        let executor = Address::generate(&env);
        let strategy_registry = Address::generate(&env);
        let distributor = Address::generate(&env);
        let vault_wasm = env.upload(InvestmentVault);
        let share_wasm = env.upload(VaultShareToken);
        let factory_id = env.register(
            VaultFactory,
            (
                access_id.clone(),
                asset_reg_id,
                risk,
                fee,
                emergency,
                executor,
                strategy_registry,
                distributor,
                vault_wasm,
                share_wasm,
            ),
        );
        let client = VaultFactoryClient::new(&env, &factory_id);
        Setup {
            env,
            client,
            access,
            asset_registry,
            admin,
            vault_manager,
            asset_manager,
            asset,
        }
    }

    #[test]
    fn create_vault_deploys_and_registers() {
        let s = setup();
        assert_eq!(s.client.get_vault_count(), 0);
        let name = String::from_str(&s.env, "Rehoboth USDC Vault");
        let symbol = String::from_str(&s.env, "rwUSDC");
        let record = s
            .client
            .create_vault(&s.vault_manager, &s.asset, &name, &symbol);
        assert_eq!(record.asset, s.asset);
        assert!(record.active);
        assert_eq!(s.client.get_vault_count(), 1);
        assert!(s.client.is_registered_vault(&record.vault));
        assert_eq!(
            s.client.get_vault_record(&record.vault),
            Some(record.clone())
        );
        assert_eq!(
            s.client.get_vault_by_asset(&s.asset),
            Some(record.vault.clone())
        );

        // The deployed token and vault are live contracts with expected state.
        let token = TokenClient::new(&s.env, &record.share_token);
        assert_eq!(token.decimals(), 7);
        assert_eq!(
            rehoboth_interfaces::ShareTokenClient::new(&s.env, &record.share_token).total_supply(),
            0
        );
        assert_eq!(token.symbol(), symbol);
        let vault_info =
            investment_vault::InvestmentVaultClient::new(&s.env, &record.vault).get_vault_info();
        assert_eq!(vault_info.asset, s.asset);
        assert_eq!(vault_info.share_token, record.share_token);
        assert_eq!(vault_info.total_assets, 0);
        assert!(vault_info.active);

        let vaults = s.client.get_vaults(&0, &50);
        assert_eq!(vaults.len(), 1);
        assert_eq!(vaults.get(0), Some(record.vault));
        let _ = &s.access;
    }

    #[test]
    fn duplicate_asset_and_inactive_asset_rejected() {
        let s = setup();
        let name = String::from_str(&s.env, "Vault");
        let symbol = String::from_str(&s.env, "V");
        s.client
            .create_vault(&s.vault_manager, &s.asset, &name, &symbol);
        let res = s
            .client
            .try_create_vault(&s.vault_manager, &s.asset, &name, &symbol);
        assert_eq!(res, Err(Ok(Error::VaultAlreadyRegistered.into())));

        let other_asset = s
            .env
            .register_stellar_asset_contract_v2(s.admin.clone())
            .address();
        let res = s
            .client
            .try_create_vault(&s.vault_manager, &other_asset, &name, &symbol);
        assert_eq!(res, Err(Ok(Error::AssetNotRegistered.into())));

        let symbol_usdc = String::from_str(&s.env, "USDC");
        let decimals = TokenClient::new(&s.env, &s.asset).decimals();
        s.asset_registry
            .register_asset(&s.asset_manager, &other_asset, &symbol_usdc, &decimals);
        s.asset_registry
            .disable_asset(&s.asset_manager, &other_asset);
        let res = s
            .client
            .try_create_vault(&s.vault_manager, &other_asset, &name, &symbol);
        assert_eq!(res, Err(Ok(Error::AssetDisabled.into())));
    }

    #[test]
    fn authorization_and_validation() {
        let s = setup();
        let stranger = Address::generate(&s.env);
        let name = String::from_str(&s.env, "Vault");
        let symbol = String::from_str(&s.env, "V");
        let res = s
            .client
            .try_create_vault(&stranger, &s.asset, &name, &symbol);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));

        let empty = String::from_str(&s.env, "");
        let res = s
            .client
            .try_create_vault(&s.vault_manager, &s.asset, &empty, &symbol);
        assert_eq!(res, Err(Ok(Error::InvalidArgument.into())));
        let res = s
            .client
            .try_create_vault(&s.vault_manager, &s.asset, &name, &empty);
        assert_eq!(res, Err(Ok(Error::InvalidSymbol.into())));

        let zero = BytesN::from_array(&s.env, &[0u8; 32]);
        let (vault_hash, token_hash) = s.client.get_wasm_hashes();
        let res = s.client.try_set_wasm_hashes(&s.admin, &zero, &token_hash);
        assert_eq!(res, Err(Ok(Error::InvalidWasmHash.into())));
        let res = s
            .client
            .try_set_wasm_hashes(&s.vault_manager, &vault_hash, &token_hash);
        assert_eq!(res, Err(Ok(Error::RoleNotGranted.into())));
        s.client.set_wasm_hashes(&s.admin, &vault_hash, &token_hash);
    }

    #[test]
    fn activate_and_deactivate_vault() {
        let s = setup();
        let name = String::from_str(&s.env, "Vault");
        let symbol = String::from_str(&s.env, "V");
        let record = s
            .client
            .create_vault(&s.vault_manager, &s.asset, &name, &symbol);
        let updated = s
            .client
            .set_vault_active(&s.vault_manager, &record.vault, &false);
        assert!(!updated.active);
        let info =
            investment_vault::InvestmentVaultClient::new(&s.env, &record.vault).get_vault_info();
        assert!(!info.active);
        assert!(s.client.is_registered_vault(&record.vault));

        let res = s
            .client
            .try_set_vault_active(&s.vault_manager, &record.vault, &false);
        assert_eq!(res, Err(Ok(Error::InvalidState.into())));

        let updated = s
            .client
            .set_vault_active(&s.vault_manager, &record.vault, &true);
        assert!(updated.active);

        let missing = Address::generate(&s.env);
        let res = s
            .client
            .try_set_vault_active(&s.vault_manager, &missing, &false);
        assert_eq!(res, Err(Ok(Error::VaultNotFound.into())));
    }
}
