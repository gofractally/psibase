//! A test service for relay (gofractally/psibase#2448), and THE EXAMPLE
//! OF A SERVICE THAT USES IT.
//!
//! SENDING: relay is given the hash of a body and never the body, so
//! this service keeps what it sent and answers `relayBody(toChain, seq)`
//! to anyone: where a carrier gets the body it carries.
//!
//! RECEIVING: its one receiving action, `receive`, in the shape every
//! receiving service has, accepts a message's record from relay in the
//! transaction that carries the proof, CHECKS THE BODY IT WAS HANDED
//! AGAINST THE RECORD'S HASH, and keeps it. A body that begins with
//! `fail` is refused, to show a receiver that fails.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// A message received, in the order received.
    #[table(name = "ReceivedTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Received {
        #[primary_key]
        pub number: u32,
        pub channel: Checksum256,
        pub fromChain: Checksum256,
        pub fromService: AccountNumber,
        /// It is a notice of a void: a message from relay itself, whose
        /// body is a `relay::Voided`.
        pub notice: bool,
        pub body: Vec<u8>,
    }

    /// THE BODY OF A MESSAGE THIS SERVICE SENT: relay has only its hash.
    #[table(name = "SentTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Sent {
        pub toChain: Checksum256,
        pub seq: u64,
        pub body: Vec<u8>,
    }
    impl Sent {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.toChain, self.seq)
        }
    }
}

#[psibase::service(name = "rly-echo", tables = "tables", query = "Query")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use async_graphql::Object;
    use psibase::services::merkle;
    use psibase::*;
    use relay::core::{CheckpointClaim, EventsClaim, Record};

    /// Sends `body` to `toService` on `toChain` through relay, to live
    /// `days` days: relay is given the body's hash, and the body is kept
    /// here.
    #[action]
    fn send(toChain: Checksum256, toService: AccountNumber, body: Vec<u8>, days: u16) -> u64 {
        let seq = relay::Wrapper::call().send(toChain, toService, sha256(&body), days);
        SentTable::read_write()
            .put(&Sent { toChain, seq, body })
            .unwrap();
        seq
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
    /// the record and the claims to `relay.accept`, which answers the
    /// record only if it is proven, is for this service, has not expired
    /// and has not been processed; then IT CHECKS THE BODY: the SHA-256
    /// of what it was handed must be the record's `bodyHash`.
    ///
    /// False: it was processed already; nothing is done. A body that
    /// begins with `fail` is refused: the action fails, the transaction
    /// is undone, and the message can be received later with the same
    /// proof. A notice of a void (a record from `relay`) is kept like
    /// any other, marked.
    #[action]
    fn receive(
        channel: Checksum256,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
        body: Vec<u8>,
    ) -> bool {
        // A FIRST MESSAGE FROM A CHAIN: this service declares its channel
        // here, in the action that accepts, if it has declared none: the
        // one this chain endorsed for that chain, and no other. So nobody
        // has to send a transaction first to declare it.
        let relay = relay::Wrapper::call();
        if relay.listening(get_service(), record.fromChain).is_none()
            && relay.endorsed(record.fromChain) == Some(channel)
        {
            relay.listen(record.fromChain, channel);
        }
        let Some(record) = relay::Wrapper::call().accept(channel, checkpoint, events, record)
        else {
            return false;
        };
        if sha256(&body) != record.bodyHash {
            abort_message("the body given is not the body of that message");
        }
        let notice = record.fromService == relay::SERVICE;
        if !notice && body.starts_with(b"fail") {
            abort_message("this message is refused by its receiver");
        }
        let table = ReceivedTable::read_write();
        let number = table.get_index_pk().iter().count() as u32;
        table
            .put(&Received {
                number,
                channel,
                fromChain: record.fromChain,
                fromService: record.fromService,
                notice,
                body,
            })
            .unwrap();
        true
    }

    /// RECEIVES WITHOUT CHECKING THE BODY: what a receiving service must
    /// not do. For the test that shows what then goes wrong.
    #[action]
    fn receiveUnchecked(
        channel: Checksum256,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
        body: Vec<u8>,
    ) -> bool {
        let Some(record) = relay::Wrapper::call().accept(channel, checkpoint, events, record)
        else {
            return false;
        };
        let table = ReceivedTable::read_write();
        let number = table.get_index_pk().iter().count() as u32;
        table
            .put(&Received {
                number,
                channel,
                fromChain: record.fromChain,
                fromService: record.fromService,
                notice: false,
                body,
            })
            .unwrap();
        true
    }

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// THE BODY OF A MESSAGE THIS SERVICE SENT (hex), by the chain it
        /// is for (hex) and its number (decimal text). Nothing: this
        /// service sent no such message. The name and arguments are the
        /// ones every sending service answers, so that a carrier can ask
        /// any of them.
        async fn relay_body(&self, to_chain: String, seq: String) -> Option<String> {
            let chain = relay::core::unhex32(&to_chain)?;
            let seq: u64 = seq.parse().ok()?;
            SentTable::read()
                .get_index_pk()
                .get(&(chain, seq))
                .map(|row| relay::core::hex(&row.body))
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query)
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
