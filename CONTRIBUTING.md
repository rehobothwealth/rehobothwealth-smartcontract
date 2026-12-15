# Contributing

## Scope

This repository contains only the RehobothWealth Soroban smart contracts, shared Rust packages,
integration tests, deployment scripts, and documentation. Do not add backend or frontend
application code here.

## Rules

- Work on a feature branch. Never commit directly to `main`.
- Never commit private keys, seed phrases, `.env` files, or funded account credentials.
- Never add automatic mainnet deployment. Mainnet deployment requires explicit written approval and
  a separate release procedure.
- Do not claim functionality is deployed, audited, or integrated with an external protocol unless
  there is reproducible evidence in the repository.
- Do not implement fake integrations. Strategy adapters must use the `StrategyAdapterInterface`.
- AI systems or agents must never receive unrestricted authority over user assets; see
  `docs/AI_SECURITY_BOUNDARY.md`.

## Development Checks

Prerequisites:

- Rust (stable toolchain via `rust-toolchain.toml`)
- `wasm32v1-none` target
- `stellar-cli` v30.1.0 or newer v30.x (required by `soroban-sdk` 30 for Wasm builds)

Run before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/build.sh
```

## Pull Requests

Describe:

- what changed and why
- the commands run and their results
- security or accounting implications
- any remaining risks or follow-up work

Keep commits focused. Include tests for behavior changes and update `docs/` when public contracts,
events, errors, storage, or deployment wiring change.
