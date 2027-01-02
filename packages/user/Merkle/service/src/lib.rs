//! The merkle service (gofractally/psibase#2447, `../DESIGN.md`): phase 1
//! of the design book's events page, "Order of implementation". An index
//! service that runs on the chain thread, each event as it is emitted.
//!
//! A service that wants an event to be provable calls `emit`. This
//! service forms the leaf (emitter, key, value: PB-E18; the emitter is
//! whoever called), puts the leaf's hash in the block's tree, which it
//! holds and whose root `transact` asks it for and writes into the block
//! header, and keeps the event under (emitter, key, block number, event
//! number) (PB-E20). What it keeps for proofs is in write-only tables,
//! and no action, its own included, reads any of that back: nothing here
//! is a shortcut an index thread could not repeat. It keeps no table of expiries and drops
//! nothing: that is the merkle index's job (`merkle_core::index`). The query service (`merkle+1`) builds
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

    /// THE RANGE LENGTH P (relay.md RL-O22): a power of two. No row: 128.
    #[table(name = "RangeLengthTable", index = 4)]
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
    pub struct RangeLength {
        pub length: u32,
    }
    impl RangeLength {
        #[primary_key]
        fn pk(&self) {}
    }

    /// THE RANGE NOW GROWING, if it holds anything: the range tree so far
    /// and whether the range holds a merkle event that is not a
    /// range-root leaf. There is no row for a range with no merkle event:
    /// nothing is written at the start of a block of such a range.
    #[table(name = "RangeTable", index = 5)]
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
    pub struct Range {
        /// The checkpoint that ends the range.
        pub checkpoint: u32,
        /// The range holds a merkle event other than a range-root leaf.
        pub flagged: bool,
        pub tree: merkle_core::range::Growing,
    }
    impl Range {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A RANGE LEAF, for the query service: the event root of a block that
    /// has one. A block with no merkle event has no row: its leaf is zero.
    #[table(name = "RangeLeafTable", index = 6, db = "WriteOnly")]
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
    pub struct RangeLeaf {
        #[primary_key]
        pub block: u32,
        pub root: psibase::Checksum256,
    }

    /// A CHECKPOINT THAT HAS A RANGE-ROOT LEAF, for the query service: its
    /// range root and its range's length.
    #[table(name = "RangeRootTable", index = 7, db = "WriteOnly")]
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
    pub struct RangeRoot {
        #[primary_key]
        pub checkpoint: u32,
        pub length: u32,
        pub root: psibase::Checksum256,
    }

    /// THE TREE OF ONE BLOCK'S MERKLE EVENTS, as it grows: the number of
    /// its leaves and at most 32 hashes. `block` is the block it is of; in
    /// any other block the tree is empty. The start of the block after
    /// writes the row empty, once; a block that follows a block with no
    /// merkle event writes nothing for it. The row is there from `init`
    /// on. `indexer`: this service is the event indexer the chain has
    /// registered, as `transact` last told it (`indexerSet`); while it is
    /// not, no event is taken.
    #[table(name = "TreeTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Tree {
        pub block: u32,
        pub tree: psibase::Merkle,
        pub indexer: bool,
    }
    impl Tree {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A block that has merkle events: how many. Rewritten at each event
    /// of the block.
    #[table(name = "BlockTable", index = 2, db = "WriteOnly")]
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
    use merkle_core::range::{checkpoint_after, is_range_length, range_root_leaf, DEFAULT_RANGE};
    use merkle_core::{leaf_hash, Leaf};
    use psibase::services::transact;
    use psibase::*;

    // THE BLOCK'S TREE WHILE A TRANSACTION RUNS (a service's memory lasts
    // one transaction). It is read from its row at the transaction's
    // first use of it and written back once, when `transact` asks for the
    // root: the write is the system's, after the transaction was settled,
    // so no sender is charged for the size of the tree.
    struct Held {
        block: u32,
        tree: Merkle,
        changed: bool,
        indexer: bool,
    }
    static mut HELD: Option<Held> = None;
    // The root has been given to `transact`: nothing more goes in.
    static mut SAVED: bool = false;
    // This transaction is the one at a block's start: the block's tree is
    // what `startBlock` put in it, and no row says otherwise.
    static mut STARTED: bool = false;

    #[allow(static_mut_refs)]
    fn held() -> &'static mut Option<Held> {
        unsafe { &mut HELD }
    }

    // The tree row as it is kept, whatever block it is of. None before
    // `init`.
    fn kept_tree() -> Option<Tree> {
        TreeTable::read().get_index_pk().get(&())
    }

    // The tree of block `block`: the kept one if it is of that block,
    // else empty.
    fn tree_of(kept: Option<Tree>, block: u32) -> Merkle {
        match kept {
            Some(row) if row.block == block => row.tree,
            _ => Merkle::default(),
        }
    }

    fn range_length() -> u32 {
        match RangeLengthTable::read().get_index_pk().get(&()) {
            Some(row) if is_range_length(row.length) => row.length,
            _ => DEFAULT_RANGE,
        }
    }

    /// Keeps an event for its proof, in the write-only tables.
    fn keep(block: u32, event: u32, leaf: Leaf, hash: Checksum256, expires: i64) {
        let _ = BlockTable::with_mode(KvMode::Write).put(&BlockRow {
            block,
            count: event + 1,
        });
        let _ = HashTable::with_mode(KvMode::Write).put(&HashRow {
            block,
            event,
            emitter: leaf.emitter,
            hash,
        });
        let _ = ByKeyTable::with_mode(KvMode::Write).put(&KeyRow {
            emitter: leaf.emitter,
            key: leaf.key.clone(),
            block,
            event,
        });
        let _ = EventTable::with_mode(KvMode::Write).put(&EventRow {
            block,
            event,
            emitter: leaf.emitter,
            key: leaf.key,
            value: leaf.value,
            expires,
        });
    }

    /// SETS THE RANGE LENGTH P: a power of two from 2 to 65,536. Only the
    /// `merkle` account. A range that is growing when the length changes
    /// is given up: its events get no checkpoint. So this is for a chain's
    /// set-up, before anything relies on its proofs.
    #[action]
    fn setRange(length: u32) {
        if get_sender() != get_service() {
            abort_message("only the merkle account sets the range length");
        }
        if !is_range_length(length) {
            abort_message("a range length is a power of two from 2 to 65536");
        }
        RangeLengthTable::read_write()
            .put(&RangeLength { length })
            .unwrap();
    }

    /// OPENS THE TREE: from here on a merkle event can be emitted. Only
    /// the `merkle` account (its install script). Again: nothing.
    #[action]
    fn init() {
        if get_sender() != get_service() {
            abort_message("only the merkle account opens the tree");
        }
        let table = TreeTable::read_write();
        if table.get_index_pk().get(&()).is_none() {
            table.put(&Tree::default()).unwrap();
        }
    }

    /// WHETHER A MERKLE EVENT CAN BE EMITTED NOW: the tree is open (`init`
    /// has run) and this service is the event indexer the chain has
    /// registered, so that the block's header carries the tree's root.
    /// Where this is false `emit` fails. A service that must not fail for
    /// want of a proof asks first.
    #[action]
    fn merkleOpen() -> bool {
        kept_tree().is_some_and(|row| row.indexer)
    }

    /// THIS SERVICE IS, OR IS NO LONGER, THE CHAIN'S EVENT INDEXER. From
    /// `transact`, inside the action that registers an indexer
    /// (`regEvIdx`), and from nobody else: `true` to the account it names,
    /// `false` to the one it replaces. While it is not the indexer this
    /// service takes no event: nothing would put the tree's root in a
    /// header. Before `init` it fails, so an account is not registered
    /// before its tree is open.
    #[action]
    fn indexerSet(indexer: bool) {
        if get_sender() != transact::SERVICE {
            abort_message("only transact says who the event indexer is");
        }
        let Some(mut row) = kept_tree() else {
            abort_message("the merkle service is not initialized");
        };
        row.indexer = indexer;
        if !indexer {
            // What this block's tree held is under no root from here on.
            row.tree = Merkle::default();
        }
        TreeTable::read_write().put(&row).unwrap();
        if let Some(held) = held() {
            held.indexer = indexer;
            if !indexer {
                held.tree = Merkle::default();
                held.changed = false;
            }
        }
    }

    /// THE START OF A BLOCK (relay.md "One proof of finality for a range
    /// of blocks"). From `transact`, at the start of every block, and
    /// from nobody else.
    ///
    /// Takes the event root of the block before, which is the head's,
    /// into the range tree; and in a checkpoint block (a block whose
    /// number is a multiple of the range length), if the range just ended
    /// held a merkle event that is not itself a range-root leaf, puts the
    /// range-root leaf (emitter `merkle`, key the checkpoint's number,
    /// value the range root) first in this block's tree.
    ///
    /// A BLOCK CANNOT START IF THIS FAILS, so nothing here can: no row is
    /// required to exist or to be well formed, no number can overflow,
    /// and a row that cannot be read is treated as absent. In a range
    /// with no merkle event it reads the range's two rows and the tree's
    /// and writes nothing. After a block with a merkle event it writes the
    /// tree's row empty.
    #[action]
    fn startBlock() {
        if get_sender() != transact::SERVICE {
            abort_message("only transact says a block has started");
        }
        unsafe { STARTED = true };
        let leaf = range_leaf();
        let Some(kept) = kept_tree() else {
            return;
        };
        if let Some((block, leaf)) = leaf {
            let mut tree = Merkle::default();
            tree.push_impl(leaf);
            *held() = Some(Held {
                block,
                tree,
                changed: true,
                indexer: kept.indexer,
            });
        } else if kept.tree.i != 0 {
            // The tree of an earlier block: emptied, so that a transaction
            // that emits nothing finds an empty tree and looks no further.
            let _ = TreeTable::read_write().put(&Tree {
                indexer: kept.indexer,
                ..Default::default()
            });
        }
    }

    /// THE ROOT OF THIS BLOCK'S MERKLE EVENTS SO FAR; the zero hash where
    /// there is none. From `transact`, as the last thing of every
    /// transaction, and from nobody else. After it no merkle event is
    /// taken in the same transaction: `emit` fails. The tree is written
    /// here if the transaction put a leaf in it, and not otherwise.
    #[action]
    fn saveMerkle() -> Checksum256 {
        if get_sender() != transact::SERVICE {
            abort_message("only transact asks for the block's event root");
        }
        unsafe { SAVED = true };
        if let Some(held) = held() {
            if held.changed {
                held.changed = false;
                let _ = TreeTable::read_write().put(&Tree {
                    block: held.block,
                    tree: held.tree.clone(),
                    indexer: held.indexer,
                });
            }
            return held.tree.root();
        }
        if unsafe { STARTED } {
            return [0u8; 32].into();
        }
        // An empty tree is empty in every block.
        let Some(kept) = kept_tree().filter(|row| row.tree.i != 0) else {
            return [0u8; 32].into();
        };
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let Some(status) = kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
        else {
            return [0u8; 32].into();
        };
        tree_of(Some(kept), status.current.blockNum).root()
    }

    // The work of a block's start on the range tree. In a checkpoint
    // block whose range held a merkle event: the block's number and the
    // hash of its range-root leaf.
    fn range_leaf() -> Option<(u32, Checksum256)> {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status = kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()?;
        let head = status.head?.header;
        let block = status.current.blockNum;
        if head.blockNum.checked_add(1) != Some(block) {
            return None;
        }
        let length = range_length();
        let ends = checkpoint_after(head.blockNum, length);
        if ends > u32::MAX as u64 {
            return None;
        }
        let ends = ends as u32;
        let place = head.blockNum - (ends - length);

        let table = RangeTable::read_write();
        let mut range = table.get_index_pk().get(&());
        // A range of another length or time: given up.
        if range
            .as_ref()
            .is_some_and(|range| range.checkpoint != ends || range.tree.count > place)
        {
            table.erase(&());
            range = None;
        }
        if head.eventMerkleRoot != [0u8; 32] {
            let mut growing = range.take().unwrap_or(Range {
                checkpoint: ends,
                flagged: false,
                tree: Default::default(),
            });
            growing.tree.pad_to(place);
            growing.tree.push(head.eventMerkleRoot);
            let _ = RangeLeafTable::with_mode(KvMode::Write).put(&RangeLeaf {
                block: head.blockNum,
                root: head.eventMerkleRoot,
            });
            if block != ends {
                let _ = table.put(&growing);
            }
            range = Some(growing);
        }
        if block != ends {
            return None;
        }
        // A checkpoint block: the range has ended.
        let mut ended = range?;
        table.erase(&());
        if !ended.flagged {
            return None;
        }
        ended.tree.pad_to(length);
        let root = ended.tree.root();
        let leaf = range_root_leaf(block, &root);
        let hash = leaf_hash(&leaf);
        let now = psibase::seconds_of(status.current.time).ticks();
        // First in this block's tree.
        keep(
            block,
            0,
            leaf,
            hash,
            now.saturating_add(MAX_DAYS as i64 * 86_400),
        );
        let _ = RangeRootTable::with_mode(KvMode::Write).put(&RangeRoot {
            checkpoint: block,
            length,
            root,
        });
        Some((block, hash))
    }

    /// EMITS A MERKLE EVENT of the calling service (the design book's
    /// index request, `emitEvent(gas, thread, service, key, value)`, as a
    /// call, until the node has that function).
    ///
    /// `thread`: the partition. There is one today: 0.
    /// `key`: bytes the sender names the event by, at most 64. With the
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
    /// under the event root of this block's header. Where it could not
    /// be (`merkleOpen` is false) the call fails and nothing is kept.
    ///
    /// PUBLIC: anyone is given the value and the proof, with no session.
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
            abort_message("a merkle event's key is at most 64 bytes");
        }
        if !(MIN_DAYS..=MAX_DAYS).contains(&days) {
            abort_message("a merkle event's proof is kept 1 to 30 days");
        }
        if unsafe { SAVED } {
            abort_message("a merkle event cannot be emitted after the block's event root is saved");
        }
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let current = kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
            .current;
        let block = current.blockNum;
        let now = psibase::seconds_of(current.time).ticks();
        if held().is_none() {
            let Some(kept) = kept_tree() else {
                abort_message(
                    "a merkle event cannot be emitted before the merkle service is initialized",
                );
            };
            let indexer = kept.indexer;
            *held() = Some(Held {
                block,
                tree: tree_of(Some(kept), block),
                changed: false,
                indexer,
            });
        }
        if !held().as_ref().unwrap().indexer {
            abort_message(
                "a merkle event cannot be emitted: merkle is not the chain's event indexer",
            );
        }

        // The range this block is in now holds an event that is not a
        // range-root leaf: its checkpoint gets one.
        let length = range_length();
        let checkpoint = checkpoint_after(block, length);
        if checkpoint <= u32::MAX as u64 {
            let checkpoint = checkpoint as u32;
            let table = RangeTable::read_write();
            match table.get_index_pk().get(&()) {
                Some(range) if range.checkpoint == checkpoint && range.flagged => {}
                Some(mut range) if range.checkpoint == checkpoint => {
                    range.flagged = true;
                    table.put(&range).unwrap();
                }
                _ => table
                    .put(&Range {
                        checkpoint,
                        flagged: true,
                        tree: Default::default(),
                    })
                    .unwrap(),
            }
        }

        let leaf = Leaf {
            emitter: get_sender(),
            key,
            value,
        };
        // The block's tree: the leaf goes in at the right edge.
        let hash = leaf_hash(&leaf);
        let held = held().as_mut().unwrap();
        let event = held.tree.i as u32;
        held.tree.push_impl(hash);
        held.changed = true;
        keep(block, event, leaf, hash, now + days as i64 * 86_400);
        event
    }
}

#[cfg(test)]
mod tests;
