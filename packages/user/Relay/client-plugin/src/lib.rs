//! The relay app's client plugin: `relay`'s `/client/client-plugin.wasm`
//! (gofractally/psibase#2448). See `api` for its interface.
//!
//! WHAT IT ASKS, AND OF WHOM.
//! - Its own service on this chain, by query through the host
//!   (`relay+1`, module `query`): this chain's id and time, the channel
//!   a service listens on, what was sent, what was processed.
//! - THE OTHER CHAIN, through the host's `outside` call (module `other`):
//!   the two hosts `relay.<root>` and `merkle.<root>` of the provider the
//!   user entered for that chain. The host lets a request through only to
//!   a host on the user's own list for (the app whose page asks, relay,
//!   the host).
//!
//! WHAT IT KEEPS: the providers, on this device (`Provider`). Nothing
//! else. relay on the chain keeps no address of any chain.
//!
//! WHAT IT SUBMITS: relay's own `void` and `notify`, with their proofs.
//! A message is RECEIVED by the app it is for, in that app's own
//! transaction: this plugin joins that transaction to attach the
//! evidence (`prove_into`), and submits nothing for it.

pub use relay_client_api as api;

mod other;
mod query;

use api::{failure, state, ApiHandler, Carried, Proven};
use psibase_client_plugin::{host, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

struct Relay;

/// A PROVIDER OF A CHAIN, as the user entered it: for the pages of one
/// app, the root host of a network that runs the chain.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Provider {
    /// The app whose page entered it, and whose pages use it.
    pub app: String,
    /// The chain's id, hex.
    pub chain: String,
    pub root: String,
}
table!(Provider, persistent, (String, String), |row| (row.app.clone(), row.chain.clone()));

/// AN ID AS THE INTERFACE CARRIES IT IS 32 BYTES. Inside this plugin it is
/// hex text, lower case, because that is what it is in the text of a
/// query to `relay+1` and in that service's answers (GraphQL): these two
/// are the one place it is turned, in and out.
fn chain_of(id: &[u8]) -> Result<String> {
    match id.len() {
        32 => Ok(relay_core::hex(id)),
        _ => Err(Error::new("a chain is named by its id: 32 bytes")),
    }
}

/// A channel's id, as [`chain_of`].
fn channel_of(id: &[u8]) -> Result<String> {
    match id.len() {
        32 => Ok(relay_core::hex(id)),
        _ => Err(Error::new("a channel is named by its id: 32 bytes")),
    }
}

/// The 32 bytes of an id this plugin holds as hex.
fn id_of(hex: &str) -> Result<Vec<u8>> {
    relay_core::unhex32(hex).map(|id| id.to_vec()).ok_or_else(|| Error::new("the relay service's answer has an id that is not 32 bytes"))
}

/// The provider entered for `chain`, for pages of the app that asks.
async fn provider_of(chain: &str) -> Result<Option<String>> {
    Ok(Table::<Provider>::new().get(&(host::origin(), chain.to_string())).await?.map(|row| row.root))
}

/// WHOSE MESSAGE: the app whose plugin (or view) calls, by the broker's
/// word (`<app>` for an app's plugin, `<app>/view` for one of its
/// views). Nothing the caller says names a service.
fn caller() -> Result<String> {
    let sender = host::sender();
    match sender.split('/').next() {
        Some(app) if !app.is_empty() && app != "host" => Ok(app.to_string()),
        _ => Err(Error::new("a message is asked about by the app it is for")),
    }
}

