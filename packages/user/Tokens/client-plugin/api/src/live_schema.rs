//! What a live query of the wallet's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; the same as text, with every field's
//! description, is `schema.graphql`). The wallet's own view prepares its
//! queries against it when it is built (a page: the build step
//! `psibase_page_queries`; Rust: psio's `pql_query!`), sends the prepared
//! bytes, and reads each answer with the reader made for that query.
//! Nothing is compiled when it runs, by anybody, and neither a query nor
//! an answer is text on the way.
//!
//! The types a query selects are the records of this crate (`TokenInfo`,
//! `BalanceLine`, `Groups`, ...), their members named in camel case as
//! GraphQL names them; a list is a connection (`edges { node cursor }`,
//! `pageInfo`). The root's fields are the resolvers of the plugin
//! (`tokens_client_plugin::live::Root`), whose `///` lines are the
//! descriptions published in `schema.graphql`.
//!
//! WHO MAY OPEN ONE: the wallet's own view, or another app's plugin (with
//! `psibase_client_plugin::live::open` / `watch`). Each field says in its
//! description whom it answers; asked by anybody else it fails. For
//! another app's plugin there are `heldBy` (what THAT app holds for the
//! signed-in person: no grant), `userBalances` and `acceptances` (the
//! person's own, only with the person's read grant: `request_read`) and
//! `tokens` (what is public). A query never asks the person anything.
//!
//! Each item says the block it is as of and `followed`: whether the node
//! sends the plugin the service's events now, so that changes made by
//! others arrive by themselves. `pending` is always false: the wallet
//! shows nothing before the chain has said it.
//!
//! A field that could not be read FAILS: it is null in the answer and its
//! reason is among the answer's errors, in the plugin's words; the other
//! fields are answered. A field of the user's lists is null, with no
//! error, until the wallet's first answer has come.

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most tokens one `tokens(ids)` names. More is that field's failure,
/// not a shorter answer.
pub const MAX_TOKENS: usize = 100;
