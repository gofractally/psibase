//! A STAND-IN FOR `relay`, for bridge's tests (gofractally/psibase#2449).
//! Installed on the account `relay` of a tester chain that does not have
//! the real one, so that bridge's check "my caller is relay" is the real
//! check. It offers what a service calls on `relay` with the same names
//! and types (`send`, `chainId`, `endorsed`, `channel`), and calls
//! `onMessage` with a channel as `relay` does.
//!
//! WHAT IT DOES NOT DO: check a proof. `deliver` hands on whatever
//! message a test gives it, which is how a test plays a carrier and how
//! it plays the faulty producers of another chain. Like `relay` it marks
//! a delivery PER CHANNEL, refuses a channel that is not of the sending
//! chain, lets the producers endorse one channel a chain, once, and
//! undoes the mark when the receiving service fails.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    #[table(name = "ConfigTable", index = 0)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Config {
        pub chainId: Checksum256,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "ChannelTable", index = 1)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct TestChannel {
        #[primary_key]
        pub channel: Checksum256,
        pub chain: Checksum256,
        pub endorsed: bool,
    }

    /// A message sent, as it would lie in the sending chain's event log.
    #[table(name = "SentTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SentMessage {
        pub toChain: Checksum256,
        pub seq: u64,
        pub fromService: AccountNumber,
        pub toService: AccountNumber,
        pub payload: Vec<u8>,
    }
    impl SentMessage {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.toChain, self.seq)
        }
    }

    #[table(name = "DeliveredTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Delivered {
        pub channel: Checksum256,
        pub seq: u64,
    }
    impl Delivered {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.channel, self.seq)
        }
    }
}

#[psibase::service(name = "relay", tables = "tables", recursive = true)]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use psibase::*;
    use relay::tables::Channel;
    use relay::{ChainId, ChannelId};

    /// A test names this chain: tester chains made from one start have
    /// one first block.
    #[action]
    fn setup(chainId: ChainId) {
        ConfigTable::read_write().put(&Config { chainId }).unwrap();
    }

    /// A test registers a channel for a chain, with no proof of anything.
    #[action]
    fn register(channel: ChannelId, chain: ChainId) {
        ChannelTable::read_write().put(&TestChannel { channel, chain, endorsed: false }).unwrap();
    }

    /// As `relay.endorse`: one channel a chain id, once, with no
    /// withdrawal. (A test plays the producers.)
    #[action]
    fn endorse(channel: ChannelId) {
        let table = ChannelTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if table.get_index_pk().iter().any(|other| other.chain == row.chain && other.endorsed) {
            abort_message("a channel is already endorsed for that chain");
        }
        row.endorsed = true;
        table.put(&row).unwrap();
    }

    #[action]
    fn chainId() -> ChainId {
        ConfigTable::read().get_index_pk().get(&()).map(|row| row.chainId).unwrap_or_default()
    }

    #[action]
    fn endorsed(chain: ChainId) -> Option<ChannelId> {
        ChannelTable::read().get_index_pk().iter().find(|row| row.chain == chain && row.endorsed).map(|row| row.channel)
    }

    #[action]
    fn channel(id: ChannelId) -> Option<Channel> {
        ChannelTable::read().get_index_pk().get(&id).map(|row| Channel {
            channel: row.channel,
            chain: row.chain,
            start: Default::default(),
            name: String::new(),
            consensus: Default::default(),
            changes: 0,
            endorsed: row.endorsed,
            anyOneProducer: false,
            descentProven: false,
            endpoints: vec![],
            registrant: get_service(),
            verifiers: vec![],
        })
    }

    /// As `relay.send`: numbers the message and keeps it where a test
    /// reads it (`sentMessage`). `fromService` is the caller.
    #[action]
    fn send(toChain: ChainId, toService: AccountNumber, payload: Vec<u8>, days: u16) -> u64 {
        if toChain == chainId() {
            abort_message("a message is for another chain");
        }
        if payload.len() > relay::MAX_PAYLOAD {
            abort_message("a payload is at most 1024 bytes");
        }
        if !(1..=30).contains(&days) {
            abort_message("a proof is kept 1 to 30 days");
        }
        let table = SentTable::read_write();
        let seq = table.get_index_pk().range((toChain, 0)..=(toChain, u64::MAX)).count() as u64;
        table.put(&SentMessage { toChain, seq, fromService: get_sender(), toService, payload }).unwrap();
        seq
    }

    /// A message this chain sent.
    #[action]
    fn sentMessage(toChain: ChainId, seq: u64) -> Option<SentMessage> {
        SentTable::read().get_index_pk().get(&(toChain, seq))
    }

    /// Whether a message was delivered on a channel.
    #[action]
    fn delivered(channel: ChannelId, seq: u64) -> bool {
        DeliveredTable::read().get_index_pk().get(&(channel, seq)).is_some()
    }

    /// DELIVERS A MESSAGE AS IF PROVEN ON `channel`, whatever it says: a
    /// test is the carrier, and the other chain's producers. Answers
    /// whether it was delivered now (`false`: already delivered on this
    /// channel, skipped). Refused if the channel is not one of
    /// `fromChain`, or the message is for another chain.
    #[action]
    fn deliver(channel: ChannelId, fromChain: ChainId, toChain: ChainId, seq: u64, fromService: AccountNumber, toService: AccountNumber, payload: Vec<u8>) -> bool {
        if toChain != chainId() {
            abort_message("the message is for another chain");
        }
        let known = ChannelTable::read().get_index_pk().get(&channel);
        if known.map(|row| row.chain) != Some(fromChain) {
            abort_message("there is no such channel of that chain");
        }
        let table = DeliveredTable::read_write();
        if table.get_index_pk().get(&(channel, seq)).is_some() {
            return false;
        }
        // Marked, then called: if the receiving service fails, the whole
        // transaction fails and the mark is undone with it.
        table.put(&Delivered { channel, seq }).unwrap();
        relay::Receiver::call_to(toService).onMessage(channel, fromChain, fromService, payload);
        true
    }
}
