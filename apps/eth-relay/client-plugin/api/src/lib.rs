//! THE CLIENT PLUGIN'S INTERFACE: what anybody reads of the Ethereum relay.
//!
//! The relay has no page. Its plugin is where another app's plugin (the
//! Ethereum bridge's, which shows the relay's finality beside the bridge)
//! reads the relay's state and the execution headers it took last AS THEY
//! CHANGE, without reading them again and without following another
//! service's events: it opens a live query here
//! (`psibase_client_plugin::live::watch("ethrelay", ...)`).
//!
//! READING IS A LIVE QUERY (`live`, gofractally/psibase#2583), prepared
//! against the schema this plugin publishes ([`live::SCHEMA`]). There is
//! no method that reads once.
//!
//! A PROOF IS ATTACHED HERE (`attach`, gofractally/psibase#2954). A proof
//! of what happened on Ethereum is checked on the chain by the relay's
//! validator, [`VALIDATOR`]; a client's host lets only the relay's own
//! plugin name that account in a transaction's evidence. So an app whose
//! action needs such a proof (the Ethereum bridge's `relay`, `deposit`,
//! `complete`) opens its transaction, adds its own action, and hands the
//! transaction to this plugin, which attaches the proof and adds no
//! action. Nothing here sends a transaction of the relay's own.

use psibase_client_plugin::interface;
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The relay: which Ethereum network it follows, the beacon block it
/// holds as final, and how many execution headers it holds.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Relay {
    /// False until the relay is set up on this network: the rest is empty.
    pub ready: bool,
    /// Which Ethereum network: its genesis validators root (64 hex
    /// digits).
    pub network: String,
    /// The slot of the finalized beacon block.
    pub slot: u64,
    /// That block's root (64 hex digits).
    pub root: String,
    /// That slot's time (seconds since 1970).
    pub time: u64,
    /// The sync-committee period the relay is in.
    pub period: u64,
    /// How many execution headers the relay holds.
    pub kept: u32,
    /// The most it holds: with that many held, each header taken puts
    /// the oldest taken out.
    pub capacity: u32,
    /// From this time of the chain's clock on (seconds since 1970) the
    /// relay is stale, until finality moves on: no proof counts.
    pub stale_at: u64,
    /// From this time on no finality update is taken: the finalized
    /// block is too old to trust what follows it.
    pub expires_at: u64,
    /// The relay is stopped: nothing is taken and no proof counts.
    pub paused: bool,
    /// Why it stopped, in the service's words; empty while it runs.
    pub reason: String,
}

/// An execution header the relay holds.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Header {
    /// The block's number.
    pub number: u64,
    /// The block's hash (64 hex digits).
    pub hash: String,
}

/// A LIVE QUERY'S SCHEMA (`live(query)`): the file `schema.bin` beside this
/// crate's manifest; the same as text, with every field's description, is
/// `schema.graphql`.
pub mod live {
    /// The schema the plugin publishes: what queries are prepared against.
    /// (Kept the plugin's own by a test of the plugin's crate.)
    pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");
}

/// The relay's account, and its plugin's name for a caller.
pub const SERVICE: &str = "ethrelay";

/// The relay's validator: the verify service that checks Ethereum
/// evidence before any action of a transaction runs. It is the validator
/// of the relay's app folder (`server/ethrelay-validate.wasm`, the account's
/// sub-account 255).
pub const VALIDATOR: &str = "ethrelay+255";

interface! {
    pub trait Api = "ethrelay" {
        /// Sent once by the host when the plugin starts.
        fn login(user: String, service: String, chain: String);

        /// A LIVE QUERY: `query` is a request prepared against the schema
        /// this plugin publishes ([`live::SCHEMA`]); it is answered at
        /// once and again whenever its answer changes (the relay's UI
        /// events, which the plugin follows for a signed-in account).
        /// Nothing is read because time passed. ANYBODY'S TO OPEN: a view
        /// or another app's plugin; what it answers is public.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// ATTACHES THE PROOF OF A FACT to a transaction ANOTHER app's
        /// plugin opened and handed over (`tx`: its handle), for the
        /// relay's validator ([`VALIDATOR`]) to check before any action
        /// of that transaction runs. `fact`: the fact as the relay's
        /// JSON, which the caller's own action carries too; `witness`:
        /// its proof as the relay's JSON, at most the relay's bound on a
        /// witness. NO ACTION IS ADDED and nobody is asked: evidence says
        /// only that a fact holds, and the chain checks it. A fact and a
        /// witness that are not the relay's, or not of one kind, are
        /// refused before anything is attached. Answers the claim that
        /// was attached (32 bytes: the fact's commitment), which is what
        /// the caller's action will look for. ANYBODY'S TO CALL: the host
        /// takes the evidence only from a plugin that is serving a
        /// request the transaction's opener made.
        fn attach(tx: u64, fact: String, witness: Vec<u8>) -> Vec<u8>;
    }
}
