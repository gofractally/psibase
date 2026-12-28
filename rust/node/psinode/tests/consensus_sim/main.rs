//! The consensus simulation: several real nodes (the consensus code, the
//! fork database, block production and execution) on one thread, over a
//! network and a clock that the test owns. The Rust twin of the C++ suites
//! `libraries/net/test/test_cft_consensus.cpp`, `test_bft_consensus.cpp`,
//! `test_consensus.cpp` and of the fuzzers `bft_fuzz.cpp` /
//! `joint_bft_fuzz.cpp`.
//!
//! * `harness`: the simulation itself and what must always hold.
//! * `cft`, `bft`, `joint`: the C++ cases, one for one (the table below).
//! * `regressions`: gofractally/psibase#2450 and #2462, restarts, and the
//!   two defects that the fuzzer found (#2468, #2469).
//! * `fuzz`: random faults and byzantine producers, from a seed.
//! * `attest`: attesting delta sets (doc/consensus/delta-set-attestation.md).
//! * `future_block`: a node waits for a block dated ahead of its clock
//!   (gofractally/psibase#2591).
//! * `joint_view_change`: the view change of a producer that joins a BFT
//!   set (gofractally/psibase#2679).
//! * `marked`: marked UI events leave a node only when their block is
//!   irreversible, and how long that takes (gofractally/psibase#2856).
//! * `message_without_a_block`: whose verify services check a producer's
//!   message that names no block, and the claims that no set has.
//!
//! Every run is reproducible: `SIM_SEED=<n>` reruns a test with the seed a
//! failure printed; `SIM_LOG=1` prints the nodes' log with virtual time and
//! the node's name (`SIM_LOG=debug`: every message). Nothing sleeps and
//! nothing opens a socket.
//!
//! # The C++ cases
//!
//! A C++ `TEST_CASE("some name")` is the test `some_name` of the module
//! named, with these exceptions and additions:
//!
//! | C++ (`libraries/net/test`) | here |
//! |---|---|
//! | `test_cft_consensus.cpp`, 5 cases | `cft::*`, all 5 |
//! | `test_bft_consensus.cpp`, 30 cases | `bft::*`, 29 |
//! | "bft latency" | `bft::bft_latency`; its 15450 ms row is given 600 s, not 300 s (`bft::bft_latency_15450_ms_is_not_steady_after_5_minutes` says why) |
//! | "verifyMsig counts distinct producers" | `bft::verify_msig_counts_distinct_producers` (the commits of a block's proof); the prepares of a view change are `a_view_change_of_one_prepare_repeated_is_not_valid` of `tests/bft_producer.rs` |
//! | "a repeated prepare is stored once" | not here: it reads the node's store of confirmations, which is the unit test `a_repeated_prepare_is_not_new` of `src/bft.rs` |
//! | `test_consensus.cpp`, 5 cases | `joint::*`, all 5 (`SIM_ROW=<n>` runs one row of the 68 transitions) |
//! | `bft_fuzz.cpp`, `joint_bft_fuzz.cpp` | `fuzz::*` |
//! | (none) | `cft::cft_the_leader_is_killed_and_restarted`, `regressions::*` |

mod attest;
mod bft;
mod candidate_key;
mod cft;
mod future_block;
mod fuzz;
mod harness;
mod joint;
mod joint_view_change;
mod marked;
mod message_without_a_block;
mod named_block;
mod regressions;
mod routing;
