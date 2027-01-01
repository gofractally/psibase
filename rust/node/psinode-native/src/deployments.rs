//! The deployment tree: native table 33 (gofractally/psibase#3374,
//! doc/consensus/deployment-directory.md).
//!
//! A compressed binary radix tree over the account number. An account has
//! a leaf while it has a code row with a hash or a row of code entries
//! (native table 34); only forks that part two accounts and the leaves
//! themselves have rows. A fork's row holds what names its two children,
//! so changing a leaf never reads the subtrees beside its path. The rows
//! are ordinary objective state: undo, forks, snapshots and state deltas
//! see the same writes as the block whose header carries the root.
//!
//! A leaf is made of the node's own two rows and of nothing else: no
//! table of any service is read here.
use crate::{
    db::Database,
    error::{check, Error, Result},
};
use psibase::{
    deployments::{branch, empty, Leaf, Proof, TransitionWriter, TABLE},
    AccountNumber, Checksum256 as Hash, CodeEntriesRow, CodeRow, DbId,
};
use std::{cell::Cell, collections::BTreeSet};

const ROOT: [u8; 3] = [0, TABLE as u8, 0];
const NODE: [u8; 3] = [0, TABLE as u8, 1];

/// The account whose leaf a write of the row under `key` can change: the
/// account of a code row or of a row of code entries. No other write is a
/// reason to make a leaf again.
pub(crate) fn candidate(db: DbId, key: &[u8]) -> Option<u64> {
    let of = |table: psibase::NativeTable| key[..2] == table.to_be_bytes();
    (db == DbId::Native
        && key.len() == 11
        && key[2] == psibase::NATIVE_TABLE_PRIMARY_INDEX
        && (of(psibase::CODE_TABLE) || of(psibase::CODE_ENTRY_TABLE)))
    .then(|| u64::from_be_bytes(key[3..].try_into().unwrap()))
}

/// What the ends of blocks have done on this thread since it started:
/// running totals, each thread its own. Each figure is counted where the
/// thing is done, none is worked out from another; a block's end adds
/// its figures when it has ended, and one that stops adds nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Accounts whose leaf was made again from their rows.
    pub candidates: u64,
    /// Reads of code rows and of rows of code entries: one of each for a
    /// candidate ([`leaf_of_rows`]).
    pub row_reads: u64,
    /// Reads of rows of the tree: the root row and forks.
    pub tree_reads: u64,
    /// Rows of the tree put or removed.
    pub tree_writes: u64,
}

thread_local! {
    static WORK: Cell<Work> = const { Cell::new(Work {
        candidates: 0,
        row_reads: 0,
        tree_reads: 0,
        tree_writes: 0,
    }) };
}

/// This thread's totals ([`Work`]).
pub fn work() -> Work {
    WORK.with(Cell::get)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Link {
    prefix: u64,
    len: u8,
    hash: Hash,
}
fn common(a: u64, b: u64) -> u8 {
    (a ^ b).leading_zeros() as u8
}
fn mask(a: u64, len: u8) -> u64 {
    if len == 0 {
        0
    } else {
        a & (u64::MAX << (64 - len))
    }
}
fn side(a: u64, len: u8) -> usize {
    ((a >> (63 - len)) & 1) as usize
}
impl Link {
    fn key(self) -> [u8; 12] {
        let mut k = [0; 12];
        k[..3].copy_from_slice(&NODE);
        k[3] = self.len;
        k[4..].copy_from_slice(&self.prefix.to_be_bytes());
        k
    }
    fn read(b: &[u8]) -> Result<Self> {
        check(b.len() == 41, "invalid deployment link length")?;
        let x = Self {
            prefix: u64::from_be_bytes(b[..8].try_into().unwrap()),
            len: b[8],
            hash: b[9..].try_into().unwrap(),
        };
        check(
            x.len <= 64 && x.prefix == mask(x.prefix, x.len),
            "invalid deployment prefix",
        )?;
        Ok(x)
    }
    fn pack(self) -> [u8; 41] {
        let mut b = [0; 41];
        b[..8].copy_from_slice(&self.prefix.to_be_bytes());
        b[8] = self.len;
        b[9..].copy_from_slice(&self.hash[..]);
        b
    }
    fn parent(k: [Link; 2]) -> Result<Link> {
        let len = common(k[0].prefix, k[1].prefix);
        check(
            len < k[0].len && len < k[1].len && k[0].prefix < k[1].prefix,
            "invalid deployment fork",
        )?;
        Ok(Self {
            prefix: mask(k[0].prefix, len),
            len,
            hash: branch(63 - len, &k[0].hash, &k[1].hash),
        })
    }
}
fn children(b: &[u8]) -> Result<[Link; 2]> {
    check(b.len() == 82, "invalid deployment branch length")?;
    Ok([Link::read(&b[..41])?, Link::read(&b[41..])?])
}
fn leaf(a: u64, b: &[u8]) -> Result<Leaf> {
    Leaf::of_row(a, b).map_err(Error::msg)
}

/// The form of a row of table 33 that a state delta carries, by its key
/// and its bytes alone: the root row is a link; a fork's row is two links
/// whose parent is the fork's key; a leaf's row is the one form a leaf
/// writes, with its entries of further kinds ([`Leaf::of_row`]). A removal
/// is held to its key. What is refused is the delta's, not this node's.
pub(crate) fn validate(key: &[u8], value: Option<&[u8]>) -> Result<()> {
    if key == ROOT {
        if let Some(b) = value {
            Link::read(b)?;
        }
        return Ok(());
    }
    check(
        key.len() == 12 && key.starts_with(&NODE) && key[3] <= 64,
        "invalid deployment key",
    )?;
    let prefix = u64::from_be_bytes(key[4..].try_into().unwrap());
    check(mask(prefix, key[3]) == prefix, "invalid deployment prefix")?;
    if let Some(b) = value {
        if key[3] == 64 {
            leaf(prefix, b)?;
        } else {
            check(
                key == Link::parent(children(b)?)?.key(),
                "deployment branch at wrong prefix",
            )?;
        }
    }
    Ok(())
}

trait Rows {
    fn read(&self, k: &[u8]) -> Result<Option<Vec<u8>>>;
    fn write(&self, k: &[u8], v: Option<&[u8]>) -> Result<()>;
}
impl Rows for Database {
    fn read(&self, k: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.kv_get_raw(DbId::Native, k)?)
    }
    fn write(&self, k: &[u8], v: Option<&[u8]>) -> Result<()> {
        Ok(match v {
            Some(value) => self.kv_put_raw(DbId::Native, k, value),
            None => self.kv_remove_raw(DbId::Native, k),
        }?)
    }
}

