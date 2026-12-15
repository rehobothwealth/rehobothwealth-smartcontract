use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{Address, Env, String};

use access_manager::{AccessManager, AccessManagerClient};
use asset_registry::{AssetRegistry, AssetRegistryClient};
use emergency_manager::{EmergencyManager, EmergencyManagerClient};
use fee_manager::{FeeManager, FeeManagerClient};
use investment_vault::{InvestmentVault, InvestmentVaultClient};
use rehoboth_shared_types::{RiskLimits, Role};
use rehoboth_test_utils::{MockStrategyAdapter, MockStrategyAdapterClient};
use risk_manager::{RiskManager, RiskManagerClient};
use strategy_executor::{StrategyExecutor, StrategyExecutorClient};
use strategy_registry::{StrategyRegistry, StrategyRegistryClient};
use treasury_manager::{TreasuryManager, TreasuryManagerClient};
use vault_factory::{VaultFactory, VaultFactoryClient};
use vault_share_token::{VaultShareToken, VaultShareTokenClient};
use yield_distributor::{YieldDistributor, YieldDistributorClient};

pub const INITIAL_TIMESTAMP: u64 = 1_000_000;
pub const USER_FUNDS: i128 = 1_000_000_000;
pub const STRATEGY_ID: u32 = 1;

pub struct System {
    pub env: Env,
    pub admin: Address,
    pub vault_manager: Address,
    pub strategy_manager: Address,
    pub risk_admin: Address,
    pub emergency_admin: Address,
    pub fee_admin: Address,
    pub treasury_admin: Address,
    pub yield_admin: Address,
    pub asset_admin: Address,
    pub operator: Address,
    pub fee_recipient: Address,
    pub treasury: Address,
    pub alice: Address,
    pub bob: Address,
    pub asset: Address,
    pub reward_asset: Address,

    pub access_id: Address,
    pub asset_registry_id: Address,
    pub risk_id: Address,
    pub fee_id: Address,
    pub emergency_id: Address,
    pub strategy_registry_id: Address,
    pub yield_id: Address,
    pub executor_id: Address,
    pub treasury_id: Address,
    pub factory_id: Address,
    pub adapter_id: Address,
    pub vault_address: Address,
    pub share_token_address: Address,

    pub access: AccessManagerClient<'static>,
    pub asset_registry: AssetRegistryClient<'static>,
    pub risk: RiskManagerClient<'static>,
    pub fee: FeeManagerClient<'static>,
    pub emergency: EmergencyManagerClient<'static>,
    pub strategy_registry: StrategyRegistryClient<'static>,
    pub yield_distributor: YieldDistributorClient<'static>,
    pub executor: StrategyExecutorClient<'static>,
    pub treasury_manager: TreasuryManagerClient<'static>,
    pub factory: VaultFactoryClient<'static>,
    pub vault: InvestmentVaultClient<'static>,
    pub share: VaultShareTokenClient<'static>,
    pub adapter: MockStrategyAdapterClient<'static>,
}

impl System {
    pub fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(INITIAL_TIMESTAMP);

        let admin = Address::generate(&env);
        let vault_manager = Address::generate(&env);
        let strategy_manager = Address::generate(&env);
        let risk_admin = Address::generate(&env);
        let emergency_admin = Address::generate(&env);
        let fee_admin = Address::generate(&env);
        let treasury_admin = Address::generate(&env);
        let yield_admin = Address::generate(&env);
        let asset_admin = Address::generate(&env);
        let operator = Address::generate(&env);
        let fee_recipient = Address::generate(&env);
        let treasury = Address::generate(&env);
        let alice = Address::generate(&env);
        let bob = Address::generate(&env);

        let access_id = env.register(AccessManager, (admin.clone(),));
        let access = AccessManagerClient::new(&env, &access_id);
        access.grant_role(&admin, &Role::VaultManager, &vault_manager);
        access.grant_role(&admin, &Role::StrategyManager, &strategy_manager);
        access.grant_role(&admin, &Role::RiskManager, &risk_admin);
        access.grant_role(&admin, &Role::EmergencyAdmin, &emergency_admin);
        access.grant_role(&admin, &Role::FeeManager, &fee_admin);
        access.grant_role(&admin, &Role::TreasuryManager, &treasury_admin);
        access.grant_role(&admin, &Role::YieldManager, &yield_admin);
        access.grant_role(&admin, &Role::AssetManager, &asset_admin);
        access.grant_role(&admin, &Role::Operator, &operator);

        let asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let reward_asset = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();

        let asset_registry_id = env.register(AssetRegistry, (access_id.clone(),));
        let asset_registry = AssetRegistryClient::new(&env, &asset_registry_id);
        let asset_decimals = TokenClient::new(&env, &asset).decimals();
        let reward_decimals = TokenClient::new(&env, &reward_asset).decimals();
        asset_registry.register_asset(
            &asset_admin,
            &asset,
            &String::from_str(&env, "USDC"),
            &asset_decimals,
        );
        asset_registry.register_asset(
            &asset_admin,
            &reward_asset,
            &String::from_str(&env, "RWD"),
            &reward_decimals,
        );

