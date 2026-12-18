//! `ex`, stage 1: the pure model of actions.md.
//!
//! No chain type, no I/O: integers in, integers out. `Model::step` is one
//! action as a pure function; `check` holds the invariants I1 to I6 and S1;
//! `fault` the planted faults; `vector` (feature `vectors`) reads, runs and
//! writes the shared test vectors.

pub mod check;
pub mod fault;
pub mod ledger;
pub mod math;
pub mod model;
pub mod wide;

#[cfg(feature = "vectors")]
pub mod scenarios;
#[cfg(feature = "vectors")]
pub mod vector;

pub use fault::{Fault, Faults};
pub use ledger::{Address, Ledger, Token, EX};
pub use math::{Pair, Price, Ratio};
pub use model::{Action, Answer, Event, Model, OrderInput, Outcome, Transfer};
