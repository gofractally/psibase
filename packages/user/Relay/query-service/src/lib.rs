//! The relay service's queries (gofractally/psibase#2448; relay.md
//! "Interface of relay"). They are public and need no account: a carrier
//! and a page of another chain read them.

use psibase::Table;
use relay::tables::{
    BlockRootTable, ChainTable, Channel, CheckpointTable, ListenTable, ProcessedTable, SentTable,
    VoidedTable,
};
use relay_core::{hex, unhex32, ChainId};

/// A registered channel, as a query shows it. Hashes are hex.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ChannelSeen {
    pub channel: String,
    pub chain: String,
    /// The consensusState the channel was registered with.
    pub start: String,
    /// WHAT THE CHAIN CALLS ITSELF, as last proven on this channel, or
    /// nothing. Its own producers' word: attested, not unique. A page
    /// says "calls itself …", with `nameTime`.
    pub name: Option<String>,
    /// THE CONTENT ID OF THE CHAIN'S PROFILE DOCUMENT (text, `bafkrei…`),
    /// proven with the name; null: it has none. The document is pjson
    /// (Branding's `PROFILE.md`), fetched from anywhere and checked
    /// against this id.
    pub profile: Option<String>,
    /// THIS CHAIN'S OWN CONTENT STORE HOLDS THAT DOCUMENT. Then the three
    /// members below are read from it; otherwise they are null and the
    /// document has to be fetched.
    pub profile_held: bool,
    /// The document's `name`: the network's name as it is displayed.
    pub display_name: Option<String>,
    /// The document's `description`.
    pub description: Option<String>,
    /// The document's `icon`: the content id (text) of the network's
    /// icon, an image of at most 32 KiB.
    pub icon: Option<String>,
    /// When the other chain emitted that name: seconds since 1970 by ITS
    /// clock, as decimal text. For "as of"; with no name, nothing.
    pub name_time: Option<String>,
    /// The serial of the name event it is from; 0 with no name. A proof
    /// of a higher one replaces the name.
    pub name_serial: u32,
    /// THE OTHER CHANNELS HERE THAT HOLD THE SAME NAME (hex), of any
    /// chain. Not empty: the name alone tells nothing apart, and a page
    /// shows the provider's address and the chain id with it.
    pub same_name: Vec<String>,
    /// The consensusState now held.
    pub consensus: String,
    pub changes: u32,
    pub endorsed: bool,
    /// The sending chain is crash-tolerant: a proof is the word of any one
    /// of its producers.
    pub any_one_producer: bool,
    /// Whether the producers were proven to descend from the chain id.
    pub descent_proven: bool,
    /// The newest checkpoint of the chain held on this channel, with the
    /// time this chain took it; nothing: none is held.
    pub latest_checkpoint: Option<CheckpointSeen>,
}

/// The most channels one page of `networks` holds.
pub const NETWORKS_PAGE: usize = 100;

/// One page of the registered channels, in the order of their ids.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct NetworksPage {
    pub rows: Vec<ChannelSeen>,
    /// There are more after the last of `rows`: ask again with its
    /// `channel` as `after`.
    pub more: bool,
}

/// The registered channels after the channel `after` (hex; none: from the
/// first), at most `first` of them and at most [`NETWORKS_PAGE`].
pub fn networks(first: Option<u32>, after: Option<&str>) -> Result<NetworksPage, String> {
    let most = first.map_or(NETWORKS_PAGE, |first| {
        (first as usize).clamp(1, NETWORKS_PAGE)
    });
    let table = chains_table();
    let index = table.get_index_pk();
    let mut rows: Vec<Channel> = match after {
        Some(after) => {
            let after = unhex32(after).ok_or("a channel is 32 bytes of hex")?;
            index
                .range(after..)
                .filter(|row| row.channel != after)
                .take(most + 1)
                .collect()
        }
        None => index.iter().take(most + 1).collect(),
    };
    let more = rows.len() > most;
    rows.truncate(most);
    Ok(NetworksPage {
        rows: rows.into_iter().map(seen).collect(),
        more,
    })
}

/// The consensus held for a chain on one channel.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct KnownSet {
    pub channel: String,
    /// Hex: the consensusState held.
    pub consensus: String,
    /// Changes of producers followed.
    pub changes: u32,
}

fn chains_table() -> ChainTable {
    ChainTable::with_service(relay::SERVICE)
}

/// One message of a chain, as this chain's relay holds it.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ProcessedSeen {
    /// It has been accepted or voided here, and the record is still kept
    /// (until its expiry and the void window have passed).
    pub processed: bool,
    /// It was voided here: kept for good.
    pub voided: bool,
    /// With `processed`: the message's expiry, seconds since 1970, as
    /// decimal text.
    pub expires: Option<String>,
}

