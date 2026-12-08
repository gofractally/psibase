//! The relay service (gofractally/psibase#2448; the design book's
//! `services/relay.md`; a calling service's view: `../INTERFACE.md`).
//!
//! `relay` carries a message from a service on one chain to a service on
//! another. On the sending chain it numbers the message and emits it as
//! one merkle event. On the receiving chain it accepts the message on a
//! proof, records the delivery and puts the message in an inbox, from
//! which the receiving service takes it. `relay` calls no service.
//!
//! WHAT `relay` READS OF A PROOF: THE CLAIMS OF THE TRANSACTION, AND
//! NOTHING ELSE. A header, a signature and a path are claim proofs: the
//! node gives them to the verify service `verify-rly` with the claim,
//! before the transaction runs, and `relay` never sees them. `relay`
//! compares each claim with what it holds, and computes every leaf hash
//! itself from the message it is given.
#![allow(non_snake_case)]

pub use relay_core as core;
pub use relay_core::{Carried, ChainId, ChannelId, Message, MAX_PAYLOAD};

/// How many messages may wait in one service's inbox on one channel,
/// unless the service has set its own limit: at 1,088 bytes a row at
/// most, 256 rows are at most 279 kB a channel.
pub const INBOX_LIMIT: u32 = 256;

/// How many messages one row of the delivery record covers: a bit each
/// (relay.md "What relay keeps": 4,096, a row of 512 bytes).
pub const DELIVERED_ROW: u64 = 4096;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};
    pub use relay_core::Verifier;
    use relay_core::{ChainId, ChannelId};

    /// ONE CHANNEL (relay.md "Chains"): a registration of a sending chain,
    /// named by the chain id and the consensus it was registered with.
    #[table(name = "ChainTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Channel {
        /// `sha256(pssz((chain, start)))`.
        pub channel: ChannelId,
        pub chain: ChainId,
        /// The consensusState the channel was registered with.
        pub start: Checksum256,
        pub name: String,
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
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Sent {
        #[primary_key]
        pub chain: ChainId,
        pub next: u64,
    }

    /// A checkpoint held (relay.md "Checkpoints").
    #[table(name = "CheckpointTable", index = 2)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Checkpoint {
        pub channel: ChannelId,
        pub checkpoint: u32,
        pub rangeRoot: Checksum256,
    }
    impl Checkpoint {
        #[primary_key]
        fn pk(&self) -> (ChannelId, u32) {
            (self.channel, self.checkpoint)
        }
    }

    /// WHAT HAS BEEN DELIVERED ON A CHANNEL (relay.md "Delivered"): one
    /// bit a message, in rows of 4,096 numbers. Bit `seq % 4096` of row
    /// `seq / 4096` (least significant bit of each byte first) is set
    /// when the message is proven here, and is never cleared: in the
    /// inbox or taken, it is not delivered again. A row is made when the
    /// first of its numbers is delivered. Any number at any time: there
    /// is no window and no order.
    #[table(name = "DeliveredTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Delivered {
        pub channel: ChannelId,
        /// `seq / 4096`.
        pub row: u64,
        /// 512 bytes.
        pub bits: Vec<u8>,
    }
    impl Delivered {
        #[primary_key]
        fn pk(&self) -> (ChannelId, u64) {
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

    /// THE INBOX (relay.md): a delivered message, until the service it is
    /// for takes it: the sending service and the payload. `relay` calls
    /// no service: the receiving service takes its message with `take`,
    /// in an action of its own, and the row goes.
    #[table(name = "InboxTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Inbox {
        pub channel: ChannelId,
        pub toService: AccountNumber,
        pub seq: u64,
        pub fromService: AccountNumber,
        pub payload: Vec<u8>,
    }
    impl Inbox {
        #[primary_key]
        fn pk(&self) -> (ChannelId, AccountNumber, u64) {
            (self.channel, self.toService, self.seq)
        }
    }

    /// HOW MANY MESSAGES WAIT in a service's inbox on a channel. Kept by
    /// `deliver` and `take`. For one channel and one service: a count
    /// across channels would let a channel of anyone's making fill a
    /// service's inbox for the true one.
    #[table(name = "WaitingTable", index = 5)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Waiting {
        pub channel: ChannelId,
        pub toService: AccountNumber,
        pub count: u32,
    }
    impl Waiting {
        #[primary_key]
        fn pk(&self) -> (ChannelId, AccountNumber) {
            (self.channel, self.toService)
        }
    }

    /// THE LIMIT A SERVICE SET for its own inbox on each channel. No row:
    /// `INBOX_LIMIT`. Zero: it accepts nothing.
    #[table(name = "InboxLimitTable", index = 6)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct InboxLimit {
        #[primary_key]
        pub service: AccountNumber,
        pub limit: u32,
    }
}

