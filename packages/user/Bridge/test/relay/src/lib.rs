//! A STAND-IN FOR `relay`, for bridge's tests (gofractally/psibase#2449).
//! Installed on the account `relay` of a tester chain that does not have
//! the real one. It offers what a service calls on `relay` with the same
//! names and types (`send`, `chainId`, `endorsed`, `channel`, `take`,
//! `setInboxLimit`), and keeps an INBOX as `relay` does: a delivered
//! message waits there, at most a limit on a channel for a service, until
//! the service it is for takes it. It calls no service.
//!
//! WHAT IT DOES NOT DO: check a proof. `deliver` puts whatever message a
//! test gives it in the inbox, which is how a test plays a carrier and how
//! it plays the faulty producers of another chain. Like `relay` it marks a
//! delivery PER CHANNEL, refuses a channel that is not of the sending
//! chain, and lets the producers endorse one channel a chain, once.
//!
//! ITS CHANNEL ROWS, ITS INBOX, ITS WAITING COUNTS AND ITS LIMITS HAVE
//! RELAY'S OWN SHAPE AND TABLE NUMBERS (`relay::tables`: 0 to 6), so
//! that whatever reads relay's rows (the bridge's query service) reads
//! these as well.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};
    use relay::tables::Verifier;

    /// As `relay::tables::Channel`, member for member.
    #[table(name = "ChainTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct TestChannel {
        #[primary_key]
        pub channel: Checksum256,
        pub chain: Checksum256,
        pub start: Checksum256,
        pub name: String,
        pub consensus: Checksum256,
        pub changes: u32,
        pub endorsed: bool,
        pub anyOneProducer: bool,
        pub descentProven: bool,
        pub verifiers: Vec<Verifier>,
    }

    /// As `relay::tables::Sent`: the next number for a chain.
    #[table(name = "SentTable", index = 1)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Sent {
        #[primary_key]
        pub chain: Checksum256,
        pub next: u64,
    }

    /// As `relay::tables::Checkpoint`. The stand-in holds none: it checks no proof.
    #[table(name = "CheckpointTable", index = 2)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Checkpoint {
        pub channel: Checksum256,
        pub checkpoint: u32,
        pub rangeRoot: Checksum256,
    }
    impl Checkpoint {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u32) {
            (self.channel, self.checkpoint)
        }
    }

    /// As `relay::tables::Delivered`: one bit a message, in rows of 4,096
    /// numbers, set when it is delivered on the channel and never cleared.
    #[table(name = "DeliveredTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Delivered {
        pub channel: Checksum256,
        pub row: u64,
        pub bits: Vec<u8>,
    }
    impl Delivered {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.channel, self.row)
        }

        pub fn has(&self, at: u64) -> bool {
            self.bits.get((at / 8) as usize).is_some_and(|byte| byte >> (at % 8) & 1 == 1)
        }

        pub fn set(&mut self, at: u64) {
            if let Some(byte) = self.bits.get_mut((at / 8) as usize) {
                *byte |= 1 << (at % 8);
            }
        }
    }

    /// As `relay::tables::Inbox`.
    #[table(name = "InboxTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Inbox {
        pub channel: Checksum256,
        pub toService: AccountNumber,
        pub seq: u64,
        pub fromService: AccountNumber,
        pub payload: Vec<u8>,
    }
    impl Inbox {
        #[primary_key]
        fn pk(&self) -> (Checksum256, AccountNumber, u64) {
            (self.channel, self.toService, self.seq)
        }
    }

    /// As `relay::tables::Waiting`.
    #[table(name = "WaitingTable", index = 5)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Waiting {
        pub channel: Checksum256,
        pub toService: AccountNumber,
        pub count: u32,
    }
    impl Waiting {
        #[primary_key]
        fn pk(&self) -> (Checksum256, AccountNumber) {
            (self.channel, self.toService)
        }
    }

    /// As `relay::tables::InboxLimit`.
    #[table(name = "InboxLimitTable", index = 6)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct InboxLimit {
        #[primary_key]
        pub service: AccountNumber,
        pub limit: u32,
    }

    // ---- the stand-in's own ----

    #[table(name = "ConfigTable", index = 7)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Config {
        pub chainId: Checksum256,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A message sent, as it would lie in the sending chain's event log.
    #[table(name = "SentLogTable", index = 8)]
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
}