/// A message voided here.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct VoidedSeen {
    /// Hex: the channel it was voided on.
    pub channel: String,
    /// Decimal text.
    pub seq: String,
    /// The service that sent it, on the channel's chain.
    pub from_service: psibase::AccountNumber,
    /// Hex.
    pub body_hash: String,
}

/// The times relay goes by.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Times {
    /// This chain's block time now, seconds since 1970, as decimal text:
    /// the clock a message is accepted or voided by here.
    pub now: String,
    /// Seconds after a message's expiry in which it can be voided.
    pub void_window: u32,
    /// The most days a message may live.
    pub max_days: u32,
    /// Seconds a sending chain keeps a proof beyond the expiry and the
    /// void window.
    pub clock_margin: u32,
}

/// The content type of a request for content of this chain's own store:
/// a POST whose body is the 36 bytes of a content id. The answer is one
/// byte and the content: `01` then the bytes, or `00` alone where the
/// store does not hold it.
pub const CONTENT_REQUEST: &str = "application/x-relay-content";

/// `ipfs+1`, this chain's content store's query service, as this service
/// calls it: the one action that serves its requests.
mod ipfs_queries {
    #[psibase::service(name = "ipfs+1", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod service {
        #[action]
        fn serveSys(
            request: psibase::HttpRequest,
            socket: Option<i32>,
            user: Option<psibase::AccountNumber>,
        ) -> Option<psibase::HttpReply> {
            unimplemented!()
        }
    }
}

/// CONTENT OF THIS CHAIN'S OWN CONTENT STORE (`ipfs`), by the content id
/// of one raw chunk (36 bytes), at most `most` bytes: a profile document
/// or an icon somebody stored here. ASKED OF THE STORE'S OWN QUERY
/// SERVICE, on chain (its door for one chunk's bytes): a service does not
/// read another service's rows. Nothing: the store does not hold it, or
/// it is larger. The bytes are checked against the id.
pub fn stored(id: &[u8], most: usize) -> Option<Vec<u8>> {
    let content = ipfs_core::Cid::from_bytes(id).filter(|id| id.is_raw())?;
    let request = psibase::HttpRequest {
        host: String::new(),
        method: "POST".into(),
        target: "/graphql".to_string().into(),
        contentType: "application/x-ipfs-chunk".into(),
        headers: Vec::new(),
        body: content.to_string().into_bytes().into(),
    };
    let reply =
        <ipfs_queries::Wrapper as psibase::ServiceWrapper>::call().serveSys(request, None, None)?;
    let bytes: Vec<u8> = reply.body.into();
    (reply.status == 200 && bytes.len() <= most && psibase::sha256(&bytes) == content.digest)
        .then_some(bytes)
}

/// The display members of a profile document kept here: (`name`,
/// `description`, `icon`). None: this chain's store does not hold it.
fn shown(profile: &[u8]) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let document = stored(profile, relay_core::MAX_PROFILE)?;
    // (Read as JSON text: every form pjson has for text and lists comes
    // out as one.)
    let read: Option<serde_json::Value> = psio::pjson_json::to_json(&document)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let member = |name: &str| {
        read.as_ref()
            .and_then(|document| document[name].as_str())
            .map(str::to_string)
    };
    Some((
        member("name"),
        member("description"),
        member("icon").filter(|id| ipfs_core::Cid::parse(id).is_some_and(|id| id.is_raw())),
    ))
}

fn seen(channel: Channel) -> ChannelSeen {
    let named = !channel.name.is_empty();
    let shown = shown(&channel.profile);
    let same_name = if named {
        channels()
            .into_iter()
            .filter(|other| other.channel != channel.channel && other.name == channel.name)
            .map(|other| hex(&other.channel[..]))
            .collect()
    } else {
        Vec::new()
    };
    ChannelSeen {
        channel: hex(&channel.channel[..]),
        chain: hex(&channel.chain[..]),
        start: hex(&channel.start[..]),
        name: named.then(|| channel.name.clone()),
        profile: ipfs_core::Cid::from_bytes(&channel.profile).map(|id| id.to_string()),
        profile_held: shown.is_some(),
        display_name: shown.as_ref().and_then(|shown| shown.0.clone()),
        description: shown.as_ref().and_then(|shown| shown.1.clone()),
        icon: shown.as_ref().and_then(|shown| shown.2.clone()),
        name_time: named.then(|| channel.nameTime.to_string()),
        name_serial: channel.nameSerial,
        same_name,
        consensus: hex(&channel.consensus[..]),
        changes: channel.changes,
        endorsed: channel.endorsed,
        any_one_producer: channel.anyOneProducer,
        descent_proven: channel.descentProven,
        latest_checkpoint: latest_checkpoint(&channel),
    }
}

pub fn channels() -> Vec<Channel> {
    chains_table().get_index_pk().iter().collect()
}

