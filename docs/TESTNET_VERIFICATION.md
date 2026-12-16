# Testnet Verification Evidence

Recorded from an actual Stellar Testnet deployment performed on 2026-12-15 UTC, followed by expanded
functional verification executed on 2026-12-16 UTC. This is a testnet deployment only. The contracts
have not been independently audited, no external protocol integrations are operational, and no
mainnet deployment has been performed.

## Deployment Summary

- Network: `testnet`
- RPC URL: `https://soroban-testnet.stellar.org`
- Network passphrase: `Test SDF Network ; September 2015`
- Deployment record: `deployments/testnet/contracts.json`
- Recorded `deployed_at`: `2026-12-15T23:49:36Z`
- Deployer, admin, fee recipient, and treasury address (public key only):
  `GDVWAKIBN6V6VT3GALDQ4KEQMG5PX745WGEFN3H4WCKRQB5HMGJX5QLL`

The deployer identity was created as a local `stellar-cli` identity outside the repository. Its
secret key was never written to the repository, logged, or passed as a command-line argument.

### Deployed Contract IDs

| Contract | Testnet Contract ID |
| --- | --- |
| `access_manager` | `CCDOBCVT3UDSNH67KKZX6YM75IXAHSK47LR5YHWIGXQOUTE65RI4LLS3` |
| `asset_registry` | `CBIT74IMJFDTXKB4FM7U6D67CNUWWPWV573DMH6DXGQHBJWQFPJMJRHX` |
| `fee_manager` | `CBIXFVMXNZZAJ5PFQXXIB5PGGMMO2XZCTHF665MVJLJTEV5STLXMZV3Q` |
| `emergency_manager` | `CBBX3IBKQ2DFXTCOKFDEA54PGP57BHDGQJWBKCB34WQYKME6U6DLUNPA` |
| `risk_manager` | `CA7CVZTTQSILUI3YD3UJTCHKAUKN2CD3CMGSATOUQEWSZ6NWHLMZHOI3` |
| `strategy_registry` | `CDFUCRDQJSK6SYQFBCA7USMUSVQELOA3WRPM6OXYZLL3MGT332QS2Y26` |
| `yield_distributor` | `CA2QS77IM5D72C4KJUGJAOKS7XQYNOPASWKYZPCRCA7675BIBBMX6TUK` |
| `strategy_executor` | `CDRTZ2LOJDJUWSX2HUWTGUIO4EZW3TJELOPAC6Y6QVNBJZYE2HKDUI4X` |
| `treasury_manager` | `CDRZLWS6WNDTLM6S6LB2HLA4WUDFGU4SDCWDBCNVU3AWX74R3T2NODIU` |
| `vault_factory` | `CD3R6DXUF3KS6XHZYW4UKQRHONGR32KUJMSLDCAHJQUIA24OD4PZLYIJ` |

### Factory-Deployed Wasm Hashes

Uploaded to testnet and stored in `vault_factory`:

| Wasm | Hash |
| --- | --- |
| `investment_vault` | `0a971ed4c873708f885f1cab34b7ce7dc954668a78c3baca2e06ad6cc5e50b56` |
| `vault_share_token` | `1212ddd7ca9f00071953e2e1591eb2de8298d29477537edbcd95fcae674acce9` |

## Local Release Build

`scripts/build.sh` (`stellar contract build --locked`) completed successfully and produced exactly
12 contract Wasm files in `target/wasm32v1-none/release/`. Local SHA-256 digests:

| Artifact | SHA-256 |
| --- | --- |
| `access_manager.wasm` | `6935fb0a377163aa5e1d26cde57b1bca04886c104861a3907b65e89f004bae55` |
| `asset_registry.wasm` | `489b1dc66fb77100c236fa007edb3791293c5a66ca338c590429b28c257a25cb` |
| `emergency_manager.wasm` | `5b6910b198eb240ab458119e78ffc305b3e10440adb04a261595fa10570c54ab` |
| `fee_manager.wasm` | `3dc6f71fa7f2a6cc8ff6534aa99cd02de148f2bb2d062f3c6d32c9c35d057e2c` |
| `investment_vault.wasm` | `0a971ed4c873708f885f1cab34b7ce7dc954668a78c3baca2e06ad6cc5e50b56` |
| `risk_manager.wasm` | `1e3760b9034100fde5e8eb2eb780fa6125f82c6175a84820f72c17afec96e04b` |
| `strategy_executor.wasm` | `52dee6ad2863bac8c3b77cabdfef12d4cf5849691172964b5ecb09d128326eb5` |
| `strategy_registry.wasm` | `e6441a9760d4d472b29a03a9148040d850d70e127624a96968b8132e6fbff4fa` |
| `treasury_manager.wasm` | `b4676d97c77b4371ece19103cd0a124481baccc92c58d77c528fb401e2a831ee` |
| `vault_factory.wasm` | `65043e495ab3c9d10111069d839f9717759cb852b31f894e1261615208803522` |
| `vault_share_token.wasm` | `1212ddd7ca9f00071953e2e1591eb2de8298d29477537edbcd95fcae674acce9` |
| `yield_distributor.wasm` | `0412439f423dbdbf2f5ed7596f53dc5eab75fb86cd86a9c1f8c67e60ccd494ac` |

