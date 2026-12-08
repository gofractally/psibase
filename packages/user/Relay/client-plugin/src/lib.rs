//! The relay app's client plugin: `relay`'s `/client-plugin.wasm`
//! (gofractally/psibase#2448). See `api` for its interface.
//!
//! WHAT IT ASKS, AND OF WHOM.
//! - Its own service on this chain, by query through the host
//!   (`relay+1`, module `query`): this chain's id, its channels, what was
//!   sent, what was delivered and taken, how full an inbox is.
//! - THE OTHER CHAIN, through the host's `outside` call (module `other`):
//!   the two hosts `relay.<root>` and `merkle.<root>` of the provider the
//!   user entered for that chain. The host lets a request through only to
//!   a host on the user's own list for (the app whose page asks, relay,
//!   the host).
//!
//! WHAT IT KEEPS: the providers, on this device (`Provider`). Nothing
//! else. relay on the chain keeps no address of any chain.
//!
//! WHAT IT SUBMITS: relay's own actions (`register`, `checkpoint`,
//! `deliver`), each with its claim as an argument, in one transaction
//! the user is shown; the transaction's evidence is each claim's 32-byte
//! digest with the claim and its proof beside it. Never an action of the
//! service a message is for.

pub use relay_client_api as api;

mod other;
mod query;

use api::{failure, state, ApiHandler, Carried};
use psibase_client_plugin::{host, kind, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

struct Relay;

/// A PROVIDER OF A CHAIN, as the user entered it: for the pages of one
/// app, the root host of a network that runs the chain.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Provider {
    /// The app whose page entered it, and whose pages use it.
    pub app: String,
    /// The chain's id, hex.
    pub chain: String,
    pub root: String,
}
table!(Provider, persistent, (String, String), |row| (row.app.clone(), row.chain.clone()));

/// A chain id as it is compared: 64 hex digits, lower case.
fn chain_of(text: &str) -> Result<String> {
    let text = text.trim().to_lowercase();
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(text)
    } else {
        Err(Error::new("a chain is named by its id: 64 hex digits"))
    }
}

/// The provider entered for `chain`, for pages of the app that asks.
async fn provider_of(chain: &str) -> Result<Option<String>> {
    Ok(Table::<Provider>::new().get(&(host::origin(), chain.to_string())).await?.map(|row| row.root))
}

fn no_provider(chain: &str) -> Error {
    Error::of(failure::NO_PROVIDER, format!("no provider of chain {chain} is entered: enter the host of a network that runs it"))
}

fn said(state: &str) -> Carried {
    Carried { state: state.to_string(), ..Carried::default() }
}

/// Asked on the receiving chain.
async fn carried_here(from: &str, here: &str, seq: u64) -> Result<Carried> {
    // What this chain holds comes first, and is this chain's word.
    let channel = query::channel_if(from).await?;
    if let Some(channel) = &channel {
        let message = query::message_at(&channel.channel, seq).await?;
        match message.state.as_str() {
            "waiting" => return Ok(Carried { state: state::DELIVERED.to_string(), ready_at_block: 0, from_service: message.from_service, payload: message.payload }),
            "taken" => return Ok(said(state::TAKEN)),
            _ => {}
        }
    }
    // Not delivered here. The rest is the sending chain's to say.
    let Some(root) = provider_of(from).await? else {
        return Ok(said(state::NOT_RECEIVED));
    };
    if seq >= other::sent(&root, from, here).await? {
        return Ok(said(state::NOT_SENT));
    }
    let proven = other::proven(&root, from, here, seq, channel.map_or(0, |channel| channel.changes)).await?;
    let (from_service, payload) = proven.message.as_ref().map(|(_, message)| (message.fromService.to_string(), message.payload.clone())).unwrap_or_default();
    Ok(if proven.ready() {
        Carried { state: state::READY.to_string(), ready_at_block: 0, from_service, payload }
    } else {
        Carried { state: state::WAITING.to_string(), ready_at_block: proven.checkpoint, from_service, payload }
    })
}

/// Asked on the sending chain.
async fn carried_there(here: &str, to: &str, seq: u64) -> Result<Carried> {
    if seq >= query::sent(to).await? {
        return Ok(said(state::NOT_SENT));
    }
    let Some(root) = provider_of(to).await? else {
        return Ok(said(state::SENT));
    };
    Ok(said(match other::arrived(&root, to, here, seq).await?.as_deref() {
        Some("waiting") => state::DELIVERED,
        Some("taken") => state::TAKEN,
        _ => state::SENT,
    }))
}

fn inbox_full(service: &str, waiting: u64, limit: u64) -> Error {
    Error::of(failure::INBOX_FULL, format!("the receiver's inbox is full: {waiting} waiting of limit {limit} (the service {service})"))
}

impl ApiHandler for Relay {
    async fn waiting(&self, channel: String, first: u64) -> Result<api::Waiting> {
        let channel = chain_of(&channel).map_err(|_| Error::new("a channel is named by its id: 64 hex digits"))?;
        // WHOSE INBOX: the app whose plugin calls, by the broker's word.
        // Nothing the caller says names a service.
        // (`<app>` for an app's plugin, `<app>/view` for one of its views.)
        let sender = host::sender();
        let caller = sender.split('/').next().unwrap_or_default();
        if caller.is_empty() || caller == "host" {
            return Err(Error::new("an inbox is asked for by the app it is for"));
        }
        query::inbox_of(&channel, caller, first).await
    }

