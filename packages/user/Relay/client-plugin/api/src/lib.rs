//! The interface of the relay app's client plugin (`relay`'s
//! `/client/client-plugin.wasm`; gofractally/psibase#2448): THE CARRYING
//! INTERFACE, `relay.carrier`, which another app's plugin (the bridge's)
//! asks through the broker.
//!
//! A RECEIVING APP RECEIVES ITS OWN MESSAGE: its service's `receive`
//! action carries the claims, in a transaction of that app's own. What
//! this plugin does for it is PROVE: a message's claims and proofs are
//! on the SENDING chain, which the plugin asks through a provider the
//! user entered for that chain ([`Api::set_provider`]), by the host's
//! `outside` call (gofractally/psibase#2456), which reaches only hosts
//! on the user's own list. [`Api::prove_into`] joins the caller's
//! transaction, attaches the evidence (each claim's digest for
//! `verify-rly`, relay's own verifier, with its proof), and answers the
//! claims and the message for the caller to put in its own action: as
//! the wallet adds a payment to another app's transaction.
//!
//! A VOID AND A NOTICE ARE RELAY'S OWN ACTIONS: the plugin submits them
//! itself ([`Api::void`], [`Api::notify`]).
//!
//! WHOSE MESSAGE: THE CALLING APP'S. A message counts on one channel,
//! the one the service it is for has declared (`relay.listen`); the
//! plugin takes the service to be the app whose plugin calls, by the
//! broker's word, and asks about that channel. There is no argument
//! that names another service.
//!
//! WHAT THE OTHER CHAIN SAYS IS NOT TRUSTED. It is read, shown as that
//! chain's word, and handed to this chain, which checks every proof.
//! Nothing else is done with it.
//!
//! IDS AND HASHES ARE BYTES, in and out: a chain's id, a channel's id and
//! a consensus are 32 bytes each, never hex text. A page turns one into
//! hex only where it shows it to a person.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The app whose plugin answers.
pub const SERVICE: &str = "relay";

/// How far a message is ([`Carried::state`], [`Proofs::state`]).
pub mod state {
    /// The sending chain knows no such message.
    pub const NOT_SENT: &str = "not-sent";
    /// Asked on the sending chain: it was sent. What became of it is the
    /// receiving chain's to say.
    pub const SENT: &str = "sent";
    /// Sent; its block is not final yet, or its checkpoint block is not
    /// made yet. `ready_at_block` says from which block of the sending
    /// chain it can be proven.
    pub const WAITING: &str = "waiting";
    /// It can be received now.
    pub const READY: &str = "ready";
    /// Asked on the receiving chain, with no provider of the sending
    /// chain: it has not been received here. It may not have been sent,
    /// may be waiting, may be ready, or may have expired.
    pub const NOT_RECEIVED: &str = "not-received";
    /// It was accepted on the receiving chain by the service it is for.
    pub const RECEIVED: &str = "received";
    /// It expired unaccepted and was voided on the receiving chain: its
    /// sender is told by a notice.
    pub const VOIDED: &str = "voided";
    /// It expired unaccepted, by the receiving chain's clock, and can be
    /// voided now (for seven days from its expiry).
    pub const EXPIRED: &str = "expired";
    /// It expired unaccepted and the time to void it has passed: it is
    /// neither received nor voided, for good.
    pub const LOST: &str = "lost";
}

/// Kinds of failure of this interface, beside the host's own
/// (`psibase_client_plugin::kind`). THE TEXT OF A FAILURE BEGINS WITH THE
/// KIND AND A COLON (`no-provider: …`), and that is what a caller
/// matches: the plugin library knows only its own kinds, so
/// `Error::kind()` answers `plugin` for these.
pub mod failure {
    /// A host of the other chain's provider is not on the user's list of
    /// outside hosts for (the app whose page asks, relay, the host). The
    /// text names the host to allow. The host's own kind.
    pub use psibase_client_plugin::kind::NOT_ALLOWED;
    /// No provider of the other chain is entered ([`super::Api::set_provider`]).
    pub const NO_PROVIDER: &str = "no-provider";
    /// Nothing says which channel: none was named, the service has
    /// declared none for that chain (`relay.listen`), and this chain has
    /// endorsed none; or the one named is not a channel of that chain.
    pub const NO_CHANNEL: &str = "no-channel";
    /// The message cannot be proven yet: `waiting`, or not sent.
    pub const NOT_READY: &str = "not-ready";
}