/// What became of one message given to `deliver`: the action returns one
/// of these for each message, in the order given.
pub mod outcome {
    /// Delivered by this call: marked, and in the inbox.
    pub const DELIVERED: u8 = 0;
    /// It was delivered before: nothing was done.
    pub const ALREADY: u8 = 1;
    /// LEFT OUT: the inbox of the service it is for, on this channel, is
    /// full. Not marked, not kept: the same proof delivers it later.
    pub const INBOX_FULL: u8 = 2;

    /// What `deliver` answered in a transaction's trace: one outcome for
    /// each message of each `deliver` in it, in order. What a carrier
    /// reads after it posts.
    pub fn of(trace: &psibase::TransactionTrace) -> Vec<u8> {
        fn within(action: &psibase::ActionTrace, out: &mut Vec<u8>) {
            if action.action.service == crate::SERVICE && action.action.method == psibase::MethodNumber::from("deliver") {
                out.extend(psio::from_pssz::<Vec<u8>>(&action.raw_retval).unwrap_or_default());
            }
            for inner in &action.inner_traces {
                if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                    within(inner, out);
                }
            }
        }
        let mut out = Vec::new();
        trace.action_traces.iter().for_each(|action| within(action, &mut out));
        out
    }
}

/// A message as the service it is for takes it out of the inbox.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Received {
    /// The chain it was sent on: the channel's chain.
    pub fromChain: ChainId,
    /// The service that sent it there.
    pub fromService: psibase::AccountNumber,
    /// The bytes as sent. The receiver validates them as its own type.
    pub payload: Vec<u8>,
}

