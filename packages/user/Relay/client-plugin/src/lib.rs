//! The relay app's client plugin: `relay`'s `/client-plugin.wasm`
//! (gofractally/psibase#2448). See `api` for what it can and cannot tell.
//!
//! WHAT IT ASKS: its own service, by query through the host (`relay+1`):
//! this chain's id, the channels it holds, how many messages it has sent
//! to a chain, and whether a message was delivered on a channel. Nothing
//! else: a client plugin can ask no other service and no other chain.
//! It keeps nothing, and submits nothing.

pub use relay_client_api as api;

mod query;

use api::{state, ApiHandler, Carried};
use psibase_client_plugin::{host, Error, Result};

struct Relay;

/// A chain id as it is compared: 64 hex digits, lower case.
fn chain_of(text: &str) -> Result<String> {
    let text = text.trim().to_lowercase();
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(text)
    } else {
        Err(Error::new("a chain is named by its id: 64 hex digits"))
    }
}

/// The words `carry` fails with: this page cannot carry, and what does.
pub fn cannot_carry(channel: &query::Channel, user: &str) -> String {
    let from = channel.endpoints.first().cloned().unwrap_or_else(|| "<the address of a node of the sending chain>".to_string());
    let account = if user.is_empty() { "<your account>" } else { user };
    format!(
        "This page cannot carry a message yet: its proof is on the other chain, which a page cannot ask. \
         The carrier program can: carry {from} <the address of this network> --as {account} --channel {} --once",
        channel.channel
    )
}

impl ApiHandler for Relay {
    async fn carried(&self, from_chain: String, to_chain: String, seq: u64) -> Result<Carried> {
        let (from, to) = (chain_of(&from_chain)?, chain_of(&to_chain)?);
        let here = query::chain_id().await?;
        if from == to {
            return Err(Error::new("a message goes from one chain to another"));
        }
        let said = |state: &str| Carried { state: state.to_string(), ..Carried::default() };
        if to == here {
            // THE RECEIVING CHAIN: received on the channel it accepts for
            // that chain, or not. Nothing of the sending chain is known.
            let channel = query::channel_of(&from).await?;
            return Ok(said(if query::delivered(&channel.channel, seq).await? { state::RECEIVED } else { state::NOT_RECEIVED }));
        }
        if from == here {
            // THE SENDING CHAIN: sent, or not. Whether it arrived is the
            // other chain's to say.
            return Ok(said(if seq < query::sent(&to).await? { state::SENT } else { state::NOT_SENT }));
        }
        Err(Error::new("neither of those chains is this one: this page can say nothing of a message between two other chains"))
    }

    async fn carry(&self, from_chain: String, seq: u64) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let channel = query::channel_of(&from).await?;
        // A message already delivered is not an error.
        if query::delivered(&channel.channel, seq).await? {
            return Ok(());
        }
        Err(Error::new(cannot_carry(&channel, &host::user())))
    }
}

struct App;
impl api::app::ApiHandler for App {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::app::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Relay, &m.method, &m.body).await {
            Err(e) if e.is_unknown_method() => api::app::api_dispatch(&App, &m.method, &m.body).await,
            answered => answered,
        }
    },
}
