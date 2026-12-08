//! THE HOST'S `outside` CALL (gofractally/psibase#2456): the one way a
//! plugin reaches another network, and only a host on the user's own
//! list for (the app whose page asks, this plugin's app, the host).
//!
//! The contract is `packages/user/Supervisor/OUTSIDE-HOSTS.md`, "The
//! call". It is declared here, as that page has it, until the plugin
//! library (`psibase_client_plugin::host`) carries it: then this module
//! is that one's and nothing else changes.

use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::{interface, Remote, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutsideRequest {
    /// "GET" or "POST".
    pub method: String,
    /// Begins with "/", query included; no fragment.
    pub path: String,
    /// Of the body; empty with no body.
    pub content_type: String,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutsideResponse {
    pub status: u16,
    pub content_type: String,
    /// At most 1 MiB; more is a refusal, not a cut.
    pub body: Vec<u8>,
}

interface! {
    pub trait Api = "host" {
        /// `https://<host><path>`. `host` is a DNS name, optionally
        /// `:port`, lower case, matched exactly as the user's list has it.
        fn outside(host: String, request: OutsideRequest) -> OutsideResponse;
    }
}

/// A GET of `path` at `host`. (A GET with no header of ours needs no
/// preflight; a psibase node answers a query in the address.)
pub async fn get(host: &str, path: String) -> Result<OutsideResponse> {
    // The host gives the exchange 20 seconds; the wait here is a little
    // longer, so that the host's own words are what comes back.
    api::Proxy(Remote::new(HOST).timeout(30_000)).outside(host.to_string(), OutsideRequest { method: "GET".to_string(), path, content_type: String::new(), body: Vec::new() }).await
}
