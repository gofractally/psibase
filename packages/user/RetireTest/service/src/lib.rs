//! One service, `retiretest`, as five releases of itself. Each release is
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
//! 5. `shape5.rs`: release 1 with an optional member appended to `Old`.
//!    Installed over release 2 it brings table 1 back over its rows, as
//!    release 1 itself does: the number's last declaration is kept.
//!
//! `RETIRE_SHAPE=<n>` in the environment of the build picks the release
//! (build.rs).

include!(concat!("shape", env!("RETIRE_TEST_SHAPE"), ".rs"));

#[cfg(test)]
mod tests;
