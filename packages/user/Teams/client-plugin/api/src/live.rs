//! What a live query of Teams' plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`, written from the `///` lines of this crate's types
//! and of the plugin's resolvers). A view prepares its queries against it
//! when it is built, sends the prepared bytes and reads each answer with
//! the reader made for that query. Nothing is compiled when it runs.
//!
//! ```graphql
//! type Query {
//!   session: Session
//!   teams: [TeamRef!]
//!   team(team: String!): Team
//!   lines(team: String!, conversation: String!, last: Int): [Line!]
//!   thread(team: String!, conversation: String!, root: String!): Thread
//!   threads(team: String!): [Found!]
//!   saved(team: String!): [Found!]
//!   unread(team: String!): [Unread!]
//!   history(team: String!, conversation: String!): History
//! }
//! ```
//!
//! Each field answers what the call of its name answers, and its types are
//! the calls' own. `team` is a team's id, `conversation` a channel's id or
//! `@account`, `root` a line's id. A FIELD THAT FAILS is null, and its
//! reason is among the answer's errors; the other fields are answered.
//!
//! WHO MAY OPEN ONE: Teams' own view. `session` is null where nobody is
//! signed in; every other field fails with [`NOT_SIGNED_IN`] then.
//!
//! A QUERY ASKS THE PERSON NOTHING AND CHANGES NOTHING. It is answered
//! from what the plugin holds. What it selects that the plugin does not
//! hold yet is read ONCE before the answer is made (the person's own
//! record, a team's files, a direct conversation's two files, how far a
//! conversation was read on this device), so the first item is the answer
//! and never a null followed by the answer. A read that failed is the
//! field's failure, with why; it is not tried again until a query is
//! opened or the person acts (`refresh`).
//!
//! EACH ITEM (`psibase_client_plugin::live::Live`): `block` is 0 (the
//! members' files are no rows of the chain); `pending` is false (what the
//! person does is held once its transaction is applied, and not before);
//! `followed` is FALSE, ALWAYS: nothing tells this plugin that another
//! member's file changed. An answer is as of the last read. What came
//! meanwhile is read when the person acts or navigates (`refresh`), or
//! when a teammate who is present says they wrote (`heard`), and never
//! because time passed. An open query is answered again whenever what the
//! plugin holds is another, and an item is sent only where the answer is.
//!
//! WHAT IS OLDER THAN A CONVERSATION'S LIMIT is left out as of the moment
//! the answer is made. Nothing is answered again because time passed: a
//! line that passes its limit while nothing changes leaves the answer at
//! the next change.
//!
//! AN ANSWER THAT IS TOO LARGE. One item carries at most
//! `psibase_client_plugin::live::MAX_ITEM_BYTES` (8 MiB). Where a query's
//! answer would not fit, the field whose answer is the largest fails with
//! [`TOO_MUCH`], and then the next largest, until what is left fits. A
//! field is answered whole or it is that failure: nothing is ever cut,
//! and the other fields are answered. (`lines` has `last`; `thread`,
//! `threads` and `saved` have no bound of their own.)

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// How every field but `session` fails where nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// How a list fails that is too large for one answer. The words are for a
/// person.
pub const TOO_MUCH: &str = "too much to show";

/// How `lines` fails where `last` is not 1 to [`crate::MAX_LINES`].
pub const LAST_RANGE: &str = "`last` is 1 to 500";

/// How a query ENDS when the plugin cannot complete its answer: the answer
/// still lacked what the plugin had already read for it. It is a fault of
/// the plugin's, never of what the view asked, and it ends the query so
/// that the plugin does not read for ever. The words are for a person.
pub const STUCK: &str =
    "Teams could not complete this answer: what it read for it was not what it lacked";
