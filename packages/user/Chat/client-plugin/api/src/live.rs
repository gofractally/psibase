//! What a live query of Chat's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: the build step
//! `psibase_page_queries`), sends the prepared bytes, and reads each answer
//! with the reader made for that query. Nothing is compiled when it runs.
//!
//! The schema's bytes carry no descriptions: what each type and field is
//! stands as text beside them, `schema.graphql`, written from the `///`
//! lines of the types of this crate and of the plugin's resolvers.
//!
//! ```graphql
//! type Query {
//!   status: Status
//!   conversations(first: Int, after: String): ConvLineConnection
//!   requests(first: Int, after: String): ConvLineConnection
//!   knocks: [String!]
//! }
//! ```
//!
//! (A field that can fail is null where it failed, and its reason is
//! among the answer's errors: the two lists. `status` and `knocks` are
//! always answered.)
//!
//! WHO MAY OPEN ONE: Chat's own view, for a signed-in account. A query
//! ASKS NOBODY AND DOES NOTHING: it is answered from what the plugin holds
//! in memory, and answered again when that changes.
//!
//! BEFORE THE SEED IS OPEN on the device (`unlock`), and while the account
//! signed in is not the one whose seed is open, `status` is answered and
//! every other field fails with [`LOCKED`]; the open query is answered
//! again when the seed is opened.
//!
//! THE TWO LISTS, `conversations` (those the person accepted or began) and
//! `requests` (those of somebody the person has not accepted), have the
//! one order: the conversation whose last line says the latest time first.
//! A page is `first` rows (at most [`MAX_PAGE`]; [`DEFAULT_PAGE`] where it
//! is not given) after the place `after`. A CURSOR IS A PLACE IN THE
//! ORDER, not a row: the time and the conversation of the row it came
//! with, 48 hex digits. A conversation that moves (a new line puts it
//! first) or goes does not make a cursor wrong: what comes after the place
//! is what stands after it now.
//!
//! EACH ITEM: `block` is 0 (a conversation is sealed mail and what devices
//! say to each other, and nothing of it is as of a block); `pending`: a
//! conversation among those selected holds a message of the person's own
//! that is on its way to the chain (`sending`); `followed`: the node sends
//! this plugin the service's events now, so what others send arrives by
//! itself.

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most rows of one page of a list.
pub const MAX_PAGE: usize = 100;
/// The rows of a page where `first` is not given.
pub const DEFAULT_PAGE: usize = 30;

/// How every field but `status` fails while the seed of the signed-in
/// account is not open on this device.
pub const LOCKED: &str = "locked";
/// How `after` fails where it is not a cursor these lists gave.
pub const NOT_A_CURSOR: &str = "not a cursor of this list";
