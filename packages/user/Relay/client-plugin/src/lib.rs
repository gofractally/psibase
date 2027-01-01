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
use psibase_client_plugin::{
    host, method, table, AccountNumber, Error, MethodNumber, Result, Table,
};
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
table!(Provider, persistent, (String, String), |row| (
    row.app.clone(),
    row.chain.clone()
));

/// A REQUEST TO CONNECT A NETWORK, made for the user by another app
/// (`need`): kept on this device until relay's own page has finished it
/// or it is an hour old.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    /// 128 random bits as hex. It grants nothing: it names this record.
    pub id: String,
    /// The app whose page started the request, as the broker stamped it.
    pub asker: String,
    /// The user it was made as.
    pub user: String,
    /// The address asked for: a root host.
    pub address: String,
    /// A path on the asker's own site to return to.
    pub back: String,
    /// Seconds since 1970, by this device's clock.
    pub made: i64,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// Relay's two actions that need no person (`needs_no_person`), by their
/// numbers.
const REGISTER: MethodNumber = method!("register");
const SET_NAME: MethodNumber = method!("setName");

/// How long a request to connect stays open, in seconds.
const ASKED_FOR: i64 = 3600;
/// The most open requests kept for one asking app.
const ASKED_MOST: usize = 8;

fn now_seconds() -> i64 {
    (psibase_client_plugin::rt::now_ms() / 1000) as i64
}

/// 16 bytes of the host's randomness.
#[cfg(target_os = "wasi")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 || bytes == [0u8; 16] {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}
#[cfg(not(target_os = "wasi"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// RELAY'S OWN PAGE: the stamped sender a view and the stamped origin
/// this app. No other app's plugin or view, and not relay's own plugin on
/// somebody else's request.
fn own_view() -> Result<()> {
    if host::origin() != host::service()
        || !psibase_client_plugin::envelope::is_view(&host::sender())
    {
        return Err(Error::new("that is done on relay's own page"));
    }
    Ok(())
}

/// Where to return is a path on the asker's own site: one leading `/`, no
/// `//`, no backslash, no control character.
fn is_path(back: &str) -> bool {
    back.starts_with('/')
        && !back.starts_with("//")
        && !back.contains("//")
        && !back.contains('\\')
        && !back.chars().any(char::is_control)
        && back.len() <= 512
}

/// The chain (hex) at an address: from what this device has entered for
/// that address (for the asking app, or on relay's own page), else asked
/// of the network there.
async fn chain_at(root: &str) -> Result<String> {
    let entered = Table::<Provider>::new()
        .range(psibase_client_plugin::Page::first(
            psibase_client_plugin::page::MAX_PAGE,
        ))
        .await?;
    let (origin, service) = (host::origin(), host::service());
    if let Some(row) = entered
        .nodes()
        .find(|row| row.root == root && (row.app == origin || row.app == service))
    {
        return Ok(row.chain.clone());
    }
    other::identity(root).await
}

/// What a name's proof adds to a transaction for one channel: nothing
/// (`held`), or the evidence and the arguments of `relay.setName`.
struct NameParts {
    held: bool,
    evidence: Vec<(AccountNumber, Vec<u8>, Vec<u8>)>,
    args: Vec<u8>,
}

/// Reads a name's proof for the channel `channel` (hex), which this chain
/// holds or which the same transaction registers. Nothing is trusted and
/// nothing is attached here.
async fn name_parts(given: &relay_core::NameProof, channel: &str) -> Result<NameParts> {
    use relay_core::{name_leaf, ClaimProof, RelayClaim, VERIFY_RELAY};
    let channel_id = relay_core::unhex32(channel)
        .ok_or_else(|| Error::new("a channel is named by its id: 32 bytes"))?;
    // WHAT THE BYTES CLAIM: the name event's leaf under a root of one
    // chain, and that root.
    let (events, by_block) = match &given.events.claim {
        RelayClaim::Events(claim) => (claim.clone(), false),
        RelayClaim::BlockEvents(claim) => (claim.clone(), true),
        _ => return Err(Error::new("the proof's second claim is not of events")),
    };
    let of_root = match (&given.root.claim, by_block) {
        (RelayClaim::Checkpoint(claim), false) | (RelayClaim::Block(claim), true) => claim.clone(),
        _ => {
            return Err(Error::new(
                "the proof's first claim is not of the root its events are under",
            ))
        }
    };
    if of_root.chain != events.chain
        || of_root.checkpoint != events.checkpoint
        || of_root.rangeRoot != events.rangeRoot
        || !events.leaves.contains(&name_leaf(&given.event))
    {
        return Err(Error::new("the proof is not of that name"));
    }
    let from = relay_core::hex(&events.chain[..]);
    if from == query::chain_id().await? {
        return Err(Error::new("a channel is of another chain"));
    }
    // A CHANNEL THIS CHAIN HOLDS is asked about. ONE IT DOES NOT HOLD is
    // taken to be registered earlier in the same transaction: the root's
    // claim goes with the name, and the chain refuses the whole
    // transaction if the channel is not there or the proof does not start
    // from its producers.
    let mut root = Some(of_root.clone());
    if let Some((chain, consensus, serial)) = query::channel(channel).await? {
        if chain != from {
            return Err(Error::new(
                "that channel is of another chain than the name's",
            ));
        }
        if serial >= given.event.serial {
            return Ok(NameParts {
                held: true,
                evidence: Vec::new(),
                args: Vec::new(),
            });
        }
        let held = match by_block {
            true => query::has_block_root(&from, channel, events.checkpoint).await?,
            false => query::has_checkpoint(&from, channel, events.checkpoint).await?,
        };
        if held {
            root = None;
        } else if relay_core::hex(&of_root.fromConsensus[..]) != consensus {
            let (_, changes) = query::known_set(&from, channel).await?;
            return Err(Error::of(failure::NOT_READY, format!("the proof starts from another consensus than this chain holds for the channel: ask for it again with {changes} changes known")));
        }
    }
    let piece = |part: &ClaimProof| {
        (
            VERIFY_RELAY,
            part.claim.digest().to_vec(),
            ClaimProof::pack(&part.claim, &part.proof),
        )
    };
    let mut evidence = Vec::new();
    if root.is_some() {
        evidence.push(piece(&given.root));
    }
    evidence.push(piece(&given.events));
    let args = psio::to_pssz(&(
        channel_id,
        root,
        events,
        given.event.serial,
        given.event.time,
        given.event.name.clone(),
        given.event.profile.clone(),
    ));
    Ok(NameParts {
        held: false,
        evidence,
        args,
    })
}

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
    relay_core::unhex32(hex)
        .map(|id| id.to_vec())
        .ok_or_else(|| Error::new("the relay service's answer has an id that is not 32 bytes"))
}

