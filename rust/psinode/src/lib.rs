//! The psibase node in Rust, first milestone (plan M1): a node that connects
//! out to C++ nodes, syncs their chain, follows it and verifies every block.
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
//! | [`blocknet`] | `blocknet.hpp` (no production) |
//! | [`load_snapshot`] | `programs/snapshot/load-snapshot.cpp`, `LightValidator.hpp`: a snapshot file into a database |
//! | [`snapshot`] | `blocknet.hpp`: the fast-forward and snapshot connection states; `light_verify` |
//! | [`cft`] | `cft.hpp`, what a node that does not vote runs |
//! | [`bft`] | `bft.hpp`, what a node that does not vote runs |
//! | [`run`] | the event loop: the peer link, signals, the status endpoint |
//! | [`options`] | the command line (C++ option names) |
//! | [`status`] | the status report, the state dump |
//!
//! See `NOTES.md`.

pub mod bft;
pub mod blocknet;
pub mod cft;
pub mod load_snapshot;
pub mod logger;
pub mod node;
pub mod options;
pub mod run;
pub mod shortest_path_routing;
pub mod snapshot;
pub mod status;
