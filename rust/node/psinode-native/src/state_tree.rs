//! The state tree as this node stores it: what a header's `merkleRoot` is
//! made of besides the block's events (`psibase_provable` has the rules).
//!
//! The ROWS `path -> value hash` are state (`DbId::MerkleRows`): in deltas
//! and in snapshots. The TREE over them (`DbId::MerkleTree`) is this node's
//! own way to have the root without all rows, and is in neither. It is one
//! block behind: the state of block N holds the tree of block N - 1's rows
//! and the paths block N wrote.
//!
//! [`advance`] reads the state of one block, which no longer changes, and
//! writes nothing: what is to be written is in its answer. So it may run on
//! another thread while the next block does. TODO: it runs at the end of the
//! next block, on that block's thread.
use crate::{
    db::Database,
    error::{check, check_as, Cause, Error, Result},
};
use psibase::{DbId, ProvenRootsRow, StatusRow};
use psibase_provable::{fork, leaf, state_root, Hash, Proof, EMPTY};

/// The row of the tree's top: the number of leaves (8 bytes, little-endian)
/// and, where there is one, the top's [`Link`].
pub const TOP: [u8; 1] = [0];
/// The paths written since the tree was made, rising, each once.
pub const WRITTEN: [u8; 1] = [1];
const FORK: u8 = 2;
/// The bits of a path; the `len` of a leaf's link.
const BITS: u8 = 160;

/// What names a subtree: the bits all its paths begin with, how many they
/// are (the place its fork parts at), and its hash. Of a leaf it is the
/// VALUE's hash, which a proof needs; [`Link::node`] is what the tree above
/// has of either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Link {
    prefix: Hash,
    len: u8,
    hash: Hash,
}

fn bit(path: &Hash, at: u8) -> bool {
    path[at as usize / 8] >> (7 - at % 8) & 1 == 1
}

/// How many bits two paths begin with alike.
fn common(a: &Hash, b: &Hash) -> u8 {
    match (0..20).find(|&i| a[i] != b[i]) {
        Some(i) => (i * 8) as u8 + (a[i] ^ b[i]).leading_zeros() as u8,
        None => BITS,
    }
}

fn masked(path: &Hash, len: u8) -> Hash {
    let mut out = [0; 20];
    let whole = len as usize / 8;
    out[..whole].copy_from_slice(&path[..whole]);
    if len % 8 != 0 {
        out[whole] = path[whole] & !(0xff >> (len % 8));
    }
    out
}

impl Link {
    const SIZE: usize = 41;
    fn leaf(path: &Hash, value: &Hash) -> Link {
        Link {
            prefix: *path,
            len: BITS,
            hash: *value,
        }
    }
    fn node(&self) -> Hash {
        match self.len {
            BITS => leaf(&self.prefix, &self.hash),
            _ => self.hash,
        }
    }
    fn parent(left: &Link, right: &Link) -> Link {
        let len = common(&left.prefix, &right.prefix);
        Link {
            prefix: masked(&left.prefix, len),
            len,
            hash: fork(len, &left.node(), &right.node()),
        }
    }
    fn key(&self) -> Vec<u8> {
        [&[FORK, self.len], &self.prefix[..]].concat()
    }
    fn pack(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.prefix);
        out.push(self.len);
        out.extend_from_slice(&self.hash);
    }
    fn read(bytes: &[u8]) -> Result<Link> {
        check(
            bytes.len() == Self::SIZE && bytes[20] <= BITS,
            "state tree: a row does not decode",
        )?;
        Ok(Link {
            prefix: bytes[..20].try_into().unwrap(),
            len: bytes[20],
            hash: bytes[21..].try_into().unwrap(),
        })
    }
}

