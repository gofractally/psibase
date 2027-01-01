//! The relay service (gofractally/psibase#2448; the design book's
//! `services/relay.md`; a calling service's view: `../INTERFACE.md`).
//!
//! `relay` carries a message from a service on one chain to a service on
//! another, AND NEVER SEES THE MESSAGE: it is given the hash of a body.
//! On the sending chain it numbers the message, gives it an expiry, and
//! emits a record of it (who, for whom, until when, the body's hash) as
//! one merkle event. On the receiving chain THE
//! SERVICE THE MESSAGE IS FOR calls `accept`, in the transaction that
//! carries the proof: `relay` checks the proof's claims, that the
//! message has not expired and has not been processed, records that it
//! now has, and answers. The receiving service is handed the body by its
//! caller and checks it against the record's hash itself. `relay` calls
//! no service and keeps no message.
//! A message that expires unaccepted can be voided, once, in a window
//! after its expiry, and the sending service is told.
//!
//! NOBODY WAITS ON ANYBODY: there is no order, no inbox and no limit. A
//! receiving service that fails undoes only the transaction it failed
//! in.
//!
//! WHAT `relay` READS OF A PROOF: THE CLAIMS, AND NOTHING ELSE. A claim
//! is an argument of the action; its 32-byte digest is a claim of the
//! transaction, which the node gave to `verify-rly` with the claim's
//! proof before any action ran. A header, a signature and a path are
//! claim proofs: `relay` never sees them, and NO BYTE OF A PROOF IS EVER
//! WRITTEN TO STATE. What is kept comes from claims and from messages.
#![allow(non_snake_case)]

pub use relay_core as core;
pub use relay_core::{
    ChainId, ChannelId, Record, Voided, CLOCK_MARGIN, MAX_DAYS, PROOF_DAYS, VOID_WINDOW,
};

/// How long a checkpoint's range root is kept, in seconds, from when it
/// was saved: as long as any message under it can still be accepted or
/// voided, which is the proof's 30 days.
pub const CHECKPOINT_LIFE: i64 = PROOF_DAYS as i64 * 86_400;

/// How long the event root of one block is kept: a day. It serves the
/// other messages of the same block, which come with it; an older
/// message is proven by its checkpoint.
pub const BLOCK_ROOT_LIFE: i64 = 86_400;

