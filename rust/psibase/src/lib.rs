//! The library of psibase.
//!
//! THE SDK IS A PART OF THIS LIBRARY, named by one compile switch. Built
//! with `--cfg psibase_sdk` (in `RUSTFLAGS`, or on the compiler's command
//! line) the library holds what a service or a plugin links: the calls of
//! the host, the types they carry, and the interfaces of the services every
//! chain boots with. Built without it (every build of this tree) the library
//! is whole, as it was, and no build of this tree changes by a byte.
//!
//! The parts the switch leaves out are marked here and in `services/mod.rs`
//! with `#[cfg(not(psibase_sdk))]`, and nowhere else: no file below these
//! two knows the switch. `sdk/guest.txt` (beside `Cargo.toml`) lists what is
//! in, part by part, with the parts that are in only because another part
//! still names them; `tools/check-guest-sdk.py` holds the list to the marks
//! and says what the SDK is by one digest of its sources.
//!
//! A test of a service links the whole library (the test chain, `boot`, the
//! transaction builder are out of the SDK).

mod account_number;
mod action_template;
mod actions;
pub mod app_deploy;
pub mod app_folder;
pub mod app_profile;
mod auth;
mod block;
mod block_id;
#[cfg(not(psibase_sdk))]
mod block_store;
#[cfg(not(psibase_sdk))]
mod boot;
mod checkers;
mod claims;
#[cfg(not(target_family = "wasm"))]
pub mod cli;
mod crypto;
mod db;
mod depgraph;
#[cfg(not(psibase_sdk))]
pub mod deployments;
/// The format of the Files app (`ipfs`): content ids, file trees, folders.
/// THE SAME SOURCE FILE as the crate `ipfs-core` (`packages/user/Ipfs/core`),
/// taken by path and not as a dependency: a package's site is chunked and
/// named here exactly as the store does it (`site_files.rs`), and every
/// workspace that builds this crate keeps its lock file as it is.
#[path = "../../../packages/user/Ipfs/core/src/lib.rs"]
pub mod files_format;
// The two databases the file store's format names by their numbers
// (it does not depend on this crate) are these two.
const _: () = assert!(
    files_format::stored_chunk::SERVICE_DB == DbId::Service as u32
        && files_format::stored_chunk::WRITE_ONLY_DB == DbId::WriteOnly as u32
);
mod flags;
mod graph_ql;
mod history_event;
mod http;
pub mod image_content_type;
mod inclusion_proof;
mod index_event;
mod ip_text;
mod kv_merkle;
#[cfg(not(target_family = "wasm"))]
mod local_socket;
pub mod memo;
mod merkle;
mod method_number;
pub mod native;
pub mod native_raw;
mod native_tables;
mod package;
mod package_handle;
mod plugin_error;
#[cfg(not(psibase_sdk))]
pub mod refusal;
#[cfg(not(target_family = "wasm"))]
mod rpc;
mod scan_result;
mod schema;
#[cfg(not(psibase_sdk))]
pub mod secret_text;
pub mod semver;
mod serve_http;
mod service;
mod service_entry;
pub mod services;
mod sha256;
mod site_files;
#[cfg(not(psibase_sdk))]
pub mod snapshot;
mod table;
#[cfg(not(psibase_sdk))]
pub mod tester;
#[cfg(not(psibase_sdk))]
pub mod tester_raw;
mod time;
mod to_key;
mod trace;
#[cfg(not(psibase_sdk))]
mod transaction_builder;
mod transaction_tree;
mod trust;
mod ui_events;
mod verifier;
mod web_services;
#[cfg(not(psibase_sdk))]
mod wif;

pub use account_number::*;
pub use action_template::*;
pub use actions::*;
pub use auth::*;
pub use block::*;
pub use block_id::*;
#[cfg(not(psibase_sdk))]
pub use block_store::*;
#[cfg(not(psibase_sdk))]
pub use boot::*;
pub use checkers::*;
pub use claims::*;
pub use crypto::*;
pub use db::*;
pub use depgraph::*;
pub use flags::*;
pub use graph_ql::*;
pub use history_event::*;
pub use http::*;
pub use inclusion_proof::*;
pub use index_event::*;
pub use kv_merkle::*;
#[cfg(not(target_family = "wasm"))]
pub use local_socket::*;
pub use memo::*;
pub use merkle::*;
pub use method_number::*;
pub use native::*;
pub use native_tables::*;
pub use package::*;
pub use package_handle::*;
pub use paste;
#[cfg(not(psibase_sdk))]
pub use refusal::{PushRefusal, PushRefusalError};
#[cfg(not(target_family = "wasm"))]
pub use rpc::*;
pub use scan_result::*;
pub use schema::*;
pub use semver::*;
pub use serve_http::*;
pub use service::*;
pub use service_entry::*;
pub use sha256::*;
#[cfg(not(target_family = "wasm"))]
pub use site_files::{files_stored, files_tiers};
pub use site_files::{publish_actions, remove_site_actions, SitePlan, UploadSize, SITE_TIER};
pub use table::*;
#[cfg(not(psibase_sdk))]
pub use tester::*;
pub use time::*;
pub use to_key::*;
pub use trace::*;
#[cfg(not(psibase_sdk))]
pub use transaction_builder::*;
pub use transaction_tree::*;
pub use ui_events::*;
pub use verifier::*;
pub use web_services::*;
#[cfg(not(psibase_sdk))]
pub use wif::*;

// For what the service macro generates into crates that do not name `psio`
// in their manifest (`#[psio::interface(crate = "psibase::psio")]`).
pub use psibase_macros::*;
pub use psio;

// Re-export these to simplify use of the `trust` macro
pub use indoc;
pub use lazy_static;

// TODO: decide on an error type. Reexporting anyhow
// and using it as a return type of library functions
// is a quick way to get nice printed errors and nice
// example code until then.
pub use ::anyhow;
pub use anyhow::{anyhow, Error};