struct Tree<'a, R> {
    db: &'a R,
    root: Option<Link>,
    /// Rows of the tree read and written through this value.
    reads: u64,
    writes: u64,
}
impl<'a, R: Rows> Tree<'a, R> {
    fn open(db: &'a R) -> Result<Self> {
        let root = db.read(&ROOT)?.map(|v| Link::read(&v)).transpose()?;
        Ok(Self {
            db,
            root,
            reads: 1,
            writes: 0,
        })
    }
    fn digest(&self) -> Hash {
        self.root.map_or_else(empty, |x| x.hash)
    }
    fn fork(&mut self, link: Link) -> Result<[Link; 2]> {
        self.reads += 1;
        let b = self
            .db
            .read(&link.key())?
            .ok_or_else(|| Error::msg("deployment fork missing"))?;
        let kids = children(&b)?;
        check(
            Link::parent(kids)? == link,
            "deployment subtree does not match previous header",
        )?;
        Ok(kids)
    }
    fn put(&mut self, key: &[u8], v: Option<&[u8]>) -> Result<()> {
        self.writes += 1;
        self.db.write(key, v)
    }
    fn put_fork(&mut self, kids: [Link; 2]) -> Result<Link> {
        let parent = Link::parent(kids)?;
        let mut b = [0; 82];
        b[..41].copy_from_slice(&kids[0].pack());
        b[41..].copy_from_slice(&kids[1].pack());
        self.put(&parent.key(), Some(&b))?;
        Ok(parent)
    }
    /// Makes the leaf of account `a` this one (`None`: the account has no
    /// leaf). A leaf that is as it was writes nothing: what names it
    /// holds its hash, and neither its row nor a fork above it is put.
    /// Otherwise the forks from the root to the leaf are read (at most
    /// 64), and the leaf and each of them is put or removed.
    fn update(&mut self, a: u64, leaf: Option<&Leaf>) -> Result<()> {
        let mut cursor = self.root;
        let mut parents = Vec::new();
        while let Some(link) = cursor {
            if link.len == 64 || common(a, link.prefix) < link.len {
                break;
            }
            let kids = self.fork(link)?;
            let edge = side(a, link.len);
            parents.push((link, kids, edge));
            cursor = Some(kids[edge]);
        }
        let exists = cursor.is_some_and(|l| l.len == 64 && l.prefix == a);
        let mut next = match leaf {
            None => {
                if !exists {
                    return Ok(());
                }
                self.put(&cursor.unwrap().key(), None)?;
                None
            }
            Some(leaf) => {
                let fresh = Link {
                    prefix: a,
                    len: 64,
                    hash: leaf.hash(),
                };
                if Some(fresh) == cursor {
                    return Ok(());
                }
                self.put(&fresh.key(), Some(&leaf.row()))?;
                if let Some(old) = cursor.filter(|_| !exists) {
                    Some(self.put_fork(if old.prefix < a {
                        [old, fresh]
                    } else {
                        [fresh, old]
                    })?)
                } else {
                    Some(fresh)
                }
            }
        };
        for (p, mut kids, edge) in parents.into_iter().rev() {
            next = Some(if let Some(n) = next {
                kids[edge] = n;
                self.put_fork(kids)?
            } else {
                self.put(&p.key(), None)?;
                kids[1 - edge]
            });
        }
        self.root = next;
        Ok(())
    }
    fn finish(&mut self, old: Hash) -> Result<()> {
        if self.digest() != old {
            self.put(
                &ROOT,
                self.root.map(Link::pack).as_ref().map(|v| v.as_slice()),
            )?;
        }
        Ok(())
    }
    /// The leaf of `account` and the path from it to the root: the bits
    /// at which a fork parts it from others, and the other child of each,
    /// bottom first. `None`: the account has no leaf.
    fn path(&mut self, account: u64) -> Result<Option<(Leaf, u64, Vec<Hash>)>> {
        let Some(mut link) = self.root else {
            return Ok(None);
        };
        let mut siblings = Vec::new();
        let mut bits = 0;
        loop {
            if common(account, link.prefix) < link.len {
                return Ok(None);
            }
            if link.len == 64 {
                let leaf = self.read_leaf(link)?;
                siblings.reverse();
                return Ok(Some((leaf, bits, siblings)));
            }
            let kids = self.fork(link)?;
            let edge = side(account, link.len);
            bits |= 1u64 << (63 - link.len);
            siblings.push(kids[1 - edge].hash);
            link = kids[edge];
        }
    }
    fn proof(&mut self, account: u64) -> Result<Proved> {
        Ok(match self.path(account)? {
            None => Proved::Absent,
            Some((leaf, mask, siblings)) => match leaf.deployment() {
                Some(deployment) => Proved::Proof(Proof {
                    deployment,
                    mask,
                    siblings,
                }),
                None => Proved::FurtherKinds,
            },
        })
    }
    fn read_leaf(&mut self, link: Link) -> Result<Leaf> {
        self.reads += 1;
        let data = self
            .db
            .read(&link.key())?
            .ok_or_else(|| Error::msg("missing deployment"))?;
        let d = leaf(link.prefix, &data)?;
        check(d.hash() == link.hash, "deployment data mismatch")?;
        Ok(d)
    }

