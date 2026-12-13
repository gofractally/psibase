//! Files at a host: `api::hosts` says what; the shared `xfiles-client`
//! is how; WHO MAY CALL is here: the Files app's own page, and nobody else.

pub use xfiles_client::SESSION_MS;

// (`files`: the account's files at a host through this plugin's own store; the page contacts no host.)
xfiles_client::hosts_handler!(pub Hosts, crate::api::hosts::ApiHandler, files);