## Initialization

`scripts/initialize_contracts.sh` completed with exit code 0:

- Confirmed the admin implicitly holds roles 1 through 9 (`has_role` returned true).
- Wired `strategy_executor.set_vault_factory` to the deployed factory.
- Transaction:
  `b2cb3bdb86f6ea6debe31804f535a6b1ae71c9a450bce82ff49059da3432a8bc`
  (`VaultFactorySet` event emitted by `strategy_executor`).

## Read-Only Verification

`scripts/verify_deployment.sh` completed with exit code 0. Twelve checks passed:

```text
ok: access_manager.get_admin
ok: fee_manager.get_fee_config
ok: emergency_manager.is_emergency_active
ok: risk_manager.get_base_limits
ok: strategy_registry.get_strategy_count
ok: yield_distributor.get_pool_balance
ok: strategy_executor.get_vault_factory
ok: treasury_manager.get_treasury_address
ok: vault_factory.get_wasm_hashes vault hash
ok: vault_factory.get_wasm_hashes share hash
ok: asset_registry.is_supported
ok: investment_vault.get_asset
All read-only contract checks passed.
```

The last check passed when run with:

```text
SAMPLE_VAULT=CA3GQ3JERCLQYJJPCGODGUA5CJUP6F6X4C47PIHOKR3UPMUJPWA4ANEG
SAMPLE_ASSET=CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC
```

## End-to-End Testnet Smoke Test

A sample vault was created through the factory using the native XLM Stellar Asset Contract on
testnet. The native asset contract ID was derived with the official CLI command
`stellar contract id asset --asset native --network testnet`.

- Native XLM asset contract:
  `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- `asset_registry.register_asset` (symbol `XLM`, decimals `7`) succeeded.
  - Transaction:
    `e5e79be32a52801ac51c2ddfdb5bb6f18a2618080bc169164cf0c9975720320a`
  - Event: `AssetRegistered`.
- `vault_factory.create_vault` (name `Rehoboth Test Vault`, symbol `RWTV`) succeeded.
  - Transaction:
    `a48dd56074ad70f1c1d8b19e2bb7c888fb1bca99fb69c120e241af61906f034f`
  - Event: `VaultCreated`.
  - Vault: `CA3GQ3JERCLQYJJPCGODGUA5CJUP6F6X4C47PIHOKR3UPMUJPWA4ANEG`
  - Share token: `CCINNGZMUXYNKI5ILOLDGXUS57ZWP4PK72XHGOV67OGM4CIMW4V4LQ7N`
- `investment_vault.deposit` (amount `10000000`, min shares `10000000`) succeeded.
  - Transaction:
    `ca9168148d1d4a45e590b0e49f94ad1183d8920a37e0efa8d0c62117740e27ff`
  - Events: `Deposit`, `SharesMinted`, and the XLM token `transfer`.
  - Returned shares: `10000000`.
  - Subsequent views: `get_total_assets = 10000000`, `get_total_shares = 10000000`,
    `get_user_shares = 10000000`, share token `balance = 10000000`.
- `investment_vault.withdraw` (shares `5000000`, min assets `5000000`) succeeded.
  - Transaction:
    `3e3fcea1f81d19ada87ad0655bec6b7c3df451c48175b228fdf6997211eca3bc`
  - Events: `Withdrawal`, `SharesBurned`, and the XLM token `transfer`.
  - Returned: `assets_out = 5000000`, `shares_burned = 5000000`.
  - Subsequent views: `get_total_assets = 5000000`, `get_total_shares = 5000000`,
    share token `balance = 5000000`.

## Issue Found and Fixed During Testnet Verification

An earlier testnet run exposed a footprint mismatch in `accrue_management_fee`: when a deposit was
simulated at the same ledger timestamp as the vault's previous fee accrual, the function returned
early and did not include the `LastFeeAccrual` write in the simulated footprint. If the submitted
transaction executed after the ledger timestamp advanced, it attempted the write and failed with
`storage: exceeded_limit` / key outside footprint.

Fix: `accrue_management_fee` now unconditionally resolves the fee config and quote and always writes
the `LastFeeAccrual` key (preserving the later timestamp), so the storage access pattern is stable
across a timestamp advance between simulation and execution. All local tests, the release build,
and the fresh testnet deployment and smoke test above were performed after this fix.

## Expanded Functional Verification (2026-12-16 UTC)

Executed against the deployed testnet contracts above with:

```bash
scripts/build_test_adapter.sh
STELLAR_ACCOUNT=rehoboth-deployer OPERATOR_ACCOUNT=rehoboth-operator \
  scripts/verify_extended_testnet.sh
