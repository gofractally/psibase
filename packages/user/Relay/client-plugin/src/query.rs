//! The plugin's one module of query text and answer parsing: what it asks
//! its own service (`relay+1`, `../query-service`) through the host.

use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

/// The `data` of an answer; the service's refusal as a failure.
async fn data(query: String) -> Result<Value> {
    let answer = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&answer)
        .map_err(|e| Error::new(format!("the relay service's answer: {e}")))?;
    if let Some(error) = answer["errors"]
        .as_array()
        .and_then(|errors| errors.first())
    {
        return Err(Error::of(
            kind::REFUSED,
            error["message"]
                .as_str()
                .unwrap_or("the relay service refused the query"),
        ));
    }
    match answer["data"].take() {
        Value::Null => Err(Error::new("the relay service's answer has no data")),
        data => Ok(data),
    }
}

fn left_out(what: &str) -> Error {
    Error::new(format!("the relay service's answer leaves out {what}"))
}

/// This chain's id, in hex.
pub async fn chain_id() -> Result<String> {
    data("query { chainId }".to_string()).await?["chainId"]
        .as_str()
        .map(str::to_lowercase)
        .ok_or_else(|| left_out("this chain's id"))
}

/// THE CHANNEL A SERVICE LISTENS ON for a chain (hex), and the changes
/// of producers of that chain this chain has followed on it. `None`:
/// the service has declared none.
pub async fn listening(service: &str, chain: &str) -> Result<Option<(String, u32)>> {
    let data = data(format!(r#"query {{ listening(service: "{service}", chain: "{chain}") chains {{ channel changes }} }}"#)).await?;
    let Some(channel) = data["listening"].as_str().map(str::to_lowercase) else {
        return Ok(None);
    };
    let changes = data["chains"]
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|row| {
                row["channel"].as_str().map(str::to_lowercase).as_deref() == Some(channel.as_str())
            })
        })
        .and_then(|row| row["changes"].as_u64())
        .ok_or_else(|| left_out("the channel's count of changes"))?;
    Ok(Some((channel, changes as u32)))
}

