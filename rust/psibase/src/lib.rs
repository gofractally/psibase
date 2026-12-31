mod account_number;
mod action_template;
mod actions;
pub mod app_deploy;
pub mod app_folder;
pub mod app_profile;
mod auth;
mod block;
mod block_id;
mod block_store;
mod boot;
mod checkers;
mod claims;
#[cfg(not(target_family = "wasm"))]
pub mod cli;
mod code_store;
mod crypto;
mod db;
mod depgraph;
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
pub mod refusal;
#[cfg(not(target_family = "wasm"))]
mod rpc;
mod scan_result;
mod schema;
pub mod secret_text;
pub mod semver;
mod serve_http;
mod service;
mod service_entry;
pub mod services;
mod sha256;
mod site_files;
pub mod snapshot;
mod table;
pub mod tester;
pub mod tester_raw;
mod time;
mod to_key;
mod trace;
mod transaction_builder;
mod transaction_tree;
mod trust;
mod ui_events;
mod verifier;
mod web_services;
mod wif;

pub use account_number::*;
pub use action_template::*;
pub use actions::*;
pub use auth::*;
pub use block::*;
pub use block_id::*;
pub use block_store::*;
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
pub use tester::*;
pub use time::*;
pub use to_key::*;
pub use trace::*;
pub use transaction_builder::*;
pub use transaction_tree::*;
pub use ui_events::*;
pub use verifier::*;
pub use web_services::*;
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
