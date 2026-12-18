//! The interface of the roles registry's client plugin
//! (gofractally/psibase#2536): which accounts a person may act as, as the
//! registry `roles` has been told by the accounts' own auth services.
//!
//! One read, for whoever shows a person their roles (Home's account
//! menu). The registry's query service answers a person about themselves
//! and about a role they hold, and nobody else: this plugin asks as the
//! signed-in person, and what it is refused it refuses.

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
        /// or a role they hold.
        fn roles_of(who: String) -> Vec<Role>;
    }
}
