//! What a live query of the auth-multi plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built, sends the prepared bytes and reads each answer with the reader
//! made for that query. Nothing is compiled when it runs.
//!
//! ```graphql
//! type Query {
//!   shared: [Group!]      # the signed-in person's shared accounts
//!   invites: [Invite!]      # invites to them, not accepted yet
//!   creating: [String!]   # accounts they are making that the chain has not said
//! }
//! ```
//!
//! Only the app's own view opens a live query. Each item says the block
//! it is as of, and `pending`: it includes something the person did here
//! (an approval, an answer to an invite, an account being made) that the
//! chain has not yet said. The next item replaces it. And `followed`:
//! changes made elsewhere arrive by themselves; false: the answer is as of
//! when it was read, and is read again only when a query is opened.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// [`Person::level`]: may see the account's proposals.
pub const VIEW: u32 = 1;
/// [`Person::level`]: may also propose.
pub const PROPOSE: u32 = 2;
/// [`Person::level`]: may also approve.
pub const APPROVE: u32 = 3;

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// A member of a shared account that is an account.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Person {
    /// The member's account name.
    pub account: String,
    /// What the member may do: 1 view, 2 propose, 3 approve.
    pub level: u32,
}

/// One action a proposal would send.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Sends {
    /// The service the action is for.
    pub service: String,
    /// The action's name.
    pub method: String,
}

/// A proposal of a shared account that is open.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Waiting {
    /// The proposal's number: what `approve` names.
    pub id: u64,
    /// The account that made it.
    pub proposer: String,
    /// The proposer's own words; empty if none.
    pub reason: String,
    /// When it can no longer be approved, in seconds since 1970.
    pub expires: u32,
    /// It changes who controls the account: it needs the account's
    /// `control` approvals instead of its `needed`.
    pub control: bool,
    /// The members that approved it, in the order they did.
    pub approved: Vec<String>,
    /// The members that rejected it, in the order they did.
    pub rejected: Vec<String>,
    /// How many approvals it needs.
    pub needed: u32,
    /// The signed-in person may approve and has not.
    pub yours: bool,
    /// The signed-in person approved it here and the chain has not yet said so.
    pub pending: bool,
    /// What it would send, in order.
    pub sends: Vec<Sends>,
    /// It has the approvals it needs and waits to be sent.
    pub ready: bool,
    /// The signed-in person may send it: it is ready, and they may
    /// propose or approve.
    pub sendable: bool,
}

/// Somebody a shared account has invited, who has not
/// accepted: no member yet.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Invited {
    /// The account name of who was invited.
    pub account: String,
    /// What they may do once they accept: 1 view, 2 propose, 3 approve.
    pub level: u32,
    /// Who invited.
    pub by: String,
}

/// An invite of a shared account to the signed-in person, who is
/// no member until they accept.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Invite {
    /// The shared account's name: what `accept` and `decline` name.
    pub account: String,
    /// Who invited.
    pub by: String,
    /// What the person may do once they accept: 1 view, 2 propose, 3 approve.
    pub level: u32,
    /// The members that have accepted, each once.
    pub people: Vec<Person>,
    /// How many approvals a send needs now.
    pub needed: u32,
    /// How many it was asked to need once enough have accepted.
    pub wanted: u32,
    /// The person accepted here and the chain has not yet said so.
    pub accepting: bool,
    /// The person declined here and the chain has not yet said so.
    pub declining: bool,
}

/// A shared account the signed-in person is a member of.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Group {
    /// The shared account's name.
    pub account: String,
    /// Its members that are accounts, each once.
    pub people: Vec<Person>,
    /// How many of its members are keys.
    pub keys: u32,
    /// How many approvals a send needs.
    pub needed: u32,
    /// How many approvals a change of who controls it needs.
    pub control: u32,
    /// Anybody may see its members.
    pub public: bool,
    /// Its open proposals, oldest first.
    pub waiting: Vec<Waiting>,
    /// Who it has invited and has not accepted, by name.
    pub invited: Vec<Invited>,
}