/// The state [`advance`] and [`prove`] read.
pub trait Rows {
    fn get(&self, db: DbId, key: &[u8]) -> Result<Option<Vec<u8>>>;
    /// The first row with a key at or after `key`.
    fn from(&self, db: DbId, key: &[u8]) -> Result<Option<(Vec<u8>, Vec<u8>)>>;
}
impl Rows for Database {
    fn get(&self, db: DbId, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.kv_get_raw(db, key)?)
    }
    fn from(&self, db: DbId, key: &[u8]) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .kv_greater_equal_raw(db, key, 0)?
            .map(|row| (row.key, row.value)))
    }
}

fn hash_of(bytes: &[u8], what: &str) -> Result<Hash> {
    bytes.try_into().map_err(|_| Error::msg(what))
}

fn all<R: Rows + ?Sized>(
    rows: &R,
    db: DbId,
    mut each: impl FnMut(Vec<u8>, Vec<u8>) -> Result<()>,
) -> Result<()> {
    let mut next = vec![];
    while let Some((key, value)) = rows.from(db, &next)? {
        next.clone_from(&key);
        next.push(0);
        each(key, value)?;
    }
    Ok(())
}

fn top<R: Rows + ?Sized>(rows: &R) -> Result<Option<(u64, Option<Link>)>> {
    let Some(row) = rows.get(DbId::MerkleTree, &TOP)? else {
        return Ok(None);
    };
    check(row.len() >= 8, "state tree: the top does not decode")?;
    let (count, link) = row.split_at(8);
    let count = u64::from_le_bytes(count.try_into().unwrap());
    check(
        (count == 0) == link.is_empty(),
        "state tree: the top does not decode",
    )?;
    let link = (count != 0).then(|| Link::read(link)).transpose()?;
    Ok(Some((count, link)))
}

/// A path written, and its value's hash now (`None`: it has no row).
type Change = (Hash, Option<Hash>);

struct Update<'a, R: ?Sized> {
    rows: &'a R,
    count: u64,
    writes: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

impl<R: Rows + ?Sized> Update<'_, R> {
    fn children(&self, link: &Link) -> Result<[Link; 2]> {
        let row = self
            .rows
            .get(DbId::MerkleTree, &link.key())?
            .ok_or_else(|| Error::msg("state tree: a fork is missing"))?;
        check(
            row.len() == 2 * Link::SIZE,
            "state tree: a fork does not decode",
        )?;
        let (left, right) = row.split_at(Link::SIZE);
        Ok([Link::read(left)?, Link::read(right)?])
    }

    /// The subtree after `changes` (rising, each path once), which are all
    /// under the fork `tree` hangs from.
    fn apply(&mut self, tree: Option<Link>, changes: &[Change]) -> Result<Option<Link>> {
        let [first, .., last] = changes else {
            return match (changes, tree) {
                ([], _) => Ok(tree),
                // One leaf, in the place of none or of its own
                ([(path, value)], tree)
                    if tree.is_none_or(|tree| tree.len == BITS && tree.prefix == *path) =>
                {
                    self.count += value.is_some() as u64;
                    self.count -= tree.is_some() as u64;
                    Ok(value.map(|value| Link::leaf(path, &value)))
                }
                ([only], Some(tree)) => {
                    let at = common(&only.0, &tree.prefix).min(tree.len);
                    self.part(Some(tree), at, changes)
                }
                _ => unreachable!("no tree, or its own leaf"),
            };
        };
        let mut at = common(&first.0, &last.0);
        if let Some(tree) = tree {
            at = at.min(common(&first.0, &tree.prefix)).min(tree.len);
        }
        self.part(tree, at, changes)
    }

    /// [`Self::apply`] to each side of bit `at`, the first one in which the
    /// changes and the tree are not all alike.
    fn part(&mut self, tree: Option<Link>, at: u8, changes: &[Change]) -> Result<Option<Link>> {
        let split = changes.partition_point(|(path, _)| !bit(path, at));
        let old = match &tree {
            Some(tree) if tree.len == at => Some(self.children(tree)?),
            _ => None,
        };
        let [left, right] = match (&old, tree) {
            (Some([left, right]), _) => [Some(*left), Some(*right)],
            (None, Some(tree)) if bit(&tree.prefix, at) => [None, Some(tree)],
            (None, tree) => [tree, None],
        };
        let new = [
            self.apply(left, &changes[..split])?,
            self.apply(right, &changes[split..])?,
        ];
        Ok(match new {
            [Some(left), Some(right)] => {
                if old == Some([left, right]) {
                    return Ok(tree);
                }
                let parent = Link::parent(&left, &right);
                let mut row = Vec::with_capacity(2 * Link::SIZE);
                left.pack(&mut row);
                right.pack(&mut row);
                self.writes.push((parent.key(), Some(row)));
                Some(parent)
            }
            [left, right] => {
                if old.is_some() {
                    self.writes.push((tree.expect("a fork").key(), None));
                }
                left.or(right)
            }
        })
    }
}