/// The carrier's answer about one message.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Carried {
    /// One of [`state`]'s.
    pub state: String,
    /// `waiting`: the block of the sending chain from which the message
    /// can be proven; 0: not known.
    pub ready_at_block: u32,
    /// The service that sent it, on the sending chain; empty where it is
    /// not known. The provider's word.
    pub from_service: String,
    /// The SHA-256 of the message's body, 32 bytes; empty where it is
    /// not known. The provider's word. (The body itself is the sending
    /// service's to give: relay never has it.)
    pub body_hash: Vec<u8>,
    /// When it expires, seconds since 1970, by the receiving chain's
    /// clock; 0 where it is not known. The provider's word.
    pub expires: i64,
}

/// WHAT THE CALLER PUTS IN ITS OWN RECEIVING ACTION ([`Api::prove_into`]):
/// the first four arguments of the one shape every receiving service
/// has,
/// `receive(channel, checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record, body: Vec<u8>)`.
/// THE BODY IS NOT HERE: relay has only its hash. The calling app gets
/// the body from its own side (the service that sent it keeps it), and
/// its receiving service checks it against the record. The evidence for
/// the claims is already attached to the caller's transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Proven {
    /// `ready` (it can be received), `expired` (it can only be voided:
    /// see [`Api::void`]) or `lost`, by this chain's clock.
    pub state: String,
    /// The channel the calling app's service listens on for the chain:
    /// its 32 bytes.
    pub channel: Vec<u8>,
    /// The pssz of the `CheckpointClaim`. None: this chain holds that
    /// checkpoint's range root on the channel, and no claim is needed.
    pub checkpoint: Option<Vec<u8>>,
    /// The pssz of the `EventsClaim`.
    pub events: Vec<u8>,
    /// The pssz of the message's `Record`: who sent it, for whom, its
    /// expiry and its body's hash. The provider's word until this chain
    /// has checked the proof.
    pub record: Vec<u8>,
}

/// A CHANNEL AS A PAGE SHOWS IT ([`Api::described`]): the two things
/// known of it, what its chain calls itself and where the user reaches
/// that chain.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Described {
    /// The channel: its 32 bytes.
    pub channel: Vec<u8>,
    /// The chain it follows: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// WHAT THE CHAIN CALLS ITSELF, as last proven on this channel;
    /// empty: nothing proven. Its own producers' word, attested and not
    /// unique: a page says "calls itself …", never the name as a fact.
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes, proven
    /// with the name; empty: it has none. The document itself (a display
    /// name, a description, an icon, links) is read with
    /// [`Api::profile`].
    pub profile: Vec<u8>,
    /// When the other chain emitted that name: seconds since 1970 by its
    /// own clock; 0 with no name. For "as of".
    pub name_time: i64,
    /// The other channels on this chain that hold the same name (32
    /// bytes each). NOT EMPTY: the name alone tells nothing apart, and a
    /// page shows `provider` and a short `chain` with it, not the name
    /// alone.
    pub same_name: Vec<Vec<u8>>,
    /// The provider the user entered for that chain, for the app whose
    /// page asks: its DNS name (`example.org`, `example.org:8443`).
    /// Empty: none entered.
    pub provider: String,
}

