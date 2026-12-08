//! THE OTHER CHAIN, asked through a provider's two hosts (`relay.<root>`
//! and `merkle.<root>`) by the host's `outside` call. This is the one
//! module that knows what that chain's answers look like.
//!
//! NOTHING HERE IS TRUSTED. An answer is parsed; what does not parse, or
//! is not about the chain and message asked for, is a failure. What does
//! is shown as that chain's word or handed to this chain, which checks
//! it. No answer chooses a host, an account or an action.

use psibase_client_plugin::host::{self, OutsideRequest};
use psibase_client_plugin::{kind, Error, Result};
use relay_core::{hex, message_key, unhex, unhex32, Carried, ChainId, CheckpointClaim, ClaimProof, DescentClaim, EventsClaim, Message, RelayClaim, RelayProof};
use serde_json::Value;

/// A provider's root host as it is kept: a DNS name, optionally `:port`,
/// lower case. Not an address, not a link.
pub fn root_of(text: &str) -> Result<String> {
    let root = text.trim().to_lowercase();
    let wrong = || Error::new("a provider is named by its host: a name like example.org, or example.org:8443; not a link and not a number address");
    let (name, port) = match root.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (root.as_str(), None),
    };
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) || port.parse::<u32>().map_or(true, |port| port == 0 || port > 65535) {
            return Err(wrong());
        }
    }
    let labels: Vec<&str> = name.split('.').collect();
    let label_ok = |label: &&str| !label.is_empty() && label.len() <= 63 && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !label.starts_with('-') && !label.ends_with('-');
    // (`relay.` and `merkle.` are put before it: the whole name stays a name.)
    if name.len() > 240 || labels.len() < 2 || !labels.iter().all(label_ok) || labels.last().is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit())) {
        return Err(wrong());
    }
    Ok(root)
}