/// What the next block does to `DbId::MerkleTree`, and the state root it
/// has in its header.
#[derive(Debug, PartialEq, Eq)]
pub struct Advance {
    pub root: Hash,
    /// Rows to put, or to remove (`None`); each key once.
    pub writes: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

/// The tree of the rows of the state `rows`, from the tree it holds (the
/// one of the block before) and the paths written since. A state without a
/// tree (a chain's first block, a snapshot) has it made from all its rows.
pub fn advance<R: Rows + ?Sized>(rows: &R) -> Result<Advance> {
    let value_of = |value: Vec<u8>| hash_of(&value, "a merkle row's value is not a hash");
    let mut update = Update {
        rows,
        count: 0,
        writes: vec![],
    };
    let mut changes: Vec<Change> = vec![];
    let mut before = None;
    let held = top(rows)?;
    match held {
        Some((count, link)) => {
            (update.count, before) = (count, link);
            let written = rows.get(DbId::MerkleTree, &WRITTEN)?.unwrap_or_default();
            check(
                written.len() % 20 == 0,
                "state tree: the paths written do not decode",
            )?;
            for path in written.chunks_exact(20) {
                let value = rows.get(DbId::MerkleRows, path)?.map(value_of);
                changes.push((path.try_into().unwrap(), value.transpose()?));
            }
        }
        None => {
            all(rows, DbId::MerkleTree, |key, _| {
                update.writes.push((key, None));
                Ok(())
            })?;
            all(rows, DbId::MerkleRows, |key, value| {
                let path = hash_of(&key, "a merkle row's key is not a path")?;
                changes.push((path, Some(value_of(value)?)));
                Ok(())
            })?;
        }
    }
    let after = update.apply(before, &changes)?;
    if held != Some((update.count, after)) {
        let mut row = update.count.to_le_bytes().to_vec();
        if let Some(link) = &after {
            link.pack(&mut row);
        }
        update.writes.push((TOP.to_vec(), Some(row)));
    }
    Ok(Advance {
        root: state_root(update.count, &after.map_or(EMPTY, |link| link.node())),
        writes: update.writes,
    })
}

/// The bytes of [`WRITTEN`]: `paths` in any order, each any number of times.
pub fn pack_written(mut paths: Vec<Hash>) -> Vec<u8> {
    paths.sort_unstable();
    paths.dedup();
    paths.concat()
}

/// What the tree in the state `rows` says of `path`. In the state block
/// N + 1 left it is the tree of what block N left, under header N + 1.
pub fn prove<R: Rows + ?Sized>(rows: &R, path: &Hash) -> Result<Proof> {
    let (count, link) =
        top(rows)?.ok_or_else(|| Error::msg("state tree: this state has no tree"))?;
    let mut proof = Proof {
        count,
        ..Proof::default()
    };
    let Some(mut link) = link else {
        return Ok(proof);
    };
    let read = Update {
        rows,
        count,
        writes: vec![],
    };
    while link.len < BITS {
        let [left, right] = read.children(&link)?;
        proof.forks[link.len as usize / 8] |= 0x80 >> (link.len % 8);
        let (next, other) = if bit(path, link.len) {
            (right, left)
        } else {
            (left, right)
        };
        proof.siblings.push(other.node());
        link = next;
    }
    proof.siblings.reverse();
    (proof.path, proof.value) = (link.prefix, link.hash);
    Ok(proof)
}

/// The refusal of a proof the head's header does not give, of what the next
/// block's header will.
pub const NEXT_HEADER_PROVES: &str = "the header of the next block will prove this, not the head's";
/// The refusal of a proof of what is not so.
pub const NOT_THE_VALUE: &str = "the state has another value under this key, or none";

/// The proof that `path` has the value with the hash `value` (`None`: has
/// none), against the `merkleRoot` of the HEAD's header: `db` is the head's
/// state. With it the event root of the block before the head, which a
/// verifier needs too. What the head's own block changed has no proof yet.
pub fn prove_to_head(db: &Database, path: &Hash, value: Option<&Hash>) -> Result<(Hash, Proof)> {
    let head = db
        .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())?
        .and_then(|status| status.head)
        .ok_or_else(|| Error::msg("the state has no head block"))?;
    let now = db
        .kv_get_raw(DbId::MerkleRows, path)?
        .map(|value| hash_of(&value, "a merkle row's value is not a hash"))
        .transpose()?;
    let refused = || {
        check_as(now.as_ref() == value, Cause::Argument, NOT_THE_VALUE)?;
        Err(Error::caused(Cause::Refused, NEXT_HEADER_PROVES))
    };
    let previous = head.header.blockNum.wrapping_sub(1);
    let events = db
        .kv_get::<ProvenRootsRow, _>(ProvenRootsRow::DB, &psibase::proven_roots_key())?
        .filter(|row| row.blockNum == previous)
        .map_or(EMPTY, |row| row.eventRoot);
    let Some((count, link)) = top(db)? else {
        return refused();
    };
    // (A node that joined has the tree of the head's own rows until the next
    // block: of no header yet)
    let root = state_root(count, &link.map_or(EMPTY, |link| link.node()));
    let root = psibase_provable::merkle_root(&root, &events);
    if head.header.merkleRoot != psibase::Checksum256::from(root) {
        return refused();
    }
    let proof = prove(db, path)?;
    let held = (count != 0 && proof.path == *path).then_some(&proof.value);
    if held != value {
        return refused();
    }
    Ok((events, proof))
}

