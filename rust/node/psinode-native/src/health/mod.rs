//! Database and node health (gofractally/psibase#2396): a record of the
//! node's figures once a second, a week of them in a ring file, a stream of
//! them over a WebSocket and ranges of them reduced for a chart.
//!
//! Node-local: nothing here is consensus, and nothing here reads or changes
//! what a block or a transaction does. The format is written down in
//! `doc/node-files/health-ring.md`, with example files in
//! `doc/node-files/vectors/health/` that the tests of this module check
//! (`tests/health_vectors.rs`); the C++ node is written from those.
//!
//! * [`record`]: the 384 bytes, field by field, and the check;
//! * [`ring`]: the file;
//! * [`reduce`]: a range reduced to buckets, and the stream's frames.

pub mod record;
pub mod reduce;
pub mod ring;

pub use record::{Record, RECORD_SIZE};
pub use reduce::frame;
pub use ring::Ring;