#[psibase::service(name = "relay", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{Carried, Received, DELIVERED_ROW, INBOX_LIMIT};
    use psibase::services::{merkle, producers, transact};
    use psibase::*;
    use relay_core::{channel_id, message_key, message_leaf, ChainId, ChannelId, CheckpointClaim, DescentClaim, EventsClaim, Message, RelayClaim, MAX_PAYLOAD};

    fn own_chain() -> ChainId {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key()).unwrap().unwrap().chainId
    }

    fn channels_of(chain: &ChainId) -> Vec<Channel> {
        ChainTable::read().get_index_by_chain().range((*chain, [0u8; 32])..=(*chain, [0xffu8; 32])).collect()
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
        let consensus = kv_get::<StatusRow, _>(&native, &status_key()).unwrap().unwrap().consensus;
        let services = match &consensus.next {
            Some(next) => &next.consensus.services,
            None => &consensus.current.services,
        };
        for verifier in verifiers {
            let same = services.iter().any(|code| code.codeNum == verifier.service && code.codeHash == verifier.codeHash);
            if !same {
                abort_message(&format!(
                    "this chain does not have the verify service {} with the code that chain's consensus names: its signatures cannot be checked here",
                    verifier.service
                ));
            }
        }
    }

    /// WHETHER THE TRANSACTION NOW RUNNING CARRIES THIS CLAIM: its digest,
    /// as a claim for `verify-rly`, which the node had checked against
    /// its proof before any action ran. Nothing else of the
    /// transaction's claims is read.
    fn carried(claim: &RelayClaim) -> bool {
        claim.is_among(&transact::Wrapper::call().getTransaction().claims)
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
    /// `chainId`: the id of the other chain's first block. `name`: a
    /// label. `claim`: that the chain `claim.chain`, which must be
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
    fn register(chainId: ChainId, name: String, claim: DescentClaim) -> ChannelId {
        if chainId == own_chain() {
            abort_message("a chain does not register itself");
        }
        if claim.chain != chainId {
            abort_message("the claim is of another chain than the one to register");
        }
        if name.len() > 64 {
            abort_message("a name is at most 64 bytes");
        }
        let proven = claim.clone();
        if !carried(&RelayClaim::Descent(claim)) {
            abort_message("the transaction carries no claim that these producers descend from that chain id");
        }
        require_verifiers(&proven.verifiers);
        let channel = channel_id(&proven.chain, &proven.consensus);
        let table = ChainTable::read_write();
        if table.get_index_pk().get(&channel).is_some() {
            abort_message("that chain is already registered with these producers");
        }
        table
            .put(&Channel {
                channel,
                chain: proven.chain,
                start: proven.consensus,
                name,
                consensus: proven.consensus,
                changes: proven.changes,
                endorsed: false,
                anyOneProducer: proven.anyOneProducer,
                descentProven: true,
                verifiers: proven.verifiers,
            })
            .unwrap();
        channel
    }

    /// MARKS THE CHANNEL SERVICES USE BY DEFAULT for its chain id. Only
    /// this chain's producers may. Once for a chain id: a second is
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
            abort_message("a channel that trusts any one producer of the other chain is never endorsed");
        }
        if channels_of(&row.chain).iter().any(|other| other.endorsed) {
            abort_message("a channel of that chain is already endorsed");
        }
        row.endorsed = true;
        table.put(&row).unwrap();
    }

    /// SENDS A MESSAGE to `toService` on the chain `toChain`. Any service
    /// may call. `fromService` is the caller. `payload`: at most 1024
    /// bytes. `days`: how long the sending chain keeps the proof, 1 to 30.
    /// Returns the message's number among those from this chain to
    /// `toChain`, from 0.
    ///
    /// Sending needs no channel and no registration: a message is tied to
    /// a channel only where a receiving chain proves it on one.
    #[action]
    fn send(toChain: ChainId, toService: AccountNumber, payload: Vec<u8>, days: u16) -> u64 {
        let fromChain = own_chain();
        if toChain == fromChain {
            abort_message("a message is for another chain");
        }
        if payload.len() > MAX_PAYLOAD {
            abort_message("a payload is at most 1024 bytes");
        }
        let table = SentTable::read_write();
        let seq = table.get_index_pk().get(&toChain).map_or(0, |row| row.next);
        table.put(&Sent { chain: toChain, next: seq + 1 }).unwrap();
        let message = Message { fromChain, toChain, seq, fromService: get_sender(), toService, payload };
        merkle::Wrapper::call().emit(0, message_key(&toChain, seq), psio::to_pssz(&message), days);
        seq
    }

    /// TAKES A CHECKPOINT on a channel. Anyone may call. `claim`: that
    /// the channel's chain, from the consensus `claim.fromConsensus`,
    /// came by `claim.changes` changes of producers to
    /// `claim.toConsensus`, under which the checkpoint block
    /// `claim.checkpoint` is final and has the range root
    /// `claim.rangeRoot`. The transaction carries the claim's digest as a
    /// claim for `verify-rly`, which checked it against its proof.
    /// `relay` requires that the claim starts from the consensus the
    /// channel holds, saves the range root, and takes the claim's
    /// `toConsensus` and count of changes as held. A checkpoint already
    /// held is skipped.
    #[action]
    fn checkpoint(channel: ChannelId, claim: CheckpointClaim) {
        let table = ChainTable::read_write();
        let Some(mut row) = table.get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if claim.chain != row.chain {
            abort_message("the checkpoint claim is of another chain than the channel's");
        }
        let proven = claim.clone();
        if !carried(&RelayClaim::Checkpoint(claim)) {
            abort_message("the transaction carries no checkpoint claim that is the one given");
        }
        let claim = proven;
        let held = CheckpointTable::read_write();
        if let Some(saved) = held.get_index_pk().get(&(channel, claim.checkpoint)) {
            if saved.rangeRoot != claim.rangeRoot {
                abort_message("another range root is held for that checkpoint");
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
        held.put(&Checkpoint { channel, checkpoint: claim.checkpoint, rangeRoot: claim.rangeRoot }).unwrap();
    }

    /// DELIVERS MESSAGES proven on a channel: marks each delivered and
    /// puts it in the inbox of the service it is for. Anyone may call.
    /// `claim`: that the leaves `claim.leaves` lie in one block under the
    /// range root `claim.rangeRoot` of the checkpoint `claim.checkpoint`
    /// of the channel's chain. The transaction carries the claim's digest
    /// as a claim for `verify-rly`, which checked it against its proof.
    /// `relay` requires that the claim names the range root it saved for
    /// that checkpoint, computes each message's leaf itself (emitter
    /// `relay`, the key of its `toChain` and `seq`, its bytes) and
    /// requires it among the claim's leaves. A message for another chain
    /// is refused.
    ///
    /// NO SERVICE IS CALLED (relay.md RL-R26): a delivery cannot be made
    /// to fail by the service the message is for. That service takes its
    /// message with `take`, in an action of its own. A message already
    /// delivered on the channel is skipped, not an error. Any number at
    /// any time (RL-R25): a message that is never delivered, or never
    /// taken, holds back no other.
    ///
    /// A FULL INBOX: a service's inbox on a channel holds a limited
    /// number of messages (256, or the limit the service set for
    /// itself). A message for a service whose inbox on this channel is
    /// full is NOT delivered: it is not marked and not kept, the rest of
    /// the messages given go on, and the same proof delivers it later,
    /// once that service has taken something.
    ///
    /// RETURNS, for each message in the order given, what became of it
    /// (`relay::outcome`): 0 delivered now, 1 already delivered, 2 left
    /// out because the inbox is full. A carrier is not done with a
    /// message that was left out.
    #[action]
    fn deliver(channel: ChannelId, claim: EventsClaim, messages: Vec<Carried>) -> Vec<u8> {
        let mut outcomes = Vec::with_capacity(messages.len());
        let Some(row) = ChainTable::read().get_index_pk().get(&channel) else {
            abort_message("there is no such channel");
        };
        if claim.chain != row.chain {
            abort_message("the events claim is of another chain than the channel's");
        }
        let Some(saved) = CheckpointTable::read().get_index_pk().get(&(channel, claim.checkpoint)) else {
            abort_message("that checkpoint is not held on the channel: post the checkpoint first");
        };
        if claim.rangeRoot != saved.rangeRoot {
            abort_message("the events claim names another range root than the one held for that checkpoint");
        }
        let proven = claim.clone();
        if !carried(&RelayClaim::Events(claim)) {
            abort_message("the transaction carries no events claim that is the one given");
        }
        let claim = proven;
        let here = own_chain();
        for carried in messages {
            // Validated before any member is read: the bytes come from
            // another chain.
            let Ok(message) = psio::from_pssz::<Message>(&carried.message) else {
                abort_message("a message's bytes are not a message");
            };
            if message.payload.len() > MAX_PAYLOAD {
                abort_message("a message's bytes are not a message");
            }
            if message.fromChain != row.chain {
                abort_message("a message is not from the channel's chain");
            }
            if message.toChain != here {
                abort_message("a message is for another chain");
            }
            if carried.key != message_key(&message.toChain, message.seq) {
                abort_message("a message's key is not the key of its chain and number");
            }
            // The leaf is computed here, never taken from the carrier.
            let leaf = message_leaf(&message.toChain, message.seq, &carried.message);
            if !claim.leaves.contains(&leaf) {
                abort_message("a message is not among the leaves proven");
            }

            let table = DeliveredTable::read_write();
            let (at_row, at) = (message.seq / DELIVERED_ROW, message.seq % DELIVERED_ROW);
            let mut record = table.get_index_pk().get(&(channel, at_row)).unwrap_or(Delivered { channel, row: at_row, bits: vec![0u8; (DELIVERED_ROW / 8) as usize] });
            if record.has(at) {
                outcomes.push(crate::outcome::ALREADY);
                continue;
            }
            // The inbox of the service it is for, on this channel: full,
            // and the message waits for another day, unmarked.
            let waiting = WaitingTable::read_write();
            let count = waiting.get_index_pk().get(&(channel, message.toService)).map_or(0, |row| row.count);
            if count >= limit_of(message.toService) {
                outcomes.push(crate::outcome::INBOX_FULL);
                continue;
            }
            waiting.put(&Waiting { channel, toService: message.toService, count: count + 1 }).unwrap();
            record.set(at);
            table.put(&record).unwrap();
            InboxTable::read_write().put(&Inbox { channel, toService: message.toService, seq: message.seq, fromService: message.fromService, payload: message.payload }).unwrap();
            outcomes.push(crate::outcome::DELIVERED);
        }
        outcomes
    }

    fn limit_of(service: AccountNumber) -> u32 {
        InboxLimitTable::read().get_index_pk().get(&service).map_or(INBOX_LIMIT, |row| row.limit)
    }

    /// SETS THE CALLER'S OWN INBOX LIMIT: how many messages may wait for
    /// it on each channel. Only a service sets its own: only it knows how
    /// fast it takes. Zero: nothing is delivered for it. Messages already
    /// waiting stay; a lower limit only stops more from arriving.
    #[action]
    fn setInboxLimit(limit: u32) {
        InboxLimitTable::read_write().put(&InboxLimit { service: get_sender(), limit }).unwrap();
    }

    /// TAKES A MESSAGE OUT OF THE INBOX: message `seq` of the channel, if
    /// it is there AND IS FOR THE CALLER. A receiving service calls this
    /// from an action of its own. The message is given once and its row
    /// is removed; it stays marked delivered, so its proof cannot put it
    /// back. Nothing: it has not been delivered, it was taken already, or
    /// it is for another service.
    ///
    /// If the caller's action fails after this, its whole transaction
    /// fails and the message is in the inbox as before: the proof need
    /// not be posted again, and a receiver that always fails holds back
    /// nobody else's message.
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

    /// The channel this chain's producers endorsed for `chain`, if any.
    #[action]
    fn endorsed(chain: ChainId) -> Option<ChannelId> {
        channels_of(&chain).into_iter().find(|channel| channel.endorsed).map(|channel| channel.channel)
    }

    /// A channel, if there is one of that id.
    #[action]
    fn channel(id: ChannelId) -> Option<Channel> {
        ChainTable::read().get_index_pk().get(&id)
    }
}