/// Writes `advance` to the state of `db`'s open write session.
fn write(db: &Database, writes: Vec<(Vec<u8>, Option<Vec<u8>>)>) -> Result<()> {
    for (key, value) in writes {
        match value {
            Some(value) => db.kv_put_raw(DbId::MerkleTree, &key, &value)?,
            None => db.kv_remove_raw(DbId::MerkleTree, &key)?,
        }
    }
    Ok(())
}

/// The event root the block `block_num` left, from its state.
pub fn event_root(db: &Database, block_num: psibase::BlockNum) -> Result<Hash> {
    use psibase::EventRootRow;
    Ok(db
        .kv_get::<EventRootRow, _>(EventRootRow::DB, &psibase::event_root_key())?
        .filter(|row| row.blockNum == block_num)
        .map_or(EMPTY, |row| row.eventRoot))
}

/// The end of a block on its own thread. `before`: a reader of the state the
/// block began from, of block `previous` (0: none). Returns the block's
/// `merkleRoot`, and leaves in `db` the tree of the state before, this
/// block's paths, its event root, and the two roots of a block before that
/// had events.
pub(crate) fn finish(
    db: &Database,
    before: &Database,
    previous: psibase::BlockNum,
) -> Result<psibase::Checksum256> {
    crate::deployments::finish(db)?;
    let Advance { root, writes } = advance(before)?;
    write(db, writes)?;
    let written = pack_written(db.take_merkle_written());
    // (`db`'s own, which a tree made again has lost)
    if db.kv_get_raw(DbId::MerkleTree, &WRITTEN)?.as_ref() != Some(&written) {
        db.kv_put_raw(DbId::MerkleTree, &WRITTEN, &written)?;
    }
    let events = db.take_merkle_events();
    if !events.is_empty() {
        db.kv_put(
            psibase::EventRootRow::DB,
            &psibase::event_root_key(),
            &psibase::EventRootRow {
                blockNum: previous + 1,
                eventRoot: psibase_provable::Ordered::Events.root(&events),
            },
        )?;
    }
    let event_root = event_root(before, previous)?;
    if event_root != EMPTY {
        db.kv_put(
            ProvenRootsRow::DB,
            &psibase::proven_roots_key(),
            &ProvenRootsRow {
                blockNum: previous,
                stateRoot: root,
                eventRoot: event_root,
            },
        )?;
    }
    Ok(psibase_provable::merkle_root(&root, &event_root).into())
}

