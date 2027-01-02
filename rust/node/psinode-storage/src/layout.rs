//! The layout of a node's store that both nodes share: which top root is
//! which, and the key bytes of the fork database. The C++ twin is
//! `libraries/psibase/native/include/psibase/storageLayout.hpp`
//! (`psibase::storage::layout`); the test at the end of this file and the
//! C++ `StorageLayoutTests` assert the same bytes for the same block id.
//!
//! This is the layout of identity string v2 (`psitri_storage.rs`), which
//! both nodes write.
//!
//! The fork database (top root [`TopRoot::ForkDb`]) is the root everything
//! of a chain is found from:
//!
//! ```text
//! 00                      -> the id of the head block (32 bytes)
//! 01 ++ id[32] ++ part[1] -> the tree of that part of that block
//! ```
//!
//! A block id begins with its block number, big-endian
//! (`psibase::block_id`), so the entries are in order of height and the
//! number is not stored a second time: every entry of one height is under
//! [`height_prefix`], and what is below a height is the range from
//! [`BLOCKS_BEGIN`] to that height's prefix.

/// The top roots of a node's store. A top root is for a tree that must
/// survive a restart of the node (and that several writers read, change and
/// write). Everything else is a tree handle held in memory: a tree with one
/// writer is built aside and stored whole as a value, and what need not
/// outlive the process (transactions waiting for a block, the tree of a
/// trial run) is never given a root. No number of a root is written anywhere
/// else in the node.
///
/// TODO: a node-local service that wants a top root of its own is not to
/// name a number. Roots from [`FIRST_DYNAMIC_ROOT`] up are to be handed out
/// by the node and remembered (a persistent table, service to root), so that
/// two services cannot take the same one. Not built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum TopRoot {
    /// Forks and saved states, and the head: see the module's description.
    ForkDb = 0,
    /// The node-local databases (`subjective`, `nativeSubjective`).
    NodeLocal = 1,
    /// Compiled modules.
    ModuleCache = 2,
    /// The objective state of the head block, for a reader that wants it in
    /// one lookup. A copy: the fork database is what holds it.
    HeadCache = 3,
}

impl TopRoot {
    /// The engine's number of this root.
    pub const fn index(self) -> u32 {
        self as u32
    }
}

/// The first root that is handed out rather than named (see [`TopRoot`]).
/// Roots 4 to 7 are not assigned.
pub const FIRST_DYNAMIC_ROOT: u32 = 8;

/// The parts of a block's entry in the fork database. In key order within a
/// block: the light state first, so that it can be there before the block
/// has been executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockPart {
    /// What validating headers needs and nothing else: a function of the
    /// headers alone.
    Light,
    /// The whole objective state, each database under its one-byte prefix.
    /// Absent on a node that validates headers only.
    Objective,
    /// Event index `n`, `n < MAX_EVENT_INDEXES`.
    EventIndex(u8),
    /// Reserved.
    BlockLog,
    /// State deltas: what names the delta of this block (a value of 40
    /// bytes, `StateDeltaRef`: the id, then the size as a little-endian
    /// `u64`), not a tree. `doc/consensus/state-deltas.md`, section 6.
    DeltaRef,
    /// The tree over the state's merkle rows, as it is stored (not state:
    /// it can be made from the rows). Absent where nothing was stored.
    StateTree,
}

/// How many event indexes a block's entry has room for (`10` to `1f`).
pub const MAX_EVENT_INDEXES: u8 = 16;

impl BlockPart {
    /// The byte that ends the part's key.
    ///
    /// # Panics
    /// For an event index that does not exist.
    pub const fn byte(self) -> u8 {
        match self {
            BlockPart::Light => 0x00,
            BlockPart::Objective => 0x01,
            BlockPart::EventIndex(n) => {
                assert!(n < MAX_EVENT_INDEXES, "no such event index");
                0x10 + n
            }
            BlockPart::BlockLog => 0x20,
            BlockPart::DeltaRef => 0x21,
            BlockPart::StateTree => 0x22,
        }
    }
}

