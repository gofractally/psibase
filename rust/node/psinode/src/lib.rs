//! The psibase node in Rust (`programs/psinode`): a node that reads the
//! C++ node's command line and config file, connects out to C++ nodes,
//! syncs their chain, follows it and verifies every block (plan milestone
//! M1, with the configuration of T22).
//!
//! One module per C++ header of `libraries/net`, each an `impl Node` block:
//! the C++ composes the node from CRTP mixins over one object
//! (`node<peer_manager, shortest_path_routing, bft<cft<blocknet>>, ForkDb>`),
//! and the mixins call each other freely through `network()`, `consensus()`
//! and `chain()`. Here that one object is [`node::Node`].
//!
//! | Module | C++ |
//! |---|---|
//! | [`node`] | `node.hpp`, the receive path of `routing_base.hpp`, the glue of `programs/psinode/main.cpp` |
//! | [`shortest_path_routing`] | `shortest_path_routing.hpp` |
//! | [`blocknet`] | `blocknet.hpp`: the distribution of blocks |
//! | [`producer`] | `blocknet.hpp`: block production, the transaction loop, `push_boot`; what a producer signs and sends |
//! | [`create_snapshot`] | `programs/snapshot/create-snapshot.cpp`: a snapshot file from a database |
//! | [`load_snapshot`] | `programs/snapshot/load-snapshot.cpp`, `LightValidator.hpp`: a snapshot file into a database |
//! | [`snapshot`] | `blocknet.hpp`: the fast-forward and snapshot connection states; `light_verify` |
//! | [`cft`] | `cft.hpp` |
//! | [`bft`] | `bft.hpp`, what a node that does not vote runs |
//! | [`peer_manager`] | `peer_manager.hpp` over all established peer connections |
//! | [`consensus_record`] | `ConsensusRecord.hpp`: what a producer keeps on disk so that it does not sign twice after a restart |
//! | [`run`] | `main.cpp` `run`: the database, the loop, the subsystems |
//! | [`http`] | the HTTP server (`psinode-http`) as a part of the run loop: `main.cpp:1716-1749`, `:2356-2393` |
//! | [`admin_config`] | `main.cpp`: a configuration change, a restart or a shutdown asked for through x-admin (`ADMIN-CONFIG.md`) |
//! | [`settings`] | what the node does with its options, and which it does not act on yet |
//! | [`logging`] | the node's log through the configured loggers (`log.cpp`, in `psinode-config`) |
//! | [`mounts`] | `--mount`: the host files services may read (`MOUNTS.md`) |
//! | [`storage_full`] | `main.cpp` `storage_full_stop`: the node stops when the store is full |
//! | [`truncate_block_log`] | none: the C++ truncates a block log only by starting from a snapshot |
//! | [`status`] | the status report, the status endpoint, the state dump |
//! | [`options`], [`program_options`], [`listen`], [`ip`], [`config`], [`startup`] | the command line, the config file, the host configuration: the crate `psinode-options`, under the names they had when they were modules here |
//!
//! See `NOTES.md`.

pub mod admin_config;
pub mod bft;
pub mod blocknet;
pub mod cft;
pub mod clock;
pub mod consensus_record;
pub mod create_snapshot;
pub mod delta_attest;
pub mod delta_join;
pub mod delta_proof;
pub mod delta_stream;
pub mod delta_sync;
mod dialer;
pub mod http;
pub mod leaving;
pub mod load_snapshot;
pub mod logging;
pub mod mounts;
pub mod node;
pub mod peer_manager;
pub mod producer;
pub mod run;
pub mod settings;
pub mod shortest_path_routing;
pub mod snapshot;
pub mod status;
pub mod storage_full;
pub mod transport;
pub mod truncate_block_log;
pub mod verify_store;

pub use psinode_options::{config, ip, listen, options, program_options, startup};
