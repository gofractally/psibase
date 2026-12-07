//! The parts of a psibase node's configuration that every node crate uses
//! (plan task T22):
//!
//! | Module | C++ |
//! |---|---|
//! | [`config_file`] | `ConfigFile.{hpp,cpp}`: the config file as options, and its editor |
//! | [`log`] | `log.{hpp,cpp}`: severities, records and their attributes, the filter and format languages, the logger configuration |
//! | [`prefix`] | `prefix.{hpp,cpp}` |
//! | [`atomic`] | none: a file replaced whole (temporary file, flush, rename) |
//!
//! The plan (5.1) puts these in `psinode-native`; they are here, in a crate
//! with no heavy dependency, because the command line (`rust/node/psinode`) and
//! every crate that logs need them before that crate exists. See `NOTES.md`.

pub mod atomic;
pub mod config_file;
pub mod log;
pub mod prefix;
