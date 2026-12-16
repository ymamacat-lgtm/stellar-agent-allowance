//! Agent Allowance — scoped spending guardrails for AI agents on Stellar.
//!
//! An owner funds this contract and sets hard rules: a total budget cap, a
//! per-transaction limit, an expiry timestamp, and a recipient allowlist.
//! The agent can then pay allowlisted recipients, but the contract rejects
//! any payment that would break the rules — overspend, non-allowlisted
//! recipient, expired allowance, or a revoked allowance. Every accepted
//! payment emits an on-chain receipt event. The owner can revoke at any
//! time and reclaim the unspent balance.
//!
//! One contract instance = one allowance for one agent.

#![no_std]
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    InvalidConfig = 4,
    Revoked = 5,
    Expired = 6,
    RecipientNotAllowed = 7,
    PerTxLimitExceeded = 8,
    BudgetCapExceeded = 9,
    InsufficientBalance = 10,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Allowance {
    pub owner: Address,
    pub agent: Address,
    pub token: Address,
    pub cap: i128,
    pub per_tx_limit: i128,
    pub spent: i128,
    pub expiry: u64,
    pub allowlist: Vec<Address>,
    pub revoked: bool,
}

#[contracttype]
enum DataKey {
    Allowance,
}

/// On-chain receipt for every accepted agent payment.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentReceipt {
    pub agent: Address,
    pub recipient: Address,
    pub amount: i128,
    pub memo: String,
    pub spent_total: i128,
    pub remaining: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllowanceRevoked {
    pub owner: Address,
    pub refunded: i128,
}

#[contract]
pub struct AgentAllowance;

#[contractimpl]
impl AgentAllowance {
    /// Create the allowance. Called once by the owner right after deploy.
    /// `expiry` is a Unix timestamp (seconds); payments at or after it fail.
    pub fn initialize(
        env: Env,
        owner: Address,
        agent: Address,
        token: Address,
        cap: i128,
        per_tx_limit: i128,
        expiry: u64,
        allowlist: Vec<Address>,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Allowance) {
            return Err(Error::AlreadyInitialized);
        }
        if cap <= 0 || per_tx_limit <= 0 || per_tx_limit > cap || allowlist.is_empty() {
            return Err(Error::InvalidConfig);
        }
        if expiry <= env.ledger().timestamp() {
            return Err(Error::InvalidConfig);
        }
        owner.require_auth();
        let allowance = Allowance {
            owner,
            agent,
            token,
            cap,
            per_tx_limit,
            spent: 0,
            expiry,
            allowlist,
            revoked: false,
        };
        env.storage().instance().set(&DataKey::Allowance, &allowance);
        Ok(())
    }

    /// Fund the allowance. Anyone may deposit, but only the owner normally
    /// does; deposits above the cap simply stay reclaimable on revoke.
    pub fn deposit(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        let allowance = Self::load(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        from.require_auth();
        let client = token::Client::new(&env, &allowance.token);
        client.transfer(&from, &env.current_contract_address(), &amount);
        Ok(())
    }

    /// Agent payment. Enforces every guardrail before moving funds.
    pub fn pay(
        env: Env,
        recipient: Address,
        amount: i128,
        memo: String,
    ) -> Result<i128, Error> {
        let mut allowance = Self::load(&env)?;
        allowance.agent.require_auth();

        if allowance.revoked {
            return Err(Error::Revoked);
        }
        if env.ledger().timestamp() >= allowance.expiry {
            return Err(Error::Expired);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if !allowance.allowlist.contains(&recipient) {
            return Err(Error::RecipientNotAllowed);
        }
        if amount > allowance.per_tx_limit {
            return Err(Error::PerTxLimitExceeded);
        }
        if allowance.spent + amount > allowance.cap {
            return Err(Error::BudgetCapExceeded);
        }
        let client = token::Client::new(&env, &allowance.token);
        if client.balance(&env.current_contract_address()) < amount {
            return Err(Error::InsufficientBalance);
        }

        client.transfer(&env.current_contract_address(), &recipient, &amount);
        allowance.spent += amount;
        env.storage()
            .instance()
            .set(&DataKey::Allowance, &allowance);

        let receipt = PaymentReceipt {
            agent: allowance.agent.clone(),
            recipient,
            amount,
            memo,
            spent_total: allowance.spent,
            remaining: allowance.cap - allowance.spent,
        };
        let remaining = receipt.remaining;
        receipt.publish(&env);
        Ok(remaining)
    }

    /// Owner kill-switch: stop the agent and reclaim the unspent balance.
    pub fn revoke(env: Env) -> Result<i128, Error> {
        let mut allowance = Self::load(&env)?;
        allowance.owner.require_auth();
        if allowance.revoked {
            return Err(Error::Revoked);
        }
        allowance.revoked = true;
        env.storage()
            .instance()
            .set(&DataKey::Allowance, &allowance);

        let client = token::Client::new(&env, &allowance.token);
        let balance = client.balance(&env.current_contract_address());
        if balance > 0 {
            client.transfer(&env.current_contract_address(), &allowance.owner, &balance);
        }
        AllowanceRevoked {
            owner: allowance.owner.clone(),
            refunded: balance,
        }
        .publish(&env);
        Ok(balance)
    }

    /// Read the full allowance state (for dashboards / judges).
    pub fn get_allowance(env: Env) -> Result<Allowance, Error> {
        Self::load(&env)
    }

    /// Budget still available to the agent (cap - spent), 0 if revoked/expired.
    pub fn remaining(env: Env) -> Result<i128, Error> {
        let allowance = Self::load(&env)?;
        if allowance.revoked || env.ledger().timestamp() >= allowance.expiry {
            return Ok(0);
        }
        Ok(allowance.cap - allowance.spent)
    }

    fn load(env: &Env) -> Result<Allowance, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Allowance)
            .ok_or(Error::NotInitialized)
    }
}

mod test;