/// THE CHANNEL A PROOF IS MADE FOR, with the changes of producers this
/// chain has followed on it: the one `given` (which must be a channel of
/// `chain` here); else the one `service` listens on; else the one this
/// chain endorsed for `chain`. `Err` says which of those is missing.
pub async fn channel_for(
    service: &str,
    chain: &str,
    given: Option<&str>,
) -> std::result::Result<(String, u32), String> {
    let asked = data(format!(r#"query {{ listening(service: "{service}", chain: "{chain}") endorsed(chain: "{chain}") chains {{ channel chain changes }} }}"#)).await.map_err(|why| why.to_string())?;
    let changes_of = |channel: &str| {
        asked["chains"].as_array().and_then(|rows| {
            rows.iter()
                .find(|row| {
                    row["channel"].as_str().map(str::to_lowercase).as_deref() == Some(channel)
                        && row["chain"].as_str().map(str::to_lowercase).as_deref() == Some(chain)
                })
                .and_then(|row| row["changes"].as_u64())
        })
    };
    let lower = |value: &Value| value.as_str().map(str::to_lowercase);
    let channel = match given {
        Some(given) => given.trim().to_lowercase(),
        None => match lower(&asked["listening"]).or_else(|| lower(&asked["endorsed"])) {
            Some(channel) => channel,
            None => return Err(format!("{service} has declared no channel for chain {chain}, this chain has endorsed none, and none was named: nothing says which channel to prove it for")),
        },
    };
    match changes_of(&channel) {
        Some(changes) => Ok((channel, changes as u32)),
        None => Err(format!(
            "{channel} is not a channel of chain {chain} on this chain"
        )),
    }
}

/// What this chain holds of a channel's name: (name or empty, its
/// time, its serial, the other channels with the same name, the
/// content id of the profile document that came with it, 36 bytes or
/// none).
pub async fn name_of(channel: &str) -> Result<(String, i64, u32, Vec<String>, Vec<u8>)> {
    let data =
        data("query { chains { channel name profile nameTime nameSerial sameName } }".to_string())
            .await?;
    let row = data["chains"]
        .as_array()
        .and_then(|rows| {
            rows.iter().find(|row| {
                row["channel"].as_str().map(str::to_lowercase).as_deref() == Some(channel)
            })
        })
        .ok_or_else(|| left_out("the channel"))?;
    Ok((
        row["name"].as_str().unwrap_or("").to_string(),
        row["nameTime"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        row["nameSerial"].as_u64().unwrap_or(0) as u32,
        row["sameName"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter_map(|c| c.as_str().map(str::to_lowercase))
                    .collect()
            })
            .unwrap_or_default(),
        content_id(&row["profile"]),
    ))
}

/// (processed, voided): what this chain holds of message `seq` under a
/// channel. `expires`: the message's expiry, where its record is known:
/// the record is then read directly, instead of looked for.
pub async fn processed(channel: &str, seq: u64, expires: Option<i64>) -> Result<(bool, bool)> {
    let given = expires
        .map(|expires| format!(r#", expires: "{expires}""#))
        .unwrap_or_default();
    let data = data(format!(
        r#"query {{ processed(channel: "{channel}", seq: "{seq}"{given}) {{ processed voided }} }}"#
    ))
    .await?;
    match (
        data["processed"]["processed"].as_bool(),
        data["processed"]["voided"].as_bool(),
    ) {
        (Some(processed), Some(voided)) => Ok((processed, voided)),
        _ => Err(left_out("whether the message was processed")),
    }
}

/// Whether this chain holds checkpoint `number` of `chain` on the channel.
pub async fn has_checkpoint(chain: &str, channel: &str, number: u32) -> Result<bool> {
    data(format!(
        r#"query {{ hasCheckpoint(chain: "{chain}", number: {number}, channel: "{channel}") }}"#
    ))
    .await?["hasCheckpoint"]
        .as_bool()
        .ok_or_else(|| left_out("whether the checkpoint is held"))
}

/// The service's refusal that a thing is not ready yet, as that kind.
fn not_ready(why: Error) -> Error {
    match why.text().strip_prefix("not-ready: ") {
        Some(rest) => Error::of(crate::failure::NOT_READY, rest),
        None => why,
    }
}

/// Message `seq` from this chain to `to` with its whole proof (the pssz
/// of `relay_core::MessageProof`), as this chain's relay gives it.
pub async fn export_proof(to: &str, seq: u64, changes: u32) -> Result<Vec<u8>> {
    let data = data(format!(r#"query {{ exportProof(toChain: "{to}", seq: "{seq}", changesKnown: {changes}) {{ proof }} }}"#)).await.map_err(not_ready)?;
    data["exportProof"]["proof"]
        .as_str()
        .and_then(relay_core::unhex)
        .ok_or_else(|| left_out("the message's proof"))
}

/// This chain's claim of descent with its proof (the pssz of
/// `relay_core::ClaimProof`), as this chain's relay gives it.
pub async fn own_claim() -> Result<Vec<u8>> {
    let data = data("query { ownClaim }".to_string()).await?;
    data["ownClaim"]
        .as_str()
        .and_then(relay_core::unhex)
        .ok_or_else(|| left_out("this chain's claim of descent"))
}

/// A content id as `relay+1` gives one (text, `bafkrei…`), as its 36
/// bytes; empty: none, or not the id of one raw chunk.
fn content_id(value: &Value) -> Vec<u8> {
    value
        .as_str()
        .and_then(ipfs_core::Cid::parse)
        .filter(|id| id.is_raw())
        .map(|id| id.to_bytes().to_vec())
        .unwrap_or_default()
}

/// CONTENT OF THIS CHAIN'S OWN CONTENT STORE, by its content id (36
/// bytes), as `relay+1` reads it: the bytes, or none where the store does
/// not hold it. UNCHECKED here: the caller hashes it.
pub async fn stored(id: &[u8]) -> Result<Option<Vec<u8>>> {
    let answer = host::query_as("application/x-relay-content", id.to_vec()).await?;
    Ok(match answer.split_first() {
        Some((1, bytes)) => Some(bytes.to_vec()),
        _ => None,
    })
}

/// The members of a channel's row the plugin asks `relay+1` for.
const NETWORK_ROW: &str = "channel chain name profile profileHeld displayName description icon nameTime sameName endorsed anyOneProducer changes latestCheckpoint { number time }";

/// A channel's row as `relay+1` gives it. (The service's answer is
/// GraphQL: an id is hex text in it.)
fn network_row(row: &Value) -> Result<crate::api::Network> {
    let id = |value: &Value| {
        value
            .as_str()
            .and_then(relay_core::unhex32)
            .map(|id| id.to_vec())
    };
    let seconds = |value: &Value| {
        value
            .as_str()
            .and_then(|n| n.parse::<i64>().ok())
            .unwrap_or(0)
    };
    Ok(crate::api::Network {
        channel: id(&row["channel"]).ok_or_else(|| left_out("a channel's id"))?,
        chain: id(&row["chain"]).ok_or_else(|| left_out("a channel's chain"))?,
        name: row["name"].as_str().unwrap_or("").to_string(),
        profile: content_id(&row["profile"]),
        profile_held: row["profileHeld"].as_bool().unwrap_or(false),
        display_name: row["displayName"].as_str().unwrap_or("").to_string(),
        description: row["description"].as_str().unwrap_or("").to_string(),
        icon: content_id(&row["icon"]),
        name_time: seconds(&row["nameTime"]),
        same_name: row["sameName"]
            .as_array()
            .map(|all| all.iter().filter_map(id).collect())
            .unwrap_or_default(),
        endorsed: row["endorsed"].as_bool().unwrap_or(false),
        any_one_producer: row["anyOneProducer"].as_bool().unwrap_or(false),
        changes: row["changes"].as_u64().unwrap_or(0) as u32,
        checkpoint: row["latestCheckpoint"]["number"].as_u64().unwrap_or(0) as u32,
        checkpoint_time: seconds(&row["latestCheckpoint"]["time"]),
    })
}

/// One page of the channels registered here, as this chain's relay
/// gives them.
pub async fn networks(first: u32, after: Option<&str>) -> Result<crate::api::Networks> {
    let after = after
        .map(|after| format!(r#", after: "{after}""#))
        .unwrap_or_default();
    let data = data(format!(
        "query {{ networks(first: {first}{after}) {{ rows {{ {NETWORK_ROW} }} more }} }}"
    ))
    .await?;
    let page = &data["networks"];
    let rows = page["rows"]
        .as_array()
        .ok_or_else(|| left_out("the channels"))?
        .iter()
        .map(network_row)
        .collect::<Result<Vec<_>>>()?;
    Ok(crate::api::Networks {
        rows,
        more: page["more"].as_bool().unwrap_or(false),
    })
}

/// The channels here of one chain (hex), the endorsed one first.
pub async fn networks_of(chain: &str) -> Result<Vec<crate::api::Network>> {
    let data = data(format!(
        r#"query {{ networksOf(chain: "{chain}") {{ {NETWORK_ROW} }} }}"#
    ))
    .await?;
    data["networksOf"]
        .as_array()
        .ok_or_else(|| left_out("the channels"))?
        .iter()
        .map(network_row)
        .collect()
}

/// One channel (hex), if it is registered here.
pub async fn network(channel: &str) -> Result<Option<crate::api::Network>> {
    let data = data(format!(
        r#"query {{ network(channel: "{channel}") {{ {NETWORK_ROW} }} }}"#
    ))
    .await?;
    match &data["network"] {
        Value::Null => Ok(None),
        row => network_row(row).map(Some),
    }
}

/// When a channel (hex) was registered and by whom, and when it was
/// endorsed, as this chain's relay reads its history events.
pub async fn connected(channel: &str) -> Result<crate::api::Connected> {
    let data = data(format!(r#"query {{ connected(channel: "{channel}") {{ registeredBy registeredTime endorsedTime }} }}"#)).await?;
    let seen = &data["connected"];
    let seconds = |value: &Value| value.as_str().and_then(|n| n.parse::<i64>().ok());
    Ok(crate::api::Connected {
        registered_by: seen["registeredBy"].as_str().unwrap_or("").to_string(),
        registered_time: seconds(&seen["registeredTime"]).unwrap_or(0),
        endorsed_time: seconds(&seen["endorsedTime"]),
    })
}

/// What this chain calls itself with its whole proof (the pssz of
/// `relay_core::NameProof`), as this chain's relay gives it.
pub async fn export_name(changes: Option<u32>) -> Result<Vec<u8>> {
    let given = changes
        .map(|changes| format!("(changesKnown: {changes})"))
        .unwrap_or_default();
    let data = data(format!("query {{ exportName{given} {{ proof }} }}"))
        .await
        .map_err(not_ready)?;
    data["exportName"]["proof"]
        .as_str()
        .and_then(relay_core::unhex)
        .ok_or_else(|| left_out("the name's proof"))
}

/// A channel as this chain holds it: (its chain, the consensus held, the
/// serial of the name held), all hex but the serial. None: there is no
/// such channel here.
pub async fn channel(channel: &str) -> Result<Option<(String, String, u32)>> {
    let data = data("query { chains { channel chain consensus nameSerial } }".to_string()).await?;
    let rows = data["chains"]
        .as_array()
        .ok_or_else(|| left_out("the channels"))?;
    let lower = |value: &Value| value.as_str().map(str::to_lowercase);
    Ok(rows
        .iter()
        .find(|row| lower(&row["channel"]).as_deref() == Some(channel))
        .and_then(|row| {
            Some((
                lower(&row["chain"])?,
                lower(&row["consensus"])?,
                row["nameSerial"].as_u64().unwrap_or(0) as u32,
            ))
        }))
}

/// The channel of `chain` whose consensus now held is `consensus` (hex).
pub async fn channel_with(chain: &str, consensus: &str) -> Result<Option<String>> {
    let data = data("query { chains { channel chain consensus } }".to_string()).await?;
    let rows = data["chains"]
        .as_array()
        .ok_or_else(|| left_out("the channels"))?;
    Ok(rows
        .iter()
        .find(|row| {
            row["chain"].as_str().map(str::to_lowercase).as_deref() == Some(chain)
                && row["consensus"].as_str().map(str::to_lowercase).as_deref() == Some(consensus)
        })
        .and_then(|row| row["channel"].as_str().map(str::to_lowercase)))
}

/// The consensus held on a channel (hex), and the changes followed.
pub async fn known_set(chain: &str, channel: &str) -> Result<(String, u32)> {
    let data = data(format!(
        r#"query {{ knownSet(chain: "{chain}", channel: "{channel}") {{ consensus changes }} }}"#
    ))
    .await?;
    let set = &data["knownSet"];
    Ok((
        set["consensus"]
            .as_str()
            .ok_or_else(|| left_out("the consensus held"))?
            .to_lowercase(),
        set["changes"].as_u64().unwrap_or(0) as u32,
    ))
}

/// Whether the channel holds that block's own event root.
pub async fn has_block_root(chain: &str, channel: &str, number: u32) -> Result<bool> {
    data(format!(
        r#"query {{ hasBlockRoot(chain: "{chain}", number: {number}, channel: "{channel}") }}"#
    ))
    .await?["hasBlockRoot"]
        .as_bool()
        .ok_or_else(|| left_out("whether a block's event root is held"))
}

/// This chain's block time, and how long after its expiry a message can
/// be voided: seconds.
pub async fn times() -> Result<(i64, i64)> {
    let data = data("query { times { now voidWindow } }".to_string()).await?;
    match (
        data["times"]["now"].as_str().and_then(|n| n.parse().ok()),
        data["times"]["voidWindow"].as_i64(),
    ) {
        (Some(now), Some(window)) => Ok((now, window)),
        _ => Err(left_out("this chain's time")),
    }
}

/// How many messages this chain has sent to `chain`.
pub async fn sent(chain: &str) -> Result<u64> {
    data(format!(r#"query {{ sent(toChain: "{chain}") }}"#)).await?["sent"]
        .as_str()
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| left_out("how many messages were sent"))
}