    // At a fork of the union, an individual tree can skip the split
    // entirely. Keep that subtree intact in its single matching child.
    fn split(&mut self, link: Option<Link>, len: u8) -> Result<[Option<Link>; 2]> {
        let mut result = [None; 2];
        if let Some(l) = link {
            if l.len == len {
                return Ok(self.fork(l)?.map(Some));
            }
            result[side(l.prefix, len)] = Some(l);
        }
        Ok(result)
    }
}

/// What the transition format carries of a leaf that changed. It has no
/// place for an entry of a further kind: a transition over such a leaf is
/// not made, and whoever follows the stream is sent a reset.
fn carried(leaf: Option<Leaf>) -> Result<Option<psibase::deployments::Deployment>> {
    leaf.map(|leaf| {
        leaf.deployment().ok_or_else(|| {
            Error::msg("a changed leaf has an entry of a further kind; a transition carries none")
        })
    })
    .transpose()
}

fn transition_inner<R: Rows>(
    old: &mut Tree<'_, R>,
    new: &mut Tree<'_, R>,
    a: Option<Link>,
    b: Option<Link>,
    out: &mut TransitionWriter,
) -> Result<()> {
    let invalid = || Error::msg("invalid or oversized deployment transition");
    let len = match (a, b) {
        (Some(l), Some(r)) if l == r => return out.shared(&l.hash).ok_or_else(invalid),
        (Some(l), Some(r)) => l.len.min(r.len).min(common(l.prefix, r.prefix)),
        (Some(l), None) | (None, Some(l)) => l.len,
        (None, None) => return Err(invalid()),
    };
    if len == 64 {
        let before = carried(a.map(|l| old.read_leaf(l)).transpose()?)?;
        let after = carried(b.map(|l| new.read_leaf(l)).transpose()?)?;
        return out.change(before, after).ok_or_else(invalid);
    }
    out.fork(63 - len).ok_or_else(invalid)?;
    let left = old.split(a, len)?;
    let right = new.split(b, len)?;
    for side in 0..2 {
        transition_inner(old, new, left[side], right[side], out)?;
    }
    Ok(())
}

fn transition_proof<R: Rows>(old: &mut Tree<'_, R>, new: &mut Tree<'_, R>) -> Result<Vec<u8>> {
    let mut out = TransitionWriter::default();
    if old.root != new.root {
        transition_inner(old, new, old.root, new.root, &mut out)?;
    }
    Ok(out.into_bytes())
}

/// Compare two immutable revisions with active read sessions. Reads the
/// root references and descends only the paths whose subtrees differ.
/// An error where a leaf that changed has an entry of a further kind,
/// before or after: the format does not carry it.
pub fn transition(before: &Database, after: &Database) -> Result<Vec<u8>> {
    transition_proof(&mut Tree::open(before)?, &mut Tree::open(after)?)
}

/// A state that is taken (a store that is opened, a snapshot, a state
/// made by deltas) holds the tree its head names: the root row names
/// `expected`, the root in the head's header, and a tree with no leaf has
/// no root row. The root row alone is read; the tree under it is not
/// walked.
pub(crate) fn check_root(db: &Database, expected: Hash) -> Result<()> {
    let tree = Tree::open(db)?;
    check(
        tree.root.map(|link| link.hash) == Some(expected).filter(|hash| *hash != empty()),
        "deployment directory disagrees with head commitment",
    )
}

/// What the tree of a state answers when asked to prove one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proved {
    /// The account has no leaf.
    Absent,
    /// The account's leaf and its path to the root.
    Proof(Proof),
    /// The account's leaf has an entry of a further kind. [`Proof`]
    /// carries a `Deployment`, which has no place for one and would not
    /// hash to the leaf: no proof of this account is made in this form.
    FurtherKinds,
}

pub fn proof(db: &Database, account: AccountNumber) -> Result<Proved> {
    Tree::open(db)?.proof(account.value)
}

/// The leaf the rows of a state give an account: of its code row and its
/// row of code entries, two reads of the `native` database, each counted
/// in `reads` where it is made ([`Work::row_reads`]). Each row was
/// held to its form where a block wrote it (a service's put, the first
/// block) and where a state delta brought it. A snapshot's rows are NOT
/// held to their form one by one: the hash of the whole state, which the
/// producers signed, stands for them (gofractally/psibase#3379). So a row
/// here that is not of its form is damage to this node's state, or came
/// in a snapshot the producers signed: either way it is not something the
/// block did.
fn leaf_of_rows(db: &Database, account: u64, reads: &mut u64) -> Result<Option<Leaf>> {
    let id = AccountNumber::new(account);
    let mut read = |key: &[u8]| {
        *reads += 1;
        db.kv_get_raw(DbId::Native, key)
    };
    let code = read(&psio::to_key(&psibase::code_key(id)))?
        .map(|bytes| {
            psio::from_pssz::<CodeRow>(&bytes).map_err(|e| {
                Error::msg(format!("the code row of account {id} does not decode: {e}"))
            })
        })
        .transpose()?;
    let key = psio::to_key(&psibase::code_entries_key(id));
    let entries = read(&key)?
        .map(|bytes| {
            CodeEntriesRow::canonical(&key, &bytes).map_err(|why| {
                Error::msg(format!("the row of code entries of account {id}: {why}"))
            })
        })
        .transpose()?;
    Ok(Leaf::of_rows(id, code.as_ref(), entries.as_ref()))
}