/// The two hosts the plugin asks of a provider.
pub fn relay_host(root: &str) -> String {
    format!("relay.{root}")
}
pub fn merkle_host(root: &str) -> String {
    format!("merkle.{root}")
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn short(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// A query of a service's public GraphQL on the other network: its
/// `data`. A host that is not on the user's list is `not-allowed`, in
/// words that name the host and why this plugin asks it.
async fn ask(at: &str, chain: &str, query: &str) -> Result<Value> {
    // A GET with no header of ours needs no preflight; a psibase node
    // answers a query in the address.
    let request = OutsideRequest { method: "GET".to_string(), path: format!("/graphql?query={}", encoded(&format!("query {{ {query} }}"))), content_type: String::new(), body: Vec::new() };
    let answer = match host::outside(at, request).await {
        Ok(answer) => answer,
        Err(why) if why.kind() == kind::NOT_ALLOWED => {
            return Err(Error::of(
                kind::NOT_ALLOWED,
                format!(
                    "{at} is not on your list of outside hosts for {} through relay. It is a host of the provider entered for chain {chain}; relay asks two hosts of a provider, relay.<provider> and merkle.<provider>, and each is its own entry on the list.",
                    host::origin()
                ),
            ));
        }
        Err(why) => return Err(why),
    };
    if answer.status != 200 {
        return Err(Error::new(format!("{at} answered {}", answer.status)));
    }
    let mut answer: Value = serde_json::from_slice(&answer.body).map_err(|_| Error::new(format!("{at} did not answer a query")))?;
    if let Some(error) = answer["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(Error::new(format!("{at} refused the query: {}", short(error["message"].as_str().unwrap_or("")))));
    }
    match answer["data"].take() {
        Value::Null => Err(Error::new(format!("{at} did not answer a query"))),
        data => Ok(data),
    }
}

fn left_out(at: &str, what: &str) -> Error {
    Error::new(format!("{at}'s answer leaves out {what}"))
}

fn bytes_of(value: &Value, at: &str, what: &str) -> Result<Vec<u8>> {
    value.as_str().and_then(unhex).ok_or_else(|| left_out(at, what))
}

/// The provider is of another chain than the one it was entered for.
fn other_chain(root: &str, chain: &str) -> Error {
    Error::new(format!("{root} is not a provider of chain {chain}: it says it is another chain"))
}

/// What the other chain's relay says: that it is `chain`, and how many
/// messages it has sent to `to`.
pub async fn sent(root: &str, chain: &str, to: &str) -> Result<u64> {
    let at = relay_host(root);
    let data = ask(&at, chain, &format!(r#"chainId sent(toChain: "{to}")"#)).await?;
    if data["chainId"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
        return Err(other_chain(root, chain));
    }
    data["sent"].as_str().and_then(|n| n.parse().ok()).ok_or_else(|| left_out(&at, "how many messages were sent"))
}

/// Where a message is ON THE OTHER CHAIN, as its relay says: the states
/// of `relay+1`'s `messageAt` there, on the channel that chain accepts
/// `here` on. `None`: it has no such channel a page can choose.
pub async fn arrived(root: &str, chain: &str, here: &str, seq: u64) -> Result<Option<String>> {
    let at = relay_host(root);
    let data = ask(&at, chain, "chainId chains { channel chain endorsed }").await?;
    if data["chainId"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
        return Err(other_chain(root, chain));
    }
    let rows: Vec<&Value> = data["chains"].as_array().map(|rows| rows.iter().filter(|row| row["chain"].as_str().map(str::to_lowercase).as_deref() == Some(here)).collect()).unwrap_or_default();
    let channel = match rows.iter().find(|row| row["endorsed"] == true) {
        Some(row) => row,
        None if rows.len() == 1 => &rows[0],
        None => return Ok(None),
    };
    let Some(channel) = channel["channel"].as_str().filter(|channel| unhex32(channel).is_some()) else {
        return Err(left_out(&at, "a channel's id"));
    };
    let data = ask(&at, chain, &format!(r#"messageAt(channel: "{channel}", seq: "{seq}") {{ state }}"#)).await?;
    Ok(Some(data["messageAt"]["state"].as_str().ok_or_else(|| left_out(&at, "where the message is"))?.to_string()))
}

/// What the other chain's merkle service gives of one message.
#[derive(Debug, Clone, Default)]
pub struct Proven {
    /// The message, if the chain has it: its key and bytes, and read.
    pub message: Option<(Carried, Message)>,
    /// The checkpoint block under which it is, or will be, proven. 0:
    /// not said.
    pub checkpoint: u32,
    /// Its block and its path to the checkpoint's range root: the events
    /// claim, and what goes beside the transaction for it. None: not
    /// provable yet.
    pub events: Option<(EventsClaim, Evidence)>,
    /// The last block of that chain its node says cannot be undone.
    pub irreversible: u32,
}

impl Proven {
    /// The message can be carried now.
    pub fn ready(&self) -> bool {
        self.message.is_some() && self.events.is_some() && self.checkpoint != 0 && self.irreversible >= self.checkpoint
    }
}

/// WHAT A TRANSACTION CARRIES FOR ONE CLAIM: the claim's digest, as the
/// transaction's claim for `verify-rly`, and beside it the claim with
/// its proof. The claim itself goes in the action that stands on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub digest: Vec<u8>,
    pub proof: Vec<u8>,
}

/// A claim and its proof as the provider gave them (`claim`, `proof`:
/// hex of their pssz), read: the claim must be one of relay's and about
/// `chain`. (This chain's verify service checks it against its proof;
/// this is only so that nothing else is handed over.)
fn claim_of(given: &Value, chain: &ChainId, at: &str) -> Result<(RelayClaim, Evidence)> {
    let claim = psio::from_pssz::<RelayClaim>(&bytes_of(&given["claim"], at, "the claim")?).map_err(|_| left_out(at, "a claim that can be read"))?;
    let proof = psio::from_pssz::<RelayProof>(&bytes_of(&given["proof"], at, "the proof")?).map_err(|_| left_out(at, "a proof that can be read"))?;
    let of = match &claim {
        RelayClaim::Checkpoint(claim) => claim.chain,
        RelayClaim::Events(claim) => claim.chain,
        RelayClaim::Descent(claim) => claim.chain,
    };
    if of != *chain {
        return Err(Error::new(format!("{at} gave a claim about another chain")));
    }
    let evidence = Evidence { digest: claim.digest().to_vec(), proof: ClaimProof::pack(&claim, &proof) };
    Ok((claim, evidence))
}

/// Message `seq` from `chain` to `here`, as `chain`'s merkle service has
/// it. `changes`: the changes of producers this chain has followed.
pub async fn proven(root: &str, chain: &str, here: &str, seq: u64, changes: u32) -> Result<Proven> {
    let at = merkle_host(root);
    let (from, to) = (unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?, unhex32(here).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?);
    let key = message_key(&to, seq);
    let data = ask(
        &at,
        chain,
        &format!(
            r#"identity {{ chain irreversible }} proofs(relay: "relay", keys: ["{}"], changesKnown: {changes}, checkpointsHeld: []) {{ found {{ key value }} proven {{ checkpoint keys claim proof }} waiting {{ key checkpoint }} }}"#,
            hex(&key)
        ),
    )
    .await?;
    if data["identity"]["chain"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
        return Err(other_chain(root, chain));
    }
    let mut out = Proven { irreversible: data["identity"]["irreversible"].as_u64().unwrap_or(0) as u32, ..Proven::default() };
    let proofs = &data["proofs"];
    let hex_key = hex(&key);
    let is_key = |value: &Value| value.as_str().map(str::to_lowercase).as_deref() == Some(hex_key.as_str());
    if let Some(found) = proofs["found"].as_array().and_then(|found| found.iter().find(|event| is_key(&event["key"]))) {
        let bytes = bytes_of(&found["value"], &at, "the message's bytes")?;
        let message = psio::from_pssz::<Message>(&bytes).map_err(|_| left_out(&at, "a message that can be read"))?;
        if message.fromChain != from || message.toChain != to || message.seq != seq {
            return Err(Error::new(format!("{at} gave another message than the one asked for")));
        }
        out.message = Some((Carried { key: key.clone(), message: bytes }, message));
    }
    if let Some(proven) = proofs["proven"].as_array().and_then(|proven| proven.iter().find(|proven| proven["keys"].as_array().is_some_and(|keys| keys.iter().any(is_key)))) {
        let (RelayClaim::Events(read), evidence) = claim_of(proven, &from, &at)? else {
            return Err(left_out(&at, "an events claim"));
        };
        out.checkpoint = read.checkpoint;
        out.events = Some((read, evidence));
    } else if let Some(waiting) = proofs["waiting"].as_array().and_then(|waiting| waiting.iter().find(|waiting| is_key(&waiting["key"]))) {
        out.checkpoint = waiting["checkpoint"].as_u64().unwrap_or(0) as u32;
    }
    Ok(out)
}

/// The proof of checkpoint `number` of `chain`, from the consensus this
/// chain holds after `changes` changes: the claim, and what goes beside
/// the transaction for it.
pub async fn checkpoint(root: &str, chain: &str, number: u32, changes: u32) -> Result<(CheckpointClaim, Evidence)> {
    let at = merkle_host(root);
    let from = unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?;
    let data = ask(&at, chain, &format!("checkpoint(number: {number}, changesKnown: {changes}) {{ claim proof }}")).await?;
    match claim_of(&data["checkpoint"], &from, &at)? {
        (RelayClaim::Checkpoint(read), evidence) if read.checkpoint == number => Ok((read, evidence)),
        _ => Err(left_out(&at, "the checkpoint asked for")),
    }
}

/// The proof that `chain`'s producers descend from its chain id: the
/// claim, and what goes beside the transaction for it.
pub async fn descent(root: &str, chain: &str) -> Result<(DescentClaim, Evidence)> {
    let at = merkle_host(root);
    let from = unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?;
    let data = ask(&at, chain, "descent { claim proof }").await?;
    match claim_of(&data["descent"], &from, &at)? {
        (RelayClaim::Descent(read), evidence) => Ok((read, evidence)),
        _ => Err(left_out(&at, "a descent claim")),
    }
}
