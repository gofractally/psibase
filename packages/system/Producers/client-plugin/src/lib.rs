//! The producers' client plugin: `producers`'s
//! `/client/client-plugin.wasm` (gofractally/psibase#2484). See the
//! interface (`producers-client-api`).
//!
//! NOT BUILT YET: every method answers "not built". What is here is what
//! the tests beside this crate are written against: the interface, the
//! schema a query is prepared against ([`query`], with the query
//! service's own records, [`views`]), the plugin's own four queries of
//! the service ([`fill`]) and what a picture is ([`picture`]).

pub use producers_client_api as api;

/// The records of the query service's schema, declared once, there.
/// (Their members have the names the schema gives them.)
#[allow(non_snake_case)]
#[path = "../../query-service/src/views.rs"]
pub mod views;

pub mod fill;
pub mod picture;
pub mod query;

use api::ApiHandler;
use psibase_client_plugin::{live::Live, Error, Result};

struct Producers;

fn not_built<T>() -> Result<T> {
    Err(Error::new("not built"))
}

impl ApiHandler for Producers {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn live(&self, _query: Vec<u8>) -> Result<Live> {
        not_built()
    }

    async fn read(&self, _query: Vec<u8>) -> Result<Vec<u8>> {
        not_built()
    }

    async fn register(&self, _endpoint: String, _claim: Vec<u8>, _proof: Vec<u8>) -> Result<()> {
        not_built()
    }

    async fn leave(&self) -> Result<()> {
        not_built()
    }

    async fn take_key(&self) -> Result<()> {
        not_built()
    }

    async fn set_card(&self, _card: Vec<u8>) -> Result<()> {
        not_built()
    }

    async fn propose(&self, _change: Vec<u8>) -> Result<Option<u32>> {
        not_built()
    }

    async fn vote(&self, _id: u32, _vote: u8) -> Result<()> {
        not_built()
    }

    async fn withdraw(&self, _id: u32) -> Result<()> {
        not_built()
    }

    async fn name_release(&self, _release: Vec<u8>) -> Result<Vec<u8>> {
        not_built()
    }
}

/// The plugin as a newly loaded module has it: what a RELOAD does to its
/// memory. For a test that starts the plugin more than once in one
/// program.
#[doc(hidden)]
pub fn as_new() {
    picture::as_new();
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        // (The host's switch: say what is answered from the picture.)
        if let Some(taken) = client_picture::host_message(&m) {
            return taken;
        }
        api::api_dispatch(&Producers, &m.method, &m.body).await
    },
}