/// ONE NETWORK THIS CHAIN KNOWS ([`Api::networks`]): a registered
/// channel, as this chain's relay holds it. Anyone may have registered
/// it; `endorsed` is this chain's producers' word.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Network {
    /// The channel: its 32 bytes.
    pub channel: Vec<u8>,
    /// The chain it follows: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// What the chain calls itself, as last proven on the channel; empty:
    /// nothing proven. Its own producers' word, attested and not unique.
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes, proven
    /// with the name; empty: it has none. The document itself (a display
    /// name, a description, an icon, links) is read with
    /// [`Api::profile`].
    pub profile: Vec<u8>,
    /// THIS CHAIN'S OWN CONTENT STORE HOLDS THE DOCUMENT (somebody kept
    /// it here: [`Api::keep_profile`]). Then the three members below are
    /// read from it, with no call outside; otherwise they are empty and
    /// [`Api::profile`] fetches the document.
    pub profile_held: bool,
    /// The document's `name`: the network's name as it is displayed.
    pub display_name: String,
    /// The document's `description`.
    pub description: String,
    /// The document's `icon`: the content id of the network's icon, 36
    /// bytes; empty: it names none. The image is read with [`Api::logo`].
    pub icon: Vec<u8>,
    /// When the other chain emitted that name: seconds since 1970 by its
    /// own clock; 0 with no name.
    pub name_time: i64,
    /// The other channels here that hold the same name (32 bytes each).
    pub same_name: Vec<Vec<u8>>,
    /// This chain's producers chose this channel for its chain.
    pub endorsed: bool,
    /// The chain is crash-tolerant: a proof from it is the word of any
    /// one of its producers.
    pub any_one_producer: bool,
    /// The changes of that chain's producers followed on the channel.
    pub changes: u32,
    /// The newest checkpoint of the chain held on the channel: its block
    /// number there, and when THIS chain took it (seconds since 1970 by
    /// this chain's clock). Both 0: none is held (they are kept 30 days).
    pub checkpoint: u32,
    pub checkpoint_time: i64,
}

/// One page of [`Api::networks`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Networks {
    pub rows: Vec<Network>,
    /// There are more: ask again with the last row's `channel` as `after`.
    pub more: bool,
}

/// WHEN A NETWORK WAS CONNECTED HERE, AND BY WHOM ([`Api::connected`]):
/// from the chain's history of relay's own events. A node keeps that
/// history as long as it chooses to: what it no longer has is empty
/// here, which is not "never".
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Connected {
    /// The account whose action registered the channel; empty: not known.
    pub registered_by: String,
    /// When: the block's time, seconds since 1970 by this chain's clock;
    /// 0: not known.
    pub registered_time: i64,
    /// When this chain's producers endorsed the channel; none: they have
    /// not, or it is not known.
    pub endorsed_time: Option<i64>,
}

/// THE NETWORK AT AN ADDRESS ([`Api::network_at`]): which chain answers
/// there, by its own word, and the connections this chain has to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reached {
    /// The address as it is kept: a root host (`example.org`,
    /// `example.org:8443`).
    pub address: String,
    /// The chain that answers there: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// This chain's connections to that chain, the endorsed one first;
    /// empty: there is none, and one can be made ([`Api::need`]).
    pub networks: Vec<Network>,
}

/// A REQUEST TO CONNECT A NETWORK that another app made for the user
/// ([`Api::need`]), as relay's own page shows it ([`Api::wanted`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wanted {
    pub id: String,
    /// The app that asked, as the broker stamped it.
    pub asker: String,
    /// The address it asked for.
    pub address: String,
    /// When: seconds since 1970, by this device's clock.
    pub made: i64,
}

/// WHAT ANOTHER NETWORK'S EXPORTED BYTES SAY ([`Api::offered`]), read
/// before anything is signed. That network's own word: this chain checks
/// the proofs only when they are submitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Offered {
    /// The chain the claim is of: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// It is THIS network's own claim: there is nothing to connect.
    pub this_network: bool,
    /// The channel here that holds those producers already; none: a
    /// connection would register one.
    pub channel: Option<Vec<u8>>,
    /// What the name bytes say the network calls itself; empty where no
    /// name was given.
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes, proven
    /// with the name; empty: it has none. The document itself (a display
    /// name, a description, an icon, links) is read with
    /// [`Api::profile`].
    pub profile: Vec<u8>,
    /// The changes of producers since that chain's first block.
    pub changes: u32,
    /// Its producers are crash-tolerant: a proof from it is the word of
    /// any one of them.
    pub any_one_producer: bool,
}

/// A link of a profile document.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// A NETWORK'S PROFILE DOCUMENT, FETCHED AND CHECKED ([`Api::profile`]):
/// what the network says of itself. Its own producers' word: the id is
/// proven, and the bytes here hash to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Profile {
    /// The document's content id, 36 bytes: the channel's `profile`.
    /// Empty: no profile is proven for the channel.
    pub id: Vec<u8>,
    /// The document, pjson, as it is stored. Empty: it could not be had
    /// (it is not in this chain's store and no address is known for that
    /// network), or what was served is not the document proven.
    pub document: Vec<u8>,
    /// The same document as JSON text, for a page that reads JSON.
    pub json: String,
    /// The members pages read (Branding's `PROFILE.md`), each empty where
    /// the document has none: the name as displayed, one line about the
    /// network, the icon's content id (36 bytes), more about it, links.
    pub name: String,
    pub description: String,
    pub icon: Vec<u8>,
    pub about: String,
    pub links: Vec<Link>,
}

