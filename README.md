# Agent Allowance — a Stellar wallet your AI agent cannot overspend

**Stellar Hacks: Full Orbit submission.** A Soroban contract that gives an AI agent a spending budget with hard, on-chain guardrails: a total budget cap, a per-transaction limit, an expiry timestamp, and a recipient allowlist. The agent can pay for API credits, data, and services autonomously — but a prompt-injected, buggy, or compromised agent cannot drain the wallet, pay a random address, or keep spending after the deadline. Every accepted payment emits an on-chain receipt event, and the owner can revoke at any time to reclaim the unspent balance.

## The problem

AI agents increasingly need to pay for things: API credits, compute, data feeds, other agents' services. Today the options are bad:

- **Give the agent your wallet key** — one bad prompt or leaked key and the whole balance is gone.
- **Approve every payment manually** — defeats the point of an autonomous agent.
- **Trust the prompt** ("never spend more than $10") — prompts are not enforcement.

Agent Allowance moves enforcement into a Soroban contract. The rules are set once by the owner; the contract — not the agent — decides what is allowed.

## Who it is for

Anyone running AI agents that spend money: indie hackers with multi-agent workflows, teams buying API credits through agents, agent-to-agent service marketplaces. Stellar fits because payments are fast and cheap, and Soroban gives programmable guardrails with delegated authorization.

## How it works

One contract instance = one allowance for one agent.

| Function | Who | What it does |
|---|---|---|
| `initialize(owner, agent, token, cap, per_tx_limit, expiry, allowlist)` | owner | Sets the rules. Rejects invalid config (e.g. per-tx limit above cap, empty allowlist, past expiry). |
| `deposit(from, amount)` | owner | Funds the allowance (any Stellar token; demo uses native XLM via its SAC). |
| `pay(recipient, amount, memo)` | agent | Pays an allowlisted recipient if every rule passes; emits a `PaymentReceipt` event and returns the remaining budget. |
| `revoke()` | owner | Kill-switch: blocks the agent and refunds the unspent balance to the owner. |
| `get_allowance()` / `remaining()` | anyone | Read state for dashboards and judges. |

`pay` rejects, with distinct contract errors, when: the allowance is revoked (`Revoked`), the expiry has passed (`Expired`), the recipient is not allowlisted (`RecipientNotAllowed`), the amount exceeds the per-transaction limit (`PerTxLimitExceeded`), the payment would exceed the total cap (`BudgetCapExceeded`), or the contract balance is insufficient (`InsufficientBalance`).

## Live on Stellar testnet

Deployed 2026-12-16. Full machine-readable record in [`deployment.json`](deployment.json).

- **Contract:** `CDLCM2DLXQ3IF6PSUZL7MTEE7K4TPL7YM4P3KMK7P2RAWSAWRND4BYU3`
  ([stellar.expert](https://stellar.expert/explorer/testnet/contract/CDLCM2DLXQ3IF6PSUZL7MTEE7K4TPL7YM4P3KMK7P2RAWSAWRND4BYU3))
- **Rules:** cap 10 XLM, per-transaction limit 3 XLM, expiry +7 days, allowlist = one API vendor account.
- **Accepted payments:** 2 XLM ([tx](https://stellar.expert/explorer/testnet/tx/af874cf9d35cf66167b15938dbf07ee0742ca739da3799a7dcefeb0eba7a04ea)), then 3 + 3 XLM ([tx](https://stellar.expert/explorer/testnet/tx/949fbcdd1ab26d1ef64a1f945a26fb4b60a111bfbb653c6ba0f9b536ea838fe7)) — remaining budget 2 XLM.
- **Rejected by the contract** (simulation against the live contract): 5 XLM single payment → `PerTxLimitExceeded`; 1 XLM to a non-allowlisted wallet → `RecipientNotAllowed`; another 3 XLM past the cap → `BudgetCapExceeded`; payment after expiry on a short-lived allowance (`CBXACNNU7ZIABGMQV5SS6H3S7Y3GLYQAPPEGT7ZIYFBKA6STW5L326XH`) → `Expired`.

Web demo: see `web/` (static page with an interactive simulator mirroring the contract rules, plus the on-chain receipts above).

## Run it yourself

Prerequisites: Rust (1.84+) with the `wasm32v1-none` target, [Stellar CLI](https://developers.stellar.org/docs/tools/cli), Node 20+.

```bash
# 1. Unit tests (7 tests: happy path + every rejection case + revoke refund)
cargo test -p agent-allowance

# 2. Build the contract WASM
stellar contract build --package agent-allowance

# 3. Full testnet demo: creates Friendbot-funded throwaway identities,
#    deploys, funds, pays, and shows all four rejections.
npm install
npm run demo

# 4. Web demo (static)
npm run serve   # or open web/index.html
```

No environment variables or secrets are required. The demo script generates throwaway **testnet** keypairs and stores them in `.secrets.local.json` (gitignored) so the deployment can be inspected later; never reuse them on mainnet. `scripts/demo.sh` is an equivalent Stellar CLI version.

## Repository layout

```
contracts/agent-allowance/src/lib.rs    Soroban contract (~200 lines)
contracts/agent-allowance/src/test.rs   unit tests for every rule
scripts/deploy-demo.mjs                 testnet deploy + live demo (stellar-sdk)
scripts/demo.sh                         same flow via Stellar CLI
web/                                    static demo page + simulator
deployment.json                         live contract ID + transaction hashes
```

## Limitations (honest)

- Testnet demo only; the contract is **not audited** — do not use with real funds without review.
- One allowance per contract instance; a factory/multi-agent registry is future work.
- Allowlist is fixed at creation; editing rules means deploying a new allowance (revoke + redeploy).
- Works with any Stellar token contract; the demo uses native XLM. Stablecoin (USDC) allowances are the obvious production configuration.
- Future work: owner-signed rule updates, spending categories, agent-to-agent payment requests, and a wallet UI for owners.

## License

MIT
