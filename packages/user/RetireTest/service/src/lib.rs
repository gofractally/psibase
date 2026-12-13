//! One service, `retiretest`, as four releases of itself. Each release is
//! a shape of its tables, and installing one over another is what the
//! rule of `packages` for schemas is about (../../Packages/TABLE-RETIREMENT.md):
//!
//! 1. `shape1.rs`: two tables, `Kept` (0) and `Old` (1, with a secondary
//!    index), and the actions that fill them.
//! 2. `shape2.rs` (the default): `Old` is gone from the schema: retired.
//!    The rows of `Old` are collected with `psibase-retire`, by `cleanup`
//!    and by the piggyback of `touchSweep`.
//! 3. `shape3.rs`: table 1 is declared again, with another row type.
//!    Refused until the old rows are gone.
//! 4. `shape4.rs`: `Kept` has another row type. Refused while `Kept` has
//!    rows.
//!
//! `RETIRE_SHAPE=<n>` in the environment of the build picks the release
//! (build.rs).

include!(concat!("shape", env!("RETIRE_TEST_SHAPE"), ".rs"));

#[cfg(test)]
mod tests;
