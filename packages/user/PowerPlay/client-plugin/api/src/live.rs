//! What a live query of PowerPlay's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built, sends the prepared bytes, and reads each answer with
//! the reader made for that query. What each type and field is, is
//! published as text beside the bytes, `schema.graphql`, written from the
//! `///` lines here and of the plugin's resolvers.
//!
//! EVERY FIELD SAYS WHERE ITS VALUE COMES FROM: the service (what its
//! query service answers and its UI events keep current), or DERIVED
//! (worked out by the plugin from what the service says).
//!
//! NO FIELD DEPENDS ON WHEN IT IS ASKED, and none on any clock. The
//! plugin reads no clock, and reads nothing because time passed. Which
//! rounds are current is the chain's to say: `latest` is the newest round
//! the chain has opened and the round of the window before it, and it
//! changes when the service says a round was opened. Whether a round has
//! closed is said only where the chain has said so (`Stake.closed`); a
//! time (`closesAt`) is the chain's own figure for a person to read.
//!
//! All amounts are whole numbers of the token's smallest unit. A hash is
//! bytes.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most windows one `rounds(windows)` names. More is that field's
/// failure, not a shorter answer.
pub const MAX_ROUNDS: usize = 16;
/// The most rounds `me.rounds` lists: the oldest the person holds
/// something in.
pub const MAX_HELD: usize = 32;
/// The most tokens `me.paid` lists: the lowest of them.
pub const MAX_PAID: usize = 8;

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// What mining runs by. From the service, but the last three.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct State {
    /// The token a round opened from now on is paid in.
    pub token: u32,
    /// What that token is called.
    pub label: String,
    /// Its decimal places.
    pub precision: u8,
    /// What a round opened from now on shares among its wins.
    pub pot: u64,
    /// The window of the newest round; 0: no round was opened yet.
    pub newest: u32,
    /// The seconds of a window: window `n` begins `n * windowSeconds`
    /// seconds after 1970. Derived (fixed).
    pub window_seconds: u32,
    /// The wins a round's difficulty is steered to. Derived (fixed).
    pub target_wins: u32,
    /// The most wins one `submit` carries. Derived (fixed).
    pub max_batch: u32,
}

/// What the signed-in person holds in a round that is not yet credited
/// to them. From the service, but `share` and `sending`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Stake {
    pub window: u32,
    /// The weight of the person's wins in the round.
    pub weight: u64,
    /// The least nonce the person's next win in the round may have: one
    /// more than their last. With the wins the person sent that the
    /// chain has not yet said, where there are any.
    pub next: u64,
    /// The token the round's pot is in.
    pub token: u32,
    /// What the weight is paid of the round's pot as the round stands:
    /// the pot by `weight` over the weight of all the round's wins,
    /// rounded down. It falls as others win, until the round takes no
    /// more wins. Derived.
    pub share: u64,
    /// The wins the person sent that the chain has not yet said: their
    /// count. Their weight is not in `weight` or `share` until it has.
    /// Derived.
    pub sending: u32,
    /// From when the round takes no more wins, in seconds since 1970:
    /// the end of the window after its own. Derived.
    pub closes_at: u64,
    /// The chain has said the round takes no more wins: a round two or
    /// more windows later was opened. False says only that the chain has
    /// not said so yet (while nobody opens a round nothing says it); the
    /// service judges a `collect` at its own block's time either way.
    /// Derived.
    pub closed: bool,
}

/// A round: the window it is of, what a try in it is made from, and how
/// it stands. From the service, but the two times and `mine`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Round {
    pub window: u32,
    /// The round's seed (32 bytes): its program is made from it.
    pub seed: Vec<u8>,
    /// A try wins if its digest begins with this many zero bits.
    pub difficulty: u8,
    /// The SHA-256 of the round's program (32 bytes): what a program
    /// made from the seed is compared with before it is run.
    pub program: Vec<u8>,
    /// The token the round's pot is in.
    pub token: u32,
    /// What the round shares among its wins: fixed when it opened.
    pub pot: u64,
    /// The weight of every win taken so far, and their count.
    pub weight: u64,
    pub wins: u32,
    /// The smallest digest of a win so far (32 bytes): all ones before
    /// the first.
    pub best: Vec<u8>,
    /// Whose win that is; empty before the first.
    pub finder: String,
    /// When the round's window begins, in seconds since 1970. Derived.
    pub opens_at: u64,
    /// From when the round takes no more wins: the end of the window
    /// after its own. Derived.
    pub closes_at: u64,
    /// What the signed-in person holds in the round. Null: nothing, or
    /// nobody is signed in.
    pub mine: Option<Stake>,
}

/// All the person has ever been paid of one token: their lifetime
/// earnings as far as they are paid out. From the service.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Paid {
    pub token: u32,
    /// In the token's smallest units.
    pub amount: u64,
}

/// The signed-in person's own. From the service, but `account`,
/// `number` and `collecting`.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Mine {
    /// The signed-in account.
    pub account: String,
    /// The account as the number a try is made for (the 8 bytes of a
    /// ticket). Derived.
    pub number: u64,
    /// The token of `earned`; 0 where nothing is earned.
    pub token: u32,
    /// What was credited to the person and is not yet paid to them.
    pub earned: u64,
    /// All the person has ever been paid, a row a token, the lowest
    /// token first: the first 8 of them. What is earned or held and not
    /// yet paid is not in it.
    pub paid: Vec<Paid>,
    /// What the person holds in rounds not yet credited, oldest round
    /// first: the first 32 of them.
    pub rounds: Vec<Stake>,
    /// There may be more such rounds than `rounds` lists: they show as
    /// the listed ones are credited. Derived.
    pub more: bool,
    /// The person asked to be paid (`collect`) and the chain has not yet
    /// said so. Derived.
    pub collecting: bool,
}
