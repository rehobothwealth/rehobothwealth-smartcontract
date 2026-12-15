# Testnet Verification Evidence

Recorded from an actual Stellar Testnet deployment performed on 2026-12-15 UTC. This is a
testnet deployment only. The contracts have not been independently audited, no external protocol
integrations are operational, and no mainnet deployment has been performed.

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

## Limitations and Disclosures

- Testnet state is operated by SDF and can be reset; these addresses are not production deployments.
- No independent security audit has been completed.
- No external investment protocol integration (e.g., Blend or a DEX) is operational. The smoke test
  only exercises core vault deposit/withdraw with the native testnet asset.
- No mainnet deployment exists or is automated.
- The ephemeral testnet identity's secret is not in this repository. Store operational testnet keys
  with appropriate key management if the deployment needs to remain administrable.
