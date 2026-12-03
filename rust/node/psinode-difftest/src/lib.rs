//! Test tooling for the Rust port of `psinode`
//! (`doc/rust-node-port-plan.md`, task T00 and section 6).
//!
//! Nothing here is node code. It records what the C++ node does and reads
//! the recordings back:
//!
//! * [`snapshot_file`]: the snapshot file `psibase create-snapshot` writes
//!   (fixture F1: block log, block proofs, `service` and `native` rows, the
//!   signed state checksum).
//! * [`capture`]: a recording of the WebSocket frames of a peer connection
//!   (fixture F2), written by the `p2p-tap` and `ws-relay` programs.
//! * [`ws`]: the WebSocket plumbing those two programs share.
//! * [`corpus`]: where the fixtures are.
//!
//! `capture/capture_chain.py` drives the C++ binaries; see `NOTES.md`.

pub mod capture;
pub mod corpus;
pub mod sig;
pub mod snapshot_file;
pub mod ws;
