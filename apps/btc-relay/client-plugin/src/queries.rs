//! What the plugin asks the relay's query service (`btcrelay+1`,
//! ../../query/src/lib.rs) in its one read: the text, and nothing else.
//!
//! In a file of its own because the service's tests ask a real query
//! service this very text on a simulated chain (../../service/src/tests.rs
//! names this file): the plugin's own tests play the node, and a field
//! renamed in the query service alone would otherwise fail nowhere.

/// The relay's state (null before the relay is set up) and the newest
/// blocks of the chain it selected, newest first: anybody's to read.
pub const RELAY_QUERY: &str = "query { relay { network height time required first paused reason } headers { height id time } }";
