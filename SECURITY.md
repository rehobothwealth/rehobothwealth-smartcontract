# Security Policy

## Status

The contracts in this repository have **not** been independently audited. Do not treat them as
production-ready or deploy them to mainnet without an independent security audit and a separate
approved release procedure.

## Reporting a Vulnerability

Do not open a public issue for a suspected vulnerability. Report it privately to the repository
maintainers using GitHub's private vulnerability reporting / Security Advisory feature for
`rehobothwealth/rehobothwealth-smartcontract`. Include:

- affected contract or package
- description of the issue and impact
- suggested reproduction steps or proof of concept
- any relevant deployment or commit identifiers

Do not include private keys, seed phrases, or funded testnet credentials in a report.

## Security Expectations

- All user and privileged state changes require Soroban authorization.
- Shares are non-transferable; only the bound vault can mint and burn shares.
- Withdrawals remain available during vault deactivation, vault pauses, and global emergencies.
- The vault uses a reentrancy lock and effects-before-interactions ordering.
- Risk limits are enforced in `RiskManager`; emergency overrides may only tighten limits.
- Mainnet deployment is never automated from CI.

See `docs/SECURITY.md`, `docs/THREAT_MODEL.md`, and `docs/RESIDUAL_RISKS.md` for the model and
disclosed limitations.