/// RELAY'S RULE FOR ITS OWN ACTIONS IN ANOTHER APP'S TRANSACTION: which
/// of them this plugin adds without asking the person, whoever the
/// calling app is. It is consulted before every `add_allowed` here, and
/// it is the whole of the word the host signs on.
///
/// `register` and `setName` NEED NO PERSON, because all of this holds:
/// - they move nothing of the signer's and change nothing that is the
///   signer's: a channel is the chain's record of another chain's
///   producers, and a name is that chain's own word on it;
/// - anyone may send either: relay asks nothing of the sender;
/// - the proof decides, not the sender: a claim that is not proven fails
///   the transaction, and a proven one says the same whoever carries it.
///   Registering is no endorsement (that is the producers' `endorse`),
///   and no service hears a channel it has not itself declared;
/// - what they cost is the signer's fuel, AND THAT IS BOUNDED: the bytes
///   handed over are at most 32 KiB for each call, and one claim asks at
///   most 256 signatures to be checked (`relay_core::MAX_SIGNATURES`).
///
/// EVERY OTHER ACTION OF RELAY'S IS REFUSED HERE: one that needed the
/// person would be asked about on relay's own page, never by the host,
/// and there is none yet.
///
/// (The host's word for it is `Allowed::Once`, the nearest it has: "the
/// owning app's stated rule allows it" has no value of its own in the
/// host yet. This function is that rule.)
fn needs_no_person(action: &str, bytes: usize) -> Result<()> {
    // Asked by an app's plugin, by the broker's word.
    caller()?;
    if !matches!(action, "register" | "setName") {
        return Err(Error::new(format!("relay adds no {action} to another app's transaction")));
    }
    if bytes > relay_core::MAX_MESSAGE_PROOF {
        return Err(Error::new("what is handed over with its proof is at most 32 KiB"));
    }
    Ok(())
}

fn no_provider(chain: &str) -> Error {
    Error::of(failure::NO_PROVIDER, format!("no provider of chain {chain} is entered: enter the host of a network that runs it"))
}

fn no_channel(service: &str, chain: &str) -> Error {
    Error::of(failure::NO_CHANNEL, format!("{service} has declared no channel for chain {chain}: nothing from it counts for {service} yet"))
}

/// A message with everything a transaction on this chain carries for
/// it, fetched from the provider of its chain.
struct Fetched {
    state: &'static str,
    channel_id: relay_core::ChannelId,
    checkpoint: Option<relay_core::CheckpointClaim>,
    events: relay_core::EventsClaim,
    message: relay_core::Record,
    evidence: Vec<host::Evidence>,
}

impl Fetched {
    /// The packed arguments of `relay.void`: the channel, the claims and
    /// the record. (A `receive` takes the same four and then the body.)
    fn args(&self) -> Vec<u8> {
        psio::to_pssz(&(self.channel_id, self.checkpoint.clone(), self.events.clone(), self.message.clone()))
    }
}

/// Message `seq` from `from_chain`, proven for a channel here.
/// `for_service`: the service it must be for (a caller receives only its
/// own). The channel: for a caller's own message, the one it names, else
/// the one its service listens on, else the one this chain endorsed (a
/// PROOF needs no declaration: the service may declare its channel in
/// the very action that accepts, and the chain refuses an accept on any
/// other channel); for a void, the one the message's service listens on,
/// which is the only one it can be voided on.
async fn fetch(from_chain: &[u8], seq: u64, for_service: Option<&str>, channel: Option<&str>) -> Result<Fetched> {
    let from = chain_of(from_chain)?;
    let here = query::chain_id().await?;
    if from == here {
        return Err(Error::new("a message goes from one chain to another"));
    }
    // A caller's own service is asked about before anybody outside is.
    let mut listens = None;
    if let Some(service) = for_service {
        listens = Some(query::channel_for(service, &from, channel).await.map_err(|why| Error::of(failure::NO_CHANNEL, why))?);
    }
    let root = provider_of(&from).await?.ok_or_else(|| no_provider(&from))?;
    if seq >= other::sent(&root, &from, &here).await? {
        return Err(Error::of(failure::NOT_READY, "that message has not been sent"));
    }
    let followed = listens.as_ref().map_or(0, |(_, changes)| *changes);
    let known = other::proven(&root, &from, &here, seq, followed).await?;
    // BY ITS CHECKPOINT once that is final; UNTIL THEN BY ITS OWN BLOCK,
    // as soon as the sending chain's producers have committed it
    // (RECENT-PROOF.md).
    let by_block = if known.ready() { None } else { other::by_block(&root, &from, &here, seq, followed).await? };
    let message = match (&known.message, &by_block) {
        (Some(message), _) if known.ready() => message.clone(),
        (_, Some(by)) => by.message.clone(),
        _ => {
            return Err(Error::of(
                failure::NOT_READY,
                match known.checkpoint {
                    0 => "that message cannot be proven yet".to_string(),
                    block => format!("that message can be proven once block {block} of its chain is final (now: {})", known.irreversible),
                },
            ))
        }
    };
    let service = message.toService.to_string();
    let (channel, changes) = match (listens, for_service) {
        (Some(listens), Some(wanted)) if wanted == service => listens,
        (_, Some(wanted)) => return Err(Error::new(format!("that message is not for {wanted}"))),
        _ => query::listening(&service, &from).await?.ok_or_else(|| no_channel(&service, &from))?,
    };
    let channel_id = relay_core::unhex32(&channel).ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
    let mut evidence = Vec::new();
    let mut checkpoint = None;
    let events;
    match by_block {
        None => {
            let (claim, piece) = known.events.clone().ok_or_else(|| Error::of(failure::NOT_READY, "that message cannot be proven yet"))?;
            if !query::has_checkpoint(&from, &channel, known.checkpoint).await? {
                let (claim, piece) = other::checkpoint(&root, &from, known.checkpoint, changes).await?;
                checkpoint = Some(claim);
                evidence.push(piece);
            }
            evidence.push(piece);
            events = claim;
        }
        Some(by) => {
            if !query::has_block_root(&from, &channel, by.block).await? {
                // (Asked again if the channel has followed other changes
                // than the count the first question assumed.)
                let of_block = if changes == followed { by.of_block.clone() } else { other::by_block(&root, &from, &here, seq, changes).await?.and_then(|again| again.of_block) };
                let Some((claim, piece)) = of_block else {
                    return Err(Error::of(failure::NOT_READY, format!("that message's block {} is not proven final yet: {}", by.block, by.why)));
                };
                checkpoint = Some(claim);
                evidence.push(piece);
            }
            evidence.push(by.events.1.clone());
            events = by.events.0.clone();
        }
    }
    let state = by_the_clock(message.expires).await?;
    Ok(Fetched { state, channel_id, checkpoint, events, message, evidence })
}

