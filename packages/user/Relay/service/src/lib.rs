//! The relay service (gofractally/psibase#2448; the design book's
//! `services/relay.md`; a calling service's view: `../INTERFACE.md`).
//!
//! `relay` carries a message from a service on one chain to a service on
//! another. On the sending chain it numbers the message and emits it as
//! one merkle event. On the receiving chain it accepts the message on a
//! proof, records the delivery, and calls the receiving service.
//!
//! WHAT `relay` READS OF A PROOF: THE CLAIMS OF THE TRANSACTION, AND
//! NOTHING ELSE. A header, a signature and a path are claim proofs: the
//! node gives them to the verify service `verify-relay` with the claim,
//! before the transaction runs, and `relay` never sees them. `relay`
//! compares each claim with what it holds, and computes every leaf hash
//! itself from the message it is given.
#![allow(non_snake_case)]

pub use relay_core as core;
pub use relay_core::{ChainId, ChannelId, Message, MAX_PAYLOAD};

/// How far past the first number not delivered a message may be delivered:
/// the delivery record of a channel is one bit for each number above that
/// mark, and this bounds its row.
pub const MAX_AHEAD: u64 = 65_536;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};
    use relay_core::{ChainId, ChannelId};

    /// A verify service the registered consensus names, and its code hash
    /// there. A signature of that chain is checked by the local service of
    /// the same name, which must have the same code.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Verifier {
        pub service: AccountNumber,
        pub codeHash: Checksum256,
    }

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
        /// THE SENDING CHAIN IS CRASH-TOLERANT (CFT): a proof is the word
        /// of any one of its producers (relay.md RL-O14). Such a channel
        /// is never endorsed.
        pub anyOneProducer: bool,
        /// Whether the producers were proven to descend from the chain
        /// id. Not built: every channel rests on the producers its
        /// registrant gave.
        pub descentProven: bool,
        /// Advisory addresses of nodes of the chain.
        pub endpoints: Vec<String>,
        pub registrant: AccountNumber,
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

    /// What has been delivered on a channel (relay.md "Delivered"): every
    /// `seq` below `mark`, and each `seq` above it whose bit is set (bit
    /// `i` of `bits`, least significant first, is `mark + i`).
    ///
    /// DIFFERS FROM relay.md, which keys the record by chain id: two
    /// channels of one chain id are two sets of producers, and a false
    /// one must not be able to mark a number delivered for the true one.
    #[table(name = "DeliveredTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Delivered {
        #[primary_key]
        pub channel: ChannelId,
        pub mark: u64,
        pub bits: Vec<u8>,
    }

    impl Delivered {
        pub fn has(&self, seq: u64) -> bool {
            if seq < self.mark {
                return true;
            }
            let at = seq - self.mark;
            self.bits.get((at / 8) as usize).is_some_and(|byte| byte >> (at % 8) & 1 == 1)
        }

        /// Records `seq`. The caller has checked it is not recorded and is
        /// less than `MAX_AHEAD` past the mark.
        pub fn set(&mut self, seq: u64) {
            let at = (seq - self.mark) as usize;
            if self.bits.len() <= at / 8 {
                self.bits.resize(at / 8 + 1, 0);
            }
            self.bits[at / 8] |= 1 << (at % 8);
            // Move the mark past every number delivered in a row.
            let mut run = 0usize;
            while self.bits.get(run / 8).is_some_and(|byte| byte >> (run % 8) & 1 == 1) {
                run += 1;
            }
            if run > 0 {
                let total = self.bits.len() * 8;
                let mut moved = vec![0u8; self.bits.len()];
                for from in run..total {
                    if self.bits[from / 8] >> (from % 8) & 1 == 1 {
                        let to = from - run;
                        moved[to / 8] |= 1 << (to % 8);
                    }
                }
                while moved.last() == Some(&0) {
                    moved.pop();
                }
                self.bits = moved;
                self.mark += run as u64;
            }
        }
    }

    /// The channel of the delivery in progress: present only while a
    /// receiving service's `onMessage` runs.
    #[table(name = "DeliveringTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Delivering {
        pub channel: ChannelId,
    }
    impl Delivering {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// One message as a carrier hands it to `deliver`: the key of its merkle
/// event on the sending chain, and its bytes as emitted there.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Carried {
    pub key: Vec<u8>,
    pub message: Vec<u8>,
}

/// WHAT A RECEIVING SERVICE IMPLEMENTS: an action of this name and these
/// arguments. There is no trait; `relay` calls it on the service a message
/// names.
#[psibase::service(name = "relay-recv", actions = "ReceiverActions", wrapper = "Receiver", structs = "receiver_structs", dispatch = false, pub_constant = false)]
#[allow(non_snake_case, unused_variables)]
pub mod receiver {
    use psibase::AccountNumber;
    use relay_core::ChainId;