```

- Admin identity public key: `GDVWAKIBN6V6VT3GALDQ4KEQMG5PX745WGEFN3H4WCKRQB5HMGJX5QLL`
- Separate operator identity public key:
  `GCP76QL2CPHA3ATKC6RTH3VQSSFQVU6MMFU2VIPO5FGOSVTAXKRTSLOL`
- Both identities exist only as local `stellar-cli` identities outside this repository; no secrets
  are recorded here.

The strategy path uses the test-only `MockStrategyAdapter` from `packages/test_utils`. It is a test
double, not a production adapter and not an external DeFi protocol integration. For the completed
run it was deployed to `CD5RLHTZBYNQUMNJWVUWOUOH76G367HWIOARXTAX2XCLQ4IBVUJCOIYT`
(tx `64b297612c7ad2e371a03934ee1a31bf71d830b77385638ed54635ebc8f83113`) and registered as strategy
id `2` (tx `9b667bd31d968a0583c9921905eb061adc86c40de0242adca61efe3198291776`, asset native XLM,
`max_allocation_bps = 2500`). A prior interrupted verification attempt left test-only adapter
`CBXP7CUV7EZ224L7PITSELC7PEY424YH2GTVPVDHEWJ5BZKKYPH6RTJH` and strategy id `1` registered with zero
position; temporary roles and fee configuration were reset before the complete run below. The final
strategy count is `2`.

### Role Separation

- Baseline views: admin implicitly holds roles `0` (Admin) and `9` (Operator); operator initially
  lacks roles `4` (EmergencyAdmin), `9` (Operator), `1` (VaultManager), and `0` (Admin).
- Expected authorization failures, verified by `--send=no` simulation:
  - operator `grant_role` (admin-only) rejected with contract error `#1` (`Unauthorized`)
  - operator `pause_vault` without EmergencyAdmin rejected with `#7` (`RoleNotGranted`)
  - operator `allocate_to_strategy` without Operator/StrategyManager rejected with `#7`
  - operator `set_fee_config` without FeeManager rejected with `#7`
- Role grants by admin (events `RoleGranted`):
  - EmergencyAdmin (`role 4`): tx `f231dde9518be8a90b4a4b1810b1cf9115cd1cf2f4613b1f52bbc6717ce6db2e`
  - Operator (`role 9`): tx `18e4c2948b7fe3abf487af70aff732efebb56f81df42cbbe5658d3fe1bec95ce`
- After grants, views returned `true` for operator roles `4` and `9`, and `false` for roles `1` and
  `0`.
- After the operational checks, admin revoked roles `4` and `9` (events `RoleRevoked`):
  - role `4`: tx `91202881b44f423c52aa8d6e74874e307a7f785f21b44868a36ada24c03ef3b8`
  - role `9`: tx `52e5a0cdd2d213c7a66e3e83be7d1e21754b25b3e30a36fd0510e07472a876f7`
- Post-revocation views returned `false` for both roles; operator `pause_vault` simulation was
  rejected with contract error `#7`.

### Fee Accrual

- Management fee base deposit of `200 XLM` (`2,000,000,000` stroops) by admin:
  tx `48cd544a89af7c528fe16e3a39ded66947f5b625f83226f04186bad3191fd67d`, events `Deposit` and
  `SharesMinted`; vault `total_assets` became `4,015,000,000`.