    async fn carried(&self, from_chain: String, to_chain: String, seq: u64) -> Result<Carried> {
        let (from, to) = (chain_of(&from_chain)?, chain_of(&to_chain)?);
        let here = query::chain_id().await?;
        if from == to {
            return Err(Error::new("a message goes from one chain to another"));
        }
        if to == here {
            return carried_here(&from, &here, seq).await;
        }
        if from == here {
            return carried_there(&here, &to, seq).await;
        }
        Err(Error::new("neither of those chains is this one: this page can say nothing of a message between two other chains"))
    }

    async fn carry(&self, from_chain: String, seq: u64) -> Result<()> {
        let from = chain_of(&from_chain)?;
        let here = query::chain_id().await?;
        if from == here {
            return Err(Error::new("a message goes from one chain to another"));
        }
        let channel = query::channel_if(&from).await?;
        // A message already delivered is not an error, and needs nobody.
        if let Some(channel) = &channel {
            if query::delivered(&channel.channel, seq).await? {
                return Ok(());
            }
        }
        let root = provider_of(&from).await?.ok_or_else(|| no_provider(&from))?;
        if seq >= other::sent(&root, &from, &here).await? {
            return Err(Error::of(failure::NOT_READY, "that message has not been sent"));
        }

        let mut tx = host::transaction();
        let verify = relay_core::VERIFY_RELAY.to_string();
        // A CHAIN THIS CHAIN HAS NO CHANNEL FOR is registered first, in
        // the same transaction, with the proof that its producers descend
        // from its chain id. The channel's id is the hash of the chain id
        // and that consensus: what `register` returns.
        let (channel, changes, new) = match channel {
            Some(channel) => (channel.channel, channel.changes, false),
            None => {
                let (descent, evidence) = other::descent(&root, &from).await?;
                let made = (relay_core::hex(&relay_core::channel_id(&descent.chain, &descent.consensus)), descent.changes, true);
                tx.evidence(verify.clone(), evidence.digest, evidence.proof);
                tx.add("register", psio::to_pssz(&(descent.chain, format!("chain {}", &from[..8]), descent)));
                made
            }
        };
        let channel_id = relay_core::unhex32(&channel).ok_or_else(|| Error::new("the relay service's answer leaves out a channel's id"))?;

        let proven = other::proven(&root, &from, &here, seq, changes).await?;
        let (Some((carried, message)), Some((events_claim, events)), true) = (proven.message.clone(), proven.events.clone(), proven.ready()) else {
            return Err(Error::of(
                failure::NOT_READY,
                match proven.checkpoint {
                    0 => "that message cannot be proven yet".to_string(),
                    block => format!("that message can be carried once block {block} of its chain is final (now: {})", proven.irreversible),
                },
            ));
        };
        // A FULL INBOX: asked before the user pays for a delivery that
        // would be left out.
        let service = message.toService.to_string();
        if !new {
            let (waiting, limit) = query::inbox(&channel, &service).await?;
            if waiting >= limit {
                return Err(inbox_full(&service, waiting, limit));
            }
        }
        if new || !query::has_checkpoint(&from, &channel, proven.checkpoint).await? {
            let (claim, evidence) = other::checkpoint(&root, &from, proven.checkpoint, changes).await?;
            tx.evidence(verify.clone(), evidence.digest, evidence.proof);
            tx.add("checkpoint", psio::to_pssz(&(channel_id, claim)));
        }
        tx.evidence(verify, events.digest, events.proof);
        tx.add("deliver", psio::to_pssz(&(channel_id, events_claim, vec![carried])));
        // A CARRY THAT ALSO REGISTERS says so, in the client's own
        // question, before anything is signed.
        if new {
            let question = host::Question {
                title: "Receive from a chain that is new here".to_string(),
                text: format!("Receiving this message also adds chain {from} to this chain's list of chains it can hear from. It trusts nobody by that."),
                choices: vec!["Add the chain and receive".to_string(), "Cancel".to_string()],
            };
            if host::ask(question).await? != 0 {
                return Err(Error::of(kind::DECLINED, "the chain was not added, and nothing was received"));
            }
        }
        tx.submit().await?;

        // WHAT BECAME OF IT. The host says the transaction was applied,
        // not what `deliver` answered: so this chain is asked. Applied
        // and not delivered: the inbox filled meanwhile, and `deliver`
        // left the message out.
        if query::delivered(&channel, seq).await? {
            return Ok(());
        }
        let (waiting, limit) = query::inbox(&channel, &service).await?;
        Err(inbox_full(&service, waiting, limit))
    }

    async fn provider(&self, chain: String) -> Result<String> {
        Ok(provider_of(&chain_of(&chain)?).await?.unwrap_or_default())
    }

    async fn set_provider(&self, chain: String, root: String) -> Result<()> {
        let chain = chain_of(&chain)?;
        let app = host::origin();
        if app.is_empty() {
            return Err(Error::new("a provider is entered from a page"));
        }
        let providers = Table::<Provider>::new();
        if root.trim().is_empty() {
            return providers.erase(&(app, chain)).await;
        }
        let root = other::root_of(&root)?;
        providers.put(&Provider { app, chain, root }).await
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
    tables: [Provider],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Relay, &m.method, &m.body).await {
            Err(e) if e.is_unknown_method() => api::app::api_dispatch(&App, &m.method, &m.body).await,
            answered => answered,
        }
    },
}
