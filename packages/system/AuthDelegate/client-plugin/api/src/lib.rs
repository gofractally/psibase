//! The interface of auth-delg's client plugin (`auth-delg`'s
//! `/client/client-plugin.wasm`): an account OWNED BY the person in use.
//!
//! - `new_account(name)`: one transaction of the person's,
//!   `auth-delg::newAccount(name, owner = the person, requireNew)`. The
//!   owner is never an argument: a page cannot name another. It is
//!   answered to this app's own view only, which is how the dock asks for
//!   Home's "New account"; another app is refused.
//! - `name_rule()`: the facts of the rule a new name follows, as the
//!   services enforce it on this path. `new_account` refuses by these same
//!   facts, before anything is sent.
//! - `live(query)`: what the account's own page watches (the module
//!   [`live`]): who owns the signed-in account. For this app's own view.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "auth-delg";

/// The facts of the rule a new account's name follows. The members are
/// named as Home's page reads them (its `NameRule`,
/// packages/user/Home/ui/src/new-account-core.ts).
#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NameRule {
    /// The fewest and the most characters.
    pub min: u32,
    pub max: u32,
    /// Every character a name may have, each once.
    pub allowed: String,
    /// It must start with a letter.
    pub firstLetter: bool,
    /// It may end with a hyphen.
    pub lastHyphen: bool,
    /// It must have a digit somewhere.
    pub digit: bool,
    /// What it may not start with.
    pub reserved: Vec<String>,
    /// It may have two hyphens in a row.
    pub doubleHyphen: bool,
}

/// What `new_account` made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Created {
    /// The new account's name.
    pub account: String,
    /// The id of the transaction that made it.
    pub id: String,
}

interface! {
    pub trait Api = "auth-delg" {
        fn login(user: String, service: String, chain: String);
        /// The facts of the rule a new account's name follows.
        fn name_rule() -> NameRule;
        /// Makes the account `name`, owned by the person in use: one
        /// transaction of theirs. Refused, with nothing sent, for a caller
        /// that is not this app's own view, with nobody signed in, for a name the
        /// rule does not allow, and while the same name is on its way.
        fn new_account(name: String) -> Created;
        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against the schema the plugin publishes
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it. For this app's own view.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
    }
}
