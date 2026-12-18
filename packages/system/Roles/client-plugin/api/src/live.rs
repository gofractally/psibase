//! What a live query of the Roles plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: psio's
//! `prepareArtifact`), sends the prepared bytes, and reads each answer
//! with the reader made for that query. Nothing is compiled when it runs,
//! by anybody.
//!
//! The schema's bytes carry no descriptions. What each type and field is,
//! who may select it and how it fails is published as text beside them,
//! `schema.graphql` (written from the `///` lines of the type here and of
//! the plugin's resolver).
//!
//! ```graphql
//! type Query {
//!   rolesOf: [Role!]    # the signed-in person's own; this app's own view only
//! }
//! ```
//!
//! A field that fails is null in the answer and its reason is among the
//! answer's errors: [`NOT_SIGNED_IN`] for nobody, or the reason the
//! registry could not be read, in words. When it can be read again the
//! same open query is answered again.
//!
//! Each item says the block it is as of and whether it is `followed`: the
//! node sends this plugin the registry's events, so a change of the
//! person's rows arrives by itself. `pending` is never set: the plugin
//! changes nothing of the registry.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. What is
// about how the plugin does it is written with `//`.

/// An account the signed-in person may act as, as the roles registry says
/// it: a row of its `rolesOf`.
// (The names and types of the registry's query service, `roles+1`; an
// account is its name.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Role {
    /// The account's name.
    pub account: String,
    /// The auth service that says the person may act as it: one that
    /// holds a slot of the account.
    pub auth_service: String,
    /// What the person may do as the account: `view`, `propose` or
    /// `approve`. For an account reached through another, the lowest
    /// along the way.
    pub level: String,
    /// Which of the account's slots that auth service holds: `both`,
    /// `owner` or `manager`.
    pub slot: String,
    /// Anyone may view the account.
    pub public: bool,
    /// The account is owned outright: full control.
    pub owned: bool,
    /// The account this one is reached through; null: it is the person's
    /// own role.
    pub via: Option<String>,
    /// The account has roles of its own.
    pub deeper: bool,
    /// How many proposals of the account wait for the one it is reached
    /// by (the person, or `via`) to approve. As of the registry's last
    /// answer: it is not kept current between answers.
    pub waiting: u32,
    /// How many proposals of the account have the approvals they need and
    /// only wait to be sent. As of the registry's last answer: it is not
    /// kept current between answers.
    pub ready: u32,
    /// On the last row only: true if the registry left rows out of its
    /// answer; null otherwise.
    pub more: Option<bool>,
}