pub fn channels_of(chain: &ChainId) -> Vec<Channel> {
    chains_table()
        .get_index_by_chain()
        .range((*chain, [0u8; 32].into())..=(*chain, [0xffu8; 32].into()))
        .collect()
}

/// THE CHANNEL A QUERY MEANS when it names a chain: the one named, else
/// the endorsed one, else the only one.
pub fn pick(chain: &ChainId, channel: Option<&str>) -> Result<Channel, String> {
    let all = channels_of(chain);
    if let Some(named) = channel {
        let id = unhex32(named).ok_or("a channel is 32 bytes of hex")?;
        return all
            .into_iter()
            .find(|row| row.channel == id)
            .ok_or_else(|| "there is no such channel of that chain".to_string());
    }
    if let Some(endorsed) = all.iter().find(|row| row.endorsed) {
        return Ok(endorsed.clone());
    }
    match all.len() {
        0 => Err("that chain is not registered".into()),
        1 => Ok(all.into_iter().next().unwrap()),
        _ => Err("that chain has several channels and none is endorsed: name one".into()),
    }
}

pub fn own_chain() -> ChainId {
    let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
    psibase::kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
        .unwrap()
        .unwrap()
        .chainId
}

/// `merkle+1`, this chain's merkle query service, as this service calls
/// it: the one action it has, which serves its public queries.
mod merkle_queries {
    #[psibase::service(name = "merkle+1", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod service {
        #[action]
        fn serveSys(request: psibase::HttpRequest) -> Option<psibase::HttpReply> {
            unimplemented!()
        }
    }
}

/// A PUBLIC QUERY OF THIS CHAIN'S MERKLE SERVICE, asked on chain: the
/// proofs of this chain's own events are `merkle+1`'s to give, and a page
/// of this chain asks relay's own queries only. `Err`: its refusal, in
/// its words.
fn merkle(query: &str) -> Result<serde_json::Value, String> {
    let request = psibase::HttpRequest {
        host: String::new(),
        method: "POST".into(),
        target: "/graphql".to_string().into(),
        contentType: "application/graphql".into(),
        headers: Vec::new(),
        body: format!("query {{ {query} }}").into_bytes(),
    };
    let reply = <merkle_queries::Wrapper as psibase::ServiceWrapper>::call()
        .serveSys(request)
        .ok_or("this chain's merkle service did not answer")?;
    let mut answer: serde_json::Value = serde_json::from_slice(&reply.body)
        .map_err(|_| "this chain's merkle service did not answer a query")?;
    if let Some(error) = answer["errors"]
        .as_array()
        .and_then(|errors| errors.first())
    {
        return Err(error["message"]
            .as_str()
            .unwrap_or("this chain's merkle service refused the query")
            .to_string());
    }
    match answer["data"].take() {
        serde_json::Value::Null => Err("this chain's merkle service did not answer a query".into()),
        data => Ok(data),
    }
}

/// A claim with its proof as `merkle+1` gives them (hex of each).
fn claim_proof(given: &serde_json::Value) -> Result<relay_core::ClaimProof, String> {
    let read = |name: &str| {
        given[name]
            .as_str()
            .and_then(relay_core::unhex)
            .ok_or("this chain's merkle service left out a claim or its proof")
    };
    Ok(relay_core::ClaimProof {
        claim: psio::from_pssz(&read("claim")?).map_err(|_| "a claim that cannot be read")?,
        proof: psio::from_pssz(&read("proof")?).map_err(|_| "a proof that cannot be read")?,
    })
}

/// A message of this chain with its whole proof, for a page to hand on.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Exported {
    /// Hex: the pssz of `relay_core::MessageProof`.
    pub proof: String,
    /// `block`: proven by the message's own block; `checkpoint`: by the
    /// checkpoint after it.
    pub by: String,
    /// That block, or that checkpoint block.
    pub number: u32,
}