- Fee configuration set by admin to management `200` bps, performance `2000` bps, fee recipient
  operator: tx `0d17f9b5bda765dfaa8e1d09b2bc0c1c79d70201b591a0e3e3cab94f8b3658e4`, event
  `FeeConfigUpdated`; `get_fee_config` returned the configured values and recipient.
- After a 15-second wait, a `1 XLM` deposit triggered management fee accrual:
  tx `0577041ab21aa21f244c2064750da9e116bb4469f216649da9fc9e2fd1da93d3`, events `Deposit`,
  `FeeCollected`, `SharesMinted`; the `FeeCollected` event carried `fee_kind: 1`, and the operator's
  share-token balance increased from `31` to `94` (63 management-fee shares minted in this run; the
  starting balance included 31 shares from the prior interrupted attempt).
- Performance fee was exercised during strategy harvest below: the harvest transaction emitted
  `FeeCollected` with `fee_kind: 2`, and the operator share balance increased from `94` to
  `1,996,142`.

### Strategy Allocate / Harvest / Recall

- Operator `allocate_to_strategy` for `50,000,000` stroops (strategy id `2`):
  tx `23273f4d86394f6cfb738023882a08cbeb7f2ca6d8b1f7ced216dbca277bf7c9`, event
  `StrategyExecuted`, returned `value_after = 50,000,000`; vault strategy position and adapter
  principal both read back as `50,000,000`.
- Simulated yield funding: transfer of `10,000,000` stroops from admin to the test adapter
  (tx `3f64906e19df48ca77906863400c7c27925c903119a7571501f499ea9df18aab`), then
  `credit_yield` by admin
  (tx `aa29c979437c420d2ef74a3b3f59778bf78504caaa5f64ebca832874672eb382`, event
  `AdapterYieldCredited`); adapter tracked yield read back as `10,000,000`.
- Operator `harvest_strategy`:
  tx `073b524d5686109b77fc878efc72ebd6db15c44b70c5bc07fc59c22801323645`, events
  `StrategyExecuted`, `YieldRecorded`, `FeeCollected` (including `fee_kind: 2`); returned profit
  `10,000,000`; adapter yield read back as `0`; vault `total_assets` became `4,035,000,000`.
- Operator `recall_from_strategy` for `20,000,000` stroops:
  tx `4b3713e8b4af6979dbd4ecd2ea2066036b3517b308e589e768516c636748f46c`, event
  `StrategyExecuted`, returned `actual_received = 20,000,000`; vault position and adapter principal
  both read back as `30,000,000`.

### Emergency Pause Controls

- Operator `block_strategy` (strategy id `2`):
  tx `8c54832d7c4469f48af0e47036aca8a5a876d634cdd2eafd7c2978c044dab42d`, event
  `StrategyBlocked`; `is_strategy_blocked = true`, `is_strategy_paused = true`.
  - `allocate_to_strategy` simulation rejected with contract error `#29` (`StrategyBlocked`).
  - `recall_from_strategy` of `5,000,000` stroops was allowed while blocked:
    tx `4bd3bd1b0b354f36fb1cfb677e5e8cebd4680107f5727a99fb43caa31aea08e6`, event
    `StrategyExecuted`; position became `25,000,000`.
  - Admin `unblock_strategy`: tx `dbc4fbbb6a994eb1c97c01e371cc9578908f3d6afbd9ce629fc86039f3b57a31`,
    event `StrategyUnblocked`; `is_strategy_blocked = false`.
- Operator `pause_vault`:
  tx `03cfa217cf9abec0927d24871f558d5e083fd02ae43799402db6779c6d42366f`, event `VaultPaused`;
  `is_vault_paused = true`, `is_deposit_paused = true`.
  - Deposit simulation rejected with contract error `#19` (`VaultPaused`).
  - `recall_from_strategy` of `5,000,000` stroops was allowed while paused:
    tx `66577072bce9c645ca7b29b3089e194cd63f9ce80c3dfab721f9b42ea606901d`, event
    `StrategyExecuted`; position became `20,000,000`.
  - Admin `unpause_vault`: tx `c4f9e6bea4ae7cfd42020a205e98cb914f8ae961654a70fbf81fbaed8027b7c3`,
    event `VaultUnpaused`; `is_vault_paused = false`.
