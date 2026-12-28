//! The broker of client plugins and views: the policy every host shares.
//!
//! - [`broker`]: who may talk to whom, instances and requests, origin,
//!   timeouts, transactions across plugins, when the user is asked. No I/O:
//!   modules are behind a trait, the host's services are calls handed to
//!   whoever drives it.
//! - [`reflect`]: a module's schema read back: its methods called with JSON
//!   arguments, its results and events as JSON, its interface as text or as
//!   TypeScript.
//! - [`live`]: a live query asked from outside any module (a page), with
//!   its query and its answers as bytes.
//! - [`places`]: the bytes places of what a module hands a page, found by
//!   its schema, and the guard that none of them reaches a page as text
//!   when the page takes byte values in kind.
//! - `wasm` (only when built for wasm32): the same two behind a small C
//!   interface, as `supervisor.wasm`, for a host that is not Rust.
//!
//! `clpsi` links this natively. A browser's supervisor instantiates the
//! wasm build: the same policy code on every host.

pub mod broker;
pub mod live;
pub mod places;
pub mod reflect;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use broker::{
    not_now, valid_app, Broker, HostCall, Kind, ModuleIo, Outside, Presentation, Submit, TxAction,
    VaultCall,
};
