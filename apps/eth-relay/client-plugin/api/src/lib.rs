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
//! no method that reads once, and nothing here changes anything: bringing
//! a proof to the relay is a transaction anybody sends, not this plugin's.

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
    }
}
