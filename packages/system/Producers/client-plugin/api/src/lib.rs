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
//! What the service types crosses this interface as the bytes the service
//! packs: a change (`producers_core::Change`), what an account says of
//! its node (`Card`), a release (`Release`), a key's claim
//! (`psibase::Claim`). This crate names none of those types: a terminal
//! view links it, and the chain crate is not built for one.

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

        /// The signed-in account offers to produce blocks, or changes
        /// its offer: `endpoint` is the address of its node, `claim` the
        /// packed claim of the key its node signs with, `proof` the
        /// node's signature that shows it holds the key (`regCandidate`).
        /// For the Producers app's own view only.
        fn register(endpoint: String, claim: Vec<u8>, proof: Vec<u8>);

        /// The signed-in account withdraws its offer (`unregCand`). For
        /// the Producers app's own view only.
        fn leave();

        /// The signed-in account, a producer in force, takes the key it
        /// has registered in place of its key in force (`takeKey`). For
        /// the Producers app's own view only.
        fn take_key();

        /// What the signed-in account says of its node: `card` is the
        /// packed card (`setCard`). For the Producers app's own view
        /// only.
        fn set_card(card: Vec<u8>);

        /// The signed-in account, a producer in force, opens a decision
        /// for `change`, the packed change, with its yes (`propose`). The
        /// decision's number; none where the host did not say what the
        /// action answered. For the Producers app's own view only.
        fn propose(change: Vec<u8>) -> Option<u32>;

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
