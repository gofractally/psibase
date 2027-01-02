//! The library of psibase.
//!
//! The SDK is a part of this library, named by a compile switch. Built with
//! `--cfg psibase_sdk` the library holds what a service or a plugin links:
//! the calls of the host, the types they carry, and the interfaces of the
//! services every chain boots with. With `--cfg psibase_sdk_tester` as well
//! it also holds the chain a test of a service runs on. Built with neither,
//! the library is whole.
//!
//! `sdk/guest.txt` (beside `Cargo.toml`) lists both parts, and
//! `tools/check-guest-sdk.py` holds the list to the marks in this file and
//! in `services/mod.rs`, and names each part by a digest of its sources.

mod account_number;
mod action_template;
mod actions;
pub mod app_deploy;
pub mod app_folder;
pub mod app_profile;
mod block;
mod block_id;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
mod block_store;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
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
mod record_keys;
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
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub mod tester;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub mod tester_raw;
mod time;
mod to_key;
mod trace;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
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
pub use block::*;
pub use block_id::*;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub use block_store::*;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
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
pub use record_keys::*;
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
pub use services::packages::{Meta, PackageExport, PackageRef};
pub use sha256::*;
#[cfg(not(target_family = "wasm"))]
pub use site_files::{files_stored, files_tiers};
pub use site_files::{publish_actions, remove_site_actions, SitePlan, UploadSize, SITE_TIER};
pub use table::*;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
pub use tester::*;
pub use time::*;
pub use to_key::*;
pub use trace::*;
#[cfg(any(not(psibase_sdk), psibase_sdk_tester))]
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

#[cfg(doctest)]
enum HeldToItsInterface {
    /// ```no_run
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AsTheInterfaceDeclares,

    /// ```compile_fail,E0046
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    /// }
    ///
    /// fn main() {}
    /// ```
    AnActionMissing,

    /// ```compile_fail,E0407
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    ///
    ///     #[action]
    ///     fn put(owner: u64) {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AnActionTooMany,

    /// ```compile_fail,E0053
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u32) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AParameterOfAnotherType,

    /// ```compile_fail,E0026
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, count: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AParameterOfAnotherName,

    /// ```compile_fail,E0080
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(n: u64, owner: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    ParametersInAnotherOrder,

    /// ```compile_fail,E0053
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u32 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AnotherResult,

    /// ```compile_fail,E0080
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     #[psio(positional)]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept-here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    APositionalActionWithParameters,

    /// ```compile_fail,E0080
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service(name = "kept_here", interface = "crate::interface")]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    AnotherName,

    /// ```no_run
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service_tables(service = "crate::interface::SERVICE")]
    /// mod tables {}
    ///
    /// #[psibase::service(
    ///     name = "kept-here",
    ///     interface = "crate::interface",
    ///     tables = "crate::tables"
    /// )]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    WithItsTables,

    /// ```compile_fail,E0080
    /// #[psibase::service(name = "kept-here", dispatch = false, gql = false)]
    /// pub mod interface {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// #[psibase::service_tables(service = "psibase::services::accounts::SERVICE")]
    /// mod tables {}
    ///
    /// #[psibase::service(
    ///     name = "kept-here",
    ///     interface = "crate::interface",
    ///     tables = "crate::tables"
    /// )]
    /// mod implementation {
    ///     #[action]
    ///     fn get(owner: u64, n: u64) -> u64 {
    ///         unimplemented!()
    ///     }
    /// }
    ///
    /// fn main() {}
    /// ```
    TablesOfAnotherAccount,
}