    /// A proven message. `payload` is the bytes as sent; the receiver
    /// validates them as its own type. The receiver MUST check that its
    /// caller (`get_sender()`) is `relay`, and that `fromChain` and
    /// `fromService` are ones it accepts. `relay.delivering()` gives the
    /// channel the message was proven on. If this fails, the delivery is
    /// undone and can be made again.
    #[action]
    fn onMessage(fromChain: ChainId, fromService: AccountNumber, payload: Vec<u8>) {
        unimplemented!()
    }
}

#[psibase::service(name = "relay", tables = "tables", recursive = true)]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{Carried, MAX_AHEAD};
    use psibase::services::{merkle, producers, transact};
    use psibase::*;
    use relay_core::{channel_id, message_key, message_leaf, read_consensus, ChainId, ChannelId, EventsClaim, Message, ProducerChange, RelayClaim, MAX_PAYLOAD};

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
    fn require_verifiers(verifiers: &[Verifier]) {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        for verifier in verifiers {
            let code = kv_get::<CodeRow, _>(&native, &code_key(verifier.service)).unwrap();
            let same = code.is_some_and(|code| code.flags & CodeRow::IS_VERIFY != 0 && code.codeHash == verifier.codeHash);
            if !same {
                abort_message(&format!(
                    "this chain does not have the verify service {} with the code that chain's consensus names: its signatures cannot be checked here",
                    verifier.service
                ));
            }
        }
    }

    /// The claims of the transaction now running that are relay's.
    fn claims() -> Vec<RelayClaim> {
        transact::Wrapper::call().getTransaction().claims.iter().filter_map(RelayClaim::from_claim).collect()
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
    /// label. `producers`: the pssz bytes of the other chain's
    /// `JointConsensus` as its node holds them; `relay` stores their hash
    /// (its `consensusState`). `changes`: the producer changes since the
    /// chain began; must be empty. `endpoints`: advisory addresses of its
    /// nodes.
    ///
    /// THIS IS THE TRUST DECISION (RL-R17). The proof that these
    /// producers descend from the chain id is not built: the channel
    /// rests on the producers given, and is marked so (`descentProven` is
    /// false). A channel for a crash-tolerant chain is marked
    /// `anyOneProducer`.
    #[action]
    fn register(chainId: ChainId, name: String, producers: Vec<u8>, changes: Vec<ProducerChange>, endpoints: Vec<String>) -> ChannelId {
        if chainId == own_chain() {
            abort_message("a chain does not register itself");
        }
        if !changes.is_empty() {
            abort_message("a registration that follows changes of producers is not accepted yet: give the consensus now in force");
        }
        if name.len() > 64 || endpoints.len() > 8 || endpoints.iter().any(|endpoint| endpoint.len() > 256) {
            abort_message("a name is at most 64 bytes; at most 8 addresses of at most 256 bytes");
        }
        let (state, consensus) = read_consensus(&producers).unwrap_or_else(|why| abort_message(why));
        if consensus.next.is_some() {
            abort_message("that chain is changing its producers: register it when the change has ended");
        }
        let verifiers: Vec<Verifier> = consensus.current.services.iter().map(|service| Verifier { service: service.codeNum, codeHash: service.codeHash }).collect();
        for producer in consensus.current.data.producers() {
            if !verifiers.iter().any(|verifier| verifier.service == producer.auth.service) {
                abort_message("a producer's key names a verify service that chain's consensus does not: its blocks are not signed");
            }
        }
        require_verifiers(&verifiers);
        let channel = channel_id(&chainId, &state);
        let table = ChainTable::read_write();
        if table.get_index_pk().get(&channel).is_some() {
            abort_message("that chain is already registered with these producers");
        }
        table
            .put(&Channel {
                channel,
                chain: chainId,
                start: state,
                name,
                consensus: state,
                changes: 0,
                endorsed: false,
                anyOneProducer: matches!(consensus.current.data, ConsensusData::CftConsensus(_)),
                descentProven: false,
                endpoints,
                registrant: get_sender(),
                verifiers,
            })
            .unwrap();
        channel
    }

    /// MARKS THE CHANNEL SERVICES USE BY DEFAULT for its chain id. Only
    /// this chain's producers may. A channel that trusts any one producer
    /// is never endorsed (RL-O14).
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
        for mut other in channels_of(&row.chain) {
            if other.endorsed && other.channel != channel {
                other.endorsed = false;
                table.put(&other).unwrap();
            }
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

    /// TAKES A CHECKPOINT of `fromChain`. Anyone may call. The
    /// transaction carries a `CheckpointClaim` for that chain, which
    /// `verify-relay` has checked against its proof. `relay` requires
    /// that the claim starts from the consensus it holds for a channel of
    /// that chain, and saves the range root. One already held is skipped.
    #[action]
    fn checkpoint(fromChain: ChainId) {
        let mut found = false;
        for claim in claims() {
            let RelayClaim::Checkpoint(claim) = claim else { continue };
            if claim.chain != fromChain {
                continue;
            }
            found = true;
            let Some(channel) = channels_of(&fromChain).into_iter().find(|channel| channel.consensus == claim.fromConsensus) else {
                abort_message("the checkpoint does not start from the consensus held for that chain");
            };
            // No change of producers is followed yet.
            if claim.changes != 0 || claim.toConsensus != channel.consensus {
                abort_message("the checkpoint names another consensus than the one held: a change of producers is not followed yet");
            }
            if claim.rangeRoot == [0u8; 32] {
                abort_message("the checkpoint has no merkle event under it");
            }
            require_verifiers(&channel.verifiers);
            let table = CheckpointTable::read_write();
            match table.get_index_pk().get(&(channel.channel, claim.checkpoint)) {
                Some(held) if held.rangeRoot == claim.rangeRoot => {}
                Some(_) => abort_message("another range root is held for that checkpoint"),
                None => table.put(&Checkpoint { channel: channel.channel, checkpoint: claim.checkpoint, rangeRoot: claim.rangeRoot }).unwrap(),
            }
        }
        if !found {
            abort_message("the transaction carries no checkpoint claim for that chain");
        }
    }

    /// The claim and channel a delivery stands on: an `EventsClaim` of
    /// this transaction for the chain and checkpoint, naming the range
    /// root a channel of that chain holds for the checkpoint.
    fn proven(fromChain: &ChainId, checkpoint: u32) -> (Channel, EventsClaim) {
        let claims: Vec<EventsClaim> = claims()
            .into_iter()
            .filter_map(|claim| match claim {
                RelayClaim::Events(claim) if claim.chain == *fromChain && claim.checkpoint == checkpoint => Some(claim),
                _ => None,
            })
            .collect();
        if claims.is_empty() {
            abort_message("the transaction carries no events claim for that chain and checkpoint");
        }
        let held = CheckpointTable::read();
        for channel in channels_of(fromChain) {
            if let Some(saved) = held.get_index_pk().get(&(channel.channel, checkpoint)) {
                if let Some(claim) = claims.iter().find(|claim| claim.rangeRoot == saved.rangeRoot) {
                    return (channel, claim.clone());
                }
            }
        }
        abort_message("the events claim does not name a range root held for that chain and checkpoint: post the checkpoint first")
    }

    /// DELIVERS MESSAGES from `fromChain`. Anyone may call. The
    /// transaction carries an `EventsClaim` for that chain and
    /// checkpoint, which `verify-relay` has checked against its proof.
    /// `relay` requires that the claim names the range root it saved,
    /// computes each message's leaf itself (emitter `relay`, the key of
    /// its `toChain` and `seq`, its bytes) and requires it among the
    /// claim's leaves. A message for another chain is refused. One
    /// already delivered is skipped. The delivery is recorded, then the
    /// receiving service is called; if that fails the transaction fails
    /// and the record is undone with it.
    #[action]
    fn deliver(fromChain: ChainId, checkpoint: u32, messages: Vec<Carried>) {
        if DeliveringTable::read().get_index_pk().get(&()).is_some() {
            abort_message("a delivery is in progress");
        }
        let (channel, claim) = proven(&fromChain, checkpoint);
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
            if message.fromChain != fromChain {
                abort_message("a message is not from the chain named");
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
            let mut record = table.get_index_pk().get(&channel.channel).unwrap_or(Delivered { channel: channel.channel, mark: 0, bits: Vec::new() });
            if record.has(message.seq) {
                continue;
            }
            if message.seq - record.mark >= MAX_AHEAD {
                abort_message("a message is too far past the first one not delivered: deliver the earlier ones first");
            }
            // Mark, then call.
            record.set(message.seq);
            table.put(&record).unwrap();
            DeliveringTable::read_write().put(&Delivering { channel: channel.channel }).unwrap();
            crate::Receiver::call_to(message.toService).onMessage(fromChain, message.fromService, message.payload);
            DeliveringTable::read_write().erase(&());
        }
    }

    /// Changes the advisory addresses of the channels of `chainId` that
    /// the caller registered.
    #[action]
    fn setEndpoints(chainId: ChainId, endpoints: Vec<String>) {
        if endpoints.len() > 8 || endpoints.iter().any(|endpoint| endpoint.len() > 256) {
            abort_message("at most 8 addresses of at most 256 bytes");
        }
        let table = ChainTable::read_write();
        let mut any = false;
        for mut channel in channels_of(&chainId) {
            if channel.registrant == get_sender() {
                channel.endpoints = endpoints.clone();
                table.put(&channel).unwrap();
                any = true;
            }
        }
        if !any {
            abort_message("the caller registered no channel of that chain");
        }
    }

    /// THE CHANNEL THE MESSAGE BEING DELIVERED WAS PROVEN ON. For a
    /// receiving service, inside its `onMessage`; fails anywhere else.
    #[action]
    fn delivering() -> ChannelId {
        match DeliveringTable::read().get_index_pk().get(&()) {
            Some(row) => row.channel,
            None => abort_message("no delivery is in progress"),
        }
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

#[cfg(test)]
mod tests;
