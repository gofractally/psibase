//! The consensus simulation: several real nodes (the consensus code, the
//! fork database, block production and execution) on one thread, over a
//! network and a clock that the test owns. The Rust twin of the C++ suites
//! `libraries/net/test/test_cft_consensus.cpp`, `test_bft_consensus.cpp`,
//! `test_consensus.cpp` and of the fuzzers `bft_fuzz.cpp` /
//! `joint_bft_fuzz.cpp`.
//!
//! * `harness`: the simulation itself and what must always hold.
//! * `cft`, `bft`, `joint`: the C++ cases, one for one (CASES.md has the
//!   table).
//! * `regressions`: gofractally/psibase#2450 and #2462, and restarts.
//! * `fuzz`: random faults and a byzantine producer, from a seed.
//!
//! Every run is reproducible: `SIM_SEED=<n>` reruns a test with the seed a
//! failure printed; `SIM_LOG=1` prints the nodes' log with virtual time and
//! the node's name. Nothing sleeps and nothing opens a socket.

mod bft;
mod cft;
mod fuzz;
mod harness;
mod joint;
mod regressions;
