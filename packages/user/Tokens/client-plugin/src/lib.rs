//! The token wallet's client plugin: `tokens`'s `/client/client-plugin.wasm`.
//!
//! The app's whole client side, the same bytes under any client (a
//! browser's supervisor, `psicl`): the user's holdings as tables kept
//! current by the service's events, the reads a view shows, and the
//! commands a user gives. A view draws and asks; it holds no logic.
//!
//! - [`state`]: the tables, and keeping them current. One query on the
//!   node's event socket is answered at a block and followed by the
//!   service's events; `logic` folds them into a `View`, and what
//!   changed is written to the tables and told to the views.
//! - [`plugin`]: the methods of the interface (`tokens-client-api`).
//! - [`named`]: the accounts of a live query's answer by their names,
//!   from one table of which members are accounts.
//! - [`own_list`]: what a person made of their list of tokens on this
//!   device (their own names for tokens, their order, the groups by
//!   issuer), kept by the host and never on chain.
//! - [`callers`]: who may call each of them (the wallet's own view,
//!   another app's plugin for its own page, anyone), checked for every
//!   message before its method runs.
//! - [`show`]: the wallet's words (amounts, sentences, rows, liveness,
//!   links), and [`ticket`]: its forms. Both are functions of what they
//!   are given, with no host, so that every view says the same and
//!   `tests/view-cases.json` can write it down.
//!
//! What needs no host is `logic.rs`. The legacy plugin's crate
//! (`../plugin`) includes it by path from here, with `errors.rs` and
//! `standing.rs`, so that there is one copy of the query text, the
//! parsing and the fold.

pub mod errors;
pub mod logic;
/// The tests of `logic`. Declared here and not in `logic.rs`, which the
/// legacy plugin's crate includes by path: they are this crate's alone.
#[cfg(test)]
#[path = "logic/tests.rs"]
mod logic_tests;
/// The rules of a standing permission.
pub mod standing;

pub mod callers;
#[cfg(feature = "audit-faults")]
pub mod faults;
pub mod live;
pub mod named;
pub mod names;
pub mod own_list;
pub mod pages;
pub mod picture;
pub mod plugin;
pub mod show;
pub mod state;
pub mod ticket;

pub use tokens_client_api as api;

/// The most rows one list returns: the query service's, for its paging
/// (`picture`, which includes that module by path).
pub const MAX_IDS: usize = logic::MAX_IDS;

impl From<errors::ErrorType> for psibase_client_plugin::Error {
    fn from(error: errors::ErrorType) -> Self {
        psibase_client_plugin::Error::new(error.to_string())
    }
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 6,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [state::Token, state::Balance, state::Waiting, state::HeldRow, state::Sync, state::RequestRow, state::Watched,
        state::Issued, state::StandingRow, state::Reader, state::Asked, state::SubName, state::StandingTo, state::Approved,
        own_list::OwnList],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        // (The host's switch: say what is answered from the picture.)
        if let Some(taken) = client_picture::host_message(&m) {
            return taken;
        }
        // Who may call it, by the broker's stamps, before anything of
        // the message is read: each method's class is in `callers`.
        callers::check(&m.method)?;
        api::api_dispatch(&plugin::Tokens, &m.method, &m.body).await
    },
}
