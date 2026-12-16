// Live testnet deployment (see deployment.json). Amounts in stroops (1 XLM = 10,000,000).
window.AGENT_ALLOWANCE = {
  contractId: "CDLCM2DLXQ3IF6PSUZL7MTEE7K4TPL7YM4P3KMK7P2RAWSAWRND4BYU3",
  cap: 100000000,        // 10 XLM
  perTx: 30000000,       // 3 XLM
  expiryLabel: "7 days",
  receipts: [
    { ok: true,  title: "Agent paid API vendor 2 XLM", detail: "Accepted. Remaining budget 8 XLM. Receipt event emitted on-chain.", hash: "af874cf9d35cf66167b15938dbf07ee0742ca739da3799a7dcefeb0eba7a04ea" },
    { ok: false, title: "Agent tried 5 XLM in one payment", detail: "Rejected by contract: PerTxLimitExceeded (Error #8). Per-transaction limit is 3 XLM." },
    { ok: false, title: "Agent tried paying a random wallet 1 XLM", detail: "Rejected by contract: RecipientNotAllowed (Error #7). Only the allowlisted vendor can be paid." },
    { ok: true,  title: "Agent paid vendor 3 XLM + 3 XLM", detail: "Accepted. Remaining budget down to 2 XLM.", hash: "949fbcdd1ab26d1ef64a1f945a26fb4b60a111bfbb653c6ba0f9b536ea838fe7" },
    { ok: false, title: "Agent tried another 3 XLM (would exceed 10 XLM cap)", detail: "Rejected by contract: BudgetCapExceeded (Error #9). Total spending can never pass the cap." },
    { ok: false, title: "Agent tried paying after expiry (short-lived allowance CBXACNNU…26XH)", detail: "Rejected by contract: Expired (Error #6)." }
  ]
};
