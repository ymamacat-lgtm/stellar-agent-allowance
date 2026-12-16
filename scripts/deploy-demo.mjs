// Agent Allowance — testnet deployment + live demo.
// Generates throwaway testnet keypairs, funds them via Friendbot, deploys
// the Soroban contract, then runs: accepted payment, per-tx rejection,
// allowlist rejection, budget-cap rejection, and an expiry rejection on a
// second short-lived allowance. Public results go to deployment.json;
// secret keys go to .secrets.local.json (gitignored, testnet only).
import * as StellarSdk from "@stellar/stellar-sdk";
import { readFileSync, writeFileSync, existsSync } from "node:fs";

const RPC_URL = process.env.STELLAR_RPC_URL || "https://soroban-testnet.stellar.org";
const PASSPHRASE = StellarSdk.Networks.TESTNET;
const XLM_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const server = new StellarSdk.rpc.Server(RPC_URL);
const XLM = (n) => BigInt(Math.round(n * 1e7));

async function fund(kp) {
  const r = await fetch(`https://friendbot.stellar.org?addr=${kp.publicKey()}`);
  if (!r.ok) throw new Error(`friendbot failed for ${kp.publicKey()}: ${r.status}`);
}

async function send(sourceKp, operation, label) {
  const account = await server.getAccount(sourceKp.publicKey());
  const tx = new StellarSdk.TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: PASSPHRASE,
  }).addOperation(operation).setTimeout(120).build();
  const sim = await server.simulateTransaction(tx);
  if (StellarSdk.rpc.Api.isSimulationError(sim)) {
    return { label, ok: false, error: sim.error, hash: null };
  }
  const prepared = StellarSdk.rpc.assembleTransaction(tx, sim).build();
  prepared.sign(sourceKp);
  const sent = await server.sendTransaction(prepared);
  if (sent.status === "ERROR") return { label, ok: false, error: JSON.stringify(sent.errorResult), hash: sent.hash };
  let got = await server.getTransaction(sent.hash);
  for (let i = 0; i < 30 && got.status === "NOT_FOUND"; i++) {
    await new Promise((r) => setTimeout(r, 2000));
    got = await server.getTransaction(sent.hash);
  }
  let value = null;
  try { value = got.returnValue ? StellarSdk.scValToNative(got.returnValue)?.toString() : null; } catch {}
  return { label, ok: got.status === "SUCCESS", hash: sent.hash, status: got.status, returnValue: value };
}

function invoke(contractId, fn, args) {
  return StellarSdk.Operation.invokeContractFunction({
    contract: contractId, function: fn, args,
  });
}
const addr = (a) => StellarSdk.nativeToScVal(a, { type: "address" });
const i128 = (n) => StellarSdk.nativeToScVal(n, { type: "i128" });
const u64 = (n) => StellarSdk.nativeToScVal(n, { type: "u64" });
const str = (s) => StellarSdk.nativeToScVal(s, { type: "string" });

async function deployAllowance(owner, agent, vendor, { cap, perTx, expiry }) {
  const wasm = readFileSync(new URL("../target/wasm32v1-none/release/agent_allowance.wasm", import.meta.url));
  const upload = await send(owner, StellarSdk.Operation.uploadContractWasm({ wasm }), "upload wasm");
  if (!upload.ok) throw new Error("wasm upload failed: " + JSON.stringify(upload));
  const wasmHash = Buffer.from(StellarSdk.hash(wasm)).toString("hex");
  const create = await send(owner, StellarSdk.Operation.createCustomContract({
    address: new StellarSdk.Address(owner.publicKey()),
    wasmHash: Buffer.from(wasmHash, "hex"),
    salt: StellarSdk.hash(Buffer.from(`agent-allowance-${Date.now()}-${Math.random()}`)),
  }), "create contract");
  if (!create.ok) throw new Error("create failed: " + JSON.stringify(create));
  // Contract id is deterministic from deployer + salt; read it from the tx meta instead:
  const txInfo = await server.getTransaction(create.hash);
  const contractId = StellarSdk.Address.fromScVal(
    txInfo.returnValue
  ).toString();
  const init = await send(owner, invoke(contractId, "initialize", [
    addr(owner.publicKey()), addr(agent.publicKey()), addr(XLM_SAC),
    i128(cap), i128(perTx), u64(expiry),
    StellarSdk.nativeToScVal([vendor.publicKey()], { type: ["address"] }),
  ]), "initialize");
  if (!init.ok) throw new Error("initialize failed: " + JSON.stringify(init));
  const dep = await send(owner, invoke(contractId, "deposit", [addr(owner.publicKey()), i128(cap)]), "deposit");
  if (!dep.ok) throw new Error("deposit failed: " + JSON.stringify(dep));
  return { contractId, upload, create, init, dep };
}

