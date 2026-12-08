//! The plugin's one module of query text and answer parsing: what it asks
//! its own service (`bridge+1`, `../query-service`) through the host.
//! Nothing else in the plugin, and nothing in a view, depends on what an
//! answer looks like.

use crate::logic;
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

/// The `data` of an answer; the service's refusal as a failure.
async fn data(query: String) -> Result<Value> {
    let answer = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&answer).map_err(|e| Error::new(format!("the bridge service's answer: {e}")))?;
    if let Some(error) = answer["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(Error::of(kind::REFUSED, error["message"].as_str().unwrap_or("the bridge service refused the query")));
    }
    match answer["data"].take() {
        Value::Null => Err(Error::new("the bridge service's answer has no data")),
        data => Ok(data),
    }
}

fn left_out(what: &str) -> Error {
    Error::new(format!("the bridge service's answer leaves out {what}"))
}

/// Where a wrapped token comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub chain: [u8; 32],
    pub home_token: u32,
    /// The wrapped token here.
    pub token: u32,
}

fn home_of(value: &Value) -> Result<Option<Home>> {
    if value.is_null() {
        return Ok(None);
    }
    let chain = value["homeChain"].as_str().and_then(logic::chain_id).ok_or_else(|| left_out("a home chain"))?;
    let number = |field: &str| value[field].as_u64().map(|n| n as u32).ok_or_else(|| left_out("a token's number"));
    Ok(Some(Home { chain, home_token: number("homeToken")?, token: number("token")? }))
}

/// What a send needs to know of a token and of the chain it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFacts {
    /// The token is a wrapped token: where it comes from.
    pub home: Option<Home>,
    /// Deposits of the token are open at the bridge.
    pub opened: bool,
    /// This chain's producers endorsed a channel for that chain.
    pub endorsed: bool,
}

pub async fn send_facts(token: u32, to_chain: &str) -> Result<SendFacts> {
    let data = data(format!(r#"query {{ home(localToken: {token}) {{ homeChain homeToken token }} opened(token: {token}) endorsed(chain: "{to_chain}") }}"#)).await?;
    Ok(SendFacts {
        home: home_of(&data["home"])?,
        opened: data["opened"].as_bool().ok_or_else(|| left_out("whether the token is open"))?,
        endorsed: data["endorsed"].as_bool().ok_or_else(|| left_out("whether the chain is endorsed"))?,
    })
}

/// The home of a local token; none for a token of this chain.
pub async fn home(token: u32) -> Result<Option<Home>> {
    home_of(&data(format!("query {{ home(localToken: {token}) {{ homeChain homeToken token }} }}")).await?["home"])
}

pub async fn wrapped_tokens() -> Result<Vec<Home>> {
    let data = data("query { wrappedTokens { homeChain homeToken token } }".to_string()).await?;
    let rows = data["wrappedTokens"].as_array().ok_or_else(|| left_out("the wrapped tokens"))?;
    rows.iter().map(|row| home_of(row)?.ok_or_else(|| left_out("a wrapped token"))).collect()
}

fn units(value: &Value, what: &str) -> Result<u64> {
    value.as_str().and_then(|text| text.parse().ok()).ok_or_else(|| left_out(what))
}

/// What is locked of each (token, chain), in the order asked.
pub async fn vaults(asked: &[(u32, String)]) -> Result<Vec<u64>> {
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let fields: String = asked.iter().enumerate().map(|(i, (token, chain))| format!(r#" v{i}: vault(token: {token}, chain: "{chain}")"#)).collect();
    let data = data(format!("query {{{fields} }}")).await?;
    (0..asked.len()).map(|i| units(&data[format!("v{i}")], "what is locked")).collect()
}

/// What the bridge holds for `user` of each token, in the order asked.
pub async fn deposits(user: &str, tokens: &[u32]) -> Result<Vec<u64>> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let fields: String = tokens.iter().enumerate().map(|(i, token)| format!(r#" d{i}: deposit(user: "{user}", token: {token})"#)).collect();
    let data = data(format!("query {{{fields} }}")).await?;
    (0..tokens.len()).map(|i| units(&data[format!("d{i}")], "a deposit")).collect()
}

/// Everything the bridge holds for `user`: (token, a wrapped token, units).
pub async fn all_deposits(user: &str) -> Result<Vec<(u32, bool, u64)>> {
    let data = data(format!(r#"query {{ deposits(user: "{user}") {{ token amount wrapped }} }}"#)).await?;
    let rows = data["deposits"].as_array().ok_or_else(|| left_out("the deposits"))?;
    rows.iter()
        .map(|row| {
            Ok((
                row["token"].as_u64().ok_or_else(|| left_out("a token"))? as u32,
                row["wrapped"].as_bool().ok_or_else(|| left_out("whether it is a wrapped token"))?,
                units(&row["amount"], "a deposit")?,
            ))
        })
        .collect()
}

/// A transfer the user sent, as the service's `sent` event has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEvent {
    pub seq: u64,
    pub to_chain: String,
    pub token: u32,
    pub units: u64,
    pub receiver: String,
    pub locked: bool,
}

/// The newest transfers `user` sent from this chain, the newest first.
pub async fn sent_by(user: &str, first: u32) -> Result<Vec<SentEvent>> {
    let data = data(format!(r#"query {{ sentBy(user: "{user}", first: {first}) {{ seq toChain token amount receiver locked }} }}"#)).await?;
    let rows = data["sentBy"].as_array().ok_or_else(|| left_out("the transfers sent"))?;
    rows.iter()
        .map(|row| {
            Ok(SentEvent {
                seq: units(&row["seq"], "a transfer's number")?,
                to_chain: row["toChain"].as_str().ok_or_else(|| left_out("a chain"))?.to_string(),
                token: row["token"].as_u64().ok_or_else(|| left_out("a token"))? as u32,
                units: units(&row["amount"], "an amount")?,
                receiver: row["receiver"].as_str().ok_or_else(|| left_out("a receiver"))?.to_string(),
                locked: row["locked"].as_bool().ok_or_else(|| left_out("whether it was locked"))?,
            })
        })
        .collect()
}