/// How many expired records are dropped for each record written.
pub const DROPPED_FOR_ONE: usize = 2;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};
    pub use relay_core::Verifier;
    use relay_core::{ChainId, ChannelId};

    /// ONE CHANNEL (relay.md "Chains"): a registration of a sending chain,
    /// named by the chain id and the consensus it was registered with.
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
    pub struct Channel {
        /// `sha256(pssz((chain, start)))`.
        pub channel: ChannelId,
        pub chain: ChainId,
        /// The consensusState the channel was registered with.
        pub start: Checksum256,
        /// WHAT THE CHAIN CALLS ITSELF, as last proven on this channel
        /// (`setName`): its Branding service's name event. Empty: none
        /// has been proven. It is that line of producers' own word:
        /// attested, not unique, and as old as `nameTime` says.
        pub name: String,
        /// THE CONTENT ID OF THE CHAIN'S PROFILE DOCUMENT, from the same
        /// name event as `name`: 36 bytes, or empty for none. The document
        /// (what the chain says of itself: a display name, a description,
        /// an icon, links) is not here: it is fetched, from anywhere, and
        /// checked against this.
        pub profile: Vec<u8>,
        /// The serial of the name event it is from; 0: none.
        pub nameSerial: u32,
        /// That event's time, seconds since 1970, by the other chain's
        /// clock: shown, never used to decide anything.
        pub nameTime: i64,
        /// The consensusState now in force: what a checkpoint's claim must
        /// start from.
        pub consensus: Checksum256,
        /// Changes of producers followed since `start`.
        pub changes: u32,
        /// The channel this chain's producers chose for `chain`. At most
        /// one a chain.
        pub endorsed: bool,
        /// THE CONSENSUS HELD IS CRASH-TOLERANT (CFT): a proof from it is
        /// the word of any one of its producers (relay.md RL-O14). Such a
        /// channel is never endorsed, and no checkpoint can be taken on
        /// it until a change to BFT has been followed.
        pub anyOneProducer: bool,
        /// The producers were proven to descend from the chain id: from
        /// its first block, by each change of producers since. Every
        /// channel is.
        pub descentProven: bool,
        pub verifiers: Vec<Verifier>,
    }
    impl Channel {
        #[primary_key]
        fn pk(&self) -> ChannelId {
            self.channel
        }

        #[secondary_key(1)]
        fn by_chain(&self) -> (ChainId, ChannelId) {
            (self.chain, self.channel)
        }
    }

    /// The next `seq` for a chain (relay.md "Sent"): all `relay` keeps of
    /// what it has sent.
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
        pub chain: ChainId,
        pub next: u64,
    }

    /// A CHECKPOINT'S RANGE ROOT, kept so that the next message of the
    /// range needs no second checkpoint proof. The root is the CLAIM's:
    /// nothing of the proof is here. Dropped once `drop` has passed
    /// (this chain's block time), two for each one saved.
    #[table(name = "CheckpointTable", index = 2)]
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
    pub struct Checkpoint {
        pub channel: ChannelId,
        pub checkpoint: u32,
        pub rangeRoot: Checksum256,
        /// Seconds since 1970: when it was saved, and `CHECKPOINT_LIFE`.
        pub drop: i64,
    }
    impl Checkpoint {
        #[primary_key]
        fn pk(&self) -> (ChannelId, u32) {
            (self.channel, self.checkpoint)
        }

        #[secondary_key(1)]
        fn by_drop(&self) -> (i64, ChannelId, u32) {
            (self.drop, self.channel, self.checkpoint)
        }
    }

    /// THE EVENT ROOT OF ONE FINAL BLOCK of a channel's chain, proven by
    /// that block's own finality (`RECENT-PROOF.md`), kept so that the
    /// next message of the same block needs no second proof of it. Beside
    /// the checkpoints and apart from them: a block that is a checkpoint
    /// has a range root there and its own event root here. Dropped once
    /// `drop` has passed, two for each one saved.
    #[table(name = "BlockRootTable", index = 6)]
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
    pub struct BlockRoot {
        pub channel: ChannelId,
        pub block: u32,
        pub eventRoot: Checksum256,
        /// Seconds since 1970: when it was saved, and `BLOCK_ROOT_LIFE`.
        pub drop: i64,
    }
    impl BlockRoot {
        #[primary_key]
        fn pk(&self) -> (ChannelId, u32) {
            (self.channel, self.block)
        }

        #[secondary_key(1)]
        fn by_drop(&self) -> (i64, ChannelId, u32) {
            (self.drop, self.channel, self.block)
        }
    }

    /// A MESSAGE THAT HAS BEEN PROCESSED: accepted, or voided. UNDER THE
    /// CHANNEL IT WAS PROCESSED ON, which is the one channel it counts
    /// on: the declared channel of the service it is for. What any other
    /// channel of the same chain records touches nothing here. It holds
    /// the message's expiry and nothing else. Dropped once
    /// `expires + VOID_WINDOW` has passed (after which the message can
    /// be neither accepted nor voided), two for each one written.
    ///
    /// ONE ROW, AND NO INDEX: its key is (expires, channel, seq). Whoever
    /// looks one up holds the message's record, which has its expiry; and
    /// the rows lie in the order they expire, so the ones to drop are the
    /// first.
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
        pub channel: ChannelId,
        pub seq: u64,
        pub expires: i64,
    }
    impl Processed {
        #[primary_key]
        fn pk(&self) -> (i64, ChannelId, u64) {
            (self.expires, self.channel, self.seq)
        }
    }

    /// A MESSAGE THAT WAS VOIDED HERE, kept for good: what `notify`
    /// needs to tell its sender again. Its key is 40 bytes and its value
    /// 40.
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
        pub channel: ChannelId,
        pub seq: u64,
        /// The service that sent it, on the channel's chain: who is told.
        pub fromService: AccountNumber,
        /// The voided message's body hash.
        pub bodyHash: Checksum256,
    }
    impl VoidedRow {
        #[primary_key]
        fn pk(&self) -> (ChannelId, u64) {
            (self.channel, self.seq)
        }
    }

    /// THE CHANNEL A SERVICE LISTENS ON for a chain: the one channel on
    /// which a message of that chain for that service is accepted or
    /// voided. Declared by the service for itself, once.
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
        pub chain: ChainId,
        pub channel: ChannelId,
    }
    impl Listen {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, ChainId) {
            (self.service, self.chain)
        }
    }
}

