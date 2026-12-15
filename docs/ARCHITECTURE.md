# Architecture

RehobothWealth is a modular Soroban smart-contract system for tokenized investment vaults on
Stellar. User funds flow only through user-owned vault interactions and on-chain accounting; no
AI system, backend, or frontend holds privileged custody authority.

## Workspace Layout

```text
contracts/
  access_manager/        Role registry and two-step admin transfer
  asset_registry/        Supported asset allow-list with decimals verification
  risk_manager/          Base limits and tightening-only emergency override
  fee_manager/           Management and performance fee configuration and quotes
  emergency_manager/     Global emergency, vault pause, and strategy block flags
  strategy_registry/     Strategy metadata, adapter allow-list, allocation caps
  strategy_executor/     Authorized vault-to-adapter allocation/recall/harvest
  yield_distributor/     Per-vault reward pool accounting and claims
  treasury_manager/      Protocol-owned treasury balances (never user vault funds)
  vault_share_token/     Non-transferable SEP-41-shaped vault share token
  investment_vault/      Core vault accounting, share pricing, fees, strategies
  vault_factory/         Deploys and registers vault + share-token pairs per asset
packages/
  contract_errors/       Shared stable error enum and abort macros
  shared_types/          Roles, public structs, constants, checked math
  interfaces/            Cross-contract client traits and auth helper traits
  test_utils/            MockStrategyAdapter used only in tests (not deployed)
integration-tests/       Multi-contract tests, invariants, events, security cases
scripts/                 Build, test, testnet deployment and verification scripts
docs/                    Architecture, contracts, events, errors, security, deployment
deployments/             Testnet deployment records; mainnet is not deployed
```

## Component Relationships

```text
              +--------------------+
              |   AccessManager    |<-----------------------+
              +---------+----------+                        |
                        | role/admin checks                 |
                        v                                   |
  +----------------+  +----------------+  +----------------+ |
  |  AssetRegistry |  |  RiskManager   |  |  FeeManager    | |
  +-------+--------+  +-------+--------+  +-------+--------+ |
          ^                   ^                   ^          |
          |                   |                   |          |
          |           +-------+---------+---------+----+     |
          |           |       |         |              |     |
          |           v       v         v              v     |
  +-------+-----------------------------------------------+  |
  |                    VaultFactory                       |--+
  |  deploys per asset: share token first, then vault     |
  +-------+-----------------------------------------------+
          | creates / registers
          v
  +---------------------------------------------+     +---------------------+
  |              InvestmentVault                |---->|  VaultShareToken    |
  |  idle + deployed accounting, share pricing  |     |  mint/burn by vault |
  |  fee accrual, strategy orchestration        |     +---------------------+
  +--+--------+-----------+-----------+---------+
     |        |           |           |
     v        v           v           v
+---------+ +-------+ +---------+ +-----------------+
|Strategy | |Strategy| |Emergency| | YieldDistributor|
|Registry | |Executor| |Manager  | |  reward pools   |
+---------+ +---+---+ +---------+ +-----------------+
                |
                v
       StrategyAdapterInterface
       (approved adapter contracts only)
```

`TreasuryManager` is independent of vault accounting and holds only protocol-owned balances.

## Core Flows

### Deposit

1. `InvestmentVault.deposit(user, amount, min_shares)` requires `user` authorization.
2. Checks vault active, emergency/vault pause, and asset enabled.
3. Accrues management fee, computes shares with floor rounding (`amount * total_shares /
   total_assets`, or 1:1 on first deposit), and enforces `min_shares` and risk limits.
4. Notifies `YieldDistributor` of the user's share change before minting.
5. Mints shares through the bound share token, transfers the asset from the user to the vault,
   updates idle assets, initializes the high-water mark on first deposit, and emits `Deposit` and
   `SharesMinted`.

### Withdrawal

1. `InvestmentVault.withdraw(user, shares, min_assets_out)` requires `user` authorization.
2. Withdrawals are not blocked by vault deactivation, vault pause, or global emergency.
3. Accrues management fee, values shares pro-rata, and recalls assets from strategies in up to two
   passes if idle liquidity is insufficient.
4. Recomputes assets out after recalls, enforces `min_assets_out`, then validates risk limits.
5. Applies effects before interactions: notifies `YieldDistributor`, burns shares, updates idle and
   deployed accounting, transfers assets to the user, and emits `Withdrawal` and `SharesBurned`.

### Strategy Lifecycle

1. `StrategyRegistry.register_strategy` allows a `StrategyManager` to register an adapter/asset pair
   with `max_allocation_bps <= 10_000`.
2. `InvestmentVault.allocate_to_strategy` checks role (`StrategyManager` or `Operator`), vault
   active state, liquidity, position count, and strategy existence; authorizes the nested token
   transfer; and calls `StrategyExecutor.allocate`.
3. `StrategyExecutor` requires vault authorization, verifies the vault is registered in the factory,
   checks emergency blocks, strategy active state, asset match, strategy cap, and `RiskManager`
   exposure limits, then transfers tokens to the adapter and calls `deposit`/`value`.
4. Recall and harvest also require vault authorization. Recalls are allowed while paused or during
   an emergency so that user exits can be served.
5. Harvest records `YieldRecorded` and applies the performance fee when above the high-water mark.

### Emergency Controls

- `EmergencyAdmin` can activate a global emergency, pause a vault, block a strategy, and set
  tightening-only risk overrides.
- `Admin` is required to deactivate a global emergency, unpause a vault, unblock a strategy, and
  clear a risk override.
- Deposits, allocations, and harvests are blocked by the relevant flags; withdrawals and strategy
  recalls remain available.

### Authorization Model

- `AccessManager` stores an `Admin` address and a pending admin for two-step transfer.
- The admin implicitly has every role; `Admin` cannot be granted or renounced as a normal role.
- Operational roles: `VaultManager`, `StrategyManager`, `RiskManager`, `EmergencyAdmin`,
  `FeeManager`, `TreasuryManager`, `YieldManager`, `AssetManager`, `Operator`.
- User flows (`deposit`, `withdraw`, `claim`, `renounce_role`, `accept_admin`, treasury withdraw
  caller) require the user's own Soroban authorization.
- Cross-contract server-side actions require vault authorization or service-role checks.

## Design Constraints

- The share token is non-transferable; transfers, approvals, and public burns fail with
  `TransferDisabled`.
- Share price and fees use 256-bit intermediate arithmetic with floor rounding (`mul_div_floor`).
- The vault maintains a reentrancy lock around state-changing asset flows. A hostile adapter
  reentering `withdraw` is rejected and rolled back.
- Strategy adapters are behind `StrategyAdapterInterface`; no external protocol integration is
  operational until an adapter is implemented and tested against the target deployment.
- No AI role exists on-chain. AI systems are off-chain participants with no unrestricted authority.
