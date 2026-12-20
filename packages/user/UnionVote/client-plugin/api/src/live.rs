//! What a live query of Union Vote's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions are `schema.graphql`,
//! written from the `///` lines of the types here and of the plugin's
//! resolvers). A view prepares its queries against it when it is built,
//! sends the prepared bytes, and reads each answer with the reader made
//! for that query. Nothing is compiled when it runs, by anybody.
//!
//! ```graphql
//! type Query {
//!   # ---- a union and its members: kept current where the account is told of its changes ----
//!   unions: [Union!]                 # the unions the signed-in account is a member of
//!   union(account: String!): Union   # null: the account has no union
//!   # ---- motions: kept current where the account is told of the union's motions ----
//!   motions(union: String!): [Motion!]   # the newest first
//!   motion(id: String!): Motion          # null: there is none
//!   awaiting: [Motion!]                  # those that wait for the signed-in account's vote
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is, and its
//! reason is among the answer's errors.)
//!
//! WHAT IS KEPT CURRENT AND WHAT IS NOT. The service tells a union's
//! members, and the union's account, when its members or the votes they
//! hold changed (the plugin then reads that union again), and of each
//! motion opened, each vote and each motion's end (the plugin brings what
//! it holds up to what was said, and reads nothing). Every open query
//! that selects what changed is answered again. To anybody else nothing
//! is told: an answer that has such a union or motion in it is as of the
//! plugin's last read, and its item says so (`followed` false). The
//! plugin reads when a query selects something it does not hold, and
//! when a view says so (`check`: the person did something or went
//! somewhere). Nothing is read because time passed.
//!
//! WHAT A MOTION WOULD SEND (`actions`) is in no event. Of a motion the
//! plugin heard of it is read once, by the motion's id, when a query
//! selects it; a query that selects nothing of it causes no read.
//!
//! AN ACCOUNT HAS TWO TEXTS (gofractally/psibase#2718). Every account
//! here is said twice: as the chain's answer wrote it (to show), and as
//! the text of its number (`number`, to find it by). Which member the
//! signed-in account is, what it voted and whether it moved a motion are
//! said here, by numbers: a view compares no name.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// A member of a union, with the votes it holds.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Member {
    /// The member's account, as the chain's answer wrote it: to show.
    pub account: String,
    /// The text of the account's number: what to find the member by.
    pub number: String,
    /// The votes the member holds.
    pub votes: u32,
    /// The member is the signed-in account.
    pub you: bool,
}

/// A union: an account whose members decide by vote what it sends.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Union {
    /// The union's account, as the chain's answer wrote it: to show.
    pub account: String,
    /// The text of the account's number: what to find the union by.
    pub number: String,
    /// The members, in the union's own order.
    pub members: Vec<Member>,
    /// All the union's votes.
    pub total_votes: u64,
    /// The fewest yes votes that pass a motion: more than half of all.
    pub needed: u64,
    /// How long a motion is open for voting, in seconds.
    pub period: u32,
    /// The account is under Union Vote now. (A union may be set before the account selects the service.)
    pub governed: bool,
    /// How many times the union was set.
    pub changes: u32,
    /// When it was last set, as the chain writes a time.
    pub changed: String,
    /// The votes the signed-in account holds in it; 0: it is no member, or nobody is signed in.
    pub yours: u32,
}

/// One action a motion sends when it is carried out.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Action {
    /// The account it is sent as.
    pub sender: String,
    /// The service it is sent to.
    pub service: String,
    /// The service's method.
    pub method: String,
    /// The method's packed arguments.
    pub raw_data: Vec<u8>,
}

/// A member's vote on a motion.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Vote {
    /// Who voted, as the chain's answer wrote the account: to show.
    pub member: String,
    /// The text of the voter's number: what to find the member by.
    pub number: String,
    /// Yes, or no.
    pub yes: bool,
    /// What the member held when the motion was read: what the vote weighs (0: no longer a member).
    pub votes: u32,
    /// When it voted, as the chain writes a time.
    pub when: String,
}

/// A motion, without what it would send (`actions`, which the plugin's
/// own type adds: it may have to be read).
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Motion {
    /// The motion's number, in digits.
    pub id: String,
    /// The union it is of, as the chain's answer wrote the account: to show.
    pub union: String,
    /// The text of the union's number: what `union(account)` and `motions(union)` find it by.
    pub union_number: String,
    /// Who moved it, as the chain's answer wrote the account.
    pub proposer: String,
    /// What it is called.
    pub title: String,
    /// When voting opened, as the chain writes a time.
    pub opened: String,
    /// When voting closes, as the chain writes a time.
    pub closes: String,
    /// Who voted, in the order they did.
    pub votes: Vec<Vote>,
    /// The members who had not voted, with what they hold.
    pub not_voted: Vec<Member>,
    /// The votes held by those who said yes.
    pub yes: u64,
    /// The votes held by those who said no.
    pub no: u64,
    /// All the union's votes.
    pub total: u64,
    /// The fewest yes votes that pass it.
    pub needed: u64,
    /// More than half of all votes said yes (or it was carried out).
    pub passed: bool,
    /// Even with every vote still out it would not pass.
    pub cannot_pass: bool,
    /// It was carried out.
    pub executed: bool,
    /// It can no longer be voted on or carried out.
    pub closed: bool,
    /// `open`, `executed`, `expired` or `withdrawn`.
    pub state: String,
    /// When it ended, as the chain writes a time; empty: it has not.
    pub ended: String,
    /// The seconds of the voting period that were left when it was read (0: none).
    pub seconds_left: u32,
    /// What the signed-in account voted: `yes`, `no`, or empty (it has not, or nobody is signed in).
    pub voted: String,
    /// The signed-in account moved it.
    pub you_moved: bool,
}