#[psibase::service(name = "relay", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{BLOCK_ROOT_LIFE, CHECKPOINT_LIFE, DROPPED_FOR_ONE};
    use psibase::services::{merkle, producers, transact};
    use psibase::*;
    use relay_core::{
        channel_id, message_key, message_leaf, ChainId, ChannelId, CheckpointClaim, DescentClaim,
        EventsClaim, Record, RelayClaim, Voided, CLOCK_MARGIN, MAX_DAYS, PROOF_DAYS, RELAY,
        VERIFY_RELAY, VOID_WINDOW,
    };

    fn own_chain() -> ChainId {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
            .chainId
    }

    fn channels_of(chain: &ChainId) -> Vec<Channel> {
        ChainTable::read()
            .get_index_by_chain()
            .range((*chain, [0u8; 32].into())..=(*chain, [0xffu8; 32].into()))
            .collect()
    }

    /// A signature of the sending chain is checked by the local verify
    /// service of the same name, and only while that service has the code
    /// the sending chain's consensus names.
    ///
    /// WHICH CODE THIS CHAIN'S VERIFY SERVICE HAS is read from the status
    /// row's consensus, not from the code table: a claim proof is checked
    /// against the chain as it was at the start of the block, and the
    /// consensus in the status row is the verify code as of then. Code
    /// set earlier in this same block did not check this transaction's
    /// proofs.
    fn require_verifiers(verifiers: &[Verifier]) {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let consensus = kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
            .consensus;
        let services = match &consensus.next {
            Some(next) => &next.consensus.services,
            None => &consensus.current.services,
        };
        for verifier in verifiers {
            let same = services
                .iter()
                .any(|code| code.codeNum == verifier.service && code.codeHash == verifier.codeHash);
            if !same {
                abort_message(&format!(
                    "this chain does not have the verify service {} with the code that chain's consensus names: its signatures cannot be checked here",
                    verifier.service
                ));
            }
        }
    }

    /// WHETHER THE TRANSACTION NOW RUNNING CARRIES THIS CLAIM: its digest,
    /// as a claim that names the code the account `verify-rly` holds at
    /// this moment, by its hash (doc/consensus/claims-build.md, 5.6,
    /// place 2). The node had run the code each claim names against its
    /// proof before any action ran, so a claim that names the code held
    /// now was checked by it. Where the account is no verify service of
    /// this chain, or its code was replaced since the claim was formed,
    /// no claim is among. Nothing else of the transaction's claims is
    /// read.
    fn carried(claim: &RelayClaim) -> bool {
        let Some(checker) = checker_hash(VERIFY_RELAY) else {
            return false;
        };
        claim.is_among(&transact::Wrapper::call().getTransaction().claims, &checker)
    }

    /// This chain's block time, in seconds since 1970: the one clock by
    /// which a message is accepted, voided or neither.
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

    /// THIS CHAIN'S ID: the id of its first block, which the node keeps in
    /// its status row. What another chain's `send` names as `toChain`.
    #[action]
    fn chainId() -> ChainId {
        own_chain()
    }

    /// REGISTERS A CHAIN: adds a channel on which this chain accepts
    /// messages proven from it. Anyone may (relay.md RL-O1).
    ///
    /// `chainId`: the id of the other chain's first block. A channel
    /// begins with no name: what the chain calls itself is proven
    /// afterwards (`setName`), never given by whoever registers. `claim`: that the chain `claim.chain`, which must be
    /// `chainId`, has the consensus `claim.consensus` in force after
    /// `claim.changes` changes of producers since that block.
    /// `relay` keeps no address of the other chain: where its nodes are
    /// is each user's own to know.
    ///
    /// THE TRANSACTION CARRIES THE CLAIM'S DIGEST as a claim for
    /// `verify-rly`, which checked it against its proof: the first
    /// block's header, whose id is the chain id and which names the first
    /// producers, and every change of producers since, each proven by the
    /// set before it. A registration is not an assertion.
    ///
    /// THIS IS THE TRUST DECISION (RL-R17): what the proof does not
    /// cover is a false line of descent signed with keys of producers
    /// long retired. A channel for a crash-tolerant consensus is marked
    /// `anyOneProducer`.
    #[action]
    fn register(chainId: ChainId, claim: DescentClaim) -> ChannelId {
        if chainId == own_chain() {
            abort_message("a chain does not register itself");
        }
        if claim.chain != chainId {
            abort_message("the claim is of another chain than the one to register");
        }
        let proven = claim.clone();
        if !carried(&RelayClaim::Descent(claim)) {
            abort_message(
                "the transaction carries no claim that these producers descend from that chain id",
            );
        }
        require_verifiers(&proven.verifiers);
        let channel = channel_id(&proven.chain, &proven.consensus);
        let table = ChainTable::read_write();
        if table.get_index_pk().get(&channel).is_some() {
            abort_message("that chain is already registered with these producers");
        }
        // INTERIM, UNTIL THE CHANNELS ARE REBUILT (`ENDORSE.md`): THE FIRST
        // CONNECTION TO A NETWORK IS THE ONE USED. The first channel of a
        // chain id, when its producers are not crash-tolerant, is marked
        // as the one this chain uses for that chain (`endorsed`), in the
        // block of its registration and with no producers' action. A
        // later channel of the same chain id is not; `endorse` remains
        // for a chain whose first channel did not qualify.
        let used = !proven.anyOneProducer && channels_of(&proven.chain).is_empty();
        table
            .put(&Channel {
                channel,
                chain: proven.chain,
                start: proven.consensus,
                name: String::new(),
                profile: Vec::new(),
                nameSerial: 0,
                nameTime: 0,
                consensus: proven.consensus,
                changes: proven.changes,
                endorsed: used,
                anyOneProducer: proven.anyOneProducer,
                descentProven: true,
                verifiers: proven.verifiers,
            })
            .unwrap();
        Wrapper::emit()
            .history()
            .chainRegistered(proven.chain, channel, get_sender());
        if used {
            Wrapper::emit()
                .history()
                .channelEndorsed(proven.chain, channel);
        }
        channel
    }

    /// A CHAIN WAS REGISTERED: the channel it made, and the account that
    /// sent the action that registered it (a service, where a service's
    /// action called `register`). When: the event's block.
    #[event(history)]
    pub fn chainRegistered(chain: ChainId, channel: ChannelId, by: AccountNumber) {}

    /// A CHANNEL BECAME THE ONE THIS CHAIN USES for its chain: as the
    /// first connection to it (interim, at its registration), or by this
    /// chain's producers' `endorse`. When: the event's block.
    #[event(history)]
    pub fn channelEndorsed(chain: ChainId, channel: ChannelId) {}

    /// MARKS THE CHANNEL SERVICES USE BY DEFAULT for its chain id. Only
    /// this chain's producers may. (INTERIM: `register` marks the first
    /// connection to a chain itself, so this is needed only where that
    /// one did not qualify.) Once for a chain id: a second is
    /// refused, and an endorsement is not withdrawn (a move would let
    /// every message delivered on the first channel be delivered again on
    /// the second to every service that follows the endorsement). A
    /// channel that trusts any one producer is never endorsed (RL-O14).
    #[action]
    fn endorse(channel: ChannelId) {
        if get_sender() != producers::PRODUCER_ACCOUNT_STRONG {
            abort_message("only this chain's producers endorse a channel");
        }
        let table = ChainTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if row.anyOneProducer {
            abort_message(
                "a channel that trusts any one producer of the other chain is never endorsed",
            );
        }
        // The one already used (by an earlier endorsement, or as the first
        // connection): nothing to do, and not a failure.
        if row.endorsed {
            return;
        }
        if channels_of(&row.chain).iter().any(|other| other.endorsed) {
            abort_message("a channel of that chain is already endorsed");
        }
        row.endorsed = true;
        table.put(&row).unwrap();
        Wrapper::emit()
            .history()
            .channelEndorsed(row.chain, channel);
    }

    /// A SERVICE DECLARES THE CHANNEL IT LISTENS ON for a chain: the
    /// caller, for itself. A message of `fromChain` for the caller is
    /// then accepted, and voided, on that channel and on no other:
    /// whatever another channel of that chain proves counts for nothing
    /// for this service. Declaring the same channel again does nothing
    /// and is not an error; ANOTHER channel for a chain already declared
    /// is refused (which channel a service hears a chain on cannot be
    /// changed yet).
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

    /// THE ONE CHANNEL A MESSAGE COUNTS ON: the channel the service it
    /// is for has declared for the chain it is from. (The one place that
    /// says so: `accept`, `void` and `notify` ask here.)
    fn counts_on(service: AccountNumber, fromChain: &ChainId) -> Option<ChannelId> {
        ListenTable::read()
            .get_index_pk()
            .get(&(service, *fromChain))
            .map(|row| row.channel)
    }

    /// The channel `service` listens on for `fromChain`, if it has
    /// declared one.
    #[action]
    fn listening(service: AccountNumber, fromChain: ChainId) -> Option<ChannelId> {
        counts_on(service, &fromChain)
    }

    /// The record of a message, as `send` and a notice emit it.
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
        // The proof is kept past the expiry by the void window and the
        // clock margin: a void in its window can still be proven.
        let keep = days + ((VOID_WINDOW + CLOCK_MARGIN) / 86_400) as u16;
        merkle::Wrapper::call().emit(
            0,
            message_key(&toChain, seq),
            psio::to_pssz(&record),
            keep.min(PROOF_DAYS),
        );
        seq
    }

    /// SENDS A MESSAGE to `toService` on the chain `toChain`. Any service
    /// may call. `bodyHash`: the SHA-256 of the message's body. THE BODY
    /// ITSELF IS NOT GIVEN: relay asserts that the caller sent a message
    /// with that hash, to that service, until that time, and nothing
    /// else. The sending service keeps the body where a carrier can get
    /// it. `days`: how long the message lives, 1 to 22: it EXPIRES at
    /// this chain's block time plus the days, and the expiry is in the
    /// record. Returns the message's number among those from this chain
    /// to `toChain`, from 0.
    ///
    /// Until it expires (by the receiving chain's clock) the service it
    /// is for can accept it there. For seven days after, anyone can void
    /// it there, and this service is then sent a notice (`Voided`). A
    /// message neither accepted nor voided by then is neither, for good.
    ///
    /// Sending needs no channel and no registration: a message is tied to
    /// a channel only where a receiving chain proves it on one.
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

    /// TAKES A CHECKPOINT on a channel, with no message: how a channel's
    /// held consensus is brought current with its chain's changes of
    /// producers when nothing is being accepted. Anyone may call.
    /// `claim`: as in `accept`; the transaction carries its digest.
    /// `relay` requires that the claim starts from the consensus the
    /// channel holds, keeps the range root, and takes the claim's
    /// `toConsensus` and count of changes as held. One already held is
    /// skipped.
    #[action]
    fn checkpoint(channel: ChannelId, claim: CheckpointClaim) {
        take_checkpoint(channel, claim, now());
    }

    /// Drops up to two processed records whose message can no longer be
    /// accepted or voided: found by their expiry, oldest first.
    fn drop_processed(now: i64) {
        let table = ProcessedTable::read_write();
        let expired: Vec<Processed> = table
            .get_index_pk()
            .range((i64::MIN, [0u8; 32].into(), 0)..(now - VOID_WINDOW + 1, [0u8; 32].into(), 0))
            .take(DROPPED_FOR_ONE)
            .collect();
        for row in expired {
            table.erase(&(row.expires, row.channel, row.seq));
        }
    }

    /// Saves a checkpoint's range root from its claim, and takes the
    /// claim's `toConsensus` and count of changes as held; drops up to
    /// two checkpoints whose time has passed.
    fn take_checkpoint(channel: ChannelId, claim: CheckpointClaim, now: i64) {
        let table = ChainTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if claim.chain != row.chain {
            abort_message("the checkpoint claim is of another chain than the channel's");
        }
        // WHICH ROOT THE CLAIM IS OF is what the transaction carries it
        // as: a checkpoint's range root, or one block's own event root.
        let by_block = if carried(&RelayClaim::Checkpoint(claim.clone())) {
            false
        } else if carried(&RelayClaim::Block(claim.clone())) {
            true
        } else {
            abort_message("the transaction carries no checkpoint claim that is the one given");
        };
        let held = CheckpointTable::read_write();
        let blocks = BlockRootTable::read_write();
        let saved = if by_block {
            blocks
                .get_index_pk()
                .get(&(channel, claim.checkpoint))
                .map(|saved| saved.eventRoot)
        } else {
            held.get_index_pk()
                .get(&(channel, claim.checkpoint))
                .map(|saved| saved.rangeRoot)
        };
        if let Some(saved) = saved {
            if saved != claim.rangeRoot {
                abort_message(if by_block {
                    "another event root is held for that block"
                } else {
                    "another range root is held for that checkpoint"
                });
            }
            return;
        }
        // The claim starts from the consensus held; or it followed no
        // change and names the consensus held.
        if claim.fromConsensus != row.consensus {
            abort_message("the checkpoint does not start from the consensus held for that channel");
        }
        require_verifiers(&row.verifiers);
        if claim.changes != 0 {
            row.consensus = claim.toConsensus;
            row.changes = row.changes.saturating_add(claim.changes);
            // A checkpoint is proven only by a BFT set.
            row.anyOneProducer = false;
            table.put(&row).unwrap();
        } else if claim.toConsensus != row.consensus {
            abort_message("a checkpoint that followed no change of producers must end at the consensus it starts from");
        }
        if by_block {
            let passed: Vec<BlockRoot> = blocks
                .get_index_by_drop()
                .range((i64::MIN, [0u8; 32].into(), 0)..(now + 1, [0u8; 32].into(), 0))
                .take(DROPPED_FOR_ONE)
                .collect();
            for old in passed {
                blocks.erase(&(old.channel, old.block));
            }
            blocks
                .put(&BlockRoot {
                    channel,
                    block: claim.checkpoint,
                    eventRoot: claim.rangeRoot,
                    drop: now + BLOCK_ROOT_LIFE,
                })
                .unwrap();
            return;
        }
        let passed: Vec<Checkpoint> = held
            .get_index_by_drop()
            .range((i64::MIN, [0u8; 32].into(), 0)..(now + 1, [0u8; 32].into(), 0))
            .take(DROPPED_FOR_ONE)
            .collect();
        for old in passed {
            held.erase(&(old.channel, old.checkpoint));
        }
        held.put(&Checkpoint {
            channel,
            checkpoint: claim.checkpoint,
            rangeRoot: claim.rangeRoot,
            drop: now + CHECKPOINT_LIFE,
        })
        .unwrap();
    }

    /// THE LEAVES AN EVENTS CLAIM PROVES ON A CHANNEL: the checkpoint
    /// claim, if given, is taken; the events claim is of the channel's
    /// chain, names the range root held for its checkpoint, and its
    /// digest is a claim of the transaction.
    fn leaves_proven(
        row: &Channel,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        now: i64,
    ) -> Vec<Checksum256> {
        let channel = row.channel;
        if let Some(claim) = checkpoint {
            take_checkpoint(channel, claim, now);
        }
        if events.chain != row.chain {
            abort_message("the events claim is of another chain than the channel's");
        }
        let leaves = events.leaves.clone();
        // Under a checkpoint's range root, or under one block's own event
        // root: by what the transaction carries the claim as.
        if carried(&RelayClaim::Events(events.clone())) {
            let Some(saved) = CheckpointTable::read()
                .get_index_pk()
                .get(&(channel, events.checkpoint))
            else {
                abort_message("that checkpoint is not held on the channel: give its claim");
            };
            if events.rangeRoot != saved.rangeRoot {
                abort_message("the events claim names another range root than the one held for that checkpoint");
            }
        } else if carried(&RelayClaim::BlockEvents(events.clone())) {
            let Some(saved) = BlockRootTable::read()
                .get_index_pk()
                .get(&(channel, events.checkpoint))
            else {
                abort_message("that block's event root is not held on the channel: give its claim");
            };
            if events.rangeRoot != saved.eventRoot {
                abort_message(
                    "the events claim names another event root than the one held for that block",
                );
            }
        } else {
            abort_message("the transaction carries no events claim that is the one given");
        }
        leaves
    }

    /// SETS WHAT A CHANNEL'S CHAIN CALLS ITSELF, on a proof. Anyone may
    /// call. `serial`, `time`, `name`, `profile`: the value of the name
    /// event the other chain's Branding service emitted (the profile is
    /// the content id of its profile document, 36 bytes, or empty for
    /// none). relay computes that
    /// event's leaf itself (emitter `branding`, the key `name`, the pssz
    /// of the three) and requires it among the leaves `events` proves
    /// under a checkpoint of THIS channel, as `accept` requires a
    /// record's. A name is at most an account name long.
    ///
    /// A HIGHER SERIAL REPLACES the name held. The same or a lower one
    /// does nothing, and is not a failure: two carriers do not fail each
    /// other, and an old proof takes nothing back.
    ///
    /// WHAT IT SAYS: that this line of producers calls its chain so. Not
    /// that the name is its alone (another channel may prove the same
    /// one), and not that it still is (nothing removes a name the chain
    /// has since changed: `nameTime` says how old it is).
    #[action]
    fn setName(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        serial: u32,
        time: i64,
        name: String,
        profile: Vec<u8>,
    ) {
        if name.len() > relay_core::MAX_NAME || serial == 0 {
            abort_message(
                "that is not a name event: a name is an account name, and its serial is at least 1",
            );
        }
        if !profile.is_empty() && !relay_core::is_content_id(&profile) {
            abort_message("that is not a name event: a profile is named by the content id of one raw chunk, 36 bytes");
        }
        let table = ChainTable::read_write();
        let Some(row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        let leaves = leaves_proven(&row, checkpoint, events, now());
        let event = relay_core::NameEvent {
            serial,
            time,
            name,
            profile,
        };
        if !leaves.contains(&relay_core::name_leaf(&event)) {
            abort_message("that name is not among the leaves proven: only what the chain's branding service emitted names it");
        }
        // (The row again: the checkpoint may have moved its consensus.)
        let mut row = table.get_index_pk().get(&channel).unwrap();
        if serial <= row.nameSerial {
            return;
        }
        row.name = event.name;
        row.profile = event.profile;
        row.nameSerial = serial;
        row.nameTime = time;
        table.put(&row).unwrap();
    }

    /// KEEPS A CHANNEL'S PROFILE IN THIS CHAIN'S OWN CONTENT STORE, so that
    /// every device here reads it with no call to another network.
    /// Anyone may call, and pays for the storage (the content store bills
    /// the transaction's payer). `document`: the profile document, whose
    /// content id must be the one the channel holds (one raw chunk, at
    /// most 16 KiB). `icon`: the image the document names as its `icon`,
    /// if it names one and the caller has it: its content id must be that
    /// one (one raw chunk, at most 32 KiB). Each is stored under this
    /// account's files (`profile-<id>`, `icon-<id>`), where it stays.
    ///
    /// Nothing is trusted but the two hashes: the bytes are the ones
    /// proven, whoever hands them in.
    #[action]
    fn keep(channel: ChannelId, document: Vec<u8>, icon: Option<Vec<u8>>) {
        let Some(row) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if document.len() > relay_core::MAX_PROFILE
            || row.profile.is_empty()
            || relay_core::content_id(&document) != row.profile
        {
            abort_message("that is not the profile document proven for the channel");
        }
        let store = |name: &str, content: Vec<u8>| {
            let id = ipfs_core::Cid::of_chunk(&content);
            // The objective tier: the one that is certain to be kept.
            ipfs::Wrapper::call().putChunks(
                vec![ipfs::ChunkIn {
                    hash: id.digest.into(),
                    data: content,
                }],
                0,
            );
            ipfs::Wrapper::call().setPath(format!("{name}-{id}"), id.to_string());
        };
        if let Some(icon) = icon {
            // The icon the document names: its `icon` member, a content
            // id in text.
            let named = psio::pjson::decode(&document)
                .ok()
                .and_then(|value| match value {
                    psio::pjson::Value::Object(members) => members
                        .into_iter()
                        .find(|(name, _)| *name == b"icon")
                        .and_then(|(_, value)| value.as_str())
                        .and_then(ipfs_core::Cid::parse),
                    _ => None,
                });
            if icon.len() > relay_core::MAX_ICON
                || named != Some(ipfs_core::Cid::of_chunk(&icon))
                || !named.is_some_and(|id| id.is_raw())
            {
                abort_message("that is not the icon the profile document names");
            }
            store("icon", icon);
        }
        store("profile", document);
    }

    /// THE ONE CHECK OF A RECORD AGAINST ITS PROOF, the same for
    /// `accept` and for `void`: the channel is the one the service the
    /// message is for listens on for the message's chain; the checkpoint
    /// claim, if given, is taken; the events claim is the transaction's,
    /// is of the channel's chain, and names the range root held for its
    /// checkpoint; the record is from that chain, for this chain; and
    /// its leaf, computed here from its bytes (emitter `relay`, the key
    /// of its `toChain` and `seq`, the pssz of the whole record), is
    /// among the claim's leaves.
    fn proven(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        message: &Record,
        now: i64,
    ) {
        let Some(row) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        match counts_on(message.toService, &row.chain) {
            Some(declared) if declared == channel => {}
            Some(_) => abort_message(
                "the service the message is for listens to that chain on another channel",
            ),
            None => abort_message(
                "the service the message is for has declared no channel for that chain",
            ),
        }
        let leaves = leaves_proven(&row, checkpoint, events, now);
        if message.fromChain != row.chain {
            abort_message("a message is not from the channel's chain");
        }
        if message.toChain != own_chain() {
            abort_message("a message is for another chain");
        }
        // The leaf is computed here, never taken from the caller.
        if !leaves.contains(&message_leaf(
            &message.toChain,
            message.seq,
            &psio::to_pssz(message),
        )) {
            abort_message("a message is not among the leaves proven");
        }
    }

    /// ACCEPTS A MESSAGE: called by THE SERVICE THE MESSAGE IS FOR, from
    /// an action of its own, in the transaction that carries the proof.
    ///
    /// `channel`: the channel the caller listens on for the message's
    /// chain (`listen`). `events`: the claim that the record's leaf is
    /// under a checkpoint's range root. `checkpoint`: the claim of that
    /// checkpoint; not needed when its range root is already held here
    /// (somebody's earlier `accept`, `void` or `checkpoint` left it).
    /// Each claim's digest is a claim of the transaction for
    /// `verify-rly`. `record`: the message's record.
    ///
    /// ANSWERS THE RECORD, and records that it is processed, when: the
    /// caller is `record.toService`; the proof holds (`proven` above);
    /// this chain's block time is before `record.expires`; and it has
    /// not been processed. ANSWERS NOTHING, and changes nothing, when it
    /// has been processed already (accepted or voided): that is not a
    /// failure, so a transaction that receives and then does more goes
    /// through when somebody received a block earlier. "Nothing" means
    /// only that: the caller and the proof were checked first, and a
    /// record is held for this message under this channel. It is never
    /// the answer to a check that failed.
    ///
    /// FAILS for a wrong caller, a wrong channel, a claim that is missing
    /// or is not the transaction's, a record that is not proven, and a
    /// message that has expired.
    ///
    /// THE BODY IS THE CALLER'S TO CHECK. What is answered says that the
    /// sending service sent a message with the body hash `bodyHash`. The
    /// caller was handed a body by whoever called it: it must require
    /// that the SHA-256 of that body is `record.bodyHash` before it acts
    /// on a byte of it. A service that does not acts on whatever it was
    /// handed, with a true record beside it.
    ///
    /// NOTHING ELSE IS DONE: no service is called, nothing of the message
    /// is kept. If the caller's action fails after this, its transaction
    /// is undone and the message is as it was, to be accepted later with
    /// the same proof. Nobody else's message is touched either way.
    #[action]
    fn accept(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
    ) -> Option<Record> {
        if get_sender() != record.toService {
            abort_message("only the service a message is for accepts it");
        }
        let now = now();
        proven(channel, checkpoint, events, &record, now);
        // NOTHING IS ANSWERED ONLY HERE: every check has passed, and a
        // record is held for this message under this channel, its own.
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
        drop_processed(now);
        table
            .put(&Processed {
                channel,
                seq: record.seq,
                expires: record.expires,
            })
            .unwrap();
        Some(record)
    }

    /// VOIDS A MESSAGE THAT EXPIRED UNACCEPTED, and tells the service
    /// that sent it. Anyone may call: it is not the receiving service's
    /// to refuse. No body is needed.
    ///
    /// The record is checked against its proof EXACTLY AS `accept`
    /// checks it (`proven` above), on the channel the service it is for
    /// listens on: a void is made only of a message the other chain's
    /// `relay` really sent, and only where that service would have
    /// accepted it. A service that has declared no channel for the chain
    /// has nothing voided.
    ///
    /// ALLOWED ONLY IN THE WINDOW: this chain's block time is at or after
    /// `record.expires` and before `record.expires + VOID_WINDOW`.
    /// REFUSED if the message has been processed (accepted, or voided
    /// already). A notice (a record from `relay`) is never voided.
    ///
    /// It records the message as processed, keeps for good who sent it
    /// and its body hash, and sends the notice: see `notify`.
    #[action]
    fn void(
        channel: ChannelId,
        checkpoint: Option<CheckpointClaim>,
        events: EventsClaim,
        record: Record,
    ) {
        if record.fromService == RELAY {
            abort_message("a notice is not voided");
        }
        let now = now();
        proven(channel, checkpoint, events, &record, now);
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
        drop_processed(now);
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

    /// Sends the notice of a voided message to the service that sent it.
    fn tell(chain: ChainId, voided: &VoidedRow) {
        let body = Voided {
            seq: voided.seq,
            bodyHash: voided.bodyHash,
        }
        .body();
        emit(chain, RELAY, voided.fromService, sha256(&body), MAX_DAYS);
    }

    /// SENDS THE NOTICE OF A VOID AGAIN. Anyone may call, at any time: a
    /// notice is an ordinary message with an expiry of its own (22
    /// days), and one that expired uncarried is simply sent again.
    /// `channel`: the channel the message was voided on; `seq`: its
    /// number.
    ///
    /// THE NOTICE: a record whose `fromService` is `relay`. That member
    /// is set by the sending chain's `relay` from its caller and never by
    /// the caller, and `relay` sends in its own name only here: so NO
    /// SERVICE CAN SEND A MESSAGE THAT READS AS A NOTICE. It goes to the
    /// service that sent the voided message, on the chain it was sent
    /// from. Its body, which relay does not hold and anyone rebuilds, is
    /// the pssz of `Voided { seq, bodyHash }`: the voided message's
    /// number among those from that chain to this one, and its body
    /// hash (40 bytes, no size before them); the notice's own `bodyHash`
    /// is the SHA-256 of them. The chain that voided is the notice's `fromChain`. It is
    /// accepted like any message, and is never voided itself.
    ///
    /// The same void can be told more than once: THE SERVICE THAT IS
    /// TOLD keeps its own record of what it has undone.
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

    /// The channel this chain's producers endorsed for `chain`, if any.
    #[action]
    fn endorsed(chain: ChainId) -> Option<ChannelId> {
        channels_of(&chain)
            .into_iter()
            .find(|channel| channel.endorsed)
            .map(|channel| channel.channel)
    }

    /// A channel, if there is one of that id.
    #[action]
    fn channel(id: ChannelId) -> Option<Channel> {
        ChainTable::read().get_index_pk().get(&id)
    }
}
