//! The interface of the producers' client plugin
//! (gofractally/psibase#2484): who produces the chain's blocks, who offers
//! to, what the producers are deciding and how their last decisions
//! ended, the releases that are named and the settings a decision
//! changes; and what an account asks of the service `producers`.
//!
//! READING. One schema, the query service's own (`producers+1`; the
//! module [`live`]): a query is prepared against it when a view is built,
//! and is asked either way:
//!
//! - `live(query)`: answered at once and again whenever what it selects
//!   changed, for as long as it is open;
//! - `read(query)`: answered once.
//!
//! Both answer from what the plugin holds of the service in its memory,
//! kept current by the service's events, and send the whole query to the
//! service where that does not hold all the query selects.
//!
//! ASKING. Each method below that changes something adds one action of
//! `producers` to a transaction of the signed-in account and submits it.
//! All of them are for the Producers app's own view: no other app's
//! plugin can have an account register, propose or vote.
//!
//! A VIEW PACKS NOTHING. It gives accounts by their names, numbers as
//! numbers, bytes it was answered as bytes, and what a person typed as
//! text; the plugin makes the service's types of them (a change, the
//! card of a node, a key's claim) and refuses, in words and before
//! anything is sent, what cannot be one. This crate names none of the
//! service's types: a terminal view links it, and the chain crate is not
//! built for one. (The one exception is a release that is named,
//! `name_release`, which is still given as the bytes the service packs.)

pub mod live;

use psibase_client_plugin::interface;

/// The service the plugin is the client of.
pub const SERVICE: &str = "producers";

/// A vote: taken back.
pub const NONE: u8 = 0;
/// A vote: yes.
pub const YES: u8 = 1;
/// A vote: no.
pub const NO: u8 = 2;

/// THE KINDS OF CHANGE the producers decide, by the service's own
/// numbers (the plugin's tests hold each to the service's). None is
/// used again for something else, and more may come: a view that meets
/// a kind it has no name for says so and shows the rest.
pub mod kind {
    /// An account that offers a node becomes a producer.
    pub const ADMIT: u8 = 0;
    /// A producer stops being one.
    pub const REMOVE: u8 = 1;
    /// The whole set, and CFT or BFT.
    pub const SET: u8 = 2;
    /// The most producers a set may name.
    pub const MAX_PRODUCERS: u8 = 3;
    /// Seconds between the snapshots the producers sign; 0 for none.
    pub const SNAPSHOT_INTERVAL: u8 = 4;
    /// The accounts of a named release run its code.
    pub const UPGRADE: u8 = 5;
    /// An upgrade that was made is undone: the number of its result.
    pub const GO_BACK: u8 = 6;
    /// The most bytes of a block.
    pub const MAX_BLOCK_SIZE: u8 = 7;
    /// How deep services may call one another.
    pub const MAX_CALL_DEPTH: u8 = 8;
    /// The most services one transaction may run.
    pub const MAX_SERVICES: u8 = 9;
    /// The most bytes of UI events of one transaction.
    pub const MAX_UI_EVENTS: u8 = 10;
    /// Nobody can act as an account.
    pub const FREEZE: u8 = 11;
    /// A frozen account is given back.
    pub const UNFREEZE: u8 = 12;
}

/// What the plugin read of the key in a node's text (`offer`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct KeyRead {
    /// The code that checks a signature of the key, by its hash: the
    /// 32 bytes the key's claim holds.
    pub key_verifier: Vec<u8>,
    /// The key's id, 32 bytes: what a fingerprint is made of.
    pub key_id: Vec<u8>,
}

/// What an account says of the node it offers or runs, as a person
/// types it (`keep`). Each may be empty: it then says nothing of that.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Says {
    /// The address other nodes reach the node at.
    pub peer: String,
    /// Who runs it.
    pub operator: String,
    /// The country it is run from: two capital letters ("DE").
    pub country: String,
    /// The operator's own site.
    pub site: String,
    /// How to reach the operator.
    pub contact: String,
    /// The node software's version, as three numbers ("0.30.1").
    pub software: String,
}

