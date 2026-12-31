//! The chains of a chain-scenario test (`test_chain` in
//! `programs/psitest/main.cpp`) and the tester's host functions over them
//! (module `psibase`), apart from the engine that runs the test module.
//!
//! Whoever runs the test module gives a host function the module's memory
//! ([`state::Memory`]) and the tester's state ([`state::TesterState`]),
//! turns a [`state::Fail`] into its own engine's failure, and is given the
//! records made on the way ([`logger::set_sink`]).

pub mod chain;
pub mod host;
pub mod logger;
pub mod state;
