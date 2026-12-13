mod account_number;
pub mod app_folder;
pub mod app_profile;
mod action_template;
mod actions;
mod auth;
mod block;
mod block_id;
mod block_store;
mod boot;
#[cfg(not(target_family = "wasm"))]
pub mod cli;
mod crypto;
mod db;
mod depgraph;
mod flags;
mod graph_ql;
mod history_event;
mod index_event;
mod http;
mod ip_text;
mod kv_merkle;
pub mod image_content_type;
#[cfg(not(target_family = "wasm"))]
mod local_socket;
pub mod memo;
mod merkle;
mod method_number;
pub mod native;
pub mod native_raw;
mod native_tables;
mod package;
mod plugin_error;
#[cfg(not(target_family = "wasm"))]
mod rpc;
mod scan_result;
mod schema;
pub mod semver;
mod serve_http;
mod service;
mod service_entry;
mod site_files;
/// The format of the Files app (`ipfs`): content ids, file trees, folders.
/// THE SAME SOURCE FILE as the crate `ipfs-core` (`packages/user/Ipfs/core`),
/// taken by path and not as a dependency: a package's site is chunked and
/// named here exactly as the store does it (`site_files.rs`), and every
/// workspace that builds this crate keeps its lock file as it is.
#[path = "../../../packages/user/Ipfs/core/src/lib.rs"]
pub mod files_format;
pub mod services;
mod sha256;
pub mod snapshot;
mod table;
pub mod tester;
pub mod tester_raw;
mod time;
mod to_key;
mod trace;
mod transaction_builder;
mod trust;
mod verifier;
mod wif;
mod web_services;

pub use account_number::*;
pub use action_template::*;
pub use actions::*;
pub use auth::*;
pub use block::*;
pub use block_id::*;
pub use block_store::*;
pub use scan_result::*;
pub use boot::*;
pub use crypto::*;
pub use db::*;
pub use depgraph::*;
pub use flags::*;
pub use graph_ql::*;
pub use history_event::*;
pub use index_event::*;
pub use http::*;
pub use kv_merkle::*;
#[cfg(not(target_family = "wasm"))]
pub use local_socket::*;
pub use memo::*;
pub use merkle::*;
pub use method_number::*;
pub use native::*;
pub use native_tables::*;
pub use package::*;
pub use paste;
#[cfg(not(target_family = "wasm"))]
pub use rpc::*;
pub use schema::*;
pub use semver::*;
pub use serve_http::*;
pub use service::*;
pub use service_entry::*;
#[cfg(not(target_family = "wasm"))]
pub use site_files::{files_stored, files_tiers};
pub use site_files::{remove_site_action, SitePlan, UploadSize, SITE_TIER};
pub use sha256::*;
pub use table::*;
pub use tester::*;
pub use time::*;
pub use to_key::*;
pub use trace::*;
pub use transaction_builder::*;
pub use verifier::*;
pub use wif::*;
pub use web_services::*;


// For what the service macro generates into crates that do not name `psio`
// in their manifest (`#[psio::interface(crate = "psibase::psio")]`).
pub use psio;
pub use psibase_macros::*;

// Re-export these to simplify use of the `trust` macro
pub use indoc;
pub use lazy_static;

// TODO: decide on an error type. Reexporting anyhow
// and using it as a return type of library functions
// is a quick way to get nice printed errors and nice
// example code until then.
pub use ::anyhow;
pub use anyhow::{anyhow, Error};
