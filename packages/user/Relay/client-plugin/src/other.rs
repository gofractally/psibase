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
use relay_core::{
    hex, message_key, unhex, unhex32, ChainId, CheckpointClaim, ClaimProof, EventsClaim, NameEvent,
    Record, RelayClaim, RelayProof,
};
use serde_json::Value;

/// A provider's root host as it is kept: a DNS name, optionally `:port`,
/// lower case. Not an address, not a link.
pub fn root_of(text: &str) -> Result<String> {
    let root = text.trim().to_lowercase();
    let wrong = || {
        Error::new("a provider is named by its host: a name like example.org, or example.org:8443; not a link and not a number address")
    };
    let (name, port) = match root.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (root.as_str(), None),
    };
    if let Some(port) = port {
        if port.is_empty()
            || port.len() > 5
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port
                .parse::<u32>()
                .map_or(true, |port| port == 0 || port > 65535)
        {
            return Err(wrong());
        }
    }
    let labels: Vec<&str> = name.split('.').collect();
    let label_ok = |label: &&str| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    // (`relay.` and `merkle.` are put before it: the whole name stays a name.)
    if name.len() > 240
        || labels.len() < 2
        || !labels.iter().all(label_ok)
        || labels
            .last()
            .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
    {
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
/// The host a network's content is fetched from: its content store.
pub fn ipfs_host(root: &str) -> String {
    format!("ipfs.{root}")
}

/// CONTENT A NETWORK SERVES BY ITS ID: the bytes at `/ipfs/<id>` on its
/// content store, at most `most` of them. UNTRUSTED: the caller checks
/// them against the id. A host that is not on the person's list is
/// `not-allowed`, in words that name it. Nothing: that store has no such
/// content, asks who is asking (a node that lets no visitor read without
/// a session answers 401 there), or what it has is longer than `most`.
pub async fn content(root: &str, id: &str, most: usize) -> Result<Option<Vec<u8>>> {
    let at = ipfs_host(root);
    let request = OutsideRequest {
        method: "GET".to_string(),
        path: format!("/ipfs/{id}"),
        content_type: String::new(),
        body: Vec::new(),
    };
    let answer = match host::outside(&at, request).await {
        Ok(answer) => answer,
        Err(why) if why.kind() == kind::NOT_ALLOWED => {
            return Err(Error::of(kind::NOT_ALLOWED, format!("{at} is not on your list of outside hosts for {} through relay. It is where that network's profile and icon are fetched from", host::origin())));
        }
        Err(why) => return Err(why),
    };
    Ok(
        (answer.status == 200 && !answer.body.is_empty() && answer.body.len() <= most)
            .then_some(answer.body),
    )
}

fn short(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// A query of a service's public GraphQL on the other network: its
/// `data`. A host that is not on the user's list is `not-allowed`, in
/// words that name the host and why this plugin asks it.
async fn ask(at: &str, chain: &str, query: &str) -> Result<Value> {
    // A POST of the query as GraphQL text. (A psibase node answers a query
    // in the address too, but takes it as written, not percent-decoded,
    // and a query has spaces and quotes that an address cannot hold. In a
    // browser this content type costs a preflight, which the node
    // answers.)
    let request = OutsideRequest {
        method: "POST".to_string(),
        path: "/graphql".to_string(),
        content_type: "application/graphql".to_string(),
        body: format!("query {{ {query} }}").into_bytes(),
    };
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
    let mut answer: Value = serde_json::from_slice(&answer.body)
        .map_err(|_| Error::new(format!("{at} did not answer a query")))?;
    if let Some(error) = answer["errors"]
        .as_array()
        .and_then(|errors| errors.first())
    {
        return Err(Error::new(format!(
            "{at} refused the query: {}",
            short(error["message"].as_str().unwrap_or(""))
        )));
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
    value
        .as_str()
        .and_then(unhex)
        .ok_or_else(|| left_out(at, what))
}

/// The provider is of another chain than the one it was entered for.
fn other_chain(root: &str, chain: &str) -> Error {
    Error::new(format!(
        "{root} is not a provider of chain {chain}: it says it is another chain"
    ))
}

/// WHICH CHAIN IS AT AN ADDRESS: what the relay of the network at `root`
/// says its chain id is (hex, lower case). Its own word.
pub async fn identity(root: &str) -> Result<String> {
    let at = relay_host(root);
    let data = ask(&at, root, "chainId").await?;
    data["chainId"]
        .as_str()
        .map(str::to_lowercase)
        .filter(|id| relay_core::unhex32(id).is_some())
        .ok_or_else(|| left_out(&at, "its chain id"))
}

/// What the other chain's relay says: that it is `chain`, and how many
/// messages it has sent to `to`.
pub async fn sent(root: &str, chain: &str, to: &str) -> Result<u64> {
    let at = relay_host(root);
    let data = ask(&at, chain, &format!(r#"chainId sent(toChain: "{to}")"#)).await?;
    if data["chainId"].as_str().map(str::to_lowercase).as_deref() != Some(chain) {
        return Err(other_chain(root, chain));
    }
    data["sent"]
        .as_str()
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| left_out(&at, "how many messages were sent"))
}

/// What the other chain's merkle service gives of one message.
#[derive(Debug, Clone, Default)]
pub struct Proven {
    /// The message's record, if the chain has it.
    pub message: Option<Record>,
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
        self.message.is_some()
            && self.events.is_some()
            && self.checkpoint != 0
            && self.irreversible >= self.checkpoint
    }
}

pub use psibase_client_plugin::host::Evidence;

/// A claim and its proof as the provider gave them (`claim`, `proof`:
/// hex of their pssz), read: the claim must be one of relay's and about
/// `chain`. (This chain's verify service checks it against its proof;
/// this is only so that nothing else is handed over.)
fn claim_of(given: &Value, chain: &ChainId, at: &str) -> Result<(RelayClaim, Evidence)> {
    let claim = psio::from_pssz::<RelayClaim>(&bytes_of(&given["claim"], at, "the claim")?)
        .map_err(|_| left_out(at, "a claim that can be read"))?;
    let proof = psio::from_pssz::<RelayProof>(&bytes_of(&given["proof"], at, "the proof")?)
        .map_err(|_| left_out(at, "a proof that can be read"))?;
    let of = match &claim {
        RelayClaim::Checkpoint(claim) | RelayClaim::Block(claim) => claim.chain,
        RelayClaim::Events(claim) | RelayClaim::BlockEvents(claim) => claim.chain,
        RelayClaim::Descent(claim) => claim.chain,
    };
    if of != *chain {
        return Err(Error::new(format!("{at} gave a claim about another chain")));
    }
    // WHAT A TRANSACTION CARRIES FOR ONE CLAIM: its digest, as the
    // transaction's claim for `verify-rly`, and beside it the claim with
    // its proof. The claim itself goes in the action that stands on it.
    let evidence = Evidence {
        verify_service: relay_core::VERIFY_RELAY.to_string(),
        claim: claim.digest().to_vec(),
        proof: ClaimProof::pack(&claim, &proof),
    };
    Ok((claim, evidence))
}

/// Message `seq` from `chain` to `here`, as `chain`'s merkle service has
/// it. `changes`: the changes of producers this chain has followed.
pub async fn proven(root: &str, chain: &str, here: &str, seq: u64, changes: u32) -> Result<Proven> {
    let at = merkle_host(root);
    let (from, to) = (
        unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?,
        unhex32(here).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?,
    );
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
    if data["identity"]["chain"]
        .as_str()
        .map(str::to_lowercase)
        .as_deref()
        != Some(chain)
    {
        return Err(other_chain(root, chain));
    }
    let mut out = Proven {
        irreversible: data["identity"]["irreversible"].as_u64().unwrap_or(0) as u32,
        ..Proven::default()
    };
    let proofs = &data["proofs"];
    let hex_key = hex(&key);
    let is_key =
        |value: &Value| value.as_str().map(str::to_lowercase).as_deref() == Some(hex_key.as_str());
    if let Some(found) = proofs["found"]
        .as_array()
        .and_then(|found| found.iter().find(|event| is_key(&event["key"])))
    {
        let bytes = bytes_of(&found["value"], &at, "the message's record")?;
        let message = psio::from_pssz::<Record>(&bytes)
            .map_err(|_| left_out(&at, "a record that can be read"))?;
        if message.fromChain != from || message.toChain != to || message.seq != seq {
            return Err(Error::new(format!(
                "{at} gave another message than the one asked for"
            )));
        }
        out.message = Some(message);
    }
    if let Some(proven) = proofs["proven"].as_array().and_then(|proven| {
        proven.iter().find(|proven| {
            proven["keys"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(is_key))
        })
    }) {
        let (RelayClaim::Events(read), evidence) = claim_of(proven, &from, &at)? else {
            return Err(left_out(&at, "an events claim"));
        };
        out.checkpoint = read.checkpoint;
        out.events = Some((read, evidence));
    } else if let Some(waiting) = proofs["waiting"]
        .as_array()
        .and_then(|waiting| waiting.iter().find(|waiting| is_key(&waiting["key"])))
    {
        out.checkpoint = waiting["checkpoint"].as_u64().unwrap_or(0) as u32;
    }
    Ok(out)
}

/// A message proven by its own block (`RECENT-PROOF.md`).
#[derive(Debug, Clone)]
pub struct ByBlock {
    pub message: Record,
    /// The message's block.
    pub block: u32,
    /// That the message's leaf is under the block's event root.
    pub events: (EventsClaim, Evidence),
    /// That the block is final and carries that root: absent when the
    /// provider's node cannot prove it yet, and then `why`.
    pub of_block: Option<(CheckpointClaim, Evidence)>,
    pub why: String,
}

/// Message `seq` from `chain` to `here`, PROVEN BY ITS OWN BLOCK, as
/// `chain`'s merkle service has it: what is carried while the checkpoint
/// after the message is not final. `None`: the provider has no such
/// message, or keeps nothing of its block. `changes`: the changes of
/// producers this chain has followed.
pub async fn by_block(
    root: &str,
    chain: &str,
    here: &str,
    seq: u64,
    changes: u32,
) -> Result<Option<ByBlock>> {
    let at = merkle_host(root);
    let (from, to) = (
        unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?,
        unhex32(here).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?,
    );
    let key = hex(&message_key(&to, seq));
    let data = ask(
        &at,
        chain,
        &format!(r#"blockProofs(relay: "relay", keys: ["{key}"], changesKnown: {changes}, blocksHeld: []) {{ found {{ key value }} proven {{ block claim proof }} checkpoints {{ number claim proof }} checkpointsWaiting {{ why }} }}"#),
    )
    .await?;
    let by = &data["blockProofs"];
    let (Some(found), Some(proven)) = (by["found"].get(0), by["proven"].get(0)) else {
        return Ok(None);
    };
    let message =
        psio::from_pssz::<Record>(&bytes_of(&found["value"], &at, "the message's record")?)
            .map_err(|_| left_out(&at, "a record that can be read"))?;
    if message.fromChain != from || message.toChain != to || message.seq != seq {
        return Err(Error::new(format!(
            "{at} gave another message than the one asked for"
        )));
    }
    let block = proven["block"].as_u64().unwrap_or(0) as u32;
    let (RelayClaim::BlockEvents(events), piece) = claim_of(proven, &from, &at)? else {
        return Err(left_out(&at, "a claim of one block's events"));
    };
    if events.checkpoint != block {
        return Err(left_out(&at, "the events of the message's block"));
    }
    let of_block = match by["checkpoints"].get(0) {
        Some(given) => match claim_of(given, &from, &at)? {
            (RelayClaim::Block(read), evidence) if read.checkpoint == block => {
                Some((read, evidence))
            }
            _ => return Err(left_out(&at, "the block asked for")),
        },
        None => None,
    };
    let why = by["checkpointsWaiting"][0]["why"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    Ok(Some(ByBlock {
        message,
        block,
        events: (events, piece),
        of_block,
        why,
    }))
}

/// The proof of checkpoint `number` of `chain`, from the consensus this
/// chain holds after `changes` changes: the claim, and what goes beside
/// the transaction for it.
pub async fn checkpoint(
    root: &str,
    chain: &str,
    number: u32,
    changes: u32,
) -> Result<(CheckpointClaim, Evidence)> {
    let at = merkle_host(root);
    let from = unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?;
    let data = ask(
        &at,
        chain,
        &format!("checkpoint(number: {number}, changesKnown: {changes}) {{ claim proof }}"),
    )
    .await?;
    match claim_of(&data["checkpoint"], &from, &at)? {
        (RelayClaim::Checkpoint(read), evidence) if read.checkpoint == number => {
            Ok((read, evidence))
        }
        _ => Err(left_out(&at, "the checkpoint asked for")),
    }
}

/// WHAT `chain` CALLS ITSELF, as its merkle service has it: the latest
/// name event of its Branding service, the checkpoint it is proven
/// under, its events claim and what goes beside a transaction for it,
/// and the chain's last irreversible block. `None`: the chain has
/// emitted no name, or none that is proven to a checkpoint yet.
pub async fn name(
    root: &str,
    chain: &str,
    changes: u32,
) -> Result<Option<(NameEvent, EventsClaim, Evidence, u32)>> {
    let at = merkle_host(root);
    let from = unhex32(chain).ok_or_else(|| Error::new("a chain id is 64 hex digits"))?;
    let key = hex(relay_core::NAME_KEY);
    let data = ask(
        &at,
        chain,
        &format!(r#"identity {{ chain irreversible }} proofs(relay: "branding", keys: ["{key}"], changesKnown: {changes}, checkpointsHeld: []) {{ found {{ key value }} proven {{ checkpoint keys claim proof }} }}"#),
    )
    .await?;
    if data["identity"]["chain"]
        .as_str()
        .map(str::to_lowercase)
        .as_deref()
        != Some(chain)
    {
        return Err(other_chain(root, chain));
    }
    let irreversible = data["identity"]["irreversible"].as_u64().unwrap_or(0) as u32;
    let proofs = &data["proofs"];
    let is_key =
        |value: &Value| value.as_str().map(str::to_lowercase).as_deref() == Some(key.as_str());
    let Some(found) = proofs["found"]
        .as_array()
        .and_then(|found| found.iter().find(|event| is_key(&event["key"])))
    else {
        return Ok(None);
    };
    let event = psio::from_pssz::<NameEvent>(&bytes_of(&found["value"], &at, "the name event")?)
        .map_err(|_| left_out(&at, "a name event that can be read"))?;
    if event.name.len() > relay_core::MAX_NAME || event.serial == 0 {
        return Err(Error::new(format!(
            "{at} gave something that is not a name event"
        )));
    }
    let Some(proven) = proofs["proven"].as_array().and_then(|proven| {
        proven.iter().find(|proven| {
            proven["keys"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(is_key))
        })
    }) else {
        return Ok(None);
    };
    let (RelayClaim::Events(claim), evidence) = claim_of(proven, &from, &at)? else {
        return Err(left_out(&at, "an events claim"));
    };
    // The leaf relay will compute must be one the claim proves.
    if !claim.leaves.contains(&relay_core::name_leaf(&event)) {
        return Err(Error::new(format!(
            "{at} gave a proof that is not of the name it gave"
        )));
    }
    Ok(Some((event, claim, evidence, irreversible)))
}
