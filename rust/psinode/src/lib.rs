//! The psibase node in Rust (`programs/psinode`), as far as it goes: the
//! command line, the config file and the host configuration (plan task
//! T22). The node itself is later tasks; [`run`] is where its run loop
//! goes.
//!
//! | Module | C++ |
//! |---|---|
//! | [`program_options`] | the part of `boost::program_options` that `main.cpp` uses |
//! | [`options`] | `main.cpp:54-300` (value types), `:2401-2700` (the options, `parse_args`) |
//! | [`listen`] | `psibase_http/http.cpp:260-423` (`listen_spec`) |
//! | [`ip`] | `common/src/SocketInfo.cpp` (`parseIPAddressPrefix`) |
//! | [`config`] | `main.cpp:1308-1540` (`PsinodeConfig`, its JSON, `to_config`), `:1974-2033`, `:2222-2240` (rewriting the file) |
//! | [`run`] | `main.cpp:1588` (`run`): for now it reports the configuration |
//!
//! The binary is `psinode-rs` until one implementation is chosen, so that
//! both can be installed side by side (plan 5.1).

pub mod config;
pub mod ip;
pub mod listen;
pub mod options;
pub mod program_options;
pub mod run;
