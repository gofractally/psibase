//! What a live query of Favor's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: psio's
//! `prepareArtifact`), sends the prepared bytes, and reads each answer with
//! the reader made for that query. Nothing is compiled when it runs.
//!
//! The schema's bytes carry no descriptions. What each type and field is
//! is published as text beside them, `schema.graphql` (written from the
//! `///` lines of the types here and of the plugin's resolvers).
//!
//! ```graphql
//! type Query {
//!   ties: Ties                             # the people you have a tie with
//!   tie(peer: String!, unit: Int!): Tie    # null: there is none
//!   settings: Settings
//!   history(first: Int): History           # the newest first
//!   requests: Requests
//!   notFollowed: NotFollowed               # null: the chain is followed
//! }
//! ```
//!
//! All of it but `notFollowed` is THE SIGNED-IN ACCOUNT'S OWN, and this
//! app's own views' alone: with nobody signed in each of those fields
//! fails with [`NOT_SIGNED_IN`].
//!
//! A FIELD THAT COULD NOT BE ANSWERED NOW (the node refused the read it
//! needs, the host could not say what an account is called) fails with
//! the words of that failure, and the query stays open: it is answered
//! again when something it selects changes.
//!
//! WHERE AN ANSWER COMES FROM. The plugin holds the account's picture of
//! Favor: read from the node once, when a query first selects it, and
//! kept current by what the service says as it happens (its UI events,
//! `favor_core::ui::FavorUi`). An answer is made from what is held; the
//! node is not asked again because time passed or to be sure.
//!
//! Each item says the block it is as of, whether the service's events are
//! followed (`followed`; why not, where they are not, is the field
//! `notFollowed`), and `pending`: it includes something the person
//! did here that the chain has not yet said. What is pending is marked
//! where it is (`pending` of a tie, a request, an entry, the settings).
//! The next item replaces it: with the chain's word, or with what was
//! there before if the chain refused.
//!
//! A UNIT is its code and an AMOUNT a whole number of the unit's smallest
//! steps, as everywhere in Favor. An account is given by its name, for a
//! view to show. A record's number and a kind are numbers; a request's
//! name is its 32 bytes.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// The most ties the plugin holds of one account ([`Ties::more`] says
/// there are others).
pub const MAX_TIES: usize = 500;
/// The most requests it holds.
pub const MAX_REQUESTS: usize = 200;
/// The most history entries it holds: the newest.
pub const MAX_HISTORY: usize = 200;
/// The entries `history` answers where `first` is not given.
pub const HISTORY: u32 = 50;

/// The kinds of a history entry ([`Entry::kind`]): the numbers of
/// `favor_core::entry::Kind`.
pub mod kind {
    use favor_core::entry::Kind;
    /// You recorded a favor `peer` showed you.
    pub const SHOWN_TO_YOU: u8 = Kind::ShownToYou.number();
    /// `peer` recorded a favor you showed them.
    pub const SHOWN_BY_YOU: u8 = Kind::ShownByYou.number();
    /// A favor between two others went by way of you (`from`, `to`).
    pub const PASSED_ON: u8 = Kind::PassedOn.number();
    /// You recorded that `peer` returned a favor.
    pub const RETURN_RECORDED: u8 = Kind::ReturnRecorded.number();
    /// `peer` recorded that you returned a favor.
    pub const RETURNED: u8 = Kind::Returned.number();
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    pub const INVITE_SHOWN_TO_YOU: u8 = Kind::InviteShownToYou.number();
    /// The favor you showed an account you invited.
    pub const INVITE_SHOWN_BY_YOU: u8 = Kind::InviteShownByYou.number();
}

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. What is
// about how the plugin does it is written with `//`.

/// You and one other person, in one unit. Every amount is a whole number
/// of the unit's smallest steps.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Tie {
    /// The other person's account name.
    pub peer: String,
    /// The unit's code.
    pub unit: u16,
    /// Favors they have shown you. 0 where the tie stands in your favor:
    /// of this and `shownByYou` at most one is not zero.
    pub shown_to_you: u64,
    /// Favors you have shown them.
    pub shown_by_you: u64,
    /// Good will you extend them: how much favor you are willing to show
    /// them before any comes back. Yours alone to set.
    pub you_extend: u64,
    /// Good will they extend you: theirs alone to set.
    pub they_extend: u64,
    /// How much more favor they can show you now.
    pub can_flow_to_you: u64,
    /// How much favor can flow back to them now.
    pub can_flow_to_them: u64,
    /// What you keep of a favor you pass on to them, in millionths.
    pub your_fee_ppm: u32,
    /// What they keep of a favor they pass on to you, in millionths.
    pub their_fee_ppm: u32,
    /// Whether favors between others may go by way of you toward them.
    pub your_forwarding: bool,
    /// Whether favors between others may go by way of them toward you.
    pub their_forwarding: bool,
    /// It includes something you did here that the chain has not yet said.
    pub pending: bool,
}