/// MESSAGE `seq` FROM THIS CHAIN TO `to`, WITH ITS WHOLE PROOF
/// (`RECENT-PROOF.md`): by its checkpoint once that is final here, by its
/// own block until then. `changes_known`: the changes of this chain's
/// producers the receiving chain's channel has followed. `Err` begins
/// with `not-ready: ` when the message is not sent or cannot be proven
/// yet.
pub fn export_proof(to: &ChainId, seq: u64, changes_known: u32) -> Result<Exported, String> {
    use relay_core::{message_key, MessageProof, Record};
    let sent = SentTable::with_service(relay::SERVICE)
        .get_index_pk()
        .get(to)
        .map_or(0, |row| row.next);
    if seq >= sent {
        return Err("not-ready: that message has not been sent".into());
    }
    let key = hex(&message_key(to, seq));
    let record = |found: &serde_json::Value| -> Result<Record, String> {
        let bytes = found["value"]
            .as_str()
            .and_then(relay_core::unhex)
            .ok_or("this chain's merkle service left out the message's record")?;
        let record: Record = psio::from_pssz(&bytes).map_err(|_| "a record that cannot be read")?;
        if record.toChain != *to || record.seq != seq {
            return Err("this chain's merkle service gave another message".into());
        }
        Ok(record)
    };
    let parts = "found { value } proven { block checkpoint claim proof } checkpoints { claim proof } checkpointsWaiting { why }";
    let data = merkle(&format!(
        r#"identity {{ irreversible }} proofs(relay: "relay", keys: ["{key}"], changesKnown: {changes_known}, checkpointsHeld: []) {{ {parts} }}"#
    ))?;
    let irreversible = data["identity"]["irreversible"].as_u64().unwrap_or(0);
    let by = &data["proofs"];
    if let (Some(found), Some(proven), Some(root)) = (
        by["found"].get(0),
        by["proven"].get(0),
        by["checkpoints"].get(0),
    ) {
        let checkpoint = proven["checkpoint"].as_u64().unwrap_or(u64::MAX);
        if irreversible >= checkpoint {
            let proof = MessageProof {
                record: record(found)?,
                root: claim_proof(root)?,
                events: claim_proof(proven)?,
            };
            return Ok(Exported {
                proof: hex(&psio::to_pssz(&proof)),
                by: "checkpoint".into(),
                number: checkpoint as u32,
            });
        }
    }
    let data = merkle(&format!(
        r#"blockProofs(relay: "relay", keys: ["{key}"], changesKnown: {changes_known}, blocksHeld: []) {{ {parts} }}"#
    ))?;
    let by = &data["blockProofs"];
    let (Some(found), Some(proven)) = (by["found"].get(0), by["proven"].get(0)) else {
        return Err("not-ready: that message cannot be proven yet".into());
    };
    let block = proven["block"].as_u64().unwrap_or(0) as u32;
    let Some(root) = by["checkpoints"].get(0) else {
        return Err(format!(
            "not-ready: that message's block {block} is not proven final yet: {}",
            by["checkpointsWaiting"][0]["why"]
                .as_str()
                .unwrap_or("this chain's merkle service does not say why")
        ));
    };
    let proof = MessageProof {
        record: record(found)?,
        root: claim_proof(root)?,
        events: claim_proof(proven)?,
    };
    Ok(Exported {
        proof: hex(&psio::to_pssz(&proof)),
        by: "block".into(),
        number: block,
    })
}

/// WHAT THIS CHAIN CALLS ITSELF, WITH ITS WHOLE PROOF: the last name
/// event of its Branding service, by its checkpoint once that is final
/// here, by its own block until then. `changes_known`: the changes of
/// this chain's producers the other chain's channel has followed; none:
/// all of them, which is what a channel registered with this chain's
/// claim of descent as it is now has followed. `Err` begins with
/// `not-ready: ` when no name was emitted or it cannot be proven yet.
pub fn export_name(changes_known: Option<u32>) -> Result<Exported, String> {
    use relay_core::{name_leaf, NameEvent, NameProof, RelayClaim, NAME_KEY};
    let changes_known = match changes_known {
        Some(changes) => changes,
        None => match claim_proof(&merkle("descent { claim proof }")?["descent"])?.claim {
            RelayClaim::Descent(claim) => claim.changes,
            _ => return Err("this chain's merkle service gave something that is not this chain's claim of descent".into()),
        },
    };
    let key = hex(NAME_KEY);
    // The event the proof is of: the one whose leaf the events claim holds.
    let proof = |found: &serde_json::Value,
                 root: &serde_json::Value,
                 proven: &serde_json::Value|
     -> Result<String, String> {
        let bytes = found["value"]
            .as_str()
            .and_then(relay_core::unhex)
            .ok_or("this chain's merkle service left out the name event")?;
        let event: NameEvent =
            psio::from_pssz(&bytes).map_err(|_| "a name event that cannot be read")?;
        let events = claim_proof(proven)?;
        let leaves = match &events.claim {
            RelayClaim::Events(claim) | RelayClaim::BlockEvents(claim) => &claim.leaves,
            _ => {
                return Err(
                    "this chain's merkle service gave something that is not an events claim".into(),
                )
            }
        };
        if !leaves.contains(&name_leaf(&event)) {
            return Err(
                "this chain's merkle service gave a proof of another event than the name".into(),
            );
        }
        Ok(hex(&psio::to_pssz(&NameProof {
            event,
            root: claim_proof(root)?,
            events,
        })))
    };
    let parts = "found { value } proven { block checkpoint claim proof } checkpoints { claim proof } checkpointsWaiting { why }";
    let data = merkle(&format!(
        r#"identity {{ irreversible }} proofs(relay: "branding", keys: ["{key}"], changesKnown: {changes_known}, checkpointsHeld: []) {{ {parts} }}"#
    ))?;
    let irreversible = data["identity"]["irreversible"].as_u64().unwrap_or(0);
    let by = &data["proofs"];
    if let (Some(found), Some(proven), Some(root)) = (
        by["found"].get(0),
        by["proven"].get(0),
        by["checkpoints"].get(0),
    ) {
        let checkpoint = proven["checkpoint"].as_u64().unwrap_or(u64::MAX);
        if irreversible >= checkpoint {
            return Ok(Exported {
                proof: proof(found, root, proven)?,
                by: "checkpoint".into(),
                number: checkpoint as u32,
            });
        }
    }
    let data = merkle(&format!(
        r#"blockProofs(relay: "branding", keys: ["{key}"], changesKnown: {changes_known}, blocksHeld: []) {{ {parts} }}"#
    ))?;
    let by = &data["blockProofs"];
    let (Some(found), Some(proven)) = (by["found"].get(0), by["proven"].get(0)) else {
        return Err("not-ready: no name of this chain can be proven yet: its branding service emits one when the name is set, and on publishName".into());
    };
    let block = proven["block"].as_u64().unwrap_or(0) as u32;
    let Some(root) = by["checkpoints"].get(0) else {
        return Err(format!(
            "not-ready: the name's block {block} is not proven final yet: {}",
            by["checkpointsWaiting"][0]["why"]
                .as_str()
                .unwrap_or("this chain's merkle service does not say why")
        ));
    };
    Ok(Exported {
        proof: proof(found, root, proven)?,
        by: "block".into(),
        number: block,
    })
}