        let risk_id = env.register(RiskManager, (access_id.clone(),));
        let risk = RiskManagerClient::new(&env, &risk_id);
        let fee_id = env.register(FeeManager, (access_id.clone(), fee_recipient.clone()));
        let fee = FeeManagerClient::new(&env, &fee_id);
        let emergency_id = env.register(EmergencyManager, (access_id.clone(),));
        let emergency = EmergencyManagerClient::new(&env, &emergency_id);
        let strategy_registry_id = env.register(
            StrategyRegistry,
            (access_id.clone(), asset_registry_id.clone()),
        );
        let strategy_registry = StrategyRegistryClient::new(&env, &strategy_registry_id);
        let yield_id = env.register(
            YieldDistributor,
            (access_id.clone(), asset_registry_id.clone()),
        );
        let yield_distributor = YieldDistributorClient::new(&env, &yield_id);
        let treasury_id = env.register(
            TreasuryManager,
            (
                access_id.clone(),
                asset_registry_id.clone(),
                treasury.clone(),
            ),
        );
        let treasury_manager = TreasuryManagerClient::new(&env, &treasury_id);

        let executor_id = env.register(
            StrategyExecutor,
            (
                access_id.clone(),
                asset_registry_id.clone(),
                risk_id.clone(),
                emergency_id.clone(),
                strategy_registry_id.clone(),
            ),
        );
        let executor = StrategyExecutorClient::new(&env, &executor_id);

        let vault_wasm = env.upload(InvestmentVault);
        let share_token_wasm = env.upload(VaultShareToken);
        let factory_id = env.register(
            VaultFactory,
            (
                access_id.clone(),
                asset_registry_id.clone(),
                risk_id.clone(),
                fee_id.clone(),
                emergency_id.clone(),
                executor_id.clone(),
                strategy_registry_id.clone(),
                yield_id.clone(),
                vault_wasm,
                share_token_wasm,
            ),
        );
        let factory = VaultFactoryClient::new(&env, &factory_id);
        executor.set_vault_factory(&admin, &factory_id);

        let record = factory.create_vault(
            &vault_manager,
            &asset,
            &String::from_str(&env, "Rehoboth USDC Vault"),
            &String::from_str(&env, "rwUSDC"),
        );
        let vault_address = record.vault;
        let share_token_address = record.share_token;
        let vault = InvestmentVaultClient::new(&env, &vault_address);
        let share = VaultShareTokenClient::new(&env, &share_token_address);

        let adapter_id = env.register(
            MockStrategyAdapter,
            (executor_id.clone(), asset.clone(), admin.clone()),
        );
        let adapter = MockStrategyAdapterClient::new(&env, &adapter_id);
        let strategy_info = strategy_registry.register_strategy(
            &strategy_manager,
            &String::from_str(&env, "Mock Yield Strategy"),
            &adapter_id,
            &asset,
            &4_000u32,
        );
        assert_eq!(strategy_info.id, STRATEGY_ID);

        StellarAssetClient::new(&env, &asset).mint(&alice, &USER_FUNDS);
        StellarAssetClient::new(&env, &asset).mint(&bob, &USER_FUNDS);
        StellarAssetClient::new(&env, &reward_asset).mint(&yield_admin, &USER_FUNDS);

        System {
            env,
            admin,
            vault_manager,
            strategy_manager,
            risk_admin,
            emergency_admin,
            fee_admin,
            treasury_admin,
            yield_admin,
            asset_admin,
            operator,
            fee_recipient,
            treasury,
            alice,
            bob,
            asset,
            reward_asset,
            access_id,
            asset_registry_id,
            risk_id,
            fee_id,
            emergency_id,
            strategy_registry_id,
            yield_id,
            executor_id,
            treasury_id,
            factory_id,
            adapter_id,
            vault_address,
            share_token_address,
            access,
            asset_registry,
            risk,
            fee,
            emergency,
            strategy_registry,
            yield_distributor,
            executor,
            treasury_manager,
            factory,
            vault,
            share,
            adapter,
        }
    }

    pub fn mint(&self, to: &Address, amount: i128) {
        StellarAssetClient::new(&self.env, &self.asset).mint(to, &amount);
    }

    pub fn token_balance(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.asset).balance(who)
    }

    pub fn reward_balance(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.reward_asset).balance(who)
    }

    pub fn deposit(&self, user: &Address, amount: i128) -> i128 {
        self.vault.deposit(user, &amount, &0)
    }

    pub fn warp(&self, seconds: u64) {
        let now = self.env.ledger().timestamp();
        self.env.ledger().set_timestamp(now + seconds);
    }

    pub fn set_fees(&self, management_bps: u32, performance_bps: u32) {
        self.fee.set_fee_config(
            &self.fee_admin,
            &management_bps,
            &performance_bps,
            &self.fee_recipient,
        );
    }

    pub fn default_limits() -> RiskLimits {
        RiskLimits {
            max_single_deposit: 0,
            max_user_deposit: 0,
            max_vault_total_assets: 0,
            max_single_withdrawal: 0,
            max_single_allocation: 0,
            max_strategy_exposure_bps: 2_500,
            max_total_exposure_bps: 7_500,
            max_slippage_bps: 500,
        }
    }

    pub fn configure_reward_pool(&self, reward_rate: i128, duration: u64) {
        let now = self.env.ledger().timestamp();
        self.yield_distributor.configure_pool(
            &self.yield_admin,
            &self.vault_address,
            &self.share_token_address,
            &self.reward_asset,
            &reward_rate,
            &(now + duration),
        );
    }

    /// Credits simulated strategy yield by minting tokens directly to the
    /// adapter and recording them via the mock adapter's admin entrypoint.
    pub fn credit_strategy_yield(&self, vault: &Address, amount: i128) -> i128 {
        self.mint(&self.adapter_id, amount);
        self.adapter.credit_yield(&self.admin, vault, &self.asset)
    }
}

impl Default for System {
    fn default() -> Self {
        Self::new()
    }
}
