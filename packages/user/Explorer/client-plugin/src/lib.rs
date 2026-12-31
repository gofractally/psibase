pub use explorer_client_api as api;

pub mod chain;
pub mod live;
pub mod service;

use api::ApiHandler;
use psibase_client_plugin::{live::Live, Result};

struct Explorer;

impl ApiHandler for Explorer {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        live::serve(query).await
    }

    async fn read(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        live::read_once(query).await
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Explorer, &m.method, &m.body).await },
}