- Operator `activate_emergency`:
  tx `c2d266cc9d23ed319cd8c0173c1a373cec8bf47ece36eb5c3d6587210311844f`, event
  `EmergencyActivated`; `is_emergency_active = true`, `is_deposit_paused = true`,
  `is_strategy_paused = true`.
  - Deposit simulation rejected with contract error `#19`.
  - `allocate_to_strategy` simulation rejected with contract error `#29`.
  - `recall_from_strategy` of `5,000,000` stroops was allowed during the emergency:
    tx `715c3d7e6184ed63e296e50013bff39b3509a5f6326cb03a6fdd5ef92dcaff64`, event
    `StrategyExecuted`; position became `15,000,000`.
  - Operator `deactivate_emergency` simulation rejected with contract error `#7` (admin-only).
  - Admin `deactivate_emergency`:
    tx `bea27eb50546a8454b81598cbe4d7155f54dd70ccd8b93731c4b7b63f7b3b8fe`, event
    `EmergencyDeactivated`; `is_emergency_active = false`, `is_strategy_paused = false`.

### Yield Distribution

- Admin `configure_pool` for the sample vault and share token with native XLM as reward asset,
  `reward_rate = 100,000` stroops per second, and `period_end` set to current time + 86,400 seconds:
  tx `184a351c19a1f7216507216c97a2df5fb3ac533133412a07c4cfbc6468e569f6`, event
  `RewardPoolConfigured`; `get_pool` returned the configured reward rate and token.
- Admin `fund_pool` with `2,000,000` stroops:
  tx `2ec107280076f8696b69b334a118b157051659ceb836a7c8cae5203ef99fc2b8`, event `YieldRecorded`;
  `get_pool_balance` read back as `2,000,000`.
- After waiting 8 seconds, `get_claimable` for admin returned `499,752` stroops. Admin `claim`:
  tx `39a6b61a5eac8a8703f6acd299bce8e179a710272f8b4f7b7dcbb6ae412d1c4a`, event
  `RewardClaimed`; settled claim was `1,499,256` stroops (accrual continued between the
  view snapshot and claim execution) and `get_pool_balance` decreased to `500,744`.

### Cleanup and Final State

- Operator recalled the remaining `15,000,000` strategy position:
  tx `c7fe6e8091d05af0af28c2128039b68c33133fe3cc116714a8878723754a2ec4`; strategy position and
  adapter principal both read back as `0`.
- Admin reset fee configuration to `0 / 0` bps with the original fee recipient:
  tx `cf102b90e548e7632d80a62d51548bcebb229f9e1f7caa0f7347a9f28e322483`, event
  `FeeConfigUpdated`; verified values.
- Admin revoked operator roles `4` and `9` (see Role Separation above).
- Admin withdrew all admin shares:
  tx `2ba2c650e467570fda0e1332e62d3c5ec8a2745b17a98c8e9e48e44d0b55127b`, events `Withdrawal`,
  `SharesBurned`, and token `transfer`; admin share balance became `0`. The yield pool's
  `total_shares` was updated through share-change notification to `1,996,142`, matching share-token
  `total_supply`.
- Final views: vault `total_assets = 2,000,110`, `total_deployed = 0`, `strategy_count = 2`,
  `is_emergency_active = false`, operator roles `4` and `9` false.
- `scripts/verify_deployment.sh` was re-run after expanded verification with the sample vault/asset
  and all read-only checks passed; its strategy-count line read
  `ok: strategy_registry.get_strategy_count (2)` (the script now accepts any numeric count rather
  than requiring zero).

## Limitations and Disclosures

- Testnet state is operated by SDF and can be reset; these addresses are not production deployments.
- No independent security audit has been completed.
- No external investment protocol integration (e.g., Blend or a DEX) is operational. The smoke test
  only exercises core vault deposit/withdraw with the native testnet asset. Expanded verification
  exercised strategy allocate/recall/harvest only through the test-only `MockStrategyAdapter`; it is
  not evidence for any live external DeFi protocol.
- Testnet now contains test-only artifacts from verification: `MockStrategyAdapter` contracts
  (including adapter `CBXP7CUV7EZ224L7PITSELC7PEY424YH2GTVPVDHEWJ5BZKKYPH6RTJH` left by an earlier
  interrupted run), strategy ids `1` (zero position) and `2` (zero position after cleanup), and
  operator fee shares remaining in the sample vault after admin withdrawal. These are testnet-only
  and do not affect local tests or the deployment record.
- No mainnet deployment exists or is automated.
- The ephemeral testnet identity's secret is not in this repository. Store operational testnet keys
  with appropriate key management if the deployment needs to remain administrable.
