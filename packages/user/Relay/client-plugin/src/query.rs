//! The plugin's one module of query text and answer parsing: what it asks
//! its own service (`relay+1`, `../query-service`) through the host.

use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

/// The `data` of an answer; the service's refusal as a failure.
async fn data(query: String) -> Result<Value> {
    let answer = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&answer).map_err(|e| Error::new(format!("the relay service's answer: {e}")))?;
    if let Some(error) = answer["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(Error::of(kind::REFUSED, error["message"].as_str().unwrap_or("the relay service refused the query")));
    }
    match answer["data"].take() {
        Value::Null => Err(Error::new("the relay service's answer has no data")),
        data => Ok(data),
    }
}

fn left_out(what: &str) -> Error {
    Error::new(format!("the relay service's answer leaves out {what}"))
}

/// A channel this chain holds, as far as the plugin reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// Hex.
    pub channel: String,
    pub endorsed: bool,
    pub endpoints: Vec<String>,
}

/// This chain's id, in hex.
pub async fn chain_id() -> Result<String> {
    data("query { chainId }".to_string()).await?["chainId"].as_str().map(str::to_lowercase).ok_or_else(|| left_out("this chain's id"))
}

/// THE CHANNEL THIS CHAIN ACCEPTS MESSAGES FROM `chain` ON: the endorsed
/// one, else its only one. A chain with several and none endorsed has
/// none a page can choose.
pub async fn channel_of(chain: &str) -> Result<Channel> {
    let data = data("query { chains { channel chain endorsed endpoints } }".to_string()).await?;
    let rows = data["chains"].as_array().ok_or_else(|| left_out("the channels"))?;
    let mut of_chain = Vec::new();
    for row in rows {
        if row["chain"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
            continue;
        }
        of_chain.push(Channel {
            channel: row["channel"].as_str().ok_or_else(|| left_out("a channel's id"))?.to_lowercase(),
            endorsed: row["endorsed"].as_bool().ok_or_else(|| left_out("whether a channel is endorsed"))?,
            endpoints: row["endpoints"].as_array().map(|list| list.iter().filter_map(|e| e.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        });
    }
    if let Some(endorsed) = of_chain.iter().find(|channel| channel.endorsed) {
        return Ok(endorsed.clone());
    }
    match of_chain.len() {
        0 => Err(Error::new("this chain has no channel for that chain: nothing from it can be received here until it is registered")),
        1 => Ok(of_chain.remove(0)),
        _ => Err(Error::new("this chain has several channels for that chain and has endorsed none")),
    }
}

/// Whether message `seq` was delivered on the channel.
pub async fn delivered(channel: &str, seq: u64) -> Result<bool> {
    data(format!(r#"query {{ delivered(channel: "{channel}", seq: "{seq}") }}"#)).await?["delivered"].as_bool().ok_or_else(|| left_out("whether the message was delivered"))
}

/// How many messages this chain has sent to `chain`.
pub async fn sent(chain: &str) -> Result<u64> {
    data(format!(r#"query {{ sent(toChain: "{chain}") }}"#)).await?["sent"].as_str().and_then(|n| n.parse().ok()).ok_or_else(|| left_out("how many messages were sent"))
}