#[psibase::service(name = "relay", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use psibase::*;
    use relay::tables::Channel;
    use relay::{ChainId, ChannelId, Received};

    /// A test names this chain: tester chains made from one start have
    /// one first block.
    #[action]
    fn setup(chainId: ChainId) {
        ConfigTable::read_write().put(&Config { chainId }).unwrap();
    }

    /// A test registers a channel for a chain, with no proof of anything.
    #[action]
    fn register(channel: ChannelId, chain: ChainId) {
        ChainTable::read_write()
            .put(&TestChannel {
                channel,
                chain,
                start: Default::default(),
                name: String::new(),
                consensus: Default::default(),
                changes: 0,
                endorsed: false,
                anyOneProducer: false,
                descentProven: false,
                verifiers: vec![],
            })
            .unwrap();
    }

    /// As `relay.endorse`: one channel a chain id, once, with no
    /// withdrawal. (A test plays the producers.)
    #[action]
    fn endorse(channel: ChannelId) {
        let table = ChainTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if table.get_index_pk().iter().any(|other| other.chain == row.chain && other.endorsed) {
            abort_message("a channel of that chain is already endorsed");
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
        ChainTable::read().get_index_pk().iter().find(|row| row.chain == chain && row.endorsed).map(|row| row.channel)
    }

    #[action]
    fn channel(id: ChannelId) -> Option<Channel> {
        ChainTable::read().get_index_pk().get(&id).map(|row| Channel {
            channel: row.channel,
            chain: row.chain,
            start: row.start,
            name: row.name,
            consensus: row.consensus,
            changes: row.changes,
            endorsed: row.endorsed,
            anyOneProducer: row.anyOneProducer,
            descentProven: row.descentProven,
            verifiers: row.verifiers,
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
        let _ = days;
        let table = SentTable::read_write();
        let seq = table.get_index_pk().get(&toChain).map_or(0, |row| row.next);
        table.put(&Sent { chain: toChain, next: seq + 1 }).unwrap();
        SentLogTable::read_write().put(&SentMessage { toChain, seq, fromService: get_sender(), toService, payload }).unwrap();
        seq
    }

    /// A message this chain sent.
    #[action]
    fn sentMessage(toChain: ChainId, seq: u64) -> Option<SentMessage> {
        SentLogTable::read().get_index_pk().get(&(toChain, seq))
    }

    /// Whether a message was delivered on a channel: in the inbox, or taken.
    #[action]
    fn delivered(channel: ChannelId, seq: u64) -> bool {
        DeliveredTable::read().get_index_pk().get(&(channel, seq / relay::DELIVERED_ROW)).is_some_and(|row| row.has(seq % relay::DELIVERED_ROW))
    }

    fn limit_of(service: AccountNumber) -> u32 {
        InboxLimitTable::read().get_index_pk().get(&service).map_or(relay::INBOX_LIMIT, |row| row.limit)
    }

    /// As `relay.setInboxLimit`: the caller's own.
    #[action]
    fn setInboxLimit(limit: u32) {
        InboxLimitTable::read_write().put(&InboxLimit { service: get_sender(), limit }).unwrap();
    }

    /// How many messages wait for a service on a channel; and one of them.
    #[action]
    fn waiting(channel: ChannelId, service: AccountNumber) -> u32 {
        WaitingTable::read().get_index_pk().get(&(channel, service)).map_or(0, |row| row.count)
    }
    /// What waits for a service on a channel, the lowest number first.
    #[action]
    fn inbox(channel: ChannelId, service: AccountNumber) -> Vec<Inbox> {
        InboxTable::read().get_index_pk().range((channel, service, 0)..=(channel, service, u64::MAX)).collect()
    }
    #[action]
    fn inboxRow(channel: ChannelId, service: AccountNumber, seq: u64) -> Option<Inbox> {
        InboxTable::read().get_index_pk().get(&(channel, service, seq))
    }

    /// DELIVERS A MESSAGE AS IF PROVEN ON `channel`, whatever it says: a
    /// test is the carrier, and the other chain's producers. As
    /// `relay.deliver` it marks the message and puts it in the inbox of
    /// the service it is for, AND CALLS NOBODY. Answers what
    /// `relay.deliver` answers for a message (`relay::outcome`): 0
    /// delivered now; 1 already delivered on this channel; 2 left out,
    /// unmarked, because the inbox of that service on the channel is
    /// full. Refused if the channel is not one of `fromChain`, or the
    /// message is for another chain.
    #[action]
    fn deliver(channel: ChannelId, fromChain: ChainId, toChain: ChainId, seq: u64, fromService: AccountNumber, toService: AccountNumber, payload: Vec<u8>) -> u8 {
        if toChain != chainId() {
            abort_message("a message is for another chain");
        }
        let known = ChainTable::read().get_index_pk().get(&channel);
        if known.map(|row| row.chain) != Some(fromChain) {
            abort_message("a message is not from the channel's chain");
        }
        let marks = DeliveredTable::read_write();
        let (at_row, at) = (seq / relay::DELIVERED_ROW, seq % relay::DELIVERED_ROW);
        let mut record = marks.get_index_pk().get(&(channel, at_row)).unwrap_or(Delivered { channel, row: at_row, bits: vec![0u8; (relay::DELIVERED_ROW / 8) as usize] });
        if record.has(at) {
            return relay::outcome::ALREADY;
        }
        let waiting = WaitingTable::read_write();
        let count = waiting.get_index_pk().get(&(channel, toService)).map_or(0, |row| row.count);
        if count >= limit_of(toService) {
            return relay::outcome::INBOX_FULL;
        }
        waiting.put(&Waiting { channel, toService, count: count + 1 }).unwrap();
        record.set(at);
        marks.put(&record).unwrap();
        InboxTable::read_write().put(&Inbox { channel, toService, seq, fromService, payload }).unwrap();
        relay::outcome::DELIVERED
    }

    /// As `relay.take`: message `seq` of the channel, if it is in the
    /// inbox AND IS FOR THE CALLER; once. If the caller's action fails
    /// after it, the message is in the inbox as before.
    #[action]
    fn take(channel: ChannelId, seq: u64) -> Option<Received> {
        let inbox = InboxTable::read_write();
        let message = inbox.get_index_pk().get(&(channel, get_sender(), seq))?;
        let fromChain = ChainTable::read().get_index_pk().get(&channel)?.chain;
        inbox.erase(&(channel, get_sender(), seq));
        let waiting = WaitingTable::read_write();
        if let Some(mut row) = waiting.get_index_pk().get(&(channel, get_sender())) {
            row.count = row.count.saturating_sub(1);
            waiting.put(&row).unwrap();
        }
        Some(Received { fromChain, fromService: message.fromService, payload: message.payload })
    }
}
