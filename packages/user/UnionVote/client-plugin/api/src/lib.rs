//! The interface of Union Vote's client plugin (`/client/client-plugin.wasm`).
//!
//! It reads: the unions the signed-in account is a member of, and one
//! union by name, each with its members, the votes they hold and its
//! motions. Every read is of the chain; nothing is kept, nothing is sent.
//! It also follows the service's events, and tells its views when a
//! union's members changed (`events`).
//! (Voting is done on Union Vote's page in the browser, through the
//! service's `/plugin.wasm`.)

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "union-vote";

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Member {
    pub account: String,
    pub votes: u32,
    /// This member is the signed-in account. (Said by the accounts'
    /// numbers: `account` is the text of the member's number, which for an
    /// account whose name does not fit it is not the name signed in with.
    /// A view takes this word and compares no texts.)
    pub you: bool,
}

/// One motion, counted as the union is now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Motion {
    pub id: u64,
    pub title: String,
    pub proposer: String,
    /// "open", "executed", "expired" or "withdrawn".
    pub state: String,
    /// More than half of all votes said yes.
    pub passed: bool,
    pub yes: u64,
    pub no: u64,
    pub total: u64,
    /// The fewest yes votes that pass it.
    pub needed: u64,
    /// When voting closes: the chain's time, as it writes it.
    pub closes: String,
    /// Seconds of the voting period left; 0: none.
    pub seconds_left: u32,
    /// What the signed-in account voted: "yes", "no", or empty.
    pub voted: String,
    /// The signed-in account is the one that moved it (`proposer`, said by
    /// the accounts' numbers as `Member::you` is).
    pub you_moved: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Union {
    pub account: String,
    /// False: the account has no union here. Nothing else is then said.
    pub found: bool,
    pub members: Vec<Member>,
    pub total: u64,
    pub needed: u64,
    /// How long a motion is open for voting, seconds.
    pub period: u32,
    /// The votes the signed-in account holds in it; 0: not a member.
    pub yours: u32,
    /// The newest first.
    pub motions: Vec<Motion>,
}

interface! {
    pub trait Api = "union-vote" {
        fn login(user: String, service: String, chain: String);
        /// The unions the signed-in account is a member of.
        fn unions() -> Vec<Union>;
        /// One union by its account name.
        fn union(account: String) -> Union;
    }
}

/// What the client plugin tells its views.
pub mod events {
    use super::*;

    interface! {
        pub trait Api = "union-vote.events" {
            /// The members of the union `account`, or the votes they
            /// hold, changed (the service's member-change event). The
            /// name and the argument are the roles contract's
            /// (notes/roles/auth-plugin-contract-calling.md): every auth
            /// service's client plugin says it so, and Home listens for
            /// it. Told for every change the plugin is sent, whoever made
            /// it and whoever is signed in.
            fn roles_members_changed(account: String);
        }
    }

    /// The argument record of the event: `{ account }`.
    pub type MembersChanged = api::args::roles_members_changed;
}
