//! `ex`, stage 1: the pure model of actions.md.
//!
//! No chain type, no I/O: integers in, integers out. `Model::step` is one
//! action as a pure function; `check` holds the invariants I1 to I6 and S1;
//! `fault` the planted faults; `vector` (feature `vectors`) reads, runs and
//! writes the shared test vectors; `tested` (the same feature) runs the
//! tested model's own answers through this model.

pub mod check;
pub mod fault;
pub mod ledger;
pub mod math;
pub mod model;
pub mod wide;

// Stage 2 (actions-2.md): the sub-stages 2b (the clock and the band) and 2f
// (the gradual pool exit).
pub mod check2;
pub mod clock;
pub mod params;
pub mod stage2;

// Margin, part 2: positions on the tested ladder, interest, the rate.
pub mod margin;

// Margin, part 3: forced covers, and no chase after one.
pub mod cover;

// The tape: the ring of trades and forced covers behind the read `trades`.
pub mod tape;

// What a loan has won or lost: the rule, the read `profit`, and its cases.
pub mod profit;

#[cfg(feature = "vectors")]
pub mod scenarios;
#[cfg(feature = "vectors")]
pub mod scenarios2;
#[cfg(feature = "vectors")]
pub mod tested;
#[cfg(feature = "vectors")]
pub mod vector;
#[cfg(feature = "vectors")]
pub mod vector2;

pub use fault::{Fault, Faults};
pub use ledger::{Address, Ledger, Token, EX};
pub use math::{Pair, Price, Ratio};
pub use model::{Action, Answer, Event, Model, OrderInput, Outcome, Transfer};
