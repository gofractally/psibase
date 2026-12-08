//! A test service for relay (gofractally/psibase#2448), and THE EXAMPLE
//! OF A RECEIVING SERVICE: it sends a message, and its one receiving
//! action, `receive`, accepts a message from relay in the transaction
//! that carries the proof, and keeps it. A payload that begins with
//! `fail` is refused, to show a receiver that fails.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// A message received, in the order received.
    #[table(name = "ReceivedTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Received {
        #[primary_key]
        pub number: u32,
        pub channel: Checksum256,
        pub fromChain: Checksum256,
        pub fromService: AccountNumber,
        /// It is a notice of a void: a message from relay itself, whose
        /// payload is a `relay::Voided`.
        pub notice: bool,
        pub payload: Vec<u8>,
    }
}

#[psibase::service(name = "rly-echo", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use psibase::services::merkle;
    use psibase::*;
    use relay::core::{CheckpointClaim, EventsClaim, Message};

    /// Sends `payload` to `toService` on `toChain` through relay, to live
    /// `days` days.
    #[action]
    fn send(toChain: Checksum256, toService: AccountNumber, payload: Vec<u8>, days: u16) -> u64 {
        relay::Wrapper::call().send(toChain, toService, payload, days)
    }

    /// Emits a merkle event of its own with any key and value: what a
    /// service that is not relay can put under a block's event root.
    #[action]
    fn emitRaw(key: Vec<u8>, value: Vec<u8>) -> u32 {
        merkle::Wrapper::call().emit(0, key, value, 1)
    }

    /// Declares, at relay, the channel this service listens on for a
    /// chain.
    #[action]
    fn listen(fromChain: Checksum256, channel: Checksum256) {
        relay::Wrapper::call().listen(fromChain, channel);
    }

    /// RECEIVES A MESSAGE: THE ONE SHAPE EVERY RECEIVING SERVICE HAS, so
    /// that a carrier can call any of them. Anyone may call, in a
    /// transaction that carries the claims' digests and proofs. It hands
    /// what it was given to `relay.accept`, which answers the message
    /// only if it is proven, is for this service, has not expired and
    /// has not been processed.
    ///
    /// False: it was processed already; nothing is done. A payload that
    /// begins with `fail` is refused: the action fails, the transaction
    /// is undone, and the message can be received later with the same
    /// proof. A notice of a void (a message from `relay`) is kept like
    /// any other, marked.
    #[action]
    fn receive(channel: Checksum256, checkpoint: Option<CheckpointClaim>, events: EventsClaim, message: Message) -> bool {
        let Some(message) = relay::Wrapper::call().accept(channel, checkpoint, events, message) else {
            return false;
        };
        let notice = message.fromService == relay::SERVICE;
        if !notice && message.payload.starts_with(b"fail") {
            abort_message("this message is refused by its receiver");
        }
        let table = ReceivedTable::read_write();
        let number = table.get_index_pk().iter().count() as u32;
        table.put(&Received { number, channel, fromChain: message.fromChain, fromService: message.fromService, notice, payload: message.payload }).unwrap();
        true
    }

    /// How many messages were received.
    #[action]
    fn count() -> u32 {
        ReceivedTable::read().get_index_pk().iter().count() as u32
    }

    /// The `number`-th message received, from 0.
    #[action]
    fn received(number: u32) -> Option<Received> {
        ReceivedTable::read().get_index_pk().get(&number)
    }
}

#[cfg(test)]
mod tests;
