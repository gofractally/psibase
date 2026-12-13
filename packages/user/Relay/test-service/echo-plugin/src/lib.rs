//! The test service rly-echo's client plugin (gofractally/psibase#2448):
//! THE EXAMPLE OF A RECEIVING APP'S PLUGIN.
//!
//! `receive` opens a transaction of rly-echo's own, asks the relay app's
//! plugin to prove the message into it (`relay.carrier.prove_into`: the
//! relay plugin fetches the claims and proofs and attaches the evidence,
//! in relay's name), adds rly-echo's own `receive` with what came back
//! and the body, and submits. Every action of the transaction is
//! rly-echo's; the evidence is relay's.

use psibase_client_plugin::{host, interface, Error, Remote, Result};
use relay_client_api as carrier;
use relay_core::{CheckpointClaim, EventsClaim, Record};

interface! {
    pub trait Api = "rly-echo" {
        /// Receives message `seq` from `from_chain` on the chain the
        /// caller is on. `body`: the message's body, which the caller
        /// has (relay has only its hash). Answers what the relay plugin
        /// said of the message: `ready` when it was received.
        fn receive(from_chain: String, seq: u64, body: Vec<u8>) -> String;
        /// Enters, at the relay app's plugin, the provider of `chain`
        /// that this app's pages use (the relay plugin keeps a provider
        /// for the app whose page asks, so it is asked from here).
        fn set_provider(chain: String, root: String);
        fn login(user: String, service: String, chain: String);
    }
}

struct Echo;

impl ApiHandler for Echo {
    async fn receive(&self, from_chain: String, seq: u64, body: Vec<u8>) -> Result<String> {
        let tx = host::open_transaction().await?;
        let proven = carrier::api::Proxy(Remote::new(carrier::SERVICE))
            .prove_into(
                tx.handle(),
                relay_core::unhex(&from_chain).unwrap_or_default(),
                seq,
                None,
            )
            .await?;
        if proven.state != carrier::state::READY {
            tx.drop().await?;
            return Ok(proven.state);
        }
        let read = |what: &str| Error::new(format!("the relay plugin's answer has no {what}"));
        let channel: [u8; 32] = proven
            .channel
            .as_slice()
            .try_into()
            .map_err(|_| read("channel"))?;
        let checkpoint: Option<CheckpointClaim> = proven
            .checkpoint
            .map(|bytes| psio::from_pssz(&bytes))
            .transpose()
            .map_err(|_| read("checkpoint claim"))?;
        let events: EventsClaim =
            psio::from_pssz(&proven.events).map_err(|_| read("events claim"))?;
        let record: Record = psio::from_pssz(&proven.record).map_err(|_| read("record"))?;
        tx.add(
            "receive",
            psio::to_pssz(&(channel, checkpoint, events, record, body)),
        )
        .await?;
        tx.submit().await?;
        Ok(proven.state)
    }

    async fn set_provider(&self, chain: String, root: String) -> Result<()> {
        carrier::api::Proxy(Remote::new(carrier::SERVICE))
            .set_provider(relay_core::unhex(&chain).unwrap_or_default(), root)
            .await
    }

    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api_dispatch(&Echo, &m.method, &m.body).await },
}