interface! {
    pub trait Api = "producers" {
        fn login(user: String, service: String, chain: String);

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against the published schema ([`live::SCHEMA`]); each
        /// item's `answer` is the pql answer to it (read with the query's
        /// own generated reader). The first comes when the service has
        /// answered; the next whenever what the query selects changed.
        /// For the Producers app's own view, and for another app's plugin
        /// where the query selects none of `decision`, `decisions`, `me`.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// The same query, answered once: the answer's bytes. Who may
        /// ask: as `live`.
        fn read(query: Vec<u8>) -> Vec<u8>;

        /// The signed-in account offers to produce blocks, or gives its
        /// offer another key: `endpoint` is the address its node answers
        /// at, and `text` the one text the node gives for a key it
        /// holds (`psibase prove-key`: the account, the key's claim and
        /// the node's signature that shows it holds the key), pasted
        /// whole (`regCandidate`). A text made for another account, or
        /// one that does not hold together, is refused here. With `peer`
        /// not empty the same transaction says it as the account's card
        /// (`setCard`): for a first offer, whose account has said
        /// nothing yet. What was read of the key. For the Producers
        /// app's own view only.
        fn offer(endpoint: String, peer: String, text: String) -> KeyRead;

        /// The signed-in account, which has offered a node, keeps its
        /// offer with what it now says: the node's address (`endpoint`),
        /// under the key it has registered (`key_verifier` and `key`,
        /// as the account's own registration was answered: the 32
        /// bytes of the hash of the key's code, and the key; the same
        /// key needs no proof; for an offer without a key, 32 zero
        /// bytes or none, and no key), and its card (`regCandidate`,
        /// then `setCard`, in one transaction). For the Producers
        /// app's own view only.
        fn keep(endpoint: String, key_verifier: Vec<u8>, key: Vec<u8>, says: Says);

        /// The signed-in account withdraws its offer (`unregCand`). For
        /// the Producers app's own view only.
        fn leave();

        /// The signed-in account, a producer in force, takes the key it
        /// has registered in place of its key in force (`takeKey`). For
        /// the Producers app's own view only.
        fn take_key();

        /// The signed-in account, a producer in force, opens a decision
        /// for a change of one account, with its yes (`propose`):
        /// [`kind::ADMIT`], [`kind::REMOVE`], [`kind::FREEZE`] or
        /// [`kind::UNFREEZE`] of `account`. The decision's number; none
        /// where the host did not say what the action answered. For the
        /// Producers app's own view only.
        fn propose_account(kind: u8, account: String) -> Option<u32>;

        /// The same for a change that is one number:
        /// [`kind::MAX_PRODUCERS`], [`kind::SNAPSHOT_INTERVAL`],
        /// [`kind::GO_BACK`], [`kind::MAX_BLOCK_SIZE`],
        /// [`kind::MAX_CALL_DEPTH`], [`kind::MAX_SERVICES`] or
        /// [`kind::MAX_UI_EVENTS`] of `value`.
        fn propose_number(kind: u8, value: u32) -> Option<u32>;

        /// The same for the whole set: `producers` in their order, under
        /// BFT or else CFT.
        fn propose_set(bft: bool, producers: Vec<String>) -> Option<u32>;

        /// The same for an upgrade to a named release: `release` is its
        /// id, 32 bytes, as a query answered it.
        fn propose_upgrade(release: Vec<u8>) -> Option<u32>;

        /// The signed-in account's vote on decision `id`: [`YES`],
        /// [`NO`], or [`NONE`] to take it back (`vote`). For the
        /// Producers app's own view only.
        fn vote(id: u32, vote: u8);

        /// The signed-in account takes back decision `id`, which it
        /// opened (`withdraw`). For the Producers app's own view only.
        fn withdraw(id: u32);

        /// The signed-in account, a producer in force, names a release
        /// to be decided: `release` is the packed release
        /// (`nameRelease`). The release's id, 32 bytes. For the Producers
        /// app's own view only.
        fn name_release(release: Vec<u8>) -> Vec<u8>;
    }
}
