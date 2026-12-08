//! The merkle service (gofractally/psibase#2447, `../DESIGN.md`): phase 1
//! of the design book's events page, "Order of implementation". An index
//! service that runs on the chain thread, each event as it is emitted.
//!
//! A service that wants an event to be provable calls `emit`. This
//! service forms the leaf (emitter, key, value: PB-E18; the emitter is
//! whoever called), hands the leaf's hash to the block's tree, which the
//! `events` service holds and `transact` reads into the block header, and
//! keeps the event under (emitter, key, block number, event number)
//! (PB-E20). What it keeps for proofs is in write-only tables: no action,
//! its own included, reads any of it back. The one thing an action reads
//! is the queue of expiries, from which each `emit` drops up to two
//! expired proofs before it keeps the new one. The query service (`r-merkle`) builds
//! proofs from it.

pub use merkle_core as core;
pub use merkle_core::MAX_KEY;

/// The shortest and longest time a proof is kept, in days (events.md
/// PB-E-O17, PB-E-O19: proposed, not approved; provisional here).
pub const MIN_DAYS: u16 = 1;
pub const MAX_DAYS: u16 = 30;

/// How many expired proofs one incoming event drops, at most.
pub const DROPS_PER_EMIT: usize = 2;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// ONE MERKLE EVENT, KEPT FOR ITS PROOF: the leaf (`emitter`, `key`,
    /// `value`), where it is (`block`, and `event`: its place among the
    /// block's merkle events, from 0), and when its proof expires (seconds:
    /// the block's time plus the days stated, PB-E16).
    #[table(name = "EventTable", index = 0, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct EventRow {
        pub block: u32,
        pub event: u32,
        pub emitter: AccountNumber,
        pub key: Vec<u8>,
        pub value: Vec<u8>,
        pub expires: i64,
    }
    impl EventRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.block, self.event)
        }
    }

    /// THE KEY INDEX (PB-E20): (emitter, key, block number, event number).
    /// The end of a key's range is its latest event.
    #[table(name = "ByKeyTable", index = 1, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct KeyRow {
        pub emitter: AccountNumber,
        pub key: Vec<u8>,
        pub block: u32,
        pub event: u32,
    }
    impl KeyRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, Vec<u8>, u32, u32) {
            (self.emitter, self.key.clone(), self.block, self.event)
        }
    }

    /// The leaf hash of each event, by place in its block: what the paths
    /// of the block's other events are made from, so it outlives the
    /// event's own expiry. Its emitter is what anyone may be shown.
    #[table(name = "HashTable", index = 3, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct HashRow {
        pub block: u32,
        pub event: u32,
        pub emitter: AccountNumber,
        pub hash: psibase::Checksum256,
    }
    impl HashRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.block, self.event)
        }
    }

    /// THE QUEUE OF WHAT TO DROP, by expiry: the one thing kept in
    /// objective state, because an action must read it. One small row for
    /// each event whose proof is still kept: when it expires, and the keys
    /// of its write-only rows, which are then removed by key without being
    /// read. The row goes with them.
    #[table(name = "QueueTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct QueueRow {
        pub expires: i64,
        pub block: u32,
        pub event: u32,
        pub emitter: AccountNumber,
        pub key: Vec<u8>,
    }
    impl QueueRow {
        #[primary_key]
        fn pk(&self) -> (i64, u32, u32) {
            (self.expires, self.block, self.event)
        }
    }

    /// A block that has merkle events: how many. Rewritten at each event
    /// of the block.
    #[table(name = "BlockTable", index = 2, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct BlockRow {
        #[primary_key]
        pub block: u32,
        pub count: u32,
    }
}

#[psibase::service(name = "merkle", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{DROPS_PER_EMIT, MAX_DAYS, MAX_KEY, MIN_DAYS};
    use merkle_core::{leaf_hash, Leaf};
    use psibase::services::events;
    use psibase::*;

    /// EMITS A MERKLE EVENT of the calling service (the design book's
    /// index request, `emitEvent(gas, thread, service, key, value)`, as a
    /// call, until the node has that function).
    ///
    /// `thread`: the partition. There is one today: 0.
    /// `key`: bytes the sender names the event by, at most 32. With the
    /// sender it is how the event's proof is found; the same key again is
    /// a separate event, and both are kept.
    /// `value`: the event's packed bytes.
    /// `days`: how long the proof is kept, 1 to 30. It stands where the
    /// stated gas will: nothing is charged for it yet. The proof expires
    /// at this block's time plus the days; it is dropped by a later
    /// `emit`, each of which first drops up to two expired proofs.
    ///
    /// The leaf is (the caller, `key`, `value`) and nothing else. It is
    /// under the event root of this block's header.
    ///
    /// AS PUBLIC AS ITS KEY: whoever can name the emitter and the key is
    /// given the value and the proof. An event meant for its parties only
    /// takes a key only they can compute, and a value that cannot be
    /// guessed and tried against the leaf's hash.
    ///
    /// Returns the leaf's place in its partition's tree for this block,
    /// from 0: what a path proves. PROVISIONAL (events.md PB-E-O34): it is
    /// not a lasting name for the event until the chain thread numbers a
    /// block's events.
    #[action]
    fn emit(thread: u8, key: Vec<u8>, value: Vec<u8>, days: u16) -> u32 {
        if thread != 0 {
            abort_message("there is one merkle partition: thread 0");
        }
        if key.len() > MAX_KEY {
            abort_message("a merkle event's key is at most 32 bytes");
        }
        if !(MIN_DAYS..=MAX_DAYS).contains(&days) {
            abort_message("a merkle event's proof is kept 1 to 30 days");
        }
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let current = kv_get::<StatusRow, _>(&native, &status_key()).unwrap().unwrap().current;
        let block = current.blockNum;
        let now = current.time.floor::<psio::time::Seconds>().ticks();

        // EXPIRED PROOFS ARE DROPPED HERE, before the new one is kept: at
        // most two for each event that comes in, the earliest expiry
        // first. No sweep, no timer, no action of its own.
        let queue = QueueTable::new();
        let due: Vec<QueueRow> = queue.get_index_pk().range(..=(now, u32::MAX, u32::MAX)).take(DROPS_PER_EMIT).collect();
        for row in due {
            EventTable::new().erase(&(row.block, row.event));
            ByKeyTable::new().erase(&(row.emitter, row.key.clone(), row.block, row.event));
            queue.erase(&(row.expires, row.block, row.event));
        }

        let leaf = Leaf { emitter: get_sender(), key, value };
        // The block's tree: the leaf's place in it comes back.
        let hash = leaf_hash(&leaf);
        let event = events::Wrapper::call().merkleLeaf(hash);

        let expires = now + days as i64 * 86_400;
        queue.put(&QueueRow { expires, block, event, emitter: leaf.emitter, key: leaf.key.clone() }).unwrap();
        BlockTable::new().put(&BlockRow { block, count: event + 1 }).unwrap();
        HashTable::new().put(&HashRow { block, event, emitter: leaf.emitter, hash }).unwrap();
        ByKeyTable::new().put(&KeyRow { emitter: leaf.emitter, key: leaf.key.clone(), block, event }).unwrap();
        EventTable::new().put(&EventRow { block, event, emitter: leaf.emitter, key: leaf.key, value: leaf.value, expires }).unwrap();
        event
    }
}

#[cfg(test)]
mod tests;