/// A hash of a history event's row, as every other query here gives a
/// hash: hex in lower case.
fn lower_hex<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    <String as serde::Deserialize>::deserialize(from).map(|text| text.to_lowercase())
}

/// A registration, as relay's history event of it says: the chain, the
/// channel it made, and the account whose action registered it. Hashes
/// are hex.
#[derive(Debug, Clone, serde::Deserialize, async_graphql::SimpleObject)]
pub struct RegisteredEvent {
    #[serde(deserialize_with = "lower_hex")]
    pub chain: String,
    #[serde(deserialize_with = "lower_hex")]
    pub channel: String,
    pub by: psibase::AccountNumber,
}

/// An endorsement by this chain's producers, as relay's history event of
/// it says. Hashes are hex.
#[derive(Debug, Clone, serde::Deserialize, async_graphql::SimpleObject)]
pub struct EndorsedEvent {
    #[serde(deserialize_with = "lower_hex")]
    pub chain: String,
    #[serde(deserialize_with = "lower_hex")]
    pub channel: String,
}

/// WHEN A CHANNEL WAS CONNECTED, AND BY WHOM, from relay's history
/// events of it. A node keeps history events as long as it chooses to:
/// what it no longer has is nothing here, and that is not "never".
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ConnectedSeen {
    /// The account whose action registered the channel.
    pub registered_by: Option<psibase::AccountNumber>,
    /// The block it was registered in, and that block's time (seconds
    /// since 1970 by this chain's clock, decimal text).
    pub registered_block: Option<u32>,
    pub registered_time: Option<String>,
    /// The block in which this chain's producers endorsed it, and its
    /// time; nothing: not endorsed, or the event is not kept.
    pub endorsed_block: Option<u32>,
    pub endorsed_time: Option<String>,
}

/// The block of an event row: its number and its time in seconds.
fn block_of(block: &psibase::EventBlockInfo) -> (Option<u32>, Option<String>) {
    (
        block.block_num,
        block
            .block_time
            .map(|time| time.floor::<psio::time::Seconds>().ticks().to_string()),
    )
}

/// The one event of each kind that names `channel` (a channel is
/// registered once and endorsed at most once).
pub fn connected(channel: &relay_core::ChannelId) -> async_graphql::Result<ConnectedSeen> {
    use psibase::EventQuery;
    // THE EVENT STORE HOLDS A HASH AS ITS BYTES: a member whose schema type
    // is `hex` is a BLOB column (packages/user/Events/src/types.cpp,
    // `ColumnKind::blob`; REvents.cpp gives it with sqlite3_result_blob64).
    // So the channel is matched as a blob, by a blob literal made here from
    // the 32 bytes. Text never equals it. (The service test
    // `a_chain_is_registered_and_named_in_one_transaction` reads a
    // registration back through this and fails if the form changes.)
    let named = format!("channel = x'{}'", hex(&channel[..]));
    let registered = EventQuery::<RegisteredEvent>::new("history.relay.chainRegistered")
        .condition(named.clone())
        .first(Some(1))
        .query()?;
    let endorsed = EventQuery::<EndorsedEvent>::new("history.relay.channelEndorsed")
        .condition(named)
        .first(Some(1))
        .query()?;
    let mut seen = ConnectedSeen {
        registered_by: None,
        registered_block: None,
        registered_time: None,
        endorsed_block: None,
        endorsed_time: None,
    };
    if let Some(edge) = registered.edges.first() {
        seen.registered_by = Some(edge.node.data.by);
        (seen.registered_block, seen.registered_time) = block_of(&edge.node.block);
    }
    if let Some(edge) = endorsed.edges.first() {
        (seen.endorsed_block, seen.endorsed_time) = block_of(&edge.node.block);
    }
    Ok(seen)
}

