#![cfg(test)]
extern crate std;
use std::boxed::Box;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token, vec, Env, String,
};

struct Fixture {
    env: Env,
    client: AgentAllowanceClient<'static>,
    token_client: token::Client<'static>,
    owner: Address,
    agent: Address,
    api_vendor: Address,
    stranger: Address,
}

fn setup(cap: i128, per_tx: i128, expiry: u64) -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let api_vendor = Address::generate(&env);
    let stranger = Address::generate(&env);

    // Test token (stands in for native XLM SAC on testnet).
    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_client = token::Client::new(&env, &token_id.address());
    let token_admin_client = token::StellarAssetClient::new(&env, &token_id.address());
    token_admin_client.mint(&owner, &10_000);

    let contract_id = env.register(AgentAllowance, ());
    let client = AgentAllowanceClient::new(&env, &contract_id);
    client.initialize(
        &owner,
        &agent,
        &token_id.address(),
        &cap,
        &per_tx,
        &expiry,
        &vec![&env, api_vendor.clone()],
    );
    client.deposit(&owner, &cap);

    // Leak env/client lifetimes for test ergonomics (test-only).
    let env_ref: &'static Env = Box::leak(Box::new(env));
    Fixture {
        env: env_ref.clone(),
        client: AgentAllowanceClient::new(env_ref, &contract_id),
        token_client: token::Client::new(env_ref, &token_id.address()),
        owner,
        agent,
        api_vendor,
        stranger,
    }
}

#[test]
fn agent_pays_allowlisted_recipient() {
    let f = setup(1_000, 300, 2_000);
    let remaining = f.client.pay(
        &f.api_vendor,
        &250,
        &String::from_str(&f.env, "api credits"),
    );
    assert_eq!(remaining, 750);
    assert_eq!(f.token_client.balance(&f.api_vendor), 250);
    assert_eq!(f.client.remaining(), 750);
}

#[test]
fn rejects_recipient_outside_allowlist() {
    let f = setup(1_000, 300, 2_000);
    let result = f.client.try_pay(
        &f.stranger,
        &100,
        &String::from_str(&f.env, "send to random wallet"),
    );
    assert_eq!(result, Err(Ok(Error::RecipientNotAllowed)));
}

#[test]
fn rejects_per_tx_limit_exceeded() {
    let f = setup(1_000, 300, 2_000);
    let result = f.client.try_pay(
        &f.api_vendor,
        &301,
        &String::from_str(&f.env, "too big"),
    );
    assert_eq!(result, Err(Ok(Error::PerTxLimitExceeded)));
}

#[test]
fn rejects_budget_cap_exceeded() {
    let f = setup(500, 300, 2_000);
    f.client
        .pay(&f.api_vendor, &300, &String::from_str(&f.env, "first"));
    let result = f.client.try_pay(
        &f.api_vendor,
        &300,
        &String::from_str(&f.env, "overspend"),
    );
    assert_eq!(result, Err(Ok(Error::BudgetCapExceeded)));
}

#[test]
fn rejects_after_expiry() {
    let f = setup(1_000, 300, 2_000);
    f.env.ledger().set_timestamp(2_000);
    let result = f.client.try_pay(
        &f.api_vendor,
        &100,
        &String::from_str(&f.env, "too late"),
    );
    assert_eq!(result, Err(Ok(Error::Expired)));
    assert_eq!(f.client.remaining(), 0);
}

#[test]
fn revoke_refunds_owner_and_blocks_agent() {
    let f = setup(1_000, 300, 2_000);
    f.client
        .pay(&f.api_vendor, &200, &String::from_str(&f.env, "before revoke"));
    let owner_before = f.token_client.balance(&f.owner);
    let refunded = f.client.revoke();
    assert_eq!(refunded, 800);
    assert_eq!(f.token_client.balance(&f.owner), owner_before + 800);

    let result = f.client.try_pay(
        &f.api_vendor,
        &100,
        &String::from_str(&f.env, "after revoke"),
    );
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

#[test]
fn rejects_invalid_config() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let vendor = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(owner.clone());
    let contract_id = env.register(AgentAllowance, ());
    let client = AgentAllowanceClient::new(&env, &contract_id);
    // per-tx limit above cap
    let result = client.try_initialize(
        &owner,
        &agent,
        &token_id.address(),
        &100,
        &200,
        &2_000,
        &vec![&env, vendor],
    );
    assert_eq!(result, Err(Ok(Error::InvalidConfig)));
}