fn said(state: &str) -> Carried {
    Carried { state: state.to_string(), ..Carried::default() }
}

/// Where a message that is not processed stands by this chain's clock:
/// `ready` before its expiry, `expired` for the void window after it,
/// `lost` after that.
async fn by_the_clock(expires: i64) -> Result<&'static str> {
    let (now, window) = query::times().await?;
    Ok(if now < expires {
        state::READY
    } else if now < expires + window {
        state::EXPIRED
    } else {
        state::LOST
    })
}

/// Asked on the receiving chain.
async fn carried_here(from: &str, here: &str, seq: u64) -> Result<Carried> {
    // What this chain holds is this chain's word: under the channel the
    // caller's service listens on, the one channel its messages count on.
    let held = |held: (bool, bool)| match held {
        (_, true) => Some(said(state::VOIDED)),
        (true, false) => Some(said(state::RECEIVED)),
        _ => None,
    };
    let listens = query::listening(&caller()?, from).await?;
    let Some(root) = provider_of(from).await? else {
        // No provider: the message's record is not known, so this
        // chain's records are looked through for it.
        if let Some((channel, _)) = &listens {
            if let Some(told) = held(query::processed(channel, seq, None).await?) {
                return Ok(told);
            }
        }
        return Ok(said(state::NOT_RECEIVED));
    };
    // The rest is the sending chain's to say.
    if seq >= other::sent(&root, from, here).await? {
        return Ok(said(state::NOT_SENT));
    }
    let proven = other::proven(&root, from, here, seq, listens.as_ref().map_or(0, |(_, changes)| *changes)).await?;
    let Some(message) = &proven.message else {
        return Ok(Carried { state: state::WAITING.to_string(), ready_at_block: proven.checkpoint, ..Carried::default() });
    };
    // With its record, this chain's own record of it is read directly.
    if let Some((channel, _)) = &listens {
        if let Some(told) = held(query::processed(channel, seq, Some(message.expires)).await?) {
            return Ok(told);
        }
    }
    let told = |state: &str, block: u32| Carried { state: state.to_string(), ready_at_block: block, from_service: message.fromService.to_string(), body_hash: message.bodyHash.to_vec(), expires: message.expires };
    Ok(match by_the_clock(message.expires).await? {
        state::READY if !proven.ready() => told(state::WAITING, proven.checkpoint),
        state => told(state, 0),
    })
}