/// The provider entered for `chain`, for pages of the app that asks.
/// Where the asking app has entered none: the one entered on relay's own
/// page, which is where a network is connected.
async fn provider_of(chain: &str) -> Result<Option<String>> {
    let table = Table::<Provider>::new();
    match table.get(&(host::origin(), chain.to_string())).await? {
        Some(row) => Ok(Some(row.root)),
        None => Ok(table
            .get(&(host::service(), chain.to_string()))
            .await?
            .map(|row| row.root)),
    }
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
///
/// The rule is held against the action's NUMBER: the one the action is
/// then added by ([`REGISTER`], [`SET_NAME`]).
fn needs_no_person(action: MethodNumber, bytes: usize) -> Result<()> {
    // Asked by an app's plugin, by the broker's word.
    caller()?;
    if !matches!(action, REGISTER | SET_NAME) {
        return Err(Error::new(format!(
            "relay adds no {action} to another app's transaction"
        )));
    }
    if bytes > relay_core::MAX_MESSAGE_PROOF {
        return Err(Error::new(
            "what is handed over with its proof is at most 32 KiB",
        ));
    }
    Ok(())
}

/// The channel `channel` (32 bytes) as this chain holds it.
async fn network_of(channel: &[u8]) -> Result<api::Network> {
    query::network(&channel_of(channel)?)
        .await?
        .ok_or_else(|| Error::new("there is no such channel here"))
}

/// CONTENT BY ITS ID (36 bytes, one raw chunk), at most `most` bytes, for
/// a network on the chain `chain` (32 bytes): the bytes, and whether THIS
/// chain's own store had them. Looked for (a) in this chain's own content
/// store, through relay's own query: no call outside; (b) at the network
/// itself, `ipfs.<address>/ipfs/<id>`, with the address this device has
/// for that chain, under the person's list of outside hosts. CHECKED
/// EITHER WAY: only bytes whose content id is `id` are answered. None: no
/// id, no address, or nothing that is the content was served.
async fn content(id: &[u8], chain: &[u8], most: usize) -> Result<Option<(Vec<u8>, bool)>> {
    if !relay_core::is_content_id(id) {
        return Ok(None);
    }
    let is_it = |bytes: &[u8]| bytes.len() <= most && relay_core::content_id(bytes) == id;
    if let Some(bytes) = query::stored(id).await?.filter(|bytes| is_it(bytes)) {
        return Ok(Some((bytes, true)));
    }
    let Some(root) = provider_of(&relay_core::hex(chain)).await? else {
        return Ok(None);
    };
    let text = ipfs_core::Cid::from_bytes(id)
        .map(|id| id.to_string())
        .unwrap_or_default();
    Ok(other::content(&root, &text, most)
        .await?
        .filter(|bytes| is_it(bytes))
        .map(|bytes| (bytes, false)))
}

/// A network's profile document, fetched and checked, with its members
/// read; and whether this chain's own store had it. None: no profile is
/// proven for the channel, or the document could not be had.
async fn profile_of(network: &api::Network) -> Result<Option<(api::Profile, bool)>> {
    let Some((document, here)) =
        content(&network.profile, &network.chain, relay_core::MAX_PROFILE).await?
    else {
        return Ok(None);
    };
    // Read as JSON text (every form pjson has for text and for a list of
    // records comes out as one), which is also what a page is handed.
    // Bytes that hash to the id and are not pjson are a document with no
    // members: the id is still what was proven.
    let json = psio::pjson_json::to_json(&document).unwrap_or_default();
    let read: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let member = |name: &str| read[name].as_str().unwrap_or("").to_string();
    let links = read["links"]
        .as_array()
        .map(|links| {
            links
                .iter()
                .filter_map(|link| {
                    Some(api::Link {
                        label: link["label"].as_str()?.to_string(),
                        url: link["url"].as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let icon = ipfs_core::Cid::parse(&member("icon"))
        .filter(|id| id.is_raw())
        .map(|id| id.to_bytes().to_vec())
        .unwrap_or_default();
    Ok(Some((
        api::Profile {
            id: network.profile.clone(),
            document,
            json,
            name: member("name"),
            description: member("description"),
            icon,
            about: member("about"),
            links,
        },
        here,
    )))
}

/// The request `id`, for relay's own page: this user's, and still open.
/// ONE refusal for everything else (never asked, finished, expired,
/// another account's, nobody signed in).
async fn asked(id: &str) -> Result<Asked> {
    own_view()?;
    let none = || Error::new("there is no such request here");
    let user = host::user();
    let Some(row) = Table::<Asked>::new().get(&id.to_string()).await? else {
        return Err(none());
    };
    if user.is_empty() || row.user != user || now_seconds() >= row.made + ASKED_FOR {
        return Err(none());
    }
    Ok(row)
}

fn no_provider(chain: &str) -> Error {
    Error::of(
        failure::NO_PROVIDER,
        format!(
            "no provider of chain {chain} is entered: enter the host of a network that runs it"
        ),
    )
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
        psio::to_pssz(&(
            self.channel_id,
            self.checkpoint.clone(),
            self.events.clone(),
            self.message.clone(),
        ))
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
async fn fetch(
    from_chain: &[u8],
    seq: u64,
    for_service: Option<&str>,
    channel: Option<&str>,
) -> Result<Fetched> {
    let from = chain_of(from_chain)?;
    let here = query::chain_id().await?;
    if from == here {
        return Err(Error::new("a message goes from one chain to another"));
    }
    // A caller's own service is asked about before anybody outside is.
    let mut listens = None;
    if let Some(service) = for_service {
        listens = Some(
            query::channel_for(service, &from, channel)
                .await
                .map_err(|why| Error::of(failure::NO_CHANNEL, why))?,
        );
    }
    let root = provider_of(&from)
        .await?
        .ok_or_else(|| no_provider(&from))?;
    if seq >= other::sent(&root, &from, &here).await? {
        return Err(Error::of(
            failure::NOT_READY,
            "that message has not been sent",
        ));
    }
    let followed = listens.as_ref().map_or(0, |(_, changes)| *changes);
    let known = other::proven(&root, &from, &here, seq, followed).await?;
    // BY ITS CHECKPOINT once that is final; UNTIL THEN BY ITS OWN BLOCK,
    // as soon as the sending chain's producers have committed it
    // (RECENT-PROOF.md).
    let by_block = if known.ready() {
        None
    } else {
        other::by_block(&root, &from, &here, seq, followed).await?
    };
    let message = match (&known.message, &by_block) {
        (Some(message), _) if known.ready() => message.clone(),
        (_, Some(by)) => by.message.clone(),
        _ => {
            return Err(Error::of(
                failure::NOT_READY,
                match known.checkpoint {
                    0 => "that message cannot be proven yet".to_string(),
                    block => format!(
                    "that message can be proven once block {block} of its chain is final (now: {})",
                    known.irreversible
                ),
                },
            ))
        }
    };
    let service = message.toService.to_string();
    let (channel, changes) = match (listens, for_service) {
        (Some(listens), Some(wanted)) if wanted == service => listens,
        (_, Some(wanted)) => return Err(Error::new(format!("that message is not for {wanted}"))),
        _ => query::listening(&service, &from)
            .await?
            .ok_or_else(|| no_channel(&service, &from))?,
    };
    let channel_id = relay_core::unhex32(&channel)
        .ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
    let mut evidence = Vec::new();
    let mut checkpoint = None;
    let events;
    match by_block {
        None => {
            let (claim, piece) = known.events.clone().ok_or_else(|| {
                Error::of(failure::NOT_READY, "that message cannot be proven yet")
            })?;
            if !query::has_checkpoint(&from, &channel, known.checkpoint).await? {
                let (claim, piece) =
                    other::checkpoint(&root, &from, known.checkpoint, changes).await?;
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
                let of_block = if changes == followed {
                    by.of_block.clone()
                } else {
                    other::by_block(&root, &from, &here, seq, changes)
                        .await?
                        .and_then(|again| again.of_block)
                };
                let Some((claim, piece)) = of_block else {
                    return Err(Error::of(
                        failure::NOT_READY,
                        format!(
                            "that message's block {} is not proven final yet: {}",
                            by.block, by.why
                        ),
                    ));
                };
                checkpoint = Some(claim);
                evidence.push(piece);
            }
            evidence.push(by.events.1.clone());
            events = by.events.0.clone();
        }
    }
    let state = by_the_clock(message.expires).await?;
    Ok(Fetched {
        state,
        channel_id,
        checkpoint,
        events,
        message,
        evidence,
    })
}

fn said(state: &str) -> Carried {
    Carried {
        state: state.to_string(),
        ..Carried::default()
    }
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
    let proven = other::proven(
        &root,
        from,
        here,
        seq,
        listens.as_ref().map_or(0, |(_, changes)| *changes),
    )
    .await?;
    let Some(message) = &proven.message else {
        return Ok(Carried {
            state: state::WAITING.to_string(),
            ready_at_block: proven.checkpoint,
            ..Carried::default()
        });
    };
    // With its record, this chain's own record of it is read directly.
    if let Some((channel, _)) = &listens {
        if let Some(told) = held(query::processed(channel, seq, Some(message.expires)).await?) {
            return Ok(told);
        }
    }
    let told = |state: &str, block: u32| Carried {
        state: state.to_string(),
        ready_at_block: block,
        from_service: message.fromService.to_string(),
        body_hash: message.bodyHash.to_vec(),
        expires: message.expires,
    };
    Ok(match by_the_clock(message.expires).await? {
        state::READY if !proven.ready() => told(state::WAITING, proven.checkpoint),
        state => told(state, 0),
    })
}

impl ApiHandler for Relay {
    async fn described(
        &self,
        from_chain: Vec<u8>,
        channel: Option<Vec<u8>>,
    ) -> Result<api::Described> {
        let from = chain_of(&from_chain)?;
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let (channel, _) = query::channel_for(&caller()?, &from, channel.as_deref())
            .await
            .map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let (name, name_time, _, same_name, profile) = query::name_of(&channel).await?;
        let same_name = same_name
            .iter()
            .map(|other| id_of(other))
            .collect::<Result<Vec<_>>>()?;
        Ok(api::Described {
            channel: id_of(&channel)?,
            chain: from_chain,
            name,
            profile,
            name_time,
            same_name,
            provider: provider_of(&from).await?.unwrap_or_default(),
        })
    }

    async fn set_name(&self, from_chain: Vec<u8>, channel: Option<Vec<u8>>) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let here = query::chain_id().await?;
        if from == here {
            return Err(Error::new("a channel is of another chain"));
        }
        let (channel, changes) = query::channel_for(&caller()?, &from, channel.as_deref())
            .await
            .map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let root = provider_of(&from)
            .await?
            .ok_or_else(|| no_provider(&from))?;
        let not_ready = || {
            Error::of(failure::NOT_READY, "no name of that chain can be proven on this channel yet: its branding service's publishName emits one")
        };
        let Some((event, events, piece, irreversible)) = other::name(&root, &from, changes).await?
        else {
            return Err(not_ready());
        };
        if irreversible < events.checkpoint {
            return Err(not_ready());
        }
        // Held already, or a later one: nothing to prove.
        if query::name_of(&channel).await?.2 >= event.serial {
            return Ok(());
        }
        let channel_id = relay_core::unhex32(&channel)
            .ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
        let mut tx = host::transaction();
        let mut checkpoint = None;
        if !query::has_checkpoint(&from, &channel, events.checkpoint).await? {
            let (claim, piece) =
                other::checkpoint(&root, &from, events.checkpoint, changes).await?;
            checkpoint = Some(claim);
            tx.evidence(piece.verify_service, piece.claim, piece.proof);
        }
        tx.evidence(piece.verify_service, piece.claim, piece.proof);
        tx.add(
            SET_NAME,
            psio::to_pssz(&(
                channel_id,
                checkpoint,
                events,
                event.serial,
                event.time,
                event.name,
                event.profile,
            )),
        );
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
            return Ok(said(if seq < query::sent(&to).await? {
                state::SENT
            } else {
                state::NOT_SENT
            }));
        }
        Err(Error::new("neither of those chains is this one: this page can say nothing of a message between two other chains"))
    }

    async fn prove_into(
        &self,
        from_chain: Vec<u8>,
        seq: u64,
        channel: Option<Vec<u8>>,
    ) -> Result<Proven> {
        // THE MESSAGE IS FOR THE CALLER'S SERVICE, or it is not the
        // caller's to receive.
        let channel = channel.as_deref().map(channel_of).transpose()?;
        let fetched = fetch(&from_chain, seq, Some(&caller()?), channel.as_deref()).await?;
        // The evidence goes on the caller's transaction, in relay's name:
        // each claim's digest for relay's own verifier, with its proof.
        let joined = host::join_callers_transaction().await?;
        for piece in &fetched.evidence {
            joined
                .evidence(
                    piece.verify_service,
                    piece.claim.clone(),
                    piece.proof.clone(),
                )
                .await?;
        }
        let channel = fetched.channel_id.to_vec();
        Ok(Proven {
            state: fetched.state.to_string(),
            channel,
            checkpoint: fetched
                .checkpoint
                .as_ref()
                .map(|claim| psio::to_pssz(claim)),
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
        query::channel_with(&chain, &relay_core::hex(&consensus))
            .await?
            .map(|channel| id_of(&channel))
            .transpose()
    }

    async fn export_proof(
        &self,
        to_chain: Vec<u8>,
        seq: u64,
        changes_known: u32,
    ) -> Result<Vec<u8>> {
        let to = chain_of(&to_chain)?;
        if to == query::chain_id().await? {
            return Err(Error::new("a message goes from one chain to another"));
        }
        // This chain's own proofs, through relay's own queries (which ask
        // this chain's merkle service on chain): no provider, nobody
        // outside.
        query::export_proof(&to, seq, changes_known).await
    }

    async fn prove_from(&self, proof: Vec<u8>, channel: Option<Vec<u8>>) -> Result<Proven> {
        let channel = channel.as_deref().map(channel_of).transpose()?;
        use relay_core::{
            message_leaf, ClaimProof, MessageProof, RelayClaim, MAX_MESSAGE_PROOF, VERIFY_RELAY,
        };
        if proof.len() > MAX_MESSAGE_PROOF {
            return Err(Error::new("a message's proof is at most 32 KiB"));
        }
        let Ok(given) = psio::from_pssz::<MessageProof>(&proof) else {
            return Err(Error::new("those bytes are not a message with its proof"));
        };
        let message = given.record.clone();
        let here = query::chain_id().await?;
        let from = relay_core::hex(&message.fromChain[..]);
        if relay_core::hex(&message.toChain[..]) != here || from == here {
            return Err(Error::new("that message is not for this chain"));
        }
        let service = message.toService.to_string();
        let wanted = caller()?;
        if wanted != service {
            return Err(Error::new(format!("that message is not for {wanted}")));
        }
        let (channel, _) = query::channel_for(&service, &from, channel.as_deref())
            .await
            .map_err(|why| Error::of(failure::NO_CHANNEL, why))?;
        let channel_id = relay_core::unhex32(&channel)
            .ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
        // WHAT THE BYTES CLAIM, read before anything is attached: the
        // message's leaf under a root of its own chain, and that root.
        let (events, by_block) = match &given.events.claim {
            RelayClaim::Events(claim) => (claim.clone(), false),
            RelayClaim::BlockEvents(claim) => (claim.clone(), true),
            _ => return Err(Error::new("the proof's second claim is not of events")),
        };
        let of_root = match (&given.root.claim, by_block) {
            (RelayClaim::Checkpoint(claim), false) | (RelayClaim::Block(claim), true) => {
                claim.clone()
            }
            _ => {
                return Err(Error::new(
                    "the proof's first claim is not of the root its events are under",
                ))
            }
        };
        if events.chain != message.fromChain || of_root.chain != message.fromChain {
            return Err(Error::new(
                "the proof's claims are about another chain than the message's",
            ));
        }
        if !events.leaves.contains(&message_leaf(
            &message.toChain,
            message.seq,
            &psio::to_pssz(&message),
        )) || of_root.checkpoint != events.checkpoint
            || of_root.rangeRoot != events.rangeRoot
        {
            return Err(Error::new("the proof is not of that message"));
        }
        let piece = |part: &ClaimProof| host::Evidence {
            verify_service: VERIFY_RELAY,
            claim: part.claim.digest().to_vec(),
            proof: ClaimProof::pack(&part.claim, &part.proof),
        };
        let held = match by_block {
            true => query::has_block_root(&from, &channel, events.checkpoint).await?,
            false => query::has_checkpoint(&from, &channel, events.checkpoint).await?,
        };
        let mut evidence = Vec::new();
        let mut checkpoint = None;
        if !held {
            let (consensus, changes) = query::known_set(&from, &channel).await?;
            if relay_core::hex(&of_root.fromConsensus[..]) != consensus {
                return Err(Error::of(failure::NOT_READY, format!("the proof starts from another consensus than this chain holds for the channel: ask for it again with {changes} changes known")));
            }
            evidence.push(piece(&given.root));
            checkpoint = Some(of_root);
        }
        evidence.push(piece(&given.events));
        let joined = host::join_callers_transaction().await?;
        for piece in &evidence {
            joined
                .evidence(
                    piece.verify_service,
                    piece.claim.clone(),
                    piece.proof.clone(),
                )
                .await?;
        }
        let state = by_the_clock(message.expires).await?;
        Ok(Proven {
            state: state.to_string(),
            channel: channel_id.to_vec(),
            checkpoint: checkpoint.as_ref().map(|claim| psio::to_pssz(claim)),
            events: psio::to_pssz(&events),
            record: psio::to_pssz(&message),
        })
    }

    async fn networks(&self, first: u32, after: Option<Vec<u8>>) -> Result<api::Networks> {
        let after = after.as_deref().map(channel_of).transpose()?;
        // This chain's word, through relay's own queries; a page is at
        // most 100.
        query::networks(first.clamp(1, 100), after.as_deref()).await
    }

    async fn profile(&self, channel: Vec<u8>) -> Result<api::Profile> {
        let network = network_of(&channel).await?;
        Ok(match profile_of(&network).await? {
            Some((profile, _)) => profile,
            None => api::Profile {
                id: network.profile,
                ..api::Profile::default()
            },
        })
    }

    async fn logo(&self, channel: Vec<u8>) -> Result<api::Logo> {
        let network = network_of(&channel).await?;
        // The icon is the one the VERIFIED document names.
        let Some((profile, _)) = profile_of(&network).await? else {
            return Ok(api::Logo::default());
        };
        let Some((image, _)) = content(&profile.icon, &network.chain, relay_core::MAX_ICON).await?
        else {
            return Ok(api::Logo::default());
        };
        let content_type = match &image[..] {
            [0x89, b'P', b'N', b'G', ..] => "image/png",
            [0xff, 0xd8, 0xff, ..] => "image/jpeg",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
            _ => "",
        };
        Ok(api::Logo {
            image,
            content_type: content_type.to_string(),
        })
    }

    async fn keep_profile(&self, channel: Vec<u8>) -> Result<api::Kept> {
        own_view()?;
        let network = network_of(&channel).await?;
        let Some((profile, document_here)) = profile_of(&network).await? else {
            return Err(Error::of(failure::NOT_READY, "that network's profile cannot be had now: it has none, or no address is known for it"));
        };
        let icon = content(&profile.icon, &network.chain, relay_core::MAX_ICON).await?;
        let icon_here = icon.as_ref().is_some_and(|(_, here)| *here);
        let kept = api::Kept {
            profile: true,
            icon: icon.is_some(),
        };
        // What this chain's store has already is not stored again.
        if document_here && (icon.is_none() || icon_here) {
            return Ok(kept);
        }
        // Relay's own action, in relay's own transaction, from relay's
        // own page: the chain checks each against its id.
        let channel_id = relay_core::unhex32(&relay_core::hex(&network.channel))
            .ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;
        let mut tx = host::transaction();
        tx.add(
            method!("keep"),
            psio::to_pssz(&(
                channel_id,
                profile.document.clone(),
                icon.filter(|(_, here)| !*here).map(|(image, _)| image),
            )),
        );
        tx.submit().await?;
        Ok(kept)
    }

    async fn connected(&self, channel: Vec<u8>) -> Result<api::Connected> {
        query::connected(&channel_of(&channel)?).await
    }

    async fn register_from(&self, claim: Vec<u8>) -> Result<api::Registered> {
        use relay_core::{ClaimProof, RelayClaim, VERIFY_RELAY};
        needs_no_person(REGISTER, claim.len())?;
        let Ok(given) = psio::from_pssz::<ClaimProof>(&claim) else {
            return Err(Error::new(
                "those bytes are not a chain's claim of descent with its proof",
            ));
        };
        let RelayClaim::Descent(descent) = &given.claim else {
            return Err(Error::new(
                "those bytes are not a chain's claim of descent with its proof",
            ));
        };
        if relay_core::hex(&descent.chain[..]) == query::chain_id().await? {
            return Err(Error::new("a chain does not register itself"));
        }
        let channel = relay_core::channel_id(&descent.chain, &descent.consensus);
        let answer = |held: bool| api::Registered {
            channel: channel.to_vec(),
            chain: descent.chain.to_vec(),
            held,
        };
        // Held already: relay refuses a second registration, so nothing
        // is added.
        if query::channel(&relay_core::hex(&channel[..]))
            .await?
            .is_some()
        {
            return Ok(answer(true));
        }
        let joined = host::join_callers_transaction().await?;
        joined
            .evidence(
                VERIFY_RELAY,
                given.claim.digest().to_vec(),
                ClaimProof::pack(&given.claim, &given.proof),
            )
            .await?;
        // Relay's own action, on relay's own rule (`needs_no_person`).
        joined
            .add_allowed(
                REGISTER,
                psio::to_pssz(&(descent.chain, descent.clone())),
                host::Allowed::Once,
            )
            .await?;
        Ok(answer(false))
    }

    async fn export_name(&self, changes_known: Option<u32>) -> Result<Vec<u8>> {
        // This chain's own word, through relay's own queries: no
        // provider, nobody outside.
        query::export_name(changes_known).await
    }

    async fn set_name_from(&self, name: Vec<u8>, channel: Vec<u8>) -> Result<api::Named> {
        needs_no_person(SET_NAME, name.len())?;
        let Ok(given) = psio::from_pssz::<relay_core::NameProof>(&name) else {
            return Err(Error::new(
                "those bytes are not a chain's name with its proof",
            ));
        };
        let parts = name_parts(&given, &channel_of(&channel)?).await?;
        let answer = |held: bool| api::Named {
            held,
            serial: given.event.serial,
            time: given.event.time,
            name: given.event.name.clone(),
            profile: given.event.profile.clone(),
        };
        if parts.held {
            return Ok(answer(true));
        }
        let joined = host::join_callers_transaction().await?;
        for (service, claim, proof) in parts.evidence {
            joined.evidence(service, claim, proof).await?;
        }
        // Relay's own action, on relay's own rule (`needs_no_person`).
        joined
            .add_allowed(SET_NAME, parts.args, host::Allowed::Once)
            .await?;
        Ok(answer(false))
    }

    async fn network(&self, channel: Vec<u8>) -> Result<Option<api::Network>> {
        query::network(&channel_of(&channel)?).await
    }

    async fn network_at(&self, address: String) -> Result<api::Reached> {
        let root = other::root_of(&address)?;
        let chain = chain_at(&root).await?;
        if chain == query::chain_id().await? {
            return Err(Error::new("that address is this network's own"));
        }
        Ok(api::Reached {
            address: root,
            chain: id_of(&chain)?,
            networks: query::networks_of(&chain).await?,
        })
    }

    async fn need(&self, address: String, back: String) -> Result<api::Network> {
        // Asked by another app's plugin, for the person on its page.
        let asker = caller()?;
        let origin = host::origin();
        if origin.is_empty() || origin == host::service() {
            return Err(Error::new(
                "a connection is asked for by another app's page: relay's own page connects",
            ));
        }
        if !is_path(&back) {
            return Err(Error::new(
                "where to return to is a path on the asking app's own site",
            ));
        }
        let root = other::root_of(&address)?;
        let chain = chain_at(&root).await?;
        if chain == query::chain_id().await? {
            return Err(Error::new("that address is this network's own"));
        }
        // ONE IS HERE: the endorsed one first.
        if let Some(network) = query::networks_of(&chain).await?.into_iter().next() {
            return Ok(network);
        }
        // NONE: written down for relay's own page, which is asked for.
        let user = host::user();
        if user.is_empty() {
            return Err(Error::new(
                "sign in first: a network is connected by an account",
            ));
        }
        let table = Table::<Asked>::new();
        let now = now_seconds();
        let rows = table
            .range(psibase_client_plugin::Page::first(
                psibase_client_plugin::page::MAX_PAGE,
            ))
            .await?;
        let mut open = Vec::new();
        for row in rows.nodes() {
            match now >= row.made + ASKED_FOR {
                true => table.erase(&row.id).await?,
                false if row.asker == origin && row.user == user => open.push(row.clone()),
                false => {}
            }
        }
        let id = match open
            .iter()
            .find(|row| row.address == root && row.back == back)
        {
            Some(row) => row.id.clone(),
            None => {
                // (A request table is not a place another app can fill.)
                open.sort_by_key(|row| row.made);
                while open.len() >= ASKED_MOST {
                    table.erase(&open.remove(0).id).await?;
                }
                let id = relay_core::hex(&random_bytes()?);
                table
                    .put(&Asked {
                        id: id.clone(),
                        asker: origin.clone(),
                        user,
                        address: root.clone(),
                        back,
                        made: now,
                    })
                    .await?;
                id
            }
        };
        let _ = host::present("add", id.clone()).await;
        let _ = asker;
        Err(Error::needs_user(
            &host::service(),
            &id,
            format!("There is no connection to {root} yet. Relay can make one: it will ask you."),
        ))
    }

    async fn wanted(&self, request: String) -> Result<api::Wanted> {
        let row = asked(&request).await?;
        Ok(api::Wanted {
            id: row.id,
            asker: row.asker,
            address: row.address,
            made: row.made,
        })
    }

    async fn offered(&self, claim: Vec<u8>, name: Option<Vec<u8>>) -> Result<api::Offered> {
        use relay_core::{name_leaf, ClaimProof, NameProof, RelayClaim, MAX_MESSAGE_PROOF};
        own_view()?;
        if claim.len() > MAX_MESSAGE_PROOF
            || name
                .as_ref()
                .is_some_and(|name| name.len() > MAX_MESSAGE_PROOF)
        {
            return Err(Error::new(
                "what is handed over with its proof is at most 32 KiB",
            ));
        }
        let Ok(ClaimProof {
            claim: RelayClaim::Descent(descent),
            ..
        }) = psio::from_pssz::<ClaimProof>(&claim)
        else {
            return Err(Error::new(
                "those bytes are not a chain's claim of descent with its proof",
            ));
        };
        let channel = relay_core::channel_id(&descent.chain, &descent.consensus);
        let mut said = api::Offered {
            chain: descent.chain.to_vec(),
            this_network: relay_core::hex(&descent.chain[..]) == query::chain_id().await?,
            channel: query::channel(&relay_core::hex(&channel[..]))
                .await?
                .map(|_| channel.to_vec()),
            changes: descent.changes,
            any_one_producer: descent.anyOneProducer,
            ..api::Offered::default()
        };
        if let Some(name) = name {
            let Ok(given) = psio::from_pssz::<NameProof>(&name) else {
                return Err(Error::new(
                    "those bytes are not a chain's name with its proof",
                ));
            };
            // The name shown is the one the bytes prove, of the same chain.
            let (RelayClaim::Events(events) | RelayClaim::BlockEvents(events)) =
                &given.events.claim
            else {
                return Err(Error::new("the proof's second claim is not of events"));
            };
            if events.chain != descent.chain || !events.leaves.contains(&name_leaf(&given.event)) {
                return Err(Error::new("that name is not of the chain the claim is of"));
            }
            said.name = given.event.name;
            said.profile = given.event.profile;
        }
        Ok(said)
    }

    async fn connect(
        &self,
        claim: Vec<u8>,
        name: Option<Vec<u8>>,
        provider: String,
    ) -> Result<api::Linked> {
        use relay_core::{ClaimProof, NameProof, RelayClaim, MAX_MESSAGE_PROOF, VERIFY_RELAY};
        own_view()?;
        if claim.len() > MAX_MESSAGE_PROOF
            || name
                .as_ref()
                .is_some_and(|name| name.len() > MAX_MESSAGE_PROOF)
        {
            return Err(Error::new(
                "what is handed over with its proof is at most 32 KiB",
            ));
        }
        let root = match provider.trim().is_empty() {
            true => None,
            false => Some(other::root_of(&provider)?),
        };
        // WHAT THAT NETWORK EXPORTED: its own word until this chain has
        // checked the proofs.
        let Ok(ClaimProof {
            claim: RelayClaim::Descent(descent),
            proof,
        }) = psio::from_pssz::<ClaimProof>(&claim)
        else {
            return Err(Error::new(
                "those bytes are not a chain's claim of descent with its proof",
            ));
        };
        let chain = relay_core::hex(&descent.chain[..]);
        if chain == query::chain_id().await? {
            return Err(Error::new("a chain does not register itself"));
        }
        let channel = relay_core::channel_id(&descent.chain, &descent.consensus);
        let channel_hex = relay_core::hex(&channel[..]);
        let mut linked = api::Linked {
            channel: channel.to_vec(),
            chain: descent.chain.to_vec(),
            ..api::Linked::default()
        };
        let mut tx = host::transaction();
        linked.held = query::channel(&channel_hex).await?.is_some();
        if !linked.held {
            let of = RelayClaim::Descent(descent.clone());
            tx.evidence(
                VERIFY_RELAY,
                of.digest().to_vec(),
                ClaimProof::pack(&of, &proof),
            );
            tx.add(REGISTER, psio::to_pssz(&(descent.chain, descent.clone())));
        }
        if let Some(name) = name {
            let Ok(given) = psio::from_pssz::<NameProof>(&name) else {
                return Err(Error::new(
                    "those bytes are not a chain's name with its proof",
                ));
            };
            let parts = name_parts(&given, &channel_hex).await?;
            linked.name = given.event.name.clone();
            linked.profile = given.event.profile.clone();
            if !parts.held {
                for (service, claim, proof) in parts.evidence {
                    tx.evidence(service, claim, proof);
                }
                tx.add(SET_NAME, parts.args);
                linked.named = true;
            }
        }
        // Relay's own transaction, from relay's own page. Nothing to
        // submit: nothing is signed.
        if !linked.held || linked.named {
            tx.submit().await?;
        }
        // Where that chain is reached, kept on this device.
        if let Some(root) = root {
            Table::<Provider>::new()
                .put(&Provider {
                    app: host::service(),
                    chain,
                    root,
                })
                .await?;
        }
        Ok(linked)
    }

    async fn finish(&self, request: String) -> Result<api::Back> {
        let row = asked(&request).await?;
        Table::<Asked>::new().erase(&row.id).await?;
        let _ = host::dismiss(row.id.clone()).await;
        // WHERE THE PERSON GOES BACK TO is said to the host from this
        // record: the app whose page asked, and the path it gave. A host
        // that does not take it: the page is given the path.
        if host::dismiss_to(row.id.clone(), row.asker.clone(), row.back.clone())
            .await
            .is_ok()
        {
            return Ok(api::Back::default());
        }
        Ok(api::Back { back: row.back })
    }

    async fn void(&self, from_chain: Vec<u8>, seq: u64) -> Result<()> {
        let fetched = fetch(&from_chain, seq, None, None).await?;
        match fetched.state {
            state::EXPIRED => {}
            state::READY => {
                return Err(Error::new(
                    "that message has not expired: the service it is for can still receive it",
                ))
            }
            _ => {
                return Err(Error::new(
                    "the time in which that message could be voided has passed",
                ))
            }
        }
        let mut tx = host::transaction();
        for piece in &fetched.evidence {
            tx.evidence(
                piece.verify_service,
                piece.claim.clone(),
                piece.proof.clone(),
            );
        }
        tx.add(method!("void"), fetched.args());
        tx.submit().await.map(|_| ())
    }

    async fn notify(&self, from_chain: Vec<u8>, seq: u64) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let here = query::chain_id().await?;
        let root = provider_of(&from)
            .await?
            .ok_or_else(|| no_provider(&from))?;
        let Some(message) = other::proven(&root, &from, &here, seq, 0).await?.message else {
            return Err(Error::of(
                failure::NOT_READY,
                "that message has not been sent",
            ));
        };
        let service = message.toService.to_string();
        let Some((channel, _)) = query::listening(&service, &from).await? else {
            return Err(no_channel(&service, &from));
        };
        if query::processed(&channel, seq, Some(message.expires))
            .await?
            .1
        {
            let channel_id = relay_core::unhex32(&channel).ok_or_else(|| {
                Error::new("the relay service's answer leaves out a channel's id")
            })?;
            let mut tx = host::transaction();
            tx.add(method!("notify"), psio::to_pssz(&(channel_id, seq)));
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
    tables: [Provider, Asked],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Relay, &m.method, &m.body).await {
            Err(e) if e.is_unknown_method() => api::app::api_dispatch(&App, &m.method, &m.body).await,
            answered => answered,
        }
    },
}
