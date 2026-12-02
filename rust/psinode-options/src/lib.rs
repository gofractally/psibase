//! What the psibase node reads before it starts (`programs/psinode/main.cpp`
//! up to `run`): the command line, the config file as options, the host
//! configuration and its JSON, and the rewriting of the config file (plan
//! task T22). The node that runs with them is `rust/psinode` (binary
//! `psinode-rs`), in the node workspace; this crate needs no engine, so it
//! is a member of `rust/` and its checks against the C++ `psinode` run
//! there.
//!
//! | Module | C++ |
//! |---|---|
//! | [`program_options`] | the part of `boost::program_options` that `main.cpp` uses |
//! | [`options`] | `main.cpp:54-300` (value types), `:2401-2700` (the options, `parse_args`) |
//! | [`listen`] | `psibase_http/http.cpp:260-423` (`listen_spec`) |
//! | [`ip`] | `common/src/SocketInfo.cpp` (`parseIPAddressPrefix`) |
//! | [`config`] | `main.cpp:1308-1540` (`PsinodeConfig`, its JSON, `to_config`), `:1974-2033`, `:2222-2240` (rewriting the file) |
//! | [`startup`] | what `main` and `run` (`main.cpp:1588`) do with the options before a database is opened |

pub mod config;
pub mod ip;
pub mod listen;
pub mod options;
pub mod program_options;
pub mod startup;
