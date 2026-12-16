#!/usr/bin/env bash
# Agent Allowance — end-to-end testnet demo.
# Creates throwaway testnet identities (Friendbot-funded), deploys the
# contract, funds an allowance, then shows one accepted payment and three
# contract rejections. No real funds; secret keys stay in your local
# Stellar CLI config and are never printed.
set -u
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
cd "$(dirname "$0")/.."

NET=testnet
# Native XLM Stellar Asset Contract on testnet:
XLM_SAC=CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC
STAMP=$(date +%s)
OWNER=aa-owner-$STAMP; AGENT=aa-agent-$STAMP; VENDOR=aa-vendor-$STAMP; STRANGER=aa-stranger-$STAMP

echo "== Building contract =="
stellar contract build --package agent-allowance || exit 1

echo "== Creating + funding testnet identities =="
for id in $OWNER $AGENT $VENDOR $STRANGER; do
  stellar keys generate "$id" --network $NET --fund >/dev/null 2>&1
  echo "$id  $(stellar keys address "$id")"
done

echo "== Deploying =="
CONTRACT=$(stellar contract deploy \
  --wasm target/wasm32v1-none/release/agent_allowance.wasm \
  --source-account "$OWNER" --network $NET)
echo "CONTRACT_ID=$CONTRACT"

EXPIRY=$(( $(date +%s) + 7*24*3600 ))
echo "== Initializing allowance: cap 10 XLM, per-tx 3 XLM, expiry +7d, allowlist=[vendor] =="
stellar contract invoke --id "$CONTRACT" --source-account "$OWNER" --network $NET -- \
  initialize --owner "$(stellar keys address $OWNER)" \
  --agent "$(stellar keys address $AGENT)" \
  --token "$XLM_SAC" --cap 100000000 --per_tx_limit 30000000 \
  --expiry "$EXPIRY" --allowlist "[\"$(stellar keys address $VENDOR)\"]"

echo "== Owner deposits 10 XLM =="
stellar contract invoke --id "$CONTRACT" --source-account "$OWNER" --network $NET -- \
  deposit --from "$(stellar keys address $OWNER)" --amount 100000000

echo "== Agent pays vendor 2 XLM (should succeed) =="
stellar contract invoke --id "$CONTRACT" --source-account "$AGENT" --network $NET -- \
  pay --recipient "$(stellar keys address $VENDOR)" --amount 20000000 --memo "api credits"

echo "== Agent tries 5 XLM in one tx (should reject: PerTxLimitExceeded) =="
stellar contract invoke --id "$CONTRACT" --source-account "$AGENT" --network $NET -- \
  pay --recipient "$(stellar keys address $VENDOR)" --amount 50000000 --memo "too big" || true

echo "== Agent tries paying a stranger (should reject: RecipientNotAllowed) =="
stellar contract invoke --id "$CONTRACT" --source-account "$AGENT" --network $NET -- \
  pay --recipient "$(stellar keys address $STRANGER)" --amount 10000000 --memo "random wallet" || true

echo "== Remaining budget =="
stellar contract invoke --id "$CONTRACT" --source-account "$AGENT" --network $NET -- remaining

echo "Done. Contract: https://stellar.expert/explorer/testnet/contract/$CONTRACT"