/// A NETWORK'S ICON, FETCHED AND CHECKED ([`Api::logo`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Logo {
    /// The image, whose content id is the one the network's profile
    /// document names as its `icon`. Empty: there is nothing to show (no
    /// profile, no icon named, the image cannot be had, or what was
    /// served is not the image named).
    pub image: Vec<u8>,
    /// `image/png`, `image/jpeg` or `image/webp`, read from the image's
    /// own first bytes (never from what a site said); empty with no
    /// image, or where the bytes are none of the three.
    pub content_type: String,
}

/// WHAT [`Api::keep_profile`] DID.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    /// The document is in this chain's store now (it was stored, or was
    /// there already).
    pub profile: bool,
    /// So is the icon it names.
    pub icon: bool,
}

/// WHAT [`Api::connect`] DID.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Linked {
    /// The channel to the network: 32 bytes.
    pub channel: Vec<u8>,
    /// The chain it follows: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// THE CHANNEL WAS HERE ALREADY: no registration was submitted.
    pub held: bool,
    /// What the network calls itself and says of itself was submitted
    /// with its proof. False: no name was given, or the channel holds
    /// that one or a later one.
    pub named: bool,
    /// The name of the name given, as that network says it; empty where
    /// none was given.
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes, proven
    /// with the name; empty: it has none. The document itself (a display
    /// name, a description, an icon, links) is read with
    /// [`Api::profile`].
    pub profile: Vec<u8>,
}

/// Where the person goes back to after a request ([`Api::finish`]):
/// a path on the asking app's site, for a client that does not return by
/// itself; empty: the client returns.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Back {
    pub back: String,
}

/// WHAT [`Api::register_from`] DID, for the caller to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Registered {
    /// The channel the registration makes (or the one held): 32 bytes.
    pub channel: Vec<u8>,
    /// The chain the claim is of: its id, 32 bytes.
    pub chain: Vec<u8>,
    /// THIS CHAIN HOLDS THAT CHANNEL ALREADY: nothing was added to the
    /// transaction.
    pub held: bool,
}

/// WHAT [`Api::set_name_from`] DID, for the caller to show. The name is
/// the other chain's word until the transaction is applied: this chain
/// then checks the proof.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Named {
    /// THE CHANNEL HOLDS THIS NAME EVENT OR A LATER ONE: nothing was
    /// added to the transaction.
    pub held: bool,
    /// The name event: its serial, its time by the other chain's clock
    /// (seconds since 1970), and the name.
    pub serial: u32,
    pub time: i64,
    pub name: String,
    /// The content id of the chain's profile document, 36 bytes, proven
    /// with the name; empty: it has none. The document itself (a display
    /// name, a description, an icon, links) is read with
    /// [`Api::profile`].
    pub profile: Vec<u8>,
}