/// What the light state of a block holds: the first byte of each key in the
/// tree under [`BlockPart::Light`].
///
/// ```text
/// 00 ++ native key -> a row of the auth services in force (CodeRow,
///                     CodeByHashRow of each verify service, the proof
///                     WasmConfigRow), under its key in `native`, unchanged
/// 01 ++ native key -> the same rows of the outgoing set: there only while
///                     two consensus configurations are in force. What the
///                     database `prevAuthServices` (5) was; a tester sees it
///                     as these rows without the prefix
/// 02               -> the consensus record (one row)
/// 03               -> the block header of this entry (one row)
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LightPart {
    AuthCurrent = 0x00,
    AuthPrevious = 0x01,
    Consensus = 0x02,
    Header = 0x03,
}

impl LightPart {
    /// What every key of this part begins with (for `Consensus` and
    /// `Header`: the key).
    pub const fn prefix(self) -> [u8; 1] {
        [self as u8]
    }
    /// The key of an auth-service row: the prefix and the row's key in
    /// `native`.
    pub fn auth_key(self, native_key: &[u8]) -> Vec<u8> {
        debug_assert!(matches!(
            self,
            LightPart::AuthCurrent | LightPart::AuthPrevious
        ));
        let mut key = Vec::with_capacity(1 + native_key.len());
        key.push(self as u8);
        key.extend_from_slice(native_key);
        key
    }
}

/// The first byte of the head's key.
pub const HEAD_TAG: u8 = 0x00;
/// The first byte of every key of a block's entry.
pub const BLOCK_TAG: u8 = 0x01;

/// The key whose value is the id of the head block.
pub const HEAD_KEY: [u8; 1] = [HEAD_TAG];
/// Every entry of every block is in `[BLOCKS_BEGIN, BLOCKS_END)`.
pub const BLOCKS_BEGIN: [u8; 1] = [BLOCK_TAG];
/// See [`BLOCKS_BEGIN`].
pub const BLOCKS_END: [u8; 1] = [BLOCK_TAG + 1];

/// Rust only (state deltas, `doc/consensus/state-deltas.md`): the first
/// byte of the keys of the state the head block was produced on. A
/// producing node keeps it until its head moves again, so that after a
/// stop that was not clean it can make the head's delta again. After every
/// block's entry: what walks the entries ends at it.
pub const BEFORE_HEAD_TAG: u8 = 0x02;
/// Every key of the state before the head is in
/// `[BEFORE_HEAD_BEGIN, BEFORE_HEAD_END)`.
pub const BEFORE_HEAD_BEGIN: [u8; 1] = [BEFORE_HEAD_TAG];
/// See [`BEFORE_HEAD_BEGIN`].
pub const BEFORE_HEAD_END: [u8; 1] = [BEFORE_HEAD_TAG + 1];

/// The key of one part of the state before the head.
pub const fn before_head_part_key(part: BlockPart) -> [u8; 2] {
    [BEFORE_HEAD_TAG, part.byte()]
}

/// The length of a block id.
pub const ID_LEN: usize = 32;

/// What every key of a block of height `num` begins with. The entries below
/// a height are `[BLOCKS_BEGIN, height_prefix(num))`.
pub const fn height_prefix(num: u32) -> [u8; 5] {
    let n = num.to_be_bytes();
    [BLOCK_TAG, n[0], n[1], n[2], n[3]]
}

/// What every key of the block `id` begins with.
pub fn block_prefix(id: &[u8; ID_LEN]) -> [u8; 1 + ID_LEN] {
    let mut key = [BLOCK_TAG; 1 + ID_LEN];
    key[1..].copy_from_slice(id);
    key
}

/// The key of one part of the block `id`.
pub fn block_part_key(id: &[u8; ID_LEN], part: BlockPart) -> [u8; 2 + ID_LEN] {
    let mut key = [BLOCK_TAG; 2 + ID_LEN];
    key[1..=ID_LEN].copy_from_slice(id);
    key[1 + ID_LEN] = part.byte();
    key
}

