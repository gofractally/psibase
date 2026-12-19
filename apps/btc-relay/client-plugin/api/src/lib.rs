//! THE CLIENT PLUGIN'S INTERFACE: what anybody reads of the Bitcoin relay.
//!
//! The relay has no page. Its plugin is where another app's plugin (the
//! Bitcoin app's, which shows the relay's newest blocks beside the bridge)
//! reads the relay's state and the blocks of its chain AS THEY CHANGE,
//! without reading them again and without following another service's
//! events: it opens a live query here
//! (`psibase_client_plugin::live::watch("btcrelay", ...)`).
//!
//! READING IS A LIVE QUERY (`live`, gofractally/psibase#2583), prepared
//! against the schema this plugin publishes ([`live::SCHEMA`]). There is
//! no method that reads once, and nothing here changes anything: bringing
//! headers to the relay is a transaction anybody sends, not this plugin's.

use psibase_client_plugin::interface;
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The relay: which Bitcoin network it follows, the newest block of the
/// chain it selected, and what a proof needs.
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
    /// The Bitcoin network it follows: `bitcoin`, `signet` or `regtest`.
    pub network: String,
    /// The height of the newest block of the chain the relay selected
    /// (the one with the most work from its trusted block).
    pub height: u32,
    /// That block's own time, as its header says it (seconds since 1970).
    pub time: u32,
    /// The confirmations a block needs before a proof in it counts.
    pub required: u32,
    /// The height of the relay's trusted block: the first block a proof
    /// may name.
    pub first: u32,
    /// The relay is stopped: no header is taken and no proof counts.
    pub paused: bool,
    /// Why it stopped, in the service's words; empty while it runs.
    pub reason: String,
}

/// A block of the chain the relay selected.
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
    pub height: u32,
    /// The block's hash as Bitcoin shows it.
    pub id: String,
    /// The block's own time, as its header says it (seconds since 1970).
    pub time: u32,
    /// How deep it is: 1 for the newest block.
    pub confirmations: u32,
    /// A proof may name it: it is the trusted block or after it, and it
    /// has the confirmations a proof needs. (Whether the relay is
    /// stopped is the relay's to say: `relay.paused`.)
    pub provable: bool,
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
    pub trait Api = "btcrelay" {
        /// Sent once by the host when the plugin starts.
        fn login(user: String, service: String, chain: String);

        /// A LIVE QUERY: `query` is a request prepared against the schema
        /// this plugin publishes ([`live::SCHEMA`]); it is answered at
        /// once and again whenever its answer changes (the relay's UI
        /// event, which the plugin follows for a signed-in account).
        /// Nothing is read because time passed. ANYBODY'S TO OPEN: a view
        /// or another app's plugin; what it answers is public.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
    }
}
