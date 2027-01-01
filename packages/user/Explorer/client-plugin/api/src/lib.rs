//! The interface of Explorer's client plugin (`explorer`'s
//! `/client/client-plugin.wasm`): the block log, for Explorer's own page.
//!
//! - `live(query)`: a query that is answered again whenever what it
//!   selects changes (the module [`live`]). The chain's newest blocks are
//!   selected this way.
//! - `read(query)`: the same query, answered once. A page of the block
//!   log, one block and the walks back through the headers are read this
//!   way.
//!
//! Both are for this app's own view. Nobody need be signed in.

use psibase_client_plugin::interface;

pub mod live;

pub const SERVICE: &str = "explorer";

interface! {
    pub trait Api = "explorer" {
        fn login(user: String, service: String, chain: String);
        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against the schema the plugin publishes
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it. For this app's own view.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// The same query, answered once: the answer's bytes. It fails
        /// with the reason where the block log could not be read. For
        /// this app's own view.
        fn read(query: Vec<u8>) -> Vec<u8>;
    }
}
