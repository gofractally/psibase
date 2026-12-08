//! The merkle service (gofractally/psibase#2447, `../DESIGN.md`): phase 1
//! of the design book's events page, "Order of implementation". An index
//! service that runs on the chain thread, each event as it is emitted.
//!
//! A service that wants an event to be provable calls `emit`. This
//! service forms the leaf (emitter, key, value: PB-E18; the emitter is
//! whoever called), hands the leaf's hash to the block's tree, which the
//! `events` service holds and `transact` reads into the block header, and
//! keeps the event under (emitter, key, block number, event number)
//! (PB-E20). Everything it keeps is in write-only tables, and no action,
//! its own included, reads any of it back: nothing here is a shortcut an
//! index thread could not repeat. It keeps no table of expiries and drops
//! nothing: that is the merkle index's job (`merkle_core::index`). The query service (`r-merkle`) builds
//! proofs from it.

pub use merkle_core as core;
pub use merkle_core::MAX_KEY;

/// The shortest and longest time a proof is kept, in days (events.md
/// PB-E-O17, PB-E-O19: proposed, not approved; provisional here).
pub const MIN_DAYS: u16 = 1;
pub const MAX_DAYS: u16 = 30;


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
    /// of the block's events are made from. Its emitter is what anyone may
    /// be shown.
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
    use crate::{MAX_DAYS, MAX_KEY, MIN_DAYS};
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
    /// at this block's time plus the days, which is recorded with the
    /// event. Nothing is dropped here: dropping is the merkle index's
    /// (`merkle_core::index`), which does not run yet.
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

        let leaf = Leaf { emitter: get_sender(), key, value };
        // The block's tree: the leaf's place in it comes back.
        let hash = leaf_hash(&leaf);
        let event = events::Wrapper::call().merkleLeaf(hash);

        let expires = now + days as i64 * 86_400;
        BlockTable::new().put(&BlockRow { block, count: event + 1 }).unwrap();
        HashTable::new().put(&HashRow { block, event, emitter: leaf.emitter, hash }).unwrap();
        ByKeyTable::new().put(&KeyRow { emitter: leaf.emitter, key: leaf.key.clone(), block, event }).unwrap();
        EventTable::new().put(&EventRow { block, event, emitter: leaf.emitter, key: leaf.key, value: leaf.value, expires }).unwrap();
        event
    }
}

#[cfg(test)]
mod tests;
