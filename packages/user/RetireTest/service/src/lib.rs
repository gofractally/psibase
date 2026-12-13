//! One service, `retiretest`, as four releases of itself. Each release is
//! a shape of its tables, and installing one over another is what the
//! rule of `packages` for schemas is about (../../Packages/TABLE-RETIREMENT.md):
//!
//! 1. `shape1.rs`: two tables, `Kept` (0) and `Old` (1, with a secondary
//!    index), and the actions that fill them.
//! 2. `shape2.rs` (the default): `Old` is gone from the schema and its
//!    rows stay. Table 2 is new, so the numbers have a gap. The rows of
//!    `Old` are deleted with `psibase-retire`, by the service's own
//!    `cleanup` and by `touchSweep`.
//! 3. `shape3.rs`: table 1 is declared again, with another row type.
//!    Refused until nothing is stored under its number.
//! 4. `shape4.rs`: `Kept` has another row type. Refused while `Kept` has
//!    rows.
//!
//! `RETIRE_SHAPE=<n>` in the environment of the build picks the release
//! (build.rs).

include!(concat!("shape", env!("RETIRE_TEST_SHAPE"), ".rs"));

#[cfg(test)]
mod tests;