/// The height of the block `id`: its first four bytes, big-endian.
pub const fn block_num_of(id: &[u8; ID_LEN]) -> u32 {
    u32::from_be_bytes([id[0], id[1], id[2], id[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The id both nodes' tests use: height 7, then 28 bytes of `ab`.
    fn id() -> [u8; ID_LEN] {
        let mut id = [0xab; ID_LEN];
        id[..4].copy_from_slice(&7u32.to_be_bytes());
        id
    }

    /// The same lines, byte for byte, as the C++ `StorageLayoutTests`.
    #[test]
    fn the_bytes_are_the_ones_the_cpp_node_writes() {
        let id = id();
        let block = "0100000007abababababababababababababababababababababababababababab";
        let lines = [
            ("head", hex(&HEAD_KEY), "00".to_string()),
            ("blocks begin", hex(&BLOCKS_BEGIN), "01".to_string()),
            ("blocks end", hex(&BLOCKS_END), "02".to_string()),
            ("height 7", hex(&height_prefix(7)), "0100000007".to_string()),
            (
                "height 0x01020304",
                hex(&height_prefix(0x0102_0304)),
                "0101020304".to_string(),
            ),
            ("block", hex(&block_prefix(&id)), block.to_string()),
            (
                "light",
                hex(&block_part_key(&id, BlockPart::Light)),
                format!("{block}00"),
            ),
            (
                "objective",
                hex(&block_part_key(&id, BlockPart::Objective)),
                format!("{block}01"),
            ),
            (
                "event index 0",
                hex(&block_part_key(&id, BlockPart::EventIndex(0))),
                format!("{block}10"),
            ),
            (
                "event index 3",
                hex(&block_part_key(&id, BlockPart::EventIndex(3))),
                format!("{block}13"),
            ),
            (
                "block log",
                hex(&block_part_key(&id, BlockPart::BlockLog)),
                format!("{block}20"),
            ),
            // (Rust only: the C++ node has no state deltas)
            (
                "delta reference",
                hex(&block_part_key(&id, BlockPart::DeltaRef)),
                format!("{block}21"),
            ),
            (
                "light: auth current",
                hex(&LightPart::AuthCurrent.prefix()),
                "00".to_string(),
            ),
            (
                "light: auth previous",
                hex(&LightPart::AuthPrevious.prefix()),
                "01".to_string(),
            ),
            (
                "light: consensus",
                hex(&LightPart::Consensus.prefix()),
                "02".to_string(),
            ),
            (
                "light: header",
                hex(&LightPart::Header.prefix()),
                "03".to_string(),
            ),
        ];
        for (name, got, want) in &lines {
            println!("{name:<22} {got}");
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn an_auth_row_keeps_its_native_key_behind_the_prefix() {
        assert_eq!(
            LightPart::AuthCurrent.auth_key(&[0x00, 0x02, 0x7f]),
            [0x00, 0x00, 0x02, 0x7f]
        );
        assert_eq!(
            LightPart::AuthPrevious.auth_key(&[0x00, 0x02, 0x7f]),
            [0x01, 0x00, 0x02, 0x7f]
        );
    }

    #[test]
    fn the_roots_have_the_numbers_the_cpp_node_gives_them() {
        assert_eq!(TopRoot::ForkDb.index(), 0);
        assert_eq!(TopRoot::NodeLocal.index(), 1);
        assert_eq!(TopRoot::ModuleCache.index(), 2);
        assert_eq!(TopRoot::HeadCache.index(), 3);
        assert_eq!(FIRST_DYNAMIC_ROOT, 8);
    }

    #[test]
    fn a_blocks_parts_are_in_order_under_its_prefixes() {
        let id = id();
        let parts = [
            BlockPart::Light,
            BlockPart::Objective,
            BlockPart::EventIndex(0),
            BlockPart::EventIndex(MAX_EVENT_INDEXES - 1),
            BlockPart::BlockLog,
            BlockPart::DeltaRef,
        ];
        let keys: Vec<_> = parts.iter().map(|p| block_part_key(&id, *p)).collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        for key in &keys {
            assert!(key.starts_with(&block_prefix(&id)));
            assert!(key.starts_with(&height_prefix(block_num_of(&id))));
            assert!(key[..] >= BLOCKS_BEGIN[..] && key[..] < BLOCKS_END[..]);
        }
        assert_eq!(block_num_of(&id), 7);
        // The head's key is outside the blocks, and below them.
        assert!(HEAD_KEY < BLOCKS_BEGIN);
        // Everything below height 8 is this block's height and lower.
        assert!(keys.iter().all(|k| k[..] < height_prefix(8)[..]));
        assert!(keys.iter().all(|k| k[..] >= height_prefix(7)[..]));
    }

    #[test]
    #[should_panic(expected = "no such event index")]
    fn there_is_no_seventeenth_event_index() {
        let _ = BlockPart::EventIndex(MAX_EVENT_INDEXES).byte();
    }
}
