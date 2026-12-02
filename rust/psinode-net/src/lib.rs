//! The psibase peer protocol (C++ `libraries/net`).
//!
//! This crate holds the message types and their framing
//! (`messages`, `serializer`): tasks T05 of `doc/rust-node-port-plan.md`.
//! The peer manager, routing and the consensus state machines are later
//! tasks and are not here yet.

pub mod messages;
pub mod serializer;

pub use messages::*;
pub use serializer::*;