/// Why what you are answered does not follow the chain by itself now.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct NotFollowed {
    /// The kind of the failure the subscription to the service's events
    /// ended with, as the host named it: `lost` (the connection to the
    /// node), `too-slow`, `reset` (the chain went another way), `no-place`
    /// (the node follows no more subscribers now), or another. Empty
    /// where no failure was said.
    pub kind: String,
    /// The failure's words.
    pub text: String,
}

/// The people you have a tie with.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Ties {
    /// By unit (its code) and then by account.
    pub rows: Vec<Tie>,
    /// You have more ties than are given here.
    pub more: bool,
}

/// Something that was recorded for you.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Entry {
    /// The entry's number: your own, counted up from 1 in the order your
    /// entries were made. Somebody else's entry of the same favor has
    /// another number. 0 while the chain has not yet said it (`pending`).
    pub id: u64,
    /// 1: you recorded a favor `peer` showed you. 2: `peer` recorded a
    /// favor you showed them. 3: a favor between two others went by way
    /// of you (`from`, `to`). 4: you recorded that `peer` returned a
    /// favor. 5: `peer` recorded that you returned a favor. 6: your
    /// inviter's favor, what your account began with. 7: the favor you
    /// showed an account you invited. It is one of these seven.
    // (A [`kind`].)
    pub kind: u8,
    /// The unit's code.
    pub unit: u16,
    /// The one other person it is about; empty for a favor passed on.
    pub peer: String,
    /// The favor's size: what was shown, passed on or returned.
    pub amount: u64,
    /// Who it reached you from; empty where it reached you from nobody.
    pub from: String,
    /// Who it went on to from you; empty where it went on to nobody.
    pub to: String,
    /// What reached you. A favor shown to you (kinds 1 and 6) reached
    /// you by no tie: this is the favor's size.
    pub received: u64,
    /// What went on from you. For a favor shown to you (kinds 1 and 6):
    /// what was put on your side, the favor and what those on the way
    /// kept of it (`sent - received`).
    pub sent: u64,
    /// What you kept of a favor you passed on; 0 otherwise.
    pub earned: u64,
    /// The note; a favor passed on has none.
    pub memo: String,
    /// When: seconds since 1970. 0 while it is pending.
    pub time: u32,
    /// You did this here and the chain has not yet said it.
    pub pending: bool,
}

/// What was recorded for you, the newest first.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct History {
    /// The newest first.
    pub rows: Vec<Entry>,
    /// There are older entries than are given here.
    pub more: bool,
}

/// A request you made: whoever holds its secret may record a favor you
/// showed them against it, once, until it runs out. It is listed while it
/// can be used, and after it ran out until you withdraw it. One that was
/// used or withdrawn is not listed: the chain deletes it, and what is left
/// of a used one is the favor's entry in `history`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Request {
    /// Its name: the SHA-256 of its secret, 32 bytes.
    #[psio(max = 32)]
    pub name: Vec<u8>,
    /// The unit's code.
    pub unit: u16,
    /// In the unit's smallest steps; 0: any amount.
    pub amount: u64,
    /// When it runs out: seconds since 1970.
    pub expires_at: u32,
    /// The one account it is for; empty: whoever holds the secret.
    pub from: String,
    /// Its secret (32 bytes), if this device made the request and still
    /// keeps it; empty otherwise. What the other person is given.
    #[psio(max = 32)]
    pub secret: Vec<u8>,
    /// You made it here and the chain has not yet said so. (One you
    /// withdrew here is not listed from then on; the answer is marked
    /// pending until the chain has said so.)
    pub pending: bool,
}

/// The requests you made.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Requests {
    /// By name: those the chain lists.
    pub rows: Vec<Request>,
    /// You made more requests than are given here.
    pub more: bool,
    /// The chain's own time these are as of, in seconds since 1970: the
    /// time of the node's answer they were last read from (0: not read
    /// yet). The chain's time now is this or later. A request whose
    /// `expiresAt` is before it has run out; of the others this does not
    /// say. It is the chain's, never a clock of the device.
    pub chain_time: u32,
}

/// Your settings, and whether the network is set up.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Settings {
    /// A favor you showed somebody is recorded only against a request of yours.
    pub request_only: bool,
    /// The network has provisioned what a quote is sealed with. While it
    /// has not, no favor can be recorded; ties, favors returned and
    /// requests work.
    pub routing_ready: bool,
    /// You changed `requestOnly` here and the chain has not yet said so.
    pub pending: bool,
}
