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
//! - `wasm` (only when built for wasm32): the same two behind a small C
//!   interface, as `supervisor.wasm`, for a host that is not Rust.
//! - `table_wire` (with `wasm`, and under test): a plugin's table calls and
//!   their answers as that host is handed them and hands them back, packed.
//! - `table_bounds`: the mosts a plugin's table call is held to by
//!   [`broker`], and so on every host, before any host is handed it.
//! - [`send_bounds`]: the mosts of what a module sends, which every host's
//!   `send` asks before it copies an envelope out of the module's memory.
//! - [`show`]: a chain of requests that only reads, and the one table of
//!   the host calls it is refused by [`broker`], and so on every host.
//!
//! `psicl` links this natively. A browser's supervisor instantiates the
//! wasm build: the same policy code on every host.

pub mod broker;
pub mod live;
pub mod reflect;
pub mod send_bounds;
pub mod show;
mod table_bounds;
#[cfg(any(target_arch = "wasm32", test))]
mod table_wire;

/// One line in a client plugin's tests that holds its page's types to the
/// plugin's interface:
///
/// ```ignore
/// psibase_broker::page_types!("favor", favor_client_plugin::__schema, "../ui/src/plugin.gen.ts");
/// ```
///
/// It is one test: the file (a path from the crate's own folder) is what
/// [`reflect::typescript`] writes for the crate's packed schema, so a
/// change of the interface fails here until the file is written again
/// ([`reflect::hold_page_types`]), and the page that takes its types from
/// the file then stops building at every call that no longer fits.
/// (Attributes written first are the test's; the service is written as
/// its name in quotes, which is what tells it from an attribute.)
#[macro_export]
macro_rules! page_types {
    ($(#[$attribute:meta])* $service:literal, $schema:path, $file:expr) => {
        #[test]
        $(#[$attribute])*
        fn the_pages_types_are_the_interface_this_plugin_has() {
            let file = ::std::path::Path::new(::core::env!("CARGO_MANIFEST_DIR")).join($file);
            if let ::core::result::Result::Err(why) =
                $crate::reflect::hold_page_types($service, &$schema(), &file)
            {
                ::core::panic!("{why:#}");
            }
        }
    };
}
#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use broker::{
    not_now, valid_app, Broker, HostCall, Joined, Kind, ModuleIo, Outside, Presentation, Submit,
    SubmitCall, TxAction, VaultCall, Verifiers,
};
