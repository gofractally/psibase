//! A test service for relay (gofractally/psibase#2448): it sends a
//! message, and keeps every message it takes out of relay's inbox. A
//! payload that begins with `fail` is refused, to show a receiver that
//! fails.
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
        pub payload: Vec<u8>,
    }
}

#[psibase::service(name = "rly-echo", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use psibase::services::merkle;
    use psibase::*;

    /// Sends `payload` to `toService` on `toChain` through relay.
    #[action]
    fn send(toChain: Checksum256, toService: AccountNumber, payload: Vec<u8>) -> u64 {
        relay::Wrapper::call().send(toChain, toService, payload, 1)
    }

    /// Emits a merkle event of its own with any key and value: what a
    /// service that is not relay can put under a block's event root.
    #[action]
    fn emitRaw(key: Vec<u8>, value: Vec<u8>) -> u32 {
        merkle::Wrapper::call().emit(0, key, value, 1)
    }

    /// RECEIVES message `seq` of a channel: takes it out of relay's
    /// inbox and keeps it. Anyone may call. False: there is nothing to
    /// take (not delivered, taken already, or not for this service). A
    /// payload that begins with `fail` is refused: the action fails, and
    /// the message is in the inbox as before.
    #[action]
    fn receive(channel: Checksum256, seq: u64) -> bool {
        let Some(message) = relay::Wrapper::call().take(channel, seq) else {
            return false;
        };
        if message.payload.starts_with(b"fail") {
            abort_message("this message is refused by its receiver");
        }
        let table = ReceivedTable::read_write();
        let number = table.get_index_pk().iter().count() as u32;
        table.put(&Received { number, channel, fromChain: message.fromChain, fromService: message.fromService, payload: message.payload }).unwrap();
        true
    }

    /// Asks relay for a message as ANOTHER caller would: what `take`
    /// gives this service for a channel and number, without keeping it.
    /// For tests of who may take what.
    #[action]
    fn peekTake(channel: Checksum256, seq: u64) -> bool {
        let taken = relay::Wrapper::call().take(channel, seq).is_some();
        if taken {
            abort_message("taken: undone by this failure");
        }
        false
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
