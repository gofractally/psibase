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
    /// The changes of producers of its chain this chain has followed.
    pub changes: u32,
}

/// This chain's id, in hex.
pub async fn chain_id() -> Result<String> {
    data("query { chainId }".to_string()).await?["chainId"].as_str().map(str::to_lowercase).ok_or_else(|| left_out("this chain's id"))
}

/// THE CHANNEL THIS CHAIN ACCEPTS MESSAGES FROM `chain` ON: the endorsed
/// one, else its only one. A chain with several and none endorsed has
/// none a page can choose.
pub async fn channel_of(chain: &str) -> Result<Channel> {
    match channel_if(chain).await? {
        Some(channel) => Ok(channel),
        None => Err(Error::new("this chain has no channel for that chain: nothing from it can be received here until it is registered")),
    }
}

/// The same; `None`: this chain has no channel for `chain`.
pub async fn channel_if(chain: &str) -> Result<Option<Channel>> {
    let data = data("query { chains { channel chain endorsed changes } }".to_string()).await?;
    let rows = data["chains"].as_array().ok_or_else(|| left_out("the channels"))?;
    let mut of_chain = Vec::new();
    for row in rows {
        if row["chain"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
            continue;
        }
        of_chain.push(Channel {
            channel: row["channel"].as_str().ok_or_else(|| left_out("a channel's id"))?.to_lowercase(),
            endorsed: row["endorsed"].as_bool().ok_or_else(|| left_out("whether a channel is endorsed"))?,
            changes: row["changes"].as_u64().ok_or_else(|| left_out("a channel's count of changes"))? as u32,
        });
    }
    if let Some(endorsed) = of_chain.iter().find(|channel| channel.endorsed) {
        return Ok(Some(endorsed.clone()));
    }
    match of_chain.len() {
        0 => Ok(None),
        1 => Ok(Some(of_chain.remove(0))),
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

/// One message of a channel on this chain: where it is, and while it
/// waits, who sent it and its bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// "not-delivered", "waiting" or "taken".
    pub state: String,
    pub from_service: String,
    pub payload: Vec<u8>,
}

pub async fn message_at(channel: &str, seq: u64) -> Result<Message> {
    let data = data(format!(r#"query {{ messageAt(channel: "{channel}", seq: "{seq}") {{ state fromService payload }} }}"#)).await?;
    let row = &data["messageAt"];
    Ok(Message {
        state: row["state"].as_str().ok_or_else(|| left_out("where the message is"))?.to_string(),
        from_service: row["fromService"].as_str().unwrap_or("").to_string(),
        payload: row["payload"].as_str().and_then(relay_core::unhex).unwrap_or_default(),
    })
}

/// Whether this chain holds checkpoint `number` of `chain` on the channel.
pub async fn has_checkpoint(chain: &str, channel: &str, number: u32) -> Result<bool> {
    data(format!(r#"query {{ hasCheckpoint(chain: "{chain}", number: {number}, channel: "{channel}") }}"#)).await?["hasCheckpoint"].as_bool().ok_or_else(|| left_out("whether the checkpoint is held"))
}

/// A service's inbox on the channel, from message number `first`.
pub async fn inbox_of(channel: &str, service: &str, first: u64) -> Result<crate::api::Waiting> {
    let data = data(format!(r#"query {{ inbox(channel: "{channel}", service: "{service}", first: "{first}") {{ waiting limit full messages {{ seq fromService payload }} }} }}"#)).await?;
    let inbox = &data["inbox"];
    let mut messages = Vec::new();
    for row in inbox["messages"].as_array().ok_or_else(|| left_out("the waiting messages"))? {
        messages.push(crate::api::WaitingMessage {
            seq: row["seq"].as_str().and_then(|n| n.parse().ok()).ok_or_else(|| left_out("a message's number"))?,
            from_service: row["fromService"].as_str().ok_or_else(|| left_out("who sent a message"))?.to_string(),
            payload: row["payload"].as_str().and_then(relay_core::unhex).ok_or_else(|| left_out("a message's bytes"))?,
        });
    }
    match (inbox["waiting"].as_u64(), inbox["limit"].as_u64(), inbox["full"].as_bool()) {
        (Some(waiting), Some(limit), Some(full)) => Ok(crate::api::Waiting { waiting: waiting as u32, limit: limit as u32, full, messages }),
        _ => Err(left_out("how full the inbox is")),
    }
}

/// How many messages wait in a service's inbox on the channel, and the
/// most that may.
pub async fn inbox(channel: &str, service: &str) -> Result<(u64, u64)> {
    let data = data(format!(r#"query {{ inbox(channel: "{channel}", service: "{service}") {{ waiting limit }} }}"#)).await?;
    match (data["inbox"]["waiting"].as_u64(), data["inbox"]["limit"].as_u64()) {
        (Some(waiting), Some(limit)) => Ok((waiting, limit)),
        _ => Err(left_out("how full the inbox is")),
    }
}