const owner = StellarSdk.Keypair.random();
const agent = StellarSdk.Keypair.random();
const vendor = StellarSdk.Keypair.random();
const stranger = StellarSdk.Keypair.random();
console.log("Funding testnet identities via Friendbot…");
await Promise.all([owner, agent, vendor, stranger].map(fund));
console.log({ owner: owner.publicKey(), agent: agent.publicKey(), vendor: vendor.publicKey(), stranger: stranger.publicKey() });

const now = Math.floor(Date.now() / 1000);
console.log("Deploying main allowance (cap 10 XLM, per-tx 3 XLM, expiry +7d)…");
const main = await deployAllowance(owner, agent, vendor, { cap: XLM(10), perTx: XLM(3), expiry: now + 7 * 86400 });
console.log("Contract:", main.contractId);

const results = [];
results.push(await send(agent, invoke(main.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(2)), str("api credits")]), "pay vendor 2 XLM"));
results.push(await send(agent, invoke(main.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(5)), str("too big")]), "pay vendor 5 XLM (per-tx)"));
results.push(await send(agent, invoke(main.contractId, "pay", [addr(stranger.publicKey()), i128(XLM(1)), str("random wallet")]), "pay stranger 1 XLM (allowlist)"));
results.push(await send(agent, invoke(main.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(3)), str("more credits")]), "pay vendor 3 XLM"));
results.push(await send(agent, invoke(main.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(3)), str("more credits")]), "pay vendor 3 XLM"));
results.push(await send(agent, invoke(main.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(3)), str("overspend")]), "pay vendor 3 XLM (budget cap)"));

console.log("Deploying short-lived allowance for expiry demo (expiry +45s)…");
const short = await deployAllowance(owner, agent, vendor, { cap: XLM(5), perTx: XLM(3), expiry: Math.floor(Date.now() / 1000) + 45 });
console.log("Short-lived contract:", short.contractId, "— waiting for expiry…");
await new Promise((r) => setTimeout(r, 50000));
results.push(await send(agent, invoke(short.contractId, "pay", [addr(vendor.publicKey()), i128(XLM(1)), str("too late")]), "pay after expiry"));

for (const r of results) console.log(r.ok ? "✅" : "⛔", r.label, r.hash || "", r.ok ? `remaining=${r.returnValue}` : (r.error || r.status || "").toString().slice(0, 300));

const deployment = {
  network: "testnet",
  deployedAt: new Date().toISOString(),
  contractId: main.contractId,
  shortLivedContractId: short.contractId,
  owner: owner.publicKey(), agent: agent.publicKey(),
  vendor: vendor.publicKey(), stranger: stranger.publicKey(),
  capStroops: XLM(10).toString(), perTxStroops: XLM(3).toString(),
  setupTxs: { upload: main.upload.hash, create: main.create.hash, initialize: main.init.hash, deposit: main.dep.hash },
  demoResults: results,
};
writeFileSync(new URL("../deployment.json", import.meta.url), JSON.stringify(deployment, null, 2));
writeFileSync(new URL("../.secrets.local.json", import.meta.url), JSON.stringify({
  note: "Throwaway Stellar TESTNET keys for the demo deployment. Never use on mainnet.",
  owner: owner.secret(), agent: agent.secret(), vendor: vendor.secret(), stranger: stranger.secret(),
}, null, 2));
console.log("Wrote deployment.json (public) and .secrets.local.json (gitignored).");
