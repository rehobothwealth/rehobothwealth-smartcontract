# Threat Model

## Assets

- User vault deposits (SEP-41 compatible Stellar assets).
- Vault share balances and pro-rata claims on vault assets.
- Reward pool funding and unclaimed rewards.
- Protocol configuration: roles, risk limits, fees, emergency flags, strategy allow-list.
- Protocol-owned treasury balances.

## Trust Boundaries and Actors

| Actor | Trust / Capability |
|---|---|
| User | Owns their account; authorizes deposits, withdrawals, claims. Cannot mint shares or bypass vault accounting. |
| Admin | Highest privileged role; can grant/revoke roles (not Admin), transfer admin, deactivate emergency, clear overrides, update factory Wasm hashes. Assumed honest/operationally secure; compromise is critical. |
| VaultManager | Creates vaults per registered asset and activates/deactivates vaults. Cannot withdraw user funds or mint shares. |
| StrategyManager / Operator | Allocate, recall, harvest vault assets within risk/strategy limits. Operator role is shared for operational actions. |
| RiskManager role | Sets base risk limits. |
| EmergencyAdmin | Activates emergencies, pauses vaults, blocks strategies, tightens risk limits. Cannot unpause/clear or loosen limits. |
| FeeManager role | Sets fee config within hard caps and fee recipient. |
| YieldManager role | Configures/funds reward pools and updates reward rates. |
| AssetManager role | Registers/enables/disables assets. Cannot move funds. |
| TreasuryManager role | Manages treasury address, withdrawers, and withdraws protocol-owned treasury balances only. |
| Strategy adapter | External contract implementing `StrategyAdapterInterface`; holds allocated assets during deployment and reports value/harvest. Trusted only after governance approval and audit. |
| Backend / frontend | Off-chain clients; submit user-authorized transactions and index events. No on-chain privileged authority. |
| AI system | Off-chain only. Must not have unrestricted authority; never granted on-chain roles or keys that bypass user authorization. |

## Threats and Mitigations

### Unauthorized role or admin takeover

- Mitigation: two-step admin transfer, `pending` match check, explicit auth, `Admin` not grantable
  as normal role, admin-only unpause/clear operations.
- Residual risk: single admin key compromise remains critical; operational multisig/key management
  is required before production.

### Share inflation / rounding exploitation

- Mitigation: floor share minting and floor asset valuation, checked 256-bit intermediates,
  minimum slippage parameters, zero-share prevention, invariant tests including rounding and full
  exit tests.
- Residual risk: direct token donations to the vault are not reflected in vault accounting; first
  depositor and small-share rounding need economic review before production.

### Reentrancy through strategy adapters

- Mitigation: vault lock guard, effects before interactions, hostile adapter test coverage.
- Residual risk: a malicious adapter may still behave arbitrarily within its allowance (for
  example transfer or fee-charging token behavior); adapters must be reviewed and allow-listed.

### Emergency controls blocking exits

- Mitigation: withdrawals never check pause/active state; recall ignores emergency blocks; tests
  verify full exit during global emergency and vault pause.
- Residual risk: a frozen/broken adapter that cannot process withdraw can still prevent withdrawal
  of deployed funds; governance should limit exposure and maintain a recovery plan.

### Risk limit bypass

- Mitigation: vault delegates validation to `RiskManager`; emergency override can only tighten;
  tests verify single, user, vault, strategy cap, strategy exposure, total exposure, and withdrawal
  limits.
- Residual risk: risk manager role can loosen base limits by design; monitor role grants.

### Fee manipulation

- Mitigation: hard caps (200 / 2,000 bps), fee recipient cannot be fee manager contract, single
  accrual capped at half total assets, high-water mark only increases, performance fee applies only
  to excess above HWM.
- Residual risk: fee configuration changes are immediate for future accruals; fee recipient share
  ownership participates in reward pools through notifications.

### Reward accounting manipulation

- Mitigation: pools accrue only time-based rate, capped by funding and period end; share changes are
  settled at old shares; total shares updated through vault-only notifications; claims verify
  remaining funding.
- Residual risk: if reward token is malicious or paused, transfers/claims may fail; donations sent
  directly to distributor are not credited unless accounted via `fund_pool`.

### Target asset behavior

- Mitigation: asset decimals verified on registration; non-zero amounts and balances checked.
- Residual risk: fee-on-transfer, rebasing, malicious, or pausable SEP-41 assets can break transfer
  accounting assumptions and should not be allow-listed without review.

### Wasm hash / factory governance

- Mitigation: admin-only hash update, non-zero validation, deterministic deployment salts,
  per-asset single vault.
- Residual risk: admin can point future vaults to new Wasm; existing vaults are unaffected and no
  upgrade path exists.

### Off-chain / AI abuse

- Mitigation: no AI role or bypass; all user asset changes require user auth; contracts enforce
  final authority.
- Residual risk: off-chain systems could trick users into signing malicious transactions; client
  transaction simulation and review are required.

## Out of Scope

- Consensus, Stellar/Soroban host security, and standard token contract vulnerabilities.
- Backend/frontend application logic (not in this repository).
- External DeFi protocol risk (Blend, DEXs, or others are not integrated here).
- Economic design, legal/regulatory compliance, and market risk.
