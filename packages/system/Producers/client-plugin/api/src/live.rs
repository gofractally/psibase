//! What a query of the producers' plugin selects from (`live(query)`,
//! `read(query)`).
//!
//! THE SCHEMA IS THE QUERY SERVICE'S. The plugin publishes the schema of
//! `producers+1` and no other ([`SCHEMA`], the file `schema.bin` beside
//! this crate's manifest; a test of the plugin and a test of the query
//! service each hold their own to that one file). A view prepares its
//! queries against it when it is built (psio's `pql_query!`; a page:
//! psio's `prepareArtifact`), sends the prepared bytes, and reads each
//! answer with the reader made for that query. An answer is the bytes
//! the query service answers the same query with, as of the block the
//! item names: nothing is compiled when it runs, by anybody.
//!
//! What each type and field is, who is answered and how a field fails is
//! published as text beside the bytes, `schema.graphql`.
//!
//! WHO MAY SELECT WHAT. The Producers app's own view: every field.
//! Another app's plugin: every field but `decision`, `decisions` and
//! `me`, which are answered by who asks; a query of another app that
//! selects one of them is refused whole and is sent nowhere.
//!
//! WHAT IS ANSWERED FROM MEMORY, and what is sent to the service. The
//! plugin holds, for the signed-in account: the producers in force and
//! the set that waits, the candidates (where they are a hundred at most),
//! what each says of its node, the open decisions (a producer in force
//! only), the last results, the named releases, the settings and what the
//! account itself is. The service's events keep them current. A query
//! that selects only of these is answered with nothing asked of the
//! node. A query that selects anything else (`upgrade`, `running`,
//! `frozen`; an open decision by its number for an account that is no
//! producer) goes to the query service WHOLE, and its answer is the
//! service's.
//!
//! THE CANDIDATES ARE HELD ONLY WHILE THEY ALL FIT ONE PAGE of the
//! service, 100. On a chain with more registered the plugin holds
//! nothing at all (the candidates are not held by halves, and a picture
//! without them answers too little to be one): every query goes to the
//! service whole, and each item of a live query says `followed: false`,
//! which is to say that it is not answered again when something changes.
//!
//! WHILE A DECIDED SET OF PRODUCERS WAITS to take over, what depends on
//! the set in force (`network`, `candidate`, `candidates`, `decision`,
//! `decisions`, `settings`, `me`) is asked of the service whole each
//! time it is asked for: the service says when a set is decided and
//! says nothing when it takes over (that is the node's act, at a block
//! of its choosing, and no action of the service runs then). No timer
//! runs for it and nothing is read because a block passed. An open live
//! query of such a field is therefore answered again when the service
//! next says anything, and when it is opened again; not at the take-over
//! itself.
//!
//! THE SETTINGS are held as the service's decisions leave them. The
//! chain's limits are a record of the chain that `root` can also write
//! by a road of its own; such a change is said by no event of this
//! service, and is seen when the plugin next reads the service whole (a
//! reload, a lost connection).
//!
//! Each item of a live query says the block it is as of and whether it
//! is `followed`: the node sends this plugin the service's events, so a
//! change arrives by itself. `pending` is never set: nothing of the
//! account's own is shown ahead of the chain.

/// The schema the plugin answers by: the query service's, as it
/// publishes it. What queries are prepared against.
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// How the plugin refuses another app's query that selects a field
/// answered by who asks.
pub const OWN_VIEW: &str = "this is for the Producers app's own view";