interface! {
    pub trait Api = "relay.carrier" {
        /// THE CHANNEL the calling app's messages from `from_chain` count
        /// on (`channel` if given, else the one its service declared,
        /// else the endorsed one), as a page shows it: what its chain
        /// calls itself with the time of that, the channels that share
        /// the name, and the provider's DNS name. This chain's word and
        /// the user's own entry: nobody outside is asked.
        fn described(from_chain: Vec<u8>, channel: Option<Vec<u8>>) -> Described;
        /// PROVES WHAT `from_chain` CALLS ITSELF on that channel: fetches
        /// the name event of its Branding service and its proof from the
        /// provider, and submits relay's own `setName`. Nothing is sent
        /// when the channel already holds that name event or a later
        /// one. `not-ready`: no name of that chain can be proven on the
        /// channel yet.
        fn set_name(from_chain: Vec<u8>, channel: Option<Vec<u8>>);
        /// Message number `seq` from `from_chain` to `to_chain` (chain ids
        /// 32 bytes each; one of the two is the chain the caller is on), FOR THE
        /// CALLING APP'S SERVICE. On the receiving chain: `received` or
        /// `voided` (this chain's word), else with a provider of the
        /// sending chain `not-sent`, `waiting`, `ready`, `expired` or
        /// `lost`, else `not-received`. On the sending chain: `not-sent`
        /// or `sent`. Fails with `not-allowed` where a provider is
        /// entered and its host is not on the user's list.
        fn carried(from_chain: Vec<u8>, to_chain: Vec<u8>, seq: u64) -> Carried;
        /// PROVES message `seq` from `from_chain` INTO THE CALLER'S
        /// TRANSACTION (the one the calling plugin has open:
        /// `host::open_transaction`, then this call; no handle is passed,
        /// and with none open the call fails). The claims and proofs are
        /// fetched from the provider of `from_chain`; the evidence is
        /// attached to it by this plugin, in relay's name; and the
        /// claims and the message are answered, for the caller to add
        /// its own service's `receive` with them and the body, and
        /// submit. The message
        /// must be for the calling app's service. Nothing is submitted
        /// here. Failures: [`failure`]'s and the host's.
        ///
        /// `channel` (32 bytes): the channel to prove it for. None: the one
        /// the calling app's service listens on (`relay.listen`); else
        /// the one this chain endorsed for `from_chain`; else it fails
        /// with `no-channel`, saying which is missing. A PROOF NEEDS NO
        /// DECLARATION: a service may declare its channel in the very
        /// action that accepts, so a first receive from a chain is the
        /// caller's one transaction. The chain refuses an accept on any
        /// channel but the service's declared one.
        fn prove_into(from_chain: Vec<u8>, seq: u64, channel: Option<Vec<u8>>) -> Proven;
        /// THIS CHAIN'S OWN CLAIM OF DESCENT WITH ITS PROOF, as bytes a
        /// page may pass to a page of another chain (the pssz of
        /// `relay_core::ClaimProof`, its claim a `RelayClaim::Descent`):
        /// that the producers now in office descend from this chain's
        /// id, which is what registering this chain elsewhere carries.
        /// Read only. This chain's own word, through relay's own
        /// queries: no provider, nobody outside.
        fn own_claim() -> Vec<u8>;
        /// THE CHANNEL HERE FOR `chain` WHOSE PRODUCERS NOW HELD ARE
        /// `consensus` (32 bytes: the consensus a descent claim names, or a
        /// channel's `consensus`): its id, or none. This chain's
        /// word; nobody outside is asked.
        fn channel_with(chain: Vec<u8>, consensus: Vec<u8>) -> Option<Vec<u8>>;
        /// ON THE SENDING CHAIN: message `seq` to `to_chain` WITH ITS
        /// WHOLE PROOF, as bytes a page may pass to a page of the
        /// receiving chain (the pssz of `relay_core::MessageProof`): by
        /// the message's own block while its checkpoint is not final, by
        /// its checkpoint after. `changes_known`: the changes of this
        /// chain's producers the receiving chain's channel has followed
        /// (its `chains { changes }`); the proof starts from there. THIS
        /// CHAIN'S OWN WORD, through relay's own queries: no provider is
        /// read and nobody outside is asked. `not-ready`: not sent, or
        /// its block is not proven final yet.
        fn export_proof(to_chain: Vec<u8>, seq: u64, changes_known: u32) -> Vec<u8>;
        /// As `prove_into`, FROM BYTES handed over instead of fetched:
        /// `proof` is what `export_proof` gave on the sending chain, at
        /// most 32 KiB. NOBODY OUTSIDE IS ASKED. Nothing in the bytes is
        /// trusted: the claims must be about the message's chain and its
        /// leaf, the message for the calling app's service and for this
        /// chain, and the chain checks every proof. The root's claim is
        /// left out of what is attached when this chain holds that root.
        /// `not-ready`: the proof starts from another consensus than
        /// this chain holds for the channel (ask for it again with the
        /// channel's count of changes).
        fn prove_from(proof: Vec<u8>, channel: Option<Vec<u8>>) -> Proven;
        /// THE NETWORKS THIS CHAIN KNOWS: every registered channel, a
        /// page at a time, in the order of the channels' ids: at most
        /// `first` (and at most 100) after the channel `after` (32 bytes;
        /// none: from the first). This chain's word, read through
        /// relay's own queries, the same for every user and every
        /// device: nobody outside is asked and nothing is kept here.
        fn networks(first: u32, after: Option<Vec<u8>>) -> Networks;
        /// ONE NETWORK THIS CHAIN KNOWS: the channel `channel` (32
        /// bytes) as [`Api::networks`] gives a row, or none. This chain's
        /// word.
        fn network(channel: Vec<u8>) -> Option<Network>;
        /// THE NETWORK AT AN ADDRESS, and this chain's connections to it.
        /// `address`: the root host of a network (`example.org`), as a
        /// person types it or as it stands after the `@` of an account's
        /// address. Which chain is there is asked of that network's own
        /// relay (`relay.<address>`, through the host's `outside` call:
        /// `not-allowed` names the host where it is not on the user's
        /// list), unless this device already has that address entered
        /// for a chain. The connections are this chain's word.
        fn network_at(address: String) -> Reached;
        /// FOR ANOTHER APP: A CONNECTION TO THE NETWORK AT `address` IS
        /// NEEDED. Where this chain has one, it is answered (the
        /// endorsed one, else the first). WHERE IT HAS NONE, the request
        /// is written down, relay's own page is asked for (`/add`, with
        /// the request's id), and the call fails with `needs-user`: the
        /// asking app tells the person that relay will ask them, and
        /// asks again when they are back. Connecting is relay's own
        /// transaction on relay's own page; the asking app adds nothing.
        /// `back`: a path on the asking app's own site where the person
        /// is returned to.
        fn need(address: String, back: String) -> Network;
        /// RELAY'S OWN PAGE ONLY: the request `request` as written down,
        /// if it is this user's and still open.
        fn wanted(request: String) -> Wanted;
        /// RELAY'S OWN PAGE ONLY: WHAT THE BYTES ANOTHER NETWORK'S PAGE
        /// EXPORTED SAY, for showing before anything is signed (`claim`
        /// and `name` as for [`Api::connect`]). Read only: nothing is
        /// attached, submitted or kept, and nobody outside is asked.
        /// Refused: bytes that are not a claim of descent, or a name
        /// that is of another chain than the claim.
        fn offered(claim: Vec<u8>, name: Option<Vec<u8>>) -> Offered;
        /// RELAY'S OWN PAGE ONLY: CONNECTS A NETWORK FROM WHAT ITS OWN
        /// PAGE EXPORTED, in relay's own transaction. `claim`: what that
        /// network's `own_claim` gave. `name`: what its `export_name`
        /// gave; none where it could prove no name (`not-ready` there):
        /// the network is then connected unnamed, which is not a
        /// failure. Each at most 32 KiB. `provider`: the root host that
        /// network is reached at, kept for its chain on this device as
        /// `set_provider` keeps one (empty: none is kept). `register`
        /// and `setName` go in ONE transaction with their evidence, and
        /// this chain checks every proof; a channel here already is not
        /// registered again, a name held already is not set again, and
        /// with nothing to submit nothing is signed. NOBODY OUTSIDE IS
        /// ASKED: the page hands over the bytes.
        fn connect(claim: Vec<u8>, name: Option<Vec<u8>>, provider: String) -> Linked;
        /// RELAY'S OWN PAGE ONLY: the request `request` is finished
        /// (connected or not): it is closed, and the person is returned
        /// to the app that asked, at the path it gave.
        fn finish(request: String) -> Back;
        /// THE PROFILE DOCUMENT OF THE NETWORK ON `channel` (32 bytes),
        /// FETCHED AND CHECKED AGAINST THE ID PROVEN HERE. Where the bytes
        /// are looked for, in this order: (a) THIS chain's own content
        /// store, if it holds that id (no call outside: content is named
        /// by its hash, whoever stored it); (b) the network itself, at
        /// `ipfs.<address>/ipfs/<id>` with the address this device has
        /// for that chain (the calling app's entry, else relay's own),
        /// through the host's `outside` call: that host must be on the
        /// person's list for the app whose page asks, else the call
        /// fails `not-allowed`, naming it. At most 16 KiB, and only bytes
        /// whose content id is the one proven are answered. NOTHING IS
        /// KEPT by the plugin.
        fn profile(channel: Vec<u8>) -> Profile;
        /// THE ICON OF THE NETWORK ON `channel`: the image its verified
        /// profile document names (`icon`), looked for in the same two
        /// places in the same order, at most 32 KiB, and answered only
        /// if its content id is the one named.
        fn logo(channel: Vec<u8>) -> Logo;
        /// RELAY'S OWN PAGE ONLY: KEEPS THE NETWORK'S PROFILE HERE, in
        /// one press: the verified document, and the icon it names if
        /// that can be had, are stored in THIS chain's content store by
        /// relay's own action (`relay.keep`), in relay's own
        /// transaction; the person's account pays for the storage. From
        /// then on every device reads them here with no call outside.
        /// What is here already is not stored again.
        fn keep_profile(channel: Vec<u8>) -> Kept;
        /// WHEN THE CHANNEL `channel` (32 bytes) WAS CONNECTED HERE AND BY
        /// WHOM: one read of this chain's history, for one network's own
        /// page. This chain's word; nobody outside is asked.
        fn connected(channel: Vec<u8>) -> Connected;
        /// REGISTERS ANOTHER CHAIN HERE FROM BYTES handed over, IN THE
        /// CALLER'S TRANSACTION (as `prove_into`): `claim` is what that chain's
        /// `own_claim` gave, at most 32 KiB. This plugin attaches the
        /// claim's evidence and ADDS RELAY'S OWN `register` to the
        /// transaction; the caller adds nothing of relay's and submits.
        /// NOBODY OUTSIDE IS ASKED AND NO PERSON IS ASKED: by relay's
        /// own rule (the plugin's `needs_no_person`) a registration
        /// moves nothing of the user's, anyone may make it, and the
        /// chain checks the proof. A channel held already: nothing is
        /// added.
        fn register_from(claim: Vec<u8>) -> Registered;
        /// ON THE CHAIN THAT IS NAMED: what this chain calls itself WITH
        /// ITS WHOLE PROOF, as bytes a page may pass to a page of another
        /// chain (the pssz of `relay_core::NameProof`). `changes_known`:
        /// the changes of this chain's producers the other chain's
        /// channel has followed; none: all of them, which is right for a
        /// channel registered with `own_claim` as it is now. This
        /// chain's own word, through relay's own queries: no provider,
        /// nobody outside. `not-ready`: no name can be proven yet (none
        /// was emitted under the producers now in office, or its block
        /// is not final): `branding.publishName` emits it again.
        fn export_name(changes_known: Option<u32>) -> Vec<u8>;
        /// NAMES A CHANNEL FROM BYTES handed over, IN THE CALLER'S
        /// TRANSACTION (as `prove_into`): `name` is what that chain's `export_name`
        /// gave, at most 32 KiB; `channel` (32 bytes) is the channel to name,
        /// which may be one the same transaction registers
        /// ([`Registered::channel`]). This plugin attaches the evidence
        /// and ADDS RELAY'S OWN `setName`; nobody outside and no person
        /// is asked, as for `register_from`. A channel that holds this
        /// name event or a later one: nothing is added. `not-ready`: the
        /// proof starts from another consensus than this chain holds for
        /// the channel.
        fn set_name_from(name: Vec<u8>, channel: Vec<u8>) -> Named;
        /// VOIDS message `seq` from `from_chain`, which expired
        /// unaccepted on the chain the caller is on: relay's own action,
        /// in relay's own transaction, with its proof. Anyone may ask,
        /// for any service's message. The service that sent it is sent
        /// a notice by the chain.
        fn void(from_chain: Vec<u8>, seq: u64);
        /// Has the chain send the notice of a void again (relay's own
        /// action): for a notice that expired before it was carried
        /// home.
        fn notify(from_chain: Vec<u8>, seq: u64);
        /// The provider the user entered for `chain`, for pages of the
        /// app that asks: its root host. Empty: none.
        fn provider(chain: Vec<u8>) -> String;
        /// ENTERS A PROVIDER OF `chain`: the root host of a network that
        /// runs that chain (`example.org`, `example.org:8443`), which the
        /// user types. Empty: removes it. Kept on this device, for the
        /// signed-in user AND THE APP WHOSE PAGE ASKS: an app's page
        /// never changes what another app's page uses.
        ///
        /// THE PLUGIN ASKS TWO HOSTS of a provider: `relay.<root>` and
        /// `merkle.<root>`. Each must be on the user's list of outside
        /// hosts, as its own entry: the list matches a host exactly.
        fn set_provider(chain: Vec<u8>, root: String);
    }
}

/// The app's own interface: what every client plugin answers.
pub mod app {
    use super::*;
    interface! {
        pub trait Api = "relay" {
            fn login(user: String, service: String, chain: String);
        }
    }
}
