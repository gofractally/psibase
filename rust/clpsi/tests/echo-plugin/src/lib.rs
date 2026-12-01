//! A client plugin that does nothing useful, for clpsi's tests. Built for
//! `wasm32-unknown-unknown` it imports only `psi.send`, `psi.log` and
//! `psi.now_ms`: the four-function interface with nothing else.

use psibase_client_plugin as pcp;
use pcp::{host, interface, table, Notify, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Who {
    pub user: String,
    pub service: String,
    pub chain: String,
    pub sender: String,
    pub origin: String,
}

/// Kept by the host, on this device: how often `count` was called.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counter {
    pub name: String,
    pub count: u64,
}
table!(Counter, persistent, String, |row| row.name.clone());

interface! {
    pub trait Api = "echo" {
        /// The text back.
        fn echo(text: String) -> String;
        /// Who is signed in, what this plugin is called here, and who asks.
        fn who() -> Who;
        /// Asks the client plugin of the service `to` who is asking it.
        fn relay(to: String) -> Who;
        /// One more than the last time, across starts of the program.
        fn count(name: String) -> u64;
        fn fail(why: String);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "echo.events" {
            fn echoed(text: String, times: u32);
        }
    }
}

struct Echo;

impl ApiHandler for Echo {
    async fn echo(&self, text: String) -> Result<String> {
        events::api::Proxy(Notify::views()).echoed(text.clone(), 1);
        Ok(text)
    }
    async fn who(&self) -> Result<Who> {
        Ok(Who {
            user: host::user(),
            service: host::service(),
            chain: host::chain(),
            sender: host::sender(),
            origin: host::origin(),
        })
    }
    async fn relay(&self, to: String) -> Result<Who> {
        api::Proxy(Remote::to(to)).who().await
    }
    async fn count(&self, name: String) -> Result<u64> {
        let table = Table::<Counter>::new();
        loop {
            let old = table.get(&name).await?;
            let new = Counter { name: name.clone(), count: old.as_ref().map_or(0, |c| c.count) + 1 };
            // Another call may have counted while this one waited for the host.
            if table.put_if(&new, old.as_ref()).await? {
                return Ok(new.count);
            }
        }
    }
    async fn fail(&self, why: String) -> Result<()> {
        Err(why.into())
    }
}

pcp::export! {
    interfaces: [api::Tag, events::api::Tag],
    tables: [Counter],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Echo, &m.method, &m.body).await },
}