/// The newest checkpoint of a chain this chain holds on a channel.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct CheckpointSeen {
    /// Hex: the channel it is held on.
    pub channel: String,
    /// The checkpoint block's number on the other chain.
    pub number: u32,
    /// When THIS chain took it: seconds since 1970 by this chain's block
    /// time, as decimal text. (Not the other chain's time of that block,
    /// which this chain does not hold.)
    pub time: String,
}

/// The highest-numbered checkpoint held on a channel, if any is.
pub fn latest_checkpoint(channel: &Channel) -> Option<CheckpointSeen> {
    CheckpointTable::with_service(relay::SERVICE)
        .get_index_pk()
        .range((channel.channel, 0)..=(channel.channel, u32::MAX))
        .last()
        .map(|row| CheckpointSeen {
            channel: hex(&row.channel[..]),
            number: row.checkpoint,
            time: (row.drop - relay::CHECKPOINT_LIFE).to_string(),
        })
}

/// THIS CHAIN'S CLAIM OF DESCENT WITH ITS PROOF (hex of the pssz of
/// `relay_core::ClaimProof`): what registering this chain elsewhere
/// carries.
pub fn own_claim() -> Result<String, String> {
    let data = merkle("descent { claim proof }")?;
    let given = claim_proof(&data["descent"])?;
    match &given.claim {
        relay_core::RelayClaim::Descent(claim) if claim.chain == own_chain() => {
            Ok(hex(&psio::to_pssz(&given)))
        }
        _ => Err(
            "this chain's merkle service gave something that is not this chain's claim of descent"
                .into(),
        ),
    }
}

