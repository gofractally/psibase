//! The package `Ex`: the service `ex` and its query service `ex+1`.

/// The index service's crate, for the package's chain tests (`tests/src/indexed.rs`
/// holds the ring of the tape to its bound on the crate's own functions).
pub use ex_index;

/// The query service's crate, for the join (`tests/src/join/wire.rs` holds its
/// row of a token service's record to the plugin's reader).
pub use r_ex;
