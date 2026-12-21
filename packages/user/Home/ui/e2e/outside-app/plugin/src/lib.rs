//! THE CLIENT PLUGIN OF THE APP OF HOME'S NODE WALK OF "AN APP ASKS ABOUT
//! AN OUTSIDE HOST" (`../../outside-hosts-node.mjs`): an app whose page
//! asks Home whether it may contact a server, and whose plugin then makes
//! the request (packages/user/Supervisor/OUTSIDE-HOSTS.md).
//!
//! Its one method is the `outside` of clpsi's test plugin
//! (rust/clpsi/tests/echo-plugin), by itself: one GET through the host,
//! and what came of it. A failure is answered as a value, with its KIND
//! beside the host's words, so that the page shows which of the host's
//! refusals it was (`not-allowed`, `host`, `not-signed-in`).
//!
//! It keeps nothing on the device and is in no package but the walk's own.

use pcp::{host, interface, Result};
use psibase_client_plugin as pcp;

interface! {
    pub trait Api = "outside-walk" {
        /// One GET of `path` at `host` (`host::outside`). Where the outside
        /// host answered: true, its status, and its body as text. Where
        /// the request was not made, or failed: false, the failure's kind,
        /// and the host's words.
        fn outside(host: String, path: String) -> (bool, String, String);
    }
}

struct OutsideWalk;

impl ApiHandler for OutsideWalk {
    async fn outside(&self, host: String, path: String) -> Result<(bool, String, String)> {
        let request = host::OutsideRequest {
            method: "GET".to_string(),
            path,
            content_type: String::new(),
            body: Vec::new(),
        };
        match host::outside(host, request).await {
            Ok(answer) => Ok((
                true,
                answer.status.to_string(),
                String::from_utf8_lossy(&answer.body).into_owned(),
            )),
            Err(error) => Ok((false, error.kind().to_string(), error.text().to_string())),
        }
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&OutsideWalk, &m.method, &m.body).await },
}