#[psibase::service(name = "relay+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::*;

    #[derive(Default)]
    struct Query;

    fn chain_of(hex: &str) -> async_graphql::Result<ChainId> {
        unhex32(hex).ok_or_else(|| async_graphql::Error::new("a chain id is 32 bytes of hex"))
    }

    fn picked(chain: &str, channel: &Option<String>) -> async_graphql::Result<Channel> {
        pick(&chain_of(chain)?, channel.as_deref()).map_err(async_graphql::Error::new)
    }

    #[Object]
    impl Query {
        /// This chain's id (hex): the id of its first block.
        async fn chain_id(&self) -> String {
            hex(&own_chain()[..])
        }

        /// Message `seq` from THIS chain to `toChain`, with its whole
        /// proof, for a page of this chain to hand to a page of the
        /// receiving chain: by its own block while its checkpoint is not
        /// final, by its checkpoint after. `changesKnown`: the changes of
        /// this chain's producers the receiving chain's channel has
        /// followed. Refused with a message that begins `not-ready: `
        /// while it is not sent or cannot be proven yet.
        async fn export_proof(
            &self,
            to_chain: String,
            seq: String,
            changes_known: u32,
        ) -> async_graphql::Result<Exported> {
            let seq: u64 = seq
                .parse()
                .map_err(|_| async_graphql::Error::new("a message's number is decimal text"))?;
            export_proof(&chain_of(&to_chain)?, seq, changes_known)
                .map_err(async_graphql::Error::new)
        }

        /// This chain's claim of descent with its proof (hex): what
        /// registering this chain on another chain carries.
        async fn own_claim(&self) -> async_graphql::Result<String> {
            own_claim().map_err(async_graphql::Error::new)
        }

        /// What this chain calls itself, with its whole proof (`proof`:
        /// hex of the pssz of `relay_core::NameProof`), for a page of
        /// this chain to hand to a page of another chain. `changesKnown`:
        /// the changes of this chain's producers that chain's channel
        /// has followed; left out: all of them, as a channel registered
        /// with `ownClaim` as it is now has. Refused with a message that
        /// begins `not-ready: ` while no name can be proven.
        async fn export_name(&self, changes_known: Option<u32>) -> async_graphql::Result<Exported> {
            export_name(changes_known).map_err(async_graphql::Error::new)
        }

        /// The newest checkpoint of `chain` held here (the highest
        /// number), on the channel `pick` means, with the time this
        /// chain took it. Nothing: none is held (they are kept 30 days).
        async fn latest_checkpoint(
            &self,
            chain: String,
            channel: Option<String>,
        ) -> async_graphql::Result<Option<CheckpointSeen>> {
            Ok(latest_checkpoint(&picked(&chain, &channel)?))
        }

        /// THE REGISTRATIONS made here, from relay's history events:
        /// each with the block it was made in (`block { blockNum
        /// blockTime }`). A node keeps history events as long as it
        /// chooses to: an old registration may have none.
        async fn registrations(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<RegisteredEvent>> {
            EventQuery::new("history.relay.chainRegistered")
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }

        /// WHEN ONE CHANNEL (hex) WAS CONNECTED AND BY WHOM: who
        /// registered it and in which block, and the block in which this
        /// chain's producers endorsed it, each with the block's time.
        /// From relay's history events; what the node no longer keeps is
        /// null.
        async fn connected(&self, channel: String) -> async_graphql::Result<ConnectedSeen> {
            let channel = unhex32(&channel)
                .ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            connected(&channel)
        }

        /// THE ENDORSEMENTS this chain's producers made, from relay's
        /// history events, each with its block.
        async fn endorsements(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<EventConnection<EndorsedEvent>> {
            EventQuery::new("history.relay.channelEndorsed")
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .query()
        }

        /// THE NETWORKS THIS CHAIN KNOWS, A PAGE AT A TIME: the
        /// registered channels in the order of their ids, at most `first`
        /// (and at most 100) after the channel `after`. `more`: ask again
        /// with the last row's `channel`.
        async fn networks(
            &self,
            first: Option<u32>,
            after: Option<String>,
        ) -> async_graphql::Result<NetworksPage> {
            networks(first, after.as_deref()).map_err(async_graphql::Error::new)
        }

        /// THE CHANNELS HERE OF ONE CHAIN (hex), the endorsed one first:
        /// at most 100.
        async fn networks_of(&self, chain: String) -> async_graphql::Result<Vec<ChannelSeen>> {
            let mut rows = channels_of(&chain_of(&chain)?);
            rows.sort_by_key(|row| !row.endorsed);
            rows.truncate(NETWORKS_PAGE);
            Ok(rows.into_iter().map(seen).collect())
        }

        /// ONE CHANNEL (hex), or nothing.
        async fn network(&self, channel: String) -> async_graphql::Result<Option<ChannelSeen>> {
            let channel = unhex32(&channel)
                .ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            Ok(chains_table().get_index_pk().get(&channel).map(seen))
        }

        /// The registered channels, all of them.
        async fn chains(&self) -> Vec<ChannelSeen> {
            channels().into_iter().map(seen).collect()
        }

        /// The consensus held for a chain, and the count of changes
        /// followed. `channel`: see `pick`.
        async fn known_set(
            &self,
            chain: String,
            channel: Option<String>,
        ) -> async_graphql::Result<KnownSet> {
            let row = picked(&chain, &channel)?;
            Ok(KnownSet {
                channel: hex(&row.channel[..]),
                consensus: hex(&row.consensus[..]),
                changes: row.changes,
            })
        }

        /// Whether that checkpoint's range root is held.
        async fn has_checkpoint(
            &self,
            chain: String,
            number: u32,
            channel: Option<String>,
        ) -> async_graphql::Result<bool> {
            let row = picked(&chain, &channel)?;
            Ok(CheckpointTable::with_service(relay::SERVICE)
                .get_index_pk()
                .get(&(row.channel, number))
                .is_some())
        }

        /// Whether that block's own event root is held (it was proven
        /// by the block's finality, not by a checkpoint).
        async fn has_block_root(
            &self,
            chain: String,
            number: u32,
            channel: Option<String>,
        ) -> async_graphql::Result<bool> {
            let row = picked(&chain, &channel)?;
            Ok(BlockRootTable::with_service(relay::SERVICE)
                .get_index_pk()
                .get(&(row.channel, number))
                .is_some())
        }

        /// One message on a channel (hex), by its number (decimal text):
        /// whether it has been processed there, and whether it was
        /// voided. The channel is the one its service listens on: a
        /// message counts on no other. `expires` (decimal text): the
        /// message's expiry, from its record: with it the record is
        /// read directly. WITHOUT IT the records are looked through, at
        /// most 5,000 of them, and beyond that it is refused: give the
        /// expiry. (`voided` needs neither.)
        async fn processed(
            &self,
            channel: String,
            seq: String,
            expires: Option<String>,
        ) -> async_graphql::Result<ProcessedSeen> {
            let chain = unhex32(&channel)
                .ok_or_else(|| async_graphql::Error::new("a channel is 32 bytes of hex"))?;
            let seq: u64 = seq
                .parse()
                .map_err(|_| async_graphql::Error::new("seq is a number"))?;
            let table = ProcessedTable::with_service(relay::SERVICE);
            let record = match expires {
                Some(expires) => {
                    let expires: i64 = expires
                        .parse()
                        .map_err(|_| async_graphql::Error::new("expires is a number"))?;
                    table.get_index_pk().get(&(expires, chain, seq))
                }
                None => {
                    let mut found = None;
                    for (looked, row) in table.get_index_pk().iter().enumerate() {
                        if looked == 5000 {
                            return Err(async_graphql::Error::new(
                                "more than 5,000 records are kept: give the message's expiry",
                            ));
                        }
                        if row.channel == chain && row.seq == seq {
                            found = Some(row);
                            break;
                        }
                    }
                    found
                }
            };
            let voided = VoidedTable::with_service(relay::SERVICE)
                .get_index_pk()
                .get(&(chain, seq))
                .is_some();
            Ok(ProcessedSeen {
                processed: record.is_some(),
                voided,
                expires: record.map(|row| row.expires.to_string()),
            })
        }

        /// THE MESSAGES VOIDED HERE of a chain (hex), on any of its
        /// channels: each one's number, who sent it and its body hash.
        /// What a notice's body is rebuilt from: the pssz of
        /// `Voided { seq, bodyHash }`, whose SHA-256 is the notice's
        /// `bodyHash`. At most 500, lowest channel and number first.
        async fn voided(&self, chain: String) -> async_graphql::Result<Vec<VoidedSeen>> {
            let chain = chain_of(&chain)?;
            let table = VoidedTable::with_service(relay::SERVICE);
            let mut out = Vec::new();
            for channel in channels_of(&chain) {
                for row in table
                    .get_index_pk()
                    .range((channel.channel, 0)..=(channel.channel, u64::MAX))
                {
                    if out.len() == 500 {
                        return Ok(out);
                    }
                    out.push(VoidedSeen {
                        channel: hex(&row.channel[..]),
                        seq: row.seq.to_string(),
                        from_service: row.fromService,
                        body_hash: hex(&row.bodyHash[..]),
                    });
                }
            }
            Ok(out)
        }

        /// The channel (hex) a service listens on for a chain, if it has
        /// declared one: the one channel on which a message of that chain
        /// for it is accepted or voided.
        async fn listening(
            &self,
            service: AccountNumber,
            chain: String,
        ) -> async_graphql::Result<Option<String>> {
            let chain = chain_of(&chain)?;
            Ok(ListenTable::with_service(relay::SERVICE)
                .get_index_pk()
                .get(&(service, chain))
                .map(|row| hex(&row.channel[..])))
        }

        /// This chain's block time and relay's fixed times.
        async fn times(&self) -> Times {
            let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
            let now = psibase::kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
                .unwrap()
                .unwrap()
                .current
                .time
                .floor::<psio::time::Seconds>()
                .ticks();
            Times {
                now: now.to_string(),
                void_window: relay::VOID_WINDOW as u32,
                max_days: relay::MAX_DAYS as u32,
                clock_margin: relay::CLOCK_MARGIN as u32,
            }
        }

        /// The channel (hex) this chain's producers endorsed for a chain,
        /// if any.
        async fn endorsed(&self, chain: String) -> async_graphql::Result<Option<String>> {
            Ok(channels_of(&chain_of(&chain)?)
                .into_iter()
                .find(|row| row.endorsed)
                .map(|row| hex(&row.channel[..])))
        }

        /// How many messages this chain has sent to that chain (decimal
        /// text): the numbers below it exist.
        async fn sent(&self, to_chain: String) -> async_graphql::Result<String> {
            let chain = chain_of(&to_chain)?;
            Ok(SentTable::with_service(relay::SERVICE)
                .get_index_pk()
                .get(&chain)
                .map_or(0, |row| row.next)
                .to_string())
        }
    }

    /// ANSWERED WITH NO SESSION (the `relay` account makes its host public
    /// at install). Besides these queries the account's site is served: the
    /// folder `site` of its files in the file store.
    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        // CONTENT OF THIS CHAIN'S STORE, AS BYTES (how relay's client
        // plugin, which reaches only this door, reads a profile or an
        // icon kept here): the body is a content id, the answer the
        // content. Read by the client's host, a page of another origin.
        if request.method == "POST" && request.contentType == CONTENT_REQUEST {
            // The answer is always 200: one byte, `01` and then the
            // content where the store holds it, `00` alone where it does
            // not. (Not here is an answer, not a failure.)
            let body = match stored(&request.body, relay_core::MAX_ICON) {
                Some(bytes) => [&[1u8][..], &bytes[..]].concat(),
                None => vec![0u8],
            };
            return Some(HttpReply {
                status: 200,
                contentType: "application/octet-stream".into(),
                body: body.into(),
                headers: psibase::allow_cors_with_origin("*"),
            });
        }
        // The queries, then the site: the pages and the client plugin are
        // the folder `site` of this account's files in the file store
        // (`site-store = "files"` in ../service/Cargo.toml), which an
        // account with a server of its own names itself.
        serve_graphql(&request, Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}