/// A state that deltas made, in the open write session of `db`: brings the
/// tree to the state's own rows. Returns what the header of the block after
/// `block_num`, the state's own, must carry as `merkleRoot`.
pub(crate) fn settle(db: &Database, block_num: psibase::BlockNum) -> Result<psibase::Checksum256> {
    let mut written = db.take_merkle_written();
    // (Without a tree all rows are read and the paths are not looked at: a
    // node that joins has one for every row there is)
    if top(db)?.is_some() {
        let held = db
            .kv_get_raw(DbId::MerkleTree, &WRITTEN)?
            .unwrap_or_default();
        written.extend(
            held.chunks_exact(20)
                .map(|path| <Hash>::try_from(path).unwrap()),
        );
        db.kv_put_raw(DbId::MerkleTree, &WRITTEN, &pack_written(written))?;
    }
    let Advance { root, writes } = advance(db)?;
    write(db, writes)?;
    db.kv_put_raw(DbId::MerkleTree, &WRITTEN, &[])?;
    Ok(psibase_provable::merkle_root(&root, &event_root(db, block_num)?).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_provable as rule;
    use std::collections::BTreeMap;

    /// The state of one block, in memory.
    #[derive(Clone, Default)]
    struct State(BTreeMap<(u32, Vec<u8>), Vec<u8>>);
    impl Rows for State {
        fn get(&self, db: DbId, key: &[u8]) -> Result<Option<Vec<u8>>> {
            Ok(self.0.get(&(db as u32, key.to_vec())).cloned())
        }
        fn from(&self, db: DbId, key: &[u8]) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
            Ok(self
                .0
                .range((db as u32, key.to_vec())..)
                .next()
                .filter(|((found, _), _)| *found == db as u32)
                .map(|((_, key), value)| (key.clone(), value.clone())))
        }
    }
    impl State {
        fn write(&mut self, db: DbId, key: Vec<u8>, value: Option<Vec<u8>>) {
            match value {
                Some(value) => drop(self.0.insert((db as u32, key), value)),
                None => drop(self.0.remove(&(db as u32, key))),
            }
        }
        /// The state after a block with these writes, and the state root in
        /// the block's header (the state's it began from).
        fn block(&self, entries: &[rule::Entry]) -> (State, Hash) {
            let mut next = self.clone();
            let Advance { root, writes } = advance(self).unwrap();
            for (key, value) in writes {
                next.write(DbId::MerkleTree, key, value);
            }
            for entry in entries {
                let value = (entry.value != rule::REMOVED).then(|| entry.value.to_vec());
                next.write(DbId::MerkleRows, entry.path.to_vec(), value);
            }
            let written = pack_written(entries.iter().map(|entry| entry.path).collect());
            next.write(DbId::MerkleTree, WRITTEN.to_vec(), Some(written));
            (next, root)
        }
        fn tree_rows(&self) -> usize {
            let tree = DbId::MerkleTree as u32;
            self.0.keys().filter(|(db, _)| *db == tree).count()
        }
    }

    // Paths that part late as well as early: few bits, in the first byte and
    // in the last
    fn path(n: u64) -> Hash {
        let mut path = [0; 20];
        path[0] = (n as u8 & 15) << 4;
        path[19] = (n >> 4) as u8 & 31;
        path
    }

    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// Blocks of random writes and removals over few paths, so that many
    /// fall on the same one. The expected root and the check of each proof
    /// are the library's, which has all leaves in memory.
    #[test]
    fn every_block_has_the_root_and_the_proofs_the_rules_give() {
        let mut seed = 7;
        let (mut state, mut leaves) = (State::default(), rule::Leaves::new());
        for block in 0..400 {
            let entries: Vec<_> = (0..random(&mut seed) % 12)
                .map(|_| rule::Entry {
                    path: path(random(&mut seed)),
                    // (for a while mostly removals, so that it empties)
                    value: if random(&mut seed) % 10 < if block % 100 < 60 { 3 } else { 9 } {
                        rule::REMOVED
                    } else {
                        rule::value_hash(&random(&mut seed).to_le_bytes())
                    },
                })
                .collect();
            let (next, root) = state.block(&entries);
            assert_eq!(root, rule::root(&leaves), "block {block}");
            for n in 0..512 {
                let proof = prove(&next, &path(n)).unwrap();
                assert_eq!(proof, rule::prove(&leaves, &path(n)));
                assert_eq!(
                    rule::check(&root, &path(n), &proof),
                    Some(leaves.get(&path(n)).copied())
                );
            }
            // The top, the list of paths, and one row for each fork
            let forks = leaves.len().saturating_sub(1);
            assert_eq!(next.tree_rows(), 2 + forks, "block {block}");
            rule::apply(&mut leaves, &entries);
            state = next;
        }
        assert!(!leaves.is_empty());
    }

    /// A node that joined has the rows and no tree, or a tree of another
    /// state with no top: the same root.
    #[test]
    fn a_state_without_a_tree_has_it_made_from_its_rows() {
        let entries: Vec<_> = (0..200)
            .map(|n| rule::Entry {
                path: path(n * 3),
                value: rule::value_hash(&[n as u8]),
            })
            .collect();
        let (first, _) = State::default().block(&entries[..100]);
        let (second, _) = first.block(&entries[100..]);
        let root = advance(&second).unwrap().root;
        let mut joined = second.clone();
        joined.write(DbId::MerkleTree, TOP.to_vec(), None);
        joined.write(DbId::MerkleTree, vec![FORK, 9], Some(vec![1]));
        let (after, joined_root) = joined.block(&[]);
        assert_eq!(joined_root, root);
        let (same, _) = second.block(&[]);
        assert_eq!(after.0, same.0);
    }

    /// A block that wrote no path leaves the tree alone; one path costs the
    /// forks above it and the top.
    #[test]
    fn what_a_block_writes_is_bounded_by_its_paths() {
        let entries: Vec<_> = (0..1000u32)
            .map(|n| rule::Entry {
                path: rule::path(rule::Kind::Row, 7, &n.to_be_bytes()),
                value: rule::value_hash(b"v"),
            })
            .collect();
        let (state, _) = State::default().block(&entries);
        let (state, root) = state.block(&[]);
        assert_eq!(
            advance(&state).unwrap(),
            Advance {
                root,
                writes: vec![]
            }
        );
        // Written again as it was: nothing either
        let (same, _) = state.block(&entries[..1]);
        assert_eq!(advance(&same).unwrap().writes, []);
        let one = rule::Entry {
            value: rule::value_hash(b"w"),
            ..entries[0]
        };
        let (changed, _) = state.block(&[one]);
        let depth = prove(&changed, &one.path).unwrap().siblings.len();
        assert_eq!(advance(&changed).unwrap().writes.len(), depth + 1);
    }
}