impl ApiHandler for Relay {
    async fn described(&self, from_chain: Vec<u8>, channel: Option<Vec<u8>>) -> Result<api::Described> {
        let from = chain_of(&from_chain)?;
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let (channel, _) = query::channel_for(&caller()?, &from, channel.as_deref()).await.map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let (name, name_time, _, same_name, description) = query::name_of(&channel).await?;
        let same_name = same_name.iter().map(|other| id_of(other)).collect::<Result<Vec<_>>>()?;
        Ok(api::Described { channel: id_of(&channel)?, chain: from_chain, name, description, name_time, same_name, provider: provider_of(&from).await?.unwrap_or_default() })
    }

    async fn set_name(&self, from_chain: Vec<u8>, channel: Option<Vec<u8>>) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let here = query::chain_id().await?;
        if from == here {
            return Err(Error::new("a channel is of another chain"));
        }
        let (channel, changes) = query::channel_for(&caller()?, &from, channel.as_deref()).await.map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let root = provider_of(&from).await?.ok_or_else(|| no_provider(&from))?;
        let not_ready = || Error::of(failure::NOT_READY, "no name of that chain can be proven on this channel yet: its branding service's publishName emits one");
        let Some((event, events, piece, irreversible)) = other::name(&root, &from, changes).await? else {
            return Err(not_ready());
        };
        if irreversible < events.checkpoint {
            return Err(not_ready());
        }
        // Held already, or a later one: nothing to prove.
        if query::name_of(&channel).await?.2 >= event.serial {
            return Ok(());
        }
        let channel_id = relay_core::unhex32(&channel).ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
        let mut tx = host::transaction();
        let mut checkpoint = None;
        if !query::has_checkpoint(&from, &channel, events.checkpoint).await? {
            let (claim, piece) = other::checkpoint(&root, &from, events.checkpoint, changes).await?;
            checkpoint = Some(claim);
            tx.evidence(piece.verify_service, piece.claim, piece.proof);
        }
        tx.evidence(piece.verify_service, piece.claim, piece.proof);
        tx.add("setName", psio::to_pssz(&(channel_id, checkpoint, events, event.serial, event.time, event.name, event.description)));
        tx.submit().await.map(|_| ())
    }

    async fn carried(&self, from_chain: Vec<u8>, to_chain: Vec<u8>, seq: u64) -> Result<Carried> {
        let (from, to) = (chain_of(&from_chain)?, chain_of(&to_chain)?);
        let here = query::chain_id().await?;
        if from == to {
            return Err(Error::new("a message goes from one chain to another"));
        }
        if to == here {
            return carried_here(&from, &here, seq).await;
        }
        if from == here {
            // THE SENDING CHAIN: sent, or not. What became of it is the
            // other chain's to say.
            return Ok(said(if seq < query::sent(&to).await? { state::SENT } else { state::NOT_SENT }));
        }
        Err(Error::new("neither of those chains is this one: this page can say nothing of a message between two other chains"))
    }

    async fn prove_into(&self, tx: u64, from_chain: Vec<u8>, seq: u64, channel: Option<Vec<u8>>) -> Result<Proven> {
        // THE MESSAGE IS FOR THE CALLER'S SERVICE, or it is not the
        // caller's to receive.
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let fetched = fetch(&from_chain, seq, Some(&caller()?), channel.as_deref()).await?;
        // The evidence goes on the caller's transaction, in relay's name:
        // each claim's digest for relay's own verifier, with its proof.
        let joined = host::join_transaction(tx);
        for piece in &fetched.evidence {
            joined.evidence(piece.verify_service.clone(), piece.claim.clone(), piece.proof.clone()).await?;
        }
        let channel = fetched.channel_id.to_vec();
        Ok(Proven {
            state: fetched.state.to_string(),
            channel,
            checkpoint: fetched.checkpoint.as_ref().map(|claim| psio::to_pssz(claim)),
            events: psio::to_pssz(&fetched.events),
            record: psio::to_pssz(&fetched.message),
        })
    }

    async fn own_claim(&self) -> Result<Vec<u8>> {
        // This chain's own word, through relay's own queries: no
        // provider, nobody outside.
        query::own_claim().await
    }

    async fn channel_with(&self, chain: Vec<u8>, consensus: Vec<u8>) -> Result<Option<Vec<u8>>> {
        let chain = chain_of(&chain)?;
        if consensus.len() != 32 {
            return Err(Error::new("a consensus is 32 bytes"));
        }
        query::channel_with(&chain, &relay_core::hex(&consensus)).await?.map(|channel| id_of(&channel)).transpose()
    }

    async fn export_proof(&self, to_chain: Vec<u8>, seq: u64, changes_known: u32) -> Result<Vec<u8>> {
        let to = chain_of(&to_chain)?;
        if to == query::chain_id().await? {
            return Err(Error::new("a message goes from one chain to another"));
        }
        // This chain's own proofs, through relay's own queries (which ask
        // this chain's merkle service on chain): no provider, nobody
        // outside.
        query::export_proof(&to, seq, changes_known).await
    }

    async fn prove_from(&self, tx: u64, proof: Vec<u8>, channel: Option<Vec<u8>>) -> Result<Proven> {
        let channel = channel.as_deref().map(channel_of).transpose()?;
        use relay_core::{message_leaf, ClaimProof, MessageProof, RelayClaim, MAX_MESSAGE_PROOF, VERIFY_RELAY};
        if proof.len() > MAX_MESSAGE_PROOF {
            return Err(Error::new("a message's proof is at most 32 KiB"));
        }
        let Ok(given) = psio::from_pssz::<MessageProof>(&proof) else {
            return Err(Error::new("those bytes are not a message with its proof"));
        };
        let message = given.record.clone();
        let here = query::chain_id().await?;
        let from = relay_core::hex(&message.fromChain);
        if relay_core::hex(&message.toChain) != here || from == here {
            return Err(Error::new("that message is not for this chain"));
        }
        let service = message.toService.to_string();
        let wanted = caller()?;
        if wanted != service {
            return Err(Error::new(format!("that message is not for {wanted}")));
        }
        let (channel, _) = query::channel_for(&service, &from, channel.as_deref()).await.map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let channel_id = relay_core::unhex32(&channel).ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
        // WHAT THE BYTES CLAIM, read before anything is attached: the
        // message's leaf under a root of its own chain, and that root.
        let (events, by_block) = match &given.events.claim {
            RelayClaim::Events(claim) => (claim.clone(), false),
            RelayClaim::BlockEvents(claim) => (claim.clone(), true),
            _ => return Err(Error::new("the proof's second claim is not of events")),
        };
        let of_root = match (&given.root.claim, by_block) {
            (RelayClaim::Checkpoint(claim), false) | (RelayClaim::Block(claim), true) => claim.clone(),
            _ => return Err(Error::new("the proof's first claim is not of the root its events are under")),
        };
        if events.chain != message.fromChain || of_root.chain != message.fromChain {
            return Err(Error::new("the proof's claims are about another chain than the message's"));
        }
        if !events.leaves.contains(&message_leaf(&message.toChain, message.seq, &psio::to_pssz(&message))) || of_root.checkpoint != events.checkpoint || of_root.rangeRoot != events.rangeRoot {
            return Err(Error::new("the proof is not of that message"));
        }
        let piece = |part: &ClaimProof| host::Evidence { verify_service: VERIFY_RELAY.to_string(), claim: part.claim.digest().to_vec(), proof: ClaimProof::pack(&part.claim, &part.proof) };
        let held = match by_block {
            true => query::has_block_root(&from, &channel, events.checkpoint).await?,
            false => query::has_checkpoint(&from, &channel, events.checkpoint).await?,
        };
        let mut evidence = Vec::new();
        let mut checkpoint = None;
        if !held {
            let (consensus, changes) = query::known_set(&from, &channel).await?;
            if relay_core::hex(&of_root.fromConsensus) != consensus {
                return Err(Error::of(failure::NOT_READY, format!("the proof starts from another consensus than this chain holds for the channel: ask for it again with {changes} changes known")));
            }
            evidence.push(piece(&given.root));
            checkpoint = Some(of_root);
        }
        evidence.push(piece(&given.events));
        let joined = host::join_transaction(tx);
        for piece in &evidence {
            joined.evidence(piece.verify_service.clone(), piece.claim.clone(), piece.proof.clone()).await?;
        }
        let state = by_the_clock(message.expires).await?;
        Ok(Proven { state: state.to_string(), channel: channel_id.to_vec(), checkpoint: checkpoint.as_ref().map(|claim| psio::to_pssz(claim)), events: psio::to_pssz(&events), record: psio::to_pssz(&message) })
    }

    async fn networks(&self, first: u32, after: Option<Vec<u8>>) -> Result<api::Networks> {
        let after = after.as_deref().map(channel_of).transpose()?;
        // This chain's word, through relay's own queries; a page is at
        // most 100.
        query::networks(first.clamp(1, 100), after.as_deref()).await
    }

    async fn connected(&self, channel: Vec<u8>) -> Result<api::Connected> {
        query::connected(&channel_of(&channel)?).await
    }

    async fn register_from(&self, tx: u64, claim: Vec<u8>) -> Result<api::Registered> {
        use relay_core::{ClaimProof, RelayClaim, MAX_MESSAGE_PROOF, VERIFY_RELAY};
        needs_no_person("register", claim.len())?;
        let Ok(given) = psio::from_pssz::<ClaimProof>(&claim) else {
            return Err(Error::new("those bytes are not a chain's claim of descent with its proof"));
        };
        let RelayClaim::Descent(descent) = &given.claim else {
            return Err(Error::new("those bytes are not a chain's claim of descent with its proof"));
        };
        if relay_core::hex(&descent.chain) == query::chain_id().await? {
            return Err(Error::new("a chain does not register itself"));
        }
        let channel = relay_core::channel_id(&descent.chain, &descent.consensus);
        let answer = |held: bool| api::Registered { channel: channel.to_vec(), chain: descent.chain.to_vec(), held };
        // Held already: relay refuses a second registration, so nothing
        // is added.
        if query::channel(&relay_core::hex(&channel)).await?.is_some() {
            return Ok(answer(true));
        }
        let joined = host::join_transaction(tx);
        joined.evidence(VERIFY_RELAY.to_string(), given.claim.digest().to_vec(), ClaimProof::pack(&given.claim, &given.proof)).await?;
        // Relay's own action, on relay's own rule (`needs_no_person`).
        joined.add_allowed("register", psio::to_pssz(&(descent.chain, descent.clone())), host::Allowed::Once).await?;
        Ok(answer(false))
    }

    async fn export_name(&self, changes_known: Option<u32>) -> Result<Vec<u8>> {
        // This chain's own word, through relay's own queries: no
        // provider, nobody outside.
        query::export_name(changes_known).await
    }

    async fn set_name_from(&self, tx: u64, name: Vec<u8>, channel: Vec<u8>) -> Result<api::Named> {
        use relay_core::{name_leaf, ClaimProof, NameProof, RelayClaim, VERIFY_RELAY};
        needs_no_person("setName", name.len())?;
        let Ok(given) = psio::from_pssz::<NameProof>(&name) else {
            return Err(Error::new("those bytes are not a chain's name with its proof"));
        };
        let channel = channel_of(&channel)?;
        let channel_id = relay_core::unhex32(&channel).unwrap();
        // WHAT THE BYTES CLAIM, read before anything is attached: the
        // name event's leaf under a root of one chain, and that root.
        let (events, by_block) = match &given.events.claim {
            RelayClaim::Events(claim) => (claim.clone(), false),
            RelayClaim::BlockEvents(claim) => (claim.clone(), true),
            _ => return Err(Error::new("the proof's second claim is not of events")),
        };
        let of_root = match (&given.root.claim, by_block) {
            (RelayClaim::Checkpoint(claim), false) | (RelayClaim::Block(claim), true) => claim.clone(),
            _ => return Err(Error::new("the proof's first claim is not of the root its events are under")),
        };
        if of_root.chain != events.chain || of_root.checkpoint != events.checkpoint || of_root.rangeRoot != events.rangeRoot || !events.leaves.contains(&name_leaf(&given.event)) {
            return Err(Error::new("the proof is not of that name"));
        }
        let from = relay_core::hex(&events.chain);
        if from == query::chain_id().await? {
            return Err(Error::new("a channel is of another chain"));
        }
        let answer = |held: bool| api::Named { held, serial: given.event.serial, time: given.event.time, name: given.event.name.clone(), description: given.event.description.clone() };
        // A CHANNEL THIS CHAIN HOLDS is asked about. ONE IT DOES NOT HOLD
        // is taken to be registered earlier in the caller's transaction:
        // the root's claim goes with the name, and the chain refuses the
        // whole transaction if the channel is not there or the proof
        // does not start from its producers.
        let mut root = Some(of_root.clone());
        if let Some((chain, consensus, serial)) = query::channel(&channel).await? {
            if chain != from {
                return Err(Error::new("that channel is of another chain than the name's"));
            }
            if serial >= given.event.serial {
                return Ok(answer(true));
            }
            let held = match by_block {
                true => query::has_block_root(&from, &channel, events.checkpoint).await?,
                false => query::has_checkpoint(&from, &channel, events.checkpoint).await?,
            };
            if held {
                root = None;
            } else if relay_core::hex(&of_root.fromConsensus) != consensus {
                let (_, changes) = query::known_set(&from, &channel).await?;
                return Err(Error::of(failure::NOT_READY, format!("the proof starts from another consensus than this chain holds for the channel: ask for it again with {changes} changes known")));
            }
        }
        let piece = |part: &ClaimProof| (VERIFY_RELAY.to_string(), part.claim.digest().to_vec(), ClaimProof::pack(&part.claim, &part.proof));
        let joined = host::join_transaction(tx);
        if root.is_some() {
            let (service, claim, proof) = piece(&given.root);
            joined.evidence(service, claim, proof).await?;
        }
        let (service, claim, proof) = piece(&given.events);
        joined.evidence(service, claim, proof).await?;
        // Relay's own action, on relay's own rule (`needs_no_person`).
        joined.add_allowed("setName", psio::to_pssz(&(channel_id, root, events, given.event.serial, given.event.time, given.event.name.clone(), given.event.description.clone())), host::Allowed::Once).await?;
        Ok(answer(false))
    }

    async fn void(&self, from_chain: Vec<u8>, seq: u64) -> Result<()> {
        let fetched = fetch(&from_chain, seq, None, None).await?;
        match fetched.state {
            state::EXPIRED => {}
            state::READY => return Err(Error::new("that message has not expired: the service it is for can still receive it")),
            _ => return Err(Error::new("the time in which that message could be voided has passed")),
        }
        let mut tx = host::transaction();
        for piece in &fetched.evidence {
            tx.evidence(piece.verify_service.clone(), piece.claim.clone(), piece.proof.clone());
        }
        tx.add("void", fetched.args());
        tx.submit().await.map(|_| ())
    }

    async fn notify(&self, from_chain: Vec<u8>, seq: u64) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let here = query::chain_id().await?;
        let root = provider_of(&from).await?.ok_or_else(|| no_provider(&from))?;
        let Some(message) = other::proven(&root, &from, &here, seq, 0).await?.message else {
            return Err(Error::of(failure::NOT_READY, "that message has not been sent"));
        };
        let service = message.toService.to_string();
        let Some((channel, _)) = query::listening(&service, &from).await? else {
            return Err(no_channel(&service, &from));
        };
        if query::processed(&channel, seq, Some(message.expires)).await?.1 {
            let channel_id = relay_core::unhex32(&channel).ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
            let mut tx = host::transaction();
            tx.add("notify", psio::to_pssz(&(channel_id, seq)));
            return tx.submit().await.map(|_| ());
        }
        Err(Error::new("that message was not voided here"))
    }

    async fn provider(&self, chain: Vec<u8>) -> Result<String> {
        Ok(provider_of(&chain_of(&chain)?).await?.unwrap_or_default())
    }

    async fn set_provider(&self, chain: Vec<u8>, root: String) -> Result<()> {
        let chain = chain_of(&chain)?;
        let app = host::origin();
        if app.is_empty() {
            return Err(Error::new("a provider is entered from a page"));
        }
        let providers = Table::<Provider>::new();
        if root.trim().is_empty() {
            return providers.erase(&(app, chain)).await;
        }
        let root = other::root_of(&root)?;
        providers.put(&Provider { app, chain, root }).await
    }
}

struct App;
impl api::app::ApiHandler for App {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::app::api::Tag],
    tables: [Provider],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Relay, &m.method, &m.body).await {
            Err(e) if e.is_unknown_method() => api::app::api_dispatch(&App, &m.method, &m.body).await,
            answered => answered,
        }
    },
}
