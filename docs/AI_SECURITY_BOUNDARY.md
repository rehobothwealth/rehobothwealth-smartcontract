# AI Security Boundary

AI systems, agents, and automated assistants are **not** trusted on-chain actors in RehobothWealth.

## Rules

1. No AI role exists in `AccessManager`. Do not create or grant an on-chain role intended to give
   an AI unrestricted authority.
2. AI must never be able to bypass user authorization. Deposits, withdrawals, claims, and role
   changes require the relevant account's Soroban authorization.
3. The smart contracts are the final authority over balances, shares, risk limits, fees, and
   emergency state. Off-chain AI recommendations cannot override contract checks.
4. Users retain control of their assets. An AI assistant may prepare transactions, explain
   contract state, or index public events, but the user must authorize movements of their funds.
5. Backend/frontend services that use AI must enforce the same boundary: AI output is advisory,
   not a privileged signing authority.
6. No private keys or seed phrases may be exposed to AI systems, logs, prompts, source code,
   committed environment files, or deployment scripts.

## Practical Implications

- Do not grant operational roles (`Operator`, `StrategyManager`, etc.) to an AI-controlled account
  with unrestricted signing keys.
- Human approval and multisig policies should gate role grants, risk changes, strategy
  registrations, and mainnet-related actions.
- Any future automation (for example strategy allocation bots) must operate within on-chain caps
  and separately managed keys, with least privilege and explicit revocation paths.
