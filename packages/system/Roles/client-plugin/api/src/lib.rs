//! The interface of the roles registry's client plugin
//! (gofractally/psibase#2536): which accounts a person may act as, as the
//! registry `roles` has been told by the accounts' own auth services.
//!
//! The registry's query service answers a person about themselves and
//! about a role they hold, and nobody else: this plugin asks as the
//! signed-in person, and what it is refused it refuses.
//!
//! TWO WAYS TO ASK.
//! - `live(query)`: the signed-in person's own roles as a LIVE QUERY (the
//!   module [`live`]): answered at once, and again whenever the registry
//!   says a row of theirs changed. For whoever shows a person their roles
//!   (Home's account menu). `refresh` has it read again now.
//! - `roles_of(who)`: one read, for the roles of a role in use.
//!
//! What each answers, who may ask and what makes a live query answer again
//! is written out in `../CONTRACT-NOTES.md`.

pub mod live;

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "roles";

/// An account `who` may act as.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Role {
    pub account: String,
    /// The auth service that says so: the account's own.
    pub auth_service: String,
    /// `view`, `propose` or `approve`: the lowest along the way.
    pub level: String,
    /// Which of the account's slots that service holds: `both`, `owner`
    /// or `manager` (what the person can do as the account differs).
    pub slot: String,
    /// Anyone may view the account.
    pub public: bool,
    /// Owned outright: full control.
    pub owned: bool,
    /// The role it is reached through; empty: `who`'s own.
    pub via: String,
    /// It has roles of its own.
    pub deeper: bool,
    /// Proposals of the account that the one it is reached by can still approve.
    pub waiting: u32,
    /// Proposals of the account that have the approvals they need and only wait to be sent.
    pub ready: u32,
    /// On the last row only: the registry left rows out of this answer.
    pub more: bool,
}

interface! {
    pub trait Api = "roles" {
        fn login(user: String, service: String, chain: String);
        /// The accounts `who` may act as. `who` is the signed-in person,
        /// or a role they hold. A service's own sub-accounts (a name
        /// with a `+`) are left out, as in the live answer.
        fn roles_of(who: String) -> Vec<Role>;

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it (read with the query's own generated reader). The first
        /// comes when the registry has answered; the next whenever what
        /// the query selects changed. Each item says whether the
        /// registry's events are followed. For this app's own view only.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Asks the registry again NOW, and answers every open live query
        /// again if what it says differs. For what no event tells (an
        /// account changing its own slot): called when the person opens
        /// the list, and after their own command that changes a slot.
        /// Fails with the reason if the registry could not be asked, and
        /// with the kind `not-signed-in` for nobody. For this app's own
        /// view only.
        fn refresh();
    }
}