fn apply(db: &Database, previous: Hash, accounts: &BTreeSet<u64>) -> Result<Hash> {
    let mut tree = Tree::open(db)?;
    check(
        tree.digest() == previous,
        "the root row is not the root of the header before",
    )?;
    let mut candidates = 0;
    let mut row_reads = 0;
    // An account whose primary is 0 is no account (the numbers 0 to 255:
    // no name's spelling is one, and 1 to 255 have a text all the same)
    // and has no leaf. Such a number is not looked at: its rows are not
    // read. The write checks refuse a code row and a row of code entries
    // of one, so on a state that blocks and state deltas made, what notes
    // one here is the removal of a row that is not there. (A snapshot's
    // rows are held only by the signed hash of the whole state.)
    let is_account = |account: &u64| AccountNumber::new(*account).base().value != 0;
    for account in accounts.iter().copied().filter(is_account) {
        candidates += 1;
        let leaf = leaf_of_rows(db, account, &mut row_reads)?;
        tree.update(account, leaf.as_ref())?;
    }
    tree.finish(previous)?;
    WORK.with(|work| {
        let mut total = work.get();
        total.candidates += candidates;
        total.row_reads += row_reads;
        total.tree_reads += tree.reads;
        total.tree_writes += tree.writes;
        work.set(total);
    });
    Ok(tree.digest())
}

/// THE END OF A BLOCK DOES NOT FAIL FROM WHAT A BLOCK HOLDS. Every row it
/// reads was held to its form where a block wrote it, and no block writes
/// a row of the tree but through this function: a service's put of one
/// is refused. (The tree's rows also come with a state delta, each held
/// to its form by [`validate`], and with a snapshot, whose rows are not
/// held one by one: the signed hash of the whole state stands for them,
/// gofractally/psibase#3379.) So whatever stops it (a row of the tree
/// that does not decode, a fork that is not there, a tree that is not the
/// one the header before names, a code row or a row of code entries that
/// is not of its form, the store itself) is this node's own state or
/// store, and says nothing of the block: it leaves here as the store's
/// failure ([`Error::Storage`]), which a node that produces and one that
/// follows both stop on, with the block neither produced nor marked. A
/// store with no room keeps its own kind.
///
/// The fork database gives the same class to a state of this node's own
/// store that is not the state of its head
/// (`fork_db::check_own_deployment_head`).
pub(crate) fn own(error: Error) -> Error {
    match error {
        Error::Other(text) => Error::Storage(format!("deployment tree: {}", &*text)),
        Error::Storage(text) => Error::Storage(format!("deployment tree: {text}")),
        other => other,
    }
}

