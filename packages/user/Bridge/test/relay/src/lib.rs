//! A STAND-IN FOR `relay`, for bridge's tests (gofractally/psibase#2449).
//! Installed on the account `relay` of a tester chain that does not have
//! the real one. It offers what a service calls on `relay`, with the same
//! names and types (`chainId`, `endorsed`, `channel`, `listen`,
//! `listening`, `send`, `accept`, `void`, `notify`), and like `relay` it
//! NEVER SEES A BODY: it numbers records, each naming a body's hash, and
//! keeps for each channel which were processed. It calls no service.
//!
//! WHAT IT DOES NOT DO: check a proof. `accept` and `void` take whatever
//! record a test hands them as proven (the claims are not read), which is
//! how a test plays a carrier and how it plays the faulty producers of
//! another chain. EVERY OTHER RULE OF `relay` IS KEPT, in relay's order
//! and with relay's words: only the service a record is for accepts it;
//! on the channel that service listens on for the record's chain and on
//! no other; a record processed already answers nothing; an expired one
//! is refused; a void only in the window after the expiry, never of what
//! was processed, never of a notice; the notice goes out in relay's own
//! name with the hash of `relay::Voided { .. }.body()`; `notify` sends it
//! again; the producers endorse one channel a chain, once.
//!
//! Nothing reads this service's rows by table (the bridge and its query
//! service call relay's actions): the rows that are relay's have relay's
//! shape and number all the same.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};
    use relay::tables::Verifier;

    /// As `relay::tables::Channel`, member for member.
    #[table(name = "ChainTable", index = 0)]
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
    pub struct TestChannel {
        #[primary_key]
        pub channel: Checksum256,
        pub chain: Checksum256,
        pub start: Checksum256,
        pub name: String,
        pub nameSerial: u32,
        pub nameTime: i64,
        pub consensus: Checksum256,
        pub changes: u32,
        pub endorsed: bool,
        pub anyOneProducer: bool,
        pub descentProven: bool,
        pub verifiers: Vec<Verifier>,
    }

    /// As `relay::tables::Sent`: the next number for a chain.
    #[table(name = "SentTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Sent {
        #[primary_key]
        pub chain: Checksum256,
        pub next: u64,
    }

    /// THE STAND-IN'S OWN, where relay keeps its checkpoints (it holds
    /// none: it checks no proof): the chain id a test gave this chain.
    #[table(name = "ConfigTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        pub chainId: Checksum256,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// As `relay::tables::Processed`: accepted, or voided, under the
    /// channel it was processed on; one row, keyed as relay's is by the
    /// record's expiry, the channel and the number. (Never dropped here.)
    #[table(name = "ProcessedTable", index = 3)]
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
    pub struct Processed {
        pub channel: Checksum256,
        pub seq: u64,
        pub expires: i64,
    }
    impl Processed {
        #[primary_key]
        fn pk(&self) -> (i64, Checksum256, u64) {
            (self.expires, self.channel, self.seq)
        }
    }

    /// As `relay::tables::VoidedRow`: what `notify` needs.
    #[table(name = "VoidedTable", index = 4)]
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
    pub struct VoidedRow {
        pub channel: Checksum256,
        pub seq: u64,
        pub fromService: AccountNumber,
        pub bodyHash: Checksum256,
    }
    impl VoidedRow {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u64) {
            (self.channel, self.seq)
        }
    }

    /// As `relay::tables::Listen`: the channel a service listens on for a chain.
    #[table(name = "ListenTable", index = 5)]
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
    pub struct Listen {
        pub service: AccountNumber,
        pub chain: Checksum256,
        pub channel: Checksum256,
    }
    impl Listen {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, Checksum256) {
            (self.service, self.chain)
        }
    }

    /// THE STAND-IN'S OWN: a record this chain sent, as it would lie in
    /// its event log (relay emits it as a merkle event and keeps none).
    #[table(name = "SentLogTable", index = 6)]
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
    pub struct SentRecord {
        pub toChain: Checksum256,
        pub seq: u64,
        pub record: relay::Record,
    }
    impl SentRecord {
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
    use relay::core::{CheckpointClaim, EventsClaim, RELAY};
    use relay::tables::Channel;
    use relay::{ChainId, ChannelId, Record, Voided, MAX_DAYS, VOID_WINDOW};

    // ---- what only a test calls ----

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
                nameSerial: 0,
                nameTime: 0,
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
    /// withdrawal. (A test plays the producers: the sender is not asked.)
    #[action]
    fn endorse(channel: ChannelId) {
        let table = ChainTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if table
            .get_index_pk()
            .iter()
            .any(|other| other.chain == row.chain && other.endorsed)
        {
            abort_message("a channel of that chain is already endorsed");
        }
        row.endorsed = true;
        table.put(&row).unwrap();
    }

    /// A record this chain sent: what a carrier reads out of its log.
    #[action]
    fn sentRecord(toChain: ChainId, seq: u64) -> Option<Record> {
        SentLogTable::read()
            .get_index_pk()
            .get(&(toChain, seq))
            .map(|row| row.record)
    }

    /// Whether a record was processed (accepted, or voided) on a
    /// channel. `expires`: the record's, which is part of relay's key.
    #[action]
    fn processed(channel: ChannelId, seq: u64, expires: i64) -> bool {
        ProcessedTable::read()
            .get_index_pk()
            .get(&(expires, channel, seq))
            .is_some()
    }

    /// What was voided on a channel under a number, if anything.
    #[action]
    fn voidedRow(channel: ChannelId, seq: u64) -> Option<VoidedRow> {
        VoidedTable::read().get_index_pk().get(&(channel, seq))
    }

    // ---- relay's own, by name and type ----

    /// This chain's block time, in seconds since 1970, as relay reads it.
    fn now() -> i64 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        psibase::seconds_of(
            kv_get::<StatusRow, _>(&native, &status_key())
                .unwrap()
                .unwrap()
                .current
                .time,
        )
        .ticks()
    }

    fn own_chain() -> ChainId {
        ConfigTable::read()
            .get_index_pk()
            .get(&())
            .map(|row| row.chainId)
            .unwrap_or_default()
    }

    #[action]
    fn chainId() -> ChainId {
        own_chain()
    }

    #[action]
    fn endorsed(chain: ChainId) -> Option<ChannelId> {
        ChainTable::read()
            .get_index_pk()
            .iter()
            .find(|row| row.chain == chain && row.endorsed)
            .map(|row| row.channel)
    }

    #[action]
    fn channel(id: ChannelId) -> Option<Channel> {
        ChainTable::read()
            .get_index_pk()
            .get(&id)
            .map(|row| Channel {
                channel: row.channel,
                chain: row.chain,
                start: row.start,
                name: row.name,
                // (The stand-in proves no name event: nothing a chain says of itself.)
                profile: Vec::new(),
                nameSerial: row.nameSerial,
                nameTime: row.nameTime,
                consensus: row.consensus,
                changes: row.changes,
                endorsed: row.endorsed,
                anyOneProducer: row.anyOneProducer,
                descentProven: row.descentProven,
                verifiers: row.verifiers,
            })
    }

    /// As `relay.listen`: the caller, for itself; one channel a chain, for good.
    #[action]
    fn listen(fromChain: ChainId, channel: ChannelId) {
        let Some(row) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if row.chain != fromChain {
            abort_message("that channel is of another chain");
        }
        let table = ListenTable::read_write();
        match table.get_index_pk().get(&(get_sender(), fromChain)) {
            Some(declared) if declared.channel == channel => return,
            Some(_) => abort_message("this service has declared another channel for that chain: it cannot be changed yet"),
            None => {}
        }
        table
            .put(&Listen {
                service: get_sender(),
                chain: fromChain,
                channel,
            })
            .unwrap();
    }

    fn counts_on(service: AccountNumber, fromChain: &ChainId) -> Option<ChannelId> {
        ListenTable::read()
            .get_index_pk()
            .get(&(service, *fromChain))
            .map(|row| row.channel)
    }

    #[action]
    fn listening(service: AccountNumber, fromChain: ChainId) -> Option<ChannelId> {
        counts_on(service, &fromChain)
    }

    /// Numbers a record and keeps it where a test reads it (`sentRecord`).
    fn emit(
        toChain: ChainId,
        fromService: AccountNumber,
        toService: AccountNumber,
        bodyHash: Checksum256,
        days: u16,
    ) -> u64 {
        let table = SentTable::read_write();
        let seq = table.get_index_pk().get(&toChain).map_or(0, |row| row.next);
        table
            .put(&Sent {
                chain: toChain,
                next: seq + 1,
            })
            .unwrap();
        let expires = now() + days as i64 * 86_400;
        let record = Record {
            fromChain: own_chain(),
            toChain,
            seq,
            fromService,
            toService,
            expires,
            bodyHash,
        };
        SentLogTable::read_write()
            .put(&SentRecord {
                toChain,
                seq,
                record,
            })
            .unwrap();
        seq
    }

    /// As `relay.send`: the hash of a body, never the body. `fromService`
    /// is the caller.
    #[action]
    fn send(toChain: ChainId, toService: AccountNumber, bodyHash: Checksum256, days: u16) -> u64 {
        if toChain == own_chain() {
            abort_message("a message is for another chain");
        }
        if !(1..=MAX_DAYS).contains(&days) {
            abort_message("a message lives 1 to 22 days");
        }
        if get_sender() == RELAY {
            abort_message("relay sends no message of this kind to itself");
        }
        emit(toChain, get_sender(), toService, bodyHash, days)
    }

    /// Relay's `proven`, WITHOUT THE PROOF: the channel is the one the
    /// service the record is for listens on for the channel's chain; the
    /// record is from that chain, for this chain. The claims are not read.
    fn taken_as_proven(channel: ChannelId, record: &Record) {
        let Some(row) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        match counts_on(record.toService, &row.chain) {
            Some(declared) if declared == channel => {}
            Some(_) => abort_message(
                "the service the message is for listens to that chain on another channel",
            ),
            None => abort_message(
                "the service the message is for has declared no channel for that chain",
            ),
        }
        if record.fromChain != row.chain {
            abort_message("a message is not from the channel's chain");
        }
        if record.toChain != own_chain() {
            abort_message("a message is for another chain");
        }
    }

    /// As `relay.accept`, with no proof check: called by the service the
    /// record is for. Answers the record and marks it processed; answers
    /// nothing if it was processed already; fails if it has expired.
    #[action]
    fn accept(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
    ) -> Option<Record> {
        let _ = (checkpoint, events);
        if get_sender() != record.toService {
            abort_message("only the service a message is for accepts it");
        }
        let now = now();
        taken_as_proven(channel, &record);
        let table = ProcessedTable::read_write();
        if table
            .get_index_pk()
            .get(&(record.expires, channel, record.seq))
            .is_some()
        {
            return None;
        }
        if now >= record.expires {
            abort_message("the message has expired: it can no longer be accepted");
        }
        table
            .put(&Processed {
                channel,
                seq: record.seq,
                expires: record.expires,
            })
            .unwrap();
        Some(record)
    }

    /// As `relay.void`, with no proof check: anyone, in the window after
    /// the record's expiry; not of what was processed; not of a notice.
    #[action]
    fn void(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
    ) {
        let _ = (checkpoint, events);
        if record.fromService == RELAY {
            abort_message("a notice is not voided");
        }
        let now = now();
        taken_as_proven(channel, &record);
        if now < record.expires {
            abort_message("the message has not expired: the service it is for can still accept it");
        }
        if now >= record.expires + VOID_WINDOW {
            abort_message("the time in which the message could be voided has passed");
        }
        let table = ProcessedTable::read_write();
        if table
            .get_index_pk()
            .get(&(record.expires, channel, record.seq))
            .is_some()
        {
            abort_message("the message has been processed: it was accepted, or voided already");
        }
        table
            .put(&Processed {
                channel,
                seq: record.seq,
                expires: record.expires,
            })
            .unwrap();
        let row = VoidedRow {
            channel,
            seq: record.seq,
            fromService: record.fromService,
            bodyHash: record.bodyHash,
        };
        VoidedTable::read_write().put(&row).unwrap();
        tell(record.fromChain, &row);
    }

    /// The notice: in relay's own name, to the service that sent the
    /// voided record, naming the hash of relay's own `Voided` body.
    fn tell(chain: ChainId, voided: &VoidedRow) {
        let body = Voided {
            seq: voided.seq,
            bodyHash: voided.bodyHash,
        }
        .body();
        emit(chain, RELAY, voided.fromService, sha256(&body), MAX_DAYS);
    }

    /// As `relay.notify`: the notice of a void made here, again.
    #[action]
    fn notify(channel: ChannelId, seq: u64) {
        let Some(row) = VoidedTable::read().get_index_pk().get(&(channel, seq)) else {
            abort_message("no such message was voided on that channel");
        };
        let Some(of) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        tell(of.chain, &row);
    }
}
