# Deployments

Deployment records are written only from actual deployments. Never invent contract addresses.

- `deployments/testnet/contracts.json` — public testnet deployment record produced by
  `scripts/deploy_testnet.sh` (when present).
- `deployments/mainnet/` — mainnet is not deployed. Mainnet requires explicit approval, an
  independent audit, and a separate release procedure. No automated mainnet deployment exists.

No private keys, seed phrases, or environment files belong in this directory.