/// The end of a block. `accounts` are those whose code row or row of code
/// entries a transaction the block kept put or removed
/// (`Database::take_deployment_candidates`): the leaf of each is made
/// again from those two rows, the tree's rows that change are put or
/// removed, and the root is the one the block's header carries. `previous`
/// is the root in the header of the block before; for a chain's first
/// block, the root of the tree with no leaf.
///
/// A number whose primary is 0 is no account: it is among `accounts`
/// where a transaction removed a row it does not have, and it is not
/// looked at.
///
/// WHAT IT COSTS IS BOUNDED BY THOSE ACCOUNTS. A block with none reads
/// nothing, writes nothing and has the root of the block before.
/// Otherwise: one read of the root row and at most one write of it; and
/// for each account two row reads (its code row, its row of code
/// entries), at most 64 reads of forks, one write of its leaf's row and
/// at most 64 writes of forks. An account whose leaf is as it was writes
/// nothing. [`work`] counts all of it.
pub(crate) fn finish(db: &Database, previous: Hash, accounts: &BTreeSet<u64>) -> Result<Hash> {
    if accounts.is_empty() {
        return Ok(previous);
    }
    apply(db, previous, accounts).map_err(own)
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::deployments::Deployment;
    use std::{cell::RefCell, collections::BTreeMap};

    type Memory = RefCell<BTreeMap<Vec<u8>, Vec<u8>>>;
    impl Rows for Memory {
        fn read(&self, k: &[u8]) -> Result<Option<Vec<u8>>> {
            Ok(self.borrow().get(k).cloned())
        }
        fn write(&self, k: &[u8], v: Option<&[u8]>) -> Result<()> {
            validate(k, v)?;
            if let Some(b) = v {
                self.borrow_mut().insert(k.to_vec(), b.to_vec());
            } else {
                assert!(self.borrow_mut().remove(k).is_some());
            }
            Ok(())
        }
    }
    /// The account whose primary is `n`: the numbers these tests write
    /// leaves for are accounts (a number whose primary is 0 is none, and
    /// bytes under its leaf's key are no leaf's row). Two of them part at
    /// the bit 8 above the bit their primaries part at.
    const fn a(n: u64) -> u64 {
        n << 8
    }
    fn site(account: u64) -> Deployment {
        Deployment {
            account,
            site: [1; 32].into(),
            ..Default::default()
        }
    }
    fn clear(account: u64) -> Deployment {
        Deployment {
            account,
            ..Default::default()
        }
    }
    /// Makes the account's leaf what `d` carries; none where it carries
    /// nothing.
    fn set(tree: &mut Tree<'_, Memory>, d: Deployment) {
        let leaf = (!d.removed()).then(|| Leaf::from(d));
        tree.update(d.account, leaf.as_ref()).unwrap()
    }
    fn proved(tree: &mut Tree<'_, Memory>, account: u64) -> Option<Proof> {
        match tree.proof(account).unwrap() {
            Proved::Absent => None,
            Proved::Proof(proof) => Some(proof),
            Proved::FurtherKinds => panic!("a leaf with an entry of a further kind"),
        }
    }
    fn install(db: &Memory, items: impl Iterator<Item = u64>) -> Hash {
        let mut tree = Tree::open(db).unwrap();
        for a in items {
            set(&mut tree, site(a))
        }
        tree.finish(empty()).unwrap();
        tree.digest()
    }

    #[test]
    fn canonical_under_permutation_and_complete_removal() {
        let ids = [
            u64::MAX,
            0x101,
            0x102,
            0x103,
            0x105,
            0x107,
            1 << 63,
            (1 << 63) + 1,
            0x125,
            0x126,
        ];
        let a = Memory::default();
        let b = Memory::default();
        let mut old = install(&a, ids.into_iter());
        assert_eq!(old, install(&b, ids.into_iter().rev()));
        assert_eq!(a, b);
        for (i, account) in ids.into_iter().enumerate() {
            let mut tree = Tree::open(&a).unwrap();
            let proof = proved(&mut tree, account).unwrap();
            assert!(proof.verify(account, &old));
            set(&mut tree, clear(account));
            tree.finish(old).unwrap();
            assert!(proved(&mut tree, account).is_none());
            assert!(!proof.verify(account, &tree.digest()));
            assert_eq!(a.borrow().len(), 2 * (ids.len() - i - 1));
            old = tree.digest();
        }
        assert_eq!(old, empty());
        assert!(a.borrow().is_empty());
    }

    #[test]
    fn full_depth_proof_corruption_and_missing_rows() {
        let db = Memory::default();
        let root = install(
            &db,
            std::iter::once(u64::MAX).chain((0..64).map(|i| u64::MAX ^ (1 << i))),
        );
        let mut tree = Tree::open(&db).unwrap();
        let mut p = proved(&mut tree, u64::MAX).unwrap();
        assert_eq!(p.mask, u64::MAX);
        assert!(p.verify(u64::MAX, &root));
        p.siblings[33][9] ^= 1;
        assert!(!p.verify(u64::MAX, &root));
        let key = tree.root.unwrap().key();
        db.borrow_mut().get_mut(key.as_slice()).unwrap()[10] ^= 1;
        assert!(tree.proof(u64::MAX).is_err());
        db.borrow_mut().remove(key.as_slice());
        assert!(tree.proof(u64::MAX).is_err());
    }

    #[test]
    fn ten_thousand_apps_update_one_path_only() {
        let db = Memory::default();
        let ids = (1..=10_000u64).map(|n| n.wrapping_mul(0x9e3779b97f4a7c15));
        let old = install(&db, ids.clone());
        assert_eq!(db.borrow().len(), 20_000);
        let a = ids.clone().last().unwrap();
        let mut tree = Tree::open(&db).unwrap();
        for id in ids {
            assert!(proved(&mut tree, id).unwrap().verify(id, &old));
        }
        let proof = proved(&mut tree, a).unwrap();
        let depth = proof.siblings.len() as u64;
        // A leaf that is as it was, and an account that has none and
        // gets none: nothing is written.
        set(&mut tree, site(a));
        set(&mut tree, clear(0));
        tree.finish(old).unwrap();
        assert_eq!(tree.writes, 0);
        // A leaf that changes: its forks are read, and it, they and the
        // root row are put.
        let mut tree = Tree::open(&db).unwrap();
        set(
            &mut tree,
            Deployment {
                code: [9; 32].into(),
                ..site(a)
            },
        );
        tree.finish(old).unwrap();
        assert_eq!(tree.reads, 1 + depth);
        assert_eq!(tree.writes, 2 + depth);
        assert_eq!(db.borrow().len(), 20_000);
        let changed = tree.digest();
        assert!(!proof.verify(a, &changed));
        // A leaf that goes takes the fork above it; one that comes back
        // makes it again.
        set(&mut tree, clear(a));
        tree.finish(changed).unwrap();
        assert_eq!(db.borrow().len(), 19_998);
        let removed = tree.digest();
        set(&mut tree, site(a));
        tree.finish(removed).unwrap();
        assert_eq!(db.borrow().len(), 20_000);
        assert_eq!(Tree::open(&db).unwrap().digest(), old);
    }

    #[test]
    fn a_candidate_is_the_account_of_a_code_row_or_of_a_row_of_code_entries() {
        let a = AccountNumber::from_exact("alice").unwrap();
        let code = psio::to_key(&psibase::code_key(a));
        let entries = psio::to_key(&psibase::code_entries_key(a));
        assert_eq!(candidate(DbId::Native, &code), Some(a.value));
        assert_eq!(candidate(DbId::Native, &entries), Some(a.value));
        // The same bytes in another database, a row of a service (the key
        // of the file store's root among them), another table of `native`,
        // another index, another length, the tree's own rows.
        let in_service = psio::to_key(&(AccountNumber::from_exact("ipfs").unwrap(), 5u16, 0u8, a));
        for (db, key) in [
            (DbId::Service, code.clone()),
            (DbId::WriteOnly, entries.clone()),
            (DbId::Service, in_service.clone()),
            (DbId::Native, in_service),
            (DbId::Native, psio::to_key(&psibase::status_key())),
            (DbId::Native, [&[0, 3, 0][..], &code[3..]].concat()),
            (DbId::Native, [&[0, 2, 1][..], &code[3..]].concat()),
            (DbId::Native, code[..10].to_vec()),
            (DbId::Native, [&code[..], &[0][..]].concat()),
            (DbId::Native, ROOT.to_vec()),
            (
                DbId::Native,
                Link {
                    prefix: a.value,
                    len: 64,
                    hash: [0; 32].into(),
                }
                .key()
                .to_vec(),
            ),
        ] {
            assert_eq!(candidate(db, &key), None, "{db:?} {key:02x?}");
        }
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The trees of doc/consensus/vectors/deployment-tree.json: the leaves
    /// of each, put in rising and in falling order of account, leave the
    /// file's rows and the file's root; each leaf has a proof exactly
    /// where it has no entry of a further kind; and with every leaf gone
    /// again no row is left.
    #[test]
    fn the_trees_are_as_the_vectors_say() {
        let file: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../doc/consensus/vectors/deployment-tree.json"
        )))
        .unwrap();
        let bytes = |value: &serde_json::Value| unhex(value.as_str().unwrap());
        let leaf_of = |name: &serde_json::Value| {
            let case = file["leaves"]
                .as_array()
                .unwrap()
                .iter()
                .find(|case| case["name"] == *name)
                .unwrap();
            let account: u64 = case["account"].as_str().unwrap().parse().unwrap();
            leaf(account, &bytes(&case["row"])).unwrap()
        };
        let trees = file["trees"].as_array().unwrap();
        assert_eq!(trees.len(), 6);
        let (mut proofs, mut without) = (0, 0);
        for case in trees {
            let name = case["name"].as_str().unwrap();
            let leaves: Vec<Leaf> = case["leaves"]
                .as_array()
                .unwrap()
                .iter()
                .map(leaf_of)
                .collect();
            let rows: BTreeMap<Vec<u8>, Vec<u8>> = case["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| (bytes(&row["key"]), bytes(&row["value"])))
                .collect();
            let root: Hash = bytes(&case["root"]).try_into().unwrap();
            for falling in [false, true] {
                let db = Memory::default();
                let mut order: Vec<&Leaf> = leaves.iter().collect();
                if falling {
                    order.reverse();
                }
                let mut tree = Tree::open(&db).unwrap();
                for &leaf in &order {
                    tree.update(leaf.account, Some(leaf)).unwrap();
                }
                tree.finish(empty()).unwrap();
                assert_eq!(tree.digest(), root, "{name}");
                assert_eq!(*db.borrow(), rows, "{name}");
                for &leaf in &order {
                    match (tree.proof(leaf.account).unwrap(), leaf.deployment()) {
                        (Proved::Proof(proof), Some(deployment)) => {
                            assert_eq!(proof.deployment, deployment, "{name}");
                            assert!(proof.verify(leaf.account, &root), "{name}");
                            proofs += 1;
                        }
                        (Proved::FurtherKinds, None) => without += 1,
                        other => panic!("{name}: {other:?}"),
                    }
                }
                for &leaf in &order {
                    tree.update(leaf.account, None).unwrap();
                }
                tree.finish(root).unwrap();
                assert_eq!(tree.digest(), empty(), "{name}");
                assert!(db.borrow().is_empty(), "{name}");
            }
        }
        assert_eq!((proofs, without), (2 * (1 + 2 + 2 + 5 + 9), 2 * 4));
    }

    /// A row of table 33 in a state delta is held to its form: the rows
    /// the tree writes pass (every write of these tests goes through the
    /// check), a leaf's row with entries of further kinds among them, and
    /// a row one rule away from them does not.
    #[test]
    fn a_row_of_a_delta_is_held_to_its_form() {
        let extended = Leaf {
            account: 0x700,
            site: [1; 32].into(),
            code: [2; 32].into(),
            vm: [0, 1],
            further: vec![(2, [3; 32].into()), (7, [4; 32].into())],
        };
        let key = Link {
            prefix: 0x700,
            len: 64,
            hash: [0; 32].into(),
        }
        .key();
        let row = extended.row();
        validate(&key, Some(&row)).unwrap();
        validate(&key, None).unwrap();
        let refused = |key: &[u8], row: &[u8], why: &str| {
            assert_eq!(validate(key, Some(row)), Err(Error::msg(why)));
        };
        refused(&key, &row[..131], "invalid deployment leaf length");
        let mut falling = row.clone();
        falling[99] = 2;
        refused(
            &key,
            &falling,
            "deployment leaf's further kinds do not rise from 2",
        );
        let mut site_twice = row.clone();
        site_twice[66] = 1;
        refused(
            &key,
            &site_twice,
            "deployment leaf's further kinds do not rise from 2",
        );
        let mut no_hash = row.clone();
        no_hash[67..99].fill(0);
        refused(
            &key,
            &no_hash,
            "deployment leaf has a further entry with no hash",
        );
        // (a leaf of a number whose primary is 0, which is no account;
        // 256 is the first that is one; and a key that is not a node's)
        let leaf_key = |account: u64| {
            Link {
                prefix: account,
                len: 64,
                hash: [0; 32].into(),
            }
            .key()
        };
        for number in [0, 1, 255] {
            refused(&leaf_key(number), &row, "deployment leaf of no account");
        }
        validate(&leaf_key(256), Some(&row)).unwrap();
        refused(&key[..11], &row, "invalid deployment key");
        // a fork under a key that is not its children's parent
        let db = Memory::default();
        install(&db, [0x100, 0x300].into_iter());
        let (fork_key, fork) = db
            .borrow()
            .iter()
            .find(|(key, _)| key.len() == 12 && key[3] < 64)
            .map(|(key, value)| (key.clone(), value.clone()))
            .unwrap();
        validate(&fork_key, Some(&fork)).unwrap();
        let mut elsewhere = fork_key.clone();
        elsewhere[3] -= 1;
        refused(&elsewhere, &fork, "deployment branch at wrong prefix");
        refused(&fork_key, &fork[..81], "invalid deployment branch length");
        refused(&ROOT, &fork[..40], "invalid deployment link length");
    }

    use psibase::deployments::{verify_transition, MAX_TRANSITION_BYTES};

    fn edit(db: &Memory, changes: impl IntoIterator<Item = Deployment>) -> Hash {
        let mut tree = Tree::open(db).unwrap();
        let root = tree.digest();
        for d in changes {
            set(&mut tree, d)
        }
        tree.finish(root).unwrap();
        tree.digest()
    }

    fn witnessed(old: &Memory, new: &Memory) -> Vec<u8> {
        transition_proof(&mut Tree::open(old).unwrap(), &mut Tree::open(new).unwrap()).unwrap()
    }

    /// A leaf with an entry of a further kind has no proof in the form
    /// that carries none, and a change of such a leaf, to it or from it,
    /// has no transition: the answer says so and the stream is reset. A
    /// change elsewhere in the same tree has its transition as before.
    #[test]
    fn a_leaf_with_a_further_kind_has_no_proof_and_no_transition() {
        let old = Memory::default();
        let was = install(&old, [a(1), a(3), a(8)].into_iter());
        let further = Leaf {
            further: vec![(2, [5; 32].into())],
            ..Leaf::from(site(a(3)))
        };
        let put = |db: &Memory, leaf: Option<&Leaf>| {
            let mut tree = Tree::open(db).unwrap();
            let root = tree.digest();
            tree.update(a(3), leaf).unwrap();
            tree.finish(root).unwrap();
            tree.digest()
        };
        let new = old.clone();
        let now = put(&new, Some(&further));
        assert_ne!(was, now, "the further entry is in the root");
        let mut tree = Tree::open(&new).unwrap();
        assert_eq!(tree.proof(a(3)).unwrap(), Proved::FurtherKinds);
        assert!(proved(&mut tree, a(1)).unwrap().verify(a(1), &now));
        assert_eq!(tree.proof(a(2)).unwrap(), Proved::Absent);
        let transition = |a: &Memory, b: &Memory| {
            transition_proof(&mut Tree::open(a).unwrap(), &mut Tree::open(b).unwrap())
        };
        let refusal = Err(Error::msg(
            "a changed leaf has an entry of a further kind; a transition carries none",
        ));
        assert_eq!(transition(&old, &new), refusal);
        assert_eq!(transition(&new, &old), refusal);
        // (also where the leaf comes or goes whole, and where only its
        // further entry changes)
        let gone = new.clone();
        put(&gone, None);
        assert_eq!(transition(&new, &gone), refusal);
        assert_eq!(transition(&gone, &new), refusal);
        let other = new.clone();
        put(
            &other,
            Some(&Leaf {
                further: vec![(2, [6; 32].into())],
                ..further.clone()
            }),
        );
        assert_eq!(transition(&new, &other), refusal);
        // A change of another leaf of the tree that holds it
        let beside = new.clone();
        let after = edit(&beside, [clear(a(8))]);
        assert_eq!(
            verify_transition(&now, &after, &witnessed(&new, &beside)),
            Some(vec![(a(8), None)])
        );
    }

    #[test]
    fn transition_includes_all_changes_and_cannot_hide_one() {
        let old = Memory::default();
        let was = install(
            &old,
            [a(1), a(3), a(4), a(8), a(9), a(10), a(35), u64::MAX].into_iter(),
        );
        let new = old.clone();
        let moved = Deployment {
            code: [7; 32].into(),
            vm: [1, 2],
            ..site(a(9))
        };
        let code_only = Deployment {
            code: [8; 32].into(),
            ..clear(1 << 63)
        };
        let now = edit(
            &new,
            [clear(a(1)), site(a(6)), moved, clear(a(35)), code_only],
        );
        let proof = witnessed(&old, &new);
        assert_eq!(
            verify_transition(&was, &now, &proof),
            Some(vec![
                (a(1), None),
                (a(6), Some(site(a(6)))),
                (a(9), Some(moved)),
                (a(35), None),
                (1 << 63, Some(code_only)),
            ])
        );
        let reverse = witnessed(&new, &old);
        assert_eq!(
            verify_transition(&now, &was, &reverse),
            Some(vec![
                (a(1), Some(site(a(1)))),
                (a(6), None),
                (a(9), Some(site(a(9)))),
                (a(35), Some(site(a(35)))),
                (1 << 63, None),
            ])
        );
        // Omit the server-code update but present an otherwise authentic proof.
        let partial = new.clone();
        let without_code = edit(&partial, [site(a(9))]);
        let omission = witnessed(&old, &partial);
        assert!(verify_transition(&was, &without_code, &omission).is_some());
        assert!(verify_transition(&was, &now, &omission).is_none());
        assert!(verify_transition(&was, &now, &reverse).is_none());
        assert!(verify_transition(&now, &now, &proof).is_none());
        let mut tampered = proof.clone();
        for i in 0..proof.len() {
            assert!(verify_transition(&was, &now, &proof[..i]).is_none());
            tampered[i] ^= 1;
            assert!(
                verify_transition(&was, &now, &tampered).is_none(),
                "byte {i}"
            );
            tampered[i] ^= 1;
        }
        tampered.push(0);
        assert!(verify_transition(&was, &now, &tampered).is_none());
    }

    #[test]
    fn transition_empty_disjoint_vacant_and_impossible_forks() {
        let old = Memory::default();
        let new = Memory::default();
        let first = install(&old, [a(1)].into_iter());
        assert_eq!(witnessed(&old, &old), Vec::<u8>::new());
        assert_eq!(verify_transition(&first, &first, &[]), Some(Vec::new()));
        assert_eq!(
            verify_transition(&first, &empty(), &witnessed(&old, &new)),
            Some(vec![(a(1), None)])
        );
        assert_eq!(
            verify_transition(&empty(), &first, &witnessed(&new, &old)),
            Some(vec![(a(1), Some(site(a(1))))])
        );
        let last = install(&new, [a(7)].into_iter());
        let mut proof = witnessed(&old, &new);
        assert_eq!(
            verify_transition(&first, &last, &proof),
            Some(vec![(a(1), None), (a(7), Some(site(a(7))))])
        );
        // The two revisions have no fork themselves. The union must still
        // split at bit 10 (the highest differing bit: bit 2 of the
        // primaries), not at another differing bit.
        assert_eq!(proof[0], 10);
        proof[0] = 9;
        assert!(verify_transition(&first, &last, &proof).is_none());
        assert!(verify_transition(&first, &last, &[63; 65]).is_none());
        assert!(verify_transition(&first, &last, &vec![0; MAX_TRANSITION_BYTES + 1]).is_none());

        let old = Memory::default();
        let was = install(&old, [a(1), a(3)].into_iter());
        let new = old.clone();
        let now = edit(&new, [site(a(2))]);
        // Both children cannot be opaque if the root changed.
        let mut forged = TransitionWriter::default();
        forged.fork(9).unwrap();
        forged.shared(&site(a(1)).leaf()).unwrap();
        forged.shared(&site(a(3)).leaf()).unwrap();
        assert!(verify_transition(&was, &now, &forged.into_bytes()).is_none());
        let mut duplicate = TransitionWriter::default();
        duplicate.fork(9).unwrap();
        duplicate.change(None, Some(site(a(2)))).unwrap();
        duplicate.change(None, Some(site(a(2)))).unwrap();
        assert!(verify_transition(&was, &now, &duplicate.into_bytes()).is_none());
    }

    #[test]
    fn transition_full_depth_and_oversized_snapshot() {
        let old = Memory::default();
        let before = install(
            &old,
            std::iter::once(u64::MAX).chain((0..64).map(|i| u64::MAX ^ (1 << i))),
        );
        let new = old.clone();
        let after = edit(&new, [clear(u64::MAX)]);
        let proof = witnessed(&old, &new);
        assert_eq!(
            verify_transition(&before, &after, &proof),
            Some(vec![(u64::MAX, None)])
        );
        let huge = Memory::default();
        install(&huge, (1..=13_000).map(a));
        let vacant = Memory::default();
        assert!(transition_proof(
            &mut Tree::open(&vacant).unwrap(),
            &mut Tree::open(&huge).unwrap()
        )
        .is_err());
    }

    #[test]
    fn transition_checks_all_six_key_insert_and_removal_combinations() {
        // Include low, high and adjacent bits to exercise asymmetric path compression.
        let ids = [a(1), a(2), a(3), a(21), 1 << 63, u64::MAX];
        let trees = (0..64)
            .map(|mask| {
                let db = Memory::default();
                let root = install(
                    &db,
                    ids.iter()
                        .enumerate()
                        .filter_map(|(i, &k)| (mask & (1 << i) != 0).then_some(k)),
                );
                (db, root)
            })
            .collect::<Vec<_>>();
        for (i, (a, was)) in trees.iter().enumerate() {
            for (j, (b, now)) in trees.iter().enumerate() {
                let expected = ids
                    .iter()
                    .enumerate()
                    .filter_map(|(n, &k)| {
                        let bit = 1 << n;
                        ((i ^ j) & bit != 0).then_some((k, (j & bit != 0).then_some(site(k))))
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    verify_transition(was, now, &witnessed(a, b)),
                    Some(expected),
                    "{i} -> {j}"
                );
            }
        }
    }

    #[test]
    fn transition_for_one_of_ten_thousand_reads_only_the_changed_paths() {
        let old = Memory::default();
        let keys = (0..10_000).map(|i| {
            let suffix = [i / (26 * 26), (i / 26) % 26, i % 26].map(|n| (b'a' + n as u8) as char);
            AccountNumber::from_exact(&format!("sites{}", suffix.iter().collect::<String>()))
                .unwrap()
                .value
        });
        let key = keys.clone().next().unwrap();
        let was = install(&old, keys);
        let depth = proved(&mut Tree::open(&old).unwrap(), key)
            .unwrap()
            .siblings
            .len();
        let new = old.clone();
        let d = Deployment {
            site: [11; 32].into(),
            ..site(key)
        };
        let now = edit(&new, [d]);
        let mut t0 = Tree::open(&old).unwrap();
        let mut t1 = Tree::open(&new).unwrap();
        let proof = transition_proof(&mut t0, &mut t1).unwrap();
        assert_eq!(
            verify_transition(&was, &now, &proof),
            Some(vec![(key, Some(d))])
        );
        assert_eq!(proof.len(), 73 + 34 * depth);
        for tree in [&t0, &t1] {
            assert_eq!(tree.reads, depth as u64 + 2);
            assert_eq!(tree.writes, 0);
        }
        let same = transition_proof(&mut t0, &mut Tree::open(&old).unwrap()).unwrap();
        assert!(same.is_empty());
        assert_eq!(t0.reads, depth as u64 + 2);
    }
}
