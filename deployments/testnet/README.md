# Testnet Deployment

Run `scripts/deploy_testnet.sh`, `scripts/initialize_contracts.sh`, and
`scripts/verify_deployment.sh` with a funded `stellar-cli` identity to produce and verify
`deployments/testnet/contracts.json`.

Only public addresses, contract IDs, Wasm hashes, and network metadata are recorded. Never record
private keys or seed phrases.

Current recorded status and verification evidence are documented in
`docs/TESTNET_VERIFICATION.md` once a deployment has actually been executed.

A real testnet deployment was executed on 2026-12-15 UTC and its public record is stored in
`contracts.json`. Verification evidence, contract IDs, and smoke-test transactions are recorded in
`docs/TESTNET_VERIFICATION.md`.
