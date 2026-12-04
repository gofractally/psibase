//! The wasm side of a psibase node, in two modules.
//!
//! * [`admission`]: whether a module may be installed and run, decided from
//!   its bytes and the chain's wasm configuration alone. It uses nothing but
//!   the standard library, and the crate without features is this module and
//!   has no dependency (`tests/no_dependencies.rs` checks both).
//! * [`engine`], behind the cargo feature `engine`: services compiled and run
//!   on the pinned wasmtime fork, configured as the C++ node configures it.
//!   The feature is the only thing that brings a dependency.
//!
//! `NOTES-admission.md` and `NOTES-engine.md` are the notes of each.

pub mod admission;
#[cfg(feature = "engine")]
pub mod engine;
