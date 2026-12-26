//! Native table 33. An account's unsigned 64-bit wire value is its radix key.
//! Only actual forks and present accounts have rows. A branch carries its
//! two child references, so replacing a leaf never reads the sibling subtrees.
//! Rows are ordinary objective revision data: undo, forks, snapshots and
//! state deltas see the same writes as the block whose header commits them.
use crate::{
    db::Database,
    error::{check, Error, Result},
};
use psibase::{
    deployments::{branch, empty, Deployment, Proof, TransitionWriter, TABLE},
    files_format as files, AccountNumber, Checksum256 as Hash, CodeRow, DbId,
};
use std::{collections::BTreeSet, sync::OnceLock, time::Instant};

const ROOT: [u8; 3] = [0, TABLE as u8, 0];
const NODE: [u8; 3] = [0, TABLE as u8, 1];
fn ipfs() -> AccountNumber {
    static ID: OnceLock<AccountNumber> = OnceLock::new();
    *ID.get_or_init(|| AccountNumber::from_exact("ipfs").unwrap())
}
fn root_prefix() -> &'static [u8] {
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    KEY.get_or_init(|| psio::to_key(&(ipfs(), 5u16, 0u8)))
}

#[derive(Default)]
pub(crate) struct Changes {
    pub previous: Option<Hash>,
    pub accounts: BTreeSet<u64>,
}
impl Changes {
    pub fn record(&mut self, db: DbId, key: &[u8]) {
        if self.previous.is_none() {
            return;
        }
        let hit = match db {
            DbId::Native => key.len() == 11 && key.starts_with(&[0, psibase::CODE_TABLE as u8, 0]),
            DbId::Service => key.len() == 19 && key.starts_with(root_prefix()),
            _ => false,
        };
        if hit {
            self.accounts
                .insert(u64::from_be_bytes(key[key.len() - 8..].try_into().unwrap()));
        }
    }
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
        b[9..].copy_from_slice(&self.hash);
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
fn leaf(a: u64, b: &[u8]) -> Result<Deployment> {
    check(b.len() == 66, "invalid deployment length")?;
    let d = Deployment {
        account: a,
        site: b[..32].try_into().unwrap(),
        code: b[32..64].try_into().unwrap(),
        vm: b[64..].try_into().unwrap(),
    };
    check(a != 0 && !d.removed(), "empty deployment leaf")?;
    Ok(d)
}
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

#[derive(Default)]
struct Stats {
    reads: u64,
    writes: u64,
    bytes: u64,
    added: i64,
    changed: u64,
    max_depth: u32,
}
struct Tree<'a, R> {
    db: &'a R,
    root: Option<Link>,
    stats: Stats,
}
impl<'a, R: Rows> Tree<'a, R> {
    fn open(db: &'a R) -> Result<Self> {
        let root = db.read(&ROOT)?.map(|v| Link::read(&v)).transpose()?;
        Ok(Self {
            db,
            root,
            stats: Stats {
                reads: 1,
                ..Default::default()
            },
        })
    }
    fn digest(&self) -> Hash {
        self.root.map_or_else(empty, |x| x.hash)
    }
    fn fork(&mut self, link: Link) -> Result<[Link; 2]> {
        self.stats.reads += 1;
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
    fn put(&mut self, key: &[u8], v: Option<&[u8]>, old: usize) -> Result<()> {
        self.stats.writes += 1;
        self.stats.bytes += (key.len() + v.map_or(0, <[u8]>::len)) as u64;
        let cost = |n: usize| if n == 0 { 0 } else { (key.len() + n) as i64 };
        self.stats.added += cost(v.map_or(0, <[u8]>::len)) - cost(old);
        self.db.write(key, v)
    }
    fn put_fork(&mut self, kids: [Link; 2], new: bool) -> Result<Link> {
        let parent = Link::parent(kids)?;
        let mut b = [0; 82];
        b[..41].copy_from_slice(&kids[0].pack());
        b[41..].copy_from_slice(&kids[1].pack());
        self.put(&parent.key(), Some(&b), if new { 0 } else { 82 })?;
        Ok(parent)
    }
    fn update(&mut self, d: Deployment) -> Result<()> {
        let a = d.account;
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
        let mut next = if d.removed() {
            if !exists {
                return Ok(());
            }
            self.put(&cursor.unwrap().key(), None, 66)?;
            None
        } else {
            let fresh = Link {
                prefix: a,
                len: 64,
                hash: d.leaf(),
            };
            if Some(fresh) == cursor {
                return Ok(());
            }
            let mut bytes = [0; 66];
            bytes[..32].copy_from_slice(&d.site);
            bytes[32..64].copy_from_slice(&d.code);
            bytes[64..].copy_from_slice(&d.vm);
            self.put(&fresh.key(), Some(&bytes), if exists { 66 } else { 0 })?;
            if let Some(old) = cursor.filter(|_| !exists) {
                Some(self.put_fork(
                    if old.prefix < a {
                        [old, fresh]
                    } else {
                        [fresh, old]
                    },
                    true,
                )?)
            } else {
                Some(fresh)
            }
        };
        self.stats.changed += 1;
        self.stats.max_depth = self.stats.max_depth.max(parents.len() as u32);
        for (p, mut kids, edge) in parents.into_iter().rev() {
            next = Some(if let Some(n) = next {
                kids[edge] = n;
                self.put_fork(kids, false)?
            } else {
                self.put(&p.key(), None, 82)?;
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
                if old == empty() { 0 } else { 41 },
            )?;
        }
        Ok(())
    }
    fn proof(&mut self, account: u64) -> Result<Option<Proof>> {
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
                let deployment = self.read_leaf(link)?;
                siblings.reverse();
                return Ok(Some(Proof {
                    deployment,
                    mask: bits,
                    siblings,
                }));
            }
            let kids = self.fork(link)?;
            let edge = side(account, link.len);
            bits |= 1u64 << (63 - link.len);
            siblings.push(kids[1 - edge].hash);
            link = kids[edge];
        }
    }
    fn read_leaf(&mut self, link: Link) -> Result<Deployment> {
        self.stats.reads += 1;
        let data = self
            .db
            .read(&link.key())?
            .ok_or_else(|| Error::msg("missing deployment"))?;
        let d = leaf(link.prefix, &data)?;
        check(d.leaf() == link.hash, "deployment data mismatch")?;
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
        let before = a.map(|l| old.read_leaf(l)).transpose()?;
        let after = b.map(|l| new.read_leaf(l)).transpose()?;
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
pub fn transition(before: &Database, after: &Database) -> Result<Vec<u8>> {
    transition_proof(&mut Tree::open(before)?, &mut Tree::open(after)?)
}

/// A loaded revision must carry the deployment directory its head signed.
/// The empty directory and a chain without commitments both omit ROOT.
pub(crate) fn check_root(db: &Database, expected: Option<Hash>) -> Result<()> {
    let tree = Tree::open(db)?;
    check(
        tree.root.map(|link| link.hash) == expected.filter(|hash| *hash != empty()),
        "deployment directory disagrees with head commitment",
    )
}

pub fn proof(db: &Database, account: AccountNumber) -> Result<Option<Proof>> {
    Tree::open(db)?.proof(account.value)
}

// RootTable primary key (ipfs,5,0,account), then the stored top folder
// (ipfs,102,digest). Read the final committed rows, never a UI event or
// a transaction's uncommitted candidate. An ordinary user file change
// that leaves the /site entry alone causes no directory write.
#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Top {
    account: AccountNumber,
    folder: Hash,
}
fn deployment(db: &Database, a: u64) -> Result<Deployment> {
    let id = AccountNumber::new(a);
    let mut d = Deployment {
        account: a,
        ..Default::default()
    };
    if let Some(row) = db.kv_get::<CodeRow, _>(DbId::Native, &psibase::code_key(id))? {
        if row.codeHash != [0; 32] {
            d.code = row.codeHash;
            d.vm = [row.vmType, row.vmVersion];
        }
    }
    if let Some(top) = db.kv_get::<Top, _>(DbId::Service, &(ipfs(), 5u16, 0u8, id))? {
        check(top.account == id, "IPFS account mismatch")?;
        let key = psio::to_key(&(ipfs(), 102u16, top.folder));
        let data = db
            .kv_get_raw(DbId::Service, &key)?
            .ok_or_else(|| Error::msg("IPFS root data missing"))?;
        let folder: files::StoredFolder =
            psio::from_pssz(&data).map_err(|_| Error::msg("invalid IPFS folder"))?;
        let name = psio::pssz::BoundedRawString(b"site".to_vec());
        if let Some(site) = folder.0.get(&name).filter(|v| v.kind == files::FOLDER) {
            let cid =
                files::Cid::from_bytes(&site.id).ok_or_else(|| Error::msg("invalid site CID"))?;
            check(!cid.is_raw(), "invalid site codec")?;
            d.site = cid.digest;
        }
    }
    Ok(d)
}

pub(crate) fn finish(db: &Database, block: u32, changes: Changes) -> Result<Option<Hash>> {
    let Some(previous) = changes.previous else {
        return Ok(None);
    };
    if changes.accounts.is_empty() {
        return Ok(Some(previous));
    }
    let start = Instant::now();
    let mut t = Tree::open(db)?;
    check(
        t.digest() == previous,
        "deployment directory disagrees with previous header",
    )?;
    let count = changes.accounts.len();
    for account in changes.accounts {
        if account != 0 {
            t.update(deployment(db, account)?)?;
        }
    }
    t.finish(previous)?;
    if std::env::var_os("PSIBASE_DEPLOYMENT_METRICS").is_some() {
        let s = &t.stats;
        eprintln!("DEPLOYMENT block={block} candidates={count} changed={} reads={} writes={} write_bytes={} added_bytes={} max_depth={} us={}",s.changed,s.reads,s.writes,s.bytes,s.added,s.max_depth,start.elapsed().as_micros());
    }
    Ok(Some(t.digest()))
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn site(account: u64) -> Deployment {
        Deployment {
            account,
            site: [1; 32],
            ..Default::default()
        }
    }
    fn clear(account: u64) -> Deployment {
        Deployment {
            account,
            ..Default::default()
        }
    }
    fn install(db: &Memory, items: impl Iterator<Item = u64>) -> Hash {
        let mut tree = Tree::open(db).unwrap();
        for a in items {
            tree.update(site(a)).unwrap()
        }
        tree.finish(empty()).unwrap();
        tree.digest()
    }

    #[test]
    fn canonical_under_permutation_and_complete_removal() {
        let ids = [u64::MAX, 1, 2, 3, 5, 7, 1 << 63, (1 << 63) + 1, 37, 38];
        let a = Memory::default();
        let b = Memory::default();
        let mut old = install(&a, ids.into_iter());
        assert_eq!(old, install(&b, ids.into_iter().rev()));
        assert_eq!(a, b);
        for (i, account) in ids.into_iter().enumerate() {
            let mut tree = Tree::open(&a).unwrap();
            let proof = tree.proof(account).unwrap().unwrap();
            assert!(proof.verify(account, &old));
            tree.update(clear(account)).unwrap();
            tree.finish(old).unwrap();
            assert!(tree.proof(account).unwrap().is_none());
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
        let mut p = tree.proof(u64::MAX).unwrap().unwrap();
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
            assert!(tree.proof(id).unwrap().unwrap().verify(id, &old));
        }
        let proof = tree.proof(a).unwrap().unwrap();
        let depth = proof.siblings.len() as u64;
        tree.update(site(a)).unwrap();
        tree.update(clear(0)).unwrap();
        tree.finish(old).unwrap();
        assert_eq!(tree.stats.writes, 0);
        let mut tree = Tree::open(&db).unwrap();
        tree.update(Deployment {
            code: [9; 32],
            ..site(a)
        })
        .unwrap();
        tree.finish(old).unwrap();
        assert_eq!(tree.stats.reads, 1 + depth);
        assert_eq!(tree.stats.writes, 2 + depth);
        assert_eq!(tree.stats.added, 0);
        let changed = tree.digest();
        assert!(!proof.verify(a, &changed));
        tree.update(clear(a)).unwrap();
        tree.finish(changed).unwrap();
        assert_eq!(tree.stats.added, -172);
        let removed = tree.digest();
        tree.update(site(a)).unwrap();
        tree.finish(removed).unwrap();
        assert_eq!(tree.stats.added, 0);
        assert_eq!(Tree::open(&db).unwrap().digest(), old);
    }

    #[test]
    fn record_only_primary_deployment_keys() {
        let a = ipfs();
        let code = psio::to_key(&psibase::code_key(a));
        let top = psio::to_key(&(ipfs(), 5u16, 0u8, a));
        let mut c = Changes::default();
        c.record(DbId::Native, &code);
        assert!(c.accounts.is_empty());
        c.previous = Some(empty());
        c.record(DbId::Service, &code);
        c.record(DbId::Native, &top);
        c.record(DbId::Service, &psio::to_key(&(ipfs(), 5u16, 1u8, a)));
        assert!(c.accounts.is_empty());
        c.record(DbId::Native, &code);
        assert_eq!(std::mem::take(&mut c.accounts), BTreeSet::from([a.value]));
        c.record(DbId::Service, &top);
        c.record(DbId::Service, &top);
        assert_eq!(c.accounts, BTreeSet::from([a.value]));
    }
    use psibase::deployments::{verify_transition, MAX_TRANSITION_BYTES};

    fn edit(db: &Memory, changes: impl IntoIterator<Item = Deployment>) -> Hash {
        let mut tree = Tree::open(db).unwrap();
        let root = tree.digest();
        for d in changes {
            tree.update(d).unwrap()
        }
        tree.finish(root).unwrap();
        tree.digest()
    }

    fn witnessed(old: &Memory, new: &Memory) -> Vec<u8> {
        transition_proof(&mut Tree::open(old).unwrap(), &mut Tree::open(new).unwrap()).unwrap()
    }

    #[test]
    fn transition_includes_all_changes_and_cannot_hide_one() {
        let old = Memory::default();
        let was = install(&old, [1, 3, 4, 8, 9, 10, 35, u64::MAX].into_iter());
        let new = old.clone();
        let moved = Deployment {
            code: [7; 32],
            vm: [1, 2],
            ..site(9)
        };
        let code_only = Deployment {
            code: [8; 32],
            ..clear(1 << 63)
        };
        let now = edit(&new, [clear(1), site(6), moved, clear(35), code_only]);
        let proof = witnessed(&old, &new);
        assert_eq!(
            verify_transition(&was, &now, &proof),
            Some(vec![
                (1, None),
                (6, Some(site(6))),
                (9, Some(moved)),
                (35, None),
                (1 << 63, Some(code_only)),
            ])
        );
        let reverse = witnessed(&new, &old);
        assert_eq!(
            verify_transition(&now, &was, &reverse),
            Some(vec![
                (1, Some(site(1))),
                (6, None),
                (9, Some(site(9))),
                (35, Some(site(35))),
                (1 << 63, None),
            ])
        );
        // Omit the server-code update but present an otherwise authentic proof.
        let partial = new.clone();
        let without_code = edit(&partial, [site(9)]);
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
        let first = install(&old, [1].into_iter());
        assert_eq!(witnessed(&old, &old), Vec::<u8>::new());
        assert_eq!(verify_transition(&first, &first, &[]), Some(Vec::new()));
        assert_eq!(
            verify_transition(&first, &empty(), &witnessed(&old, &new)),
            Some(vec![(1, None)])
        );
        assert_eq!(
            verify_transition(&empty(), &first, &witnessed(&new, &old)),
            Some(vec![(1, Some(site(1)))])
        );
        let last = install(&new, [7].into_iter());
        let mut proof = witnessed(&old, &new);
        assert_eq!(
            verify_transition(&first, &last, &proof),
            Some(vec![(1, None), (7, Some(site(7)))])
        );
        // The two revisions have no fork themselves. The union must still
        // split at bit 2 (highest differing bit), not at another differing bit.
        assert_eq!(proof[0], 2);
        proof[0] = 1;
        assert!(verify_transition(&first, &last, &proof).is_none());
        assert!(verify_transition(&first, &last, &[63; 65]).is_none());
        assert!(verify_transition(&first, &last, &vec![0; MAX_TRANSITION_BYTES + 1]).is_none());

        let old = Memory::default();
        let a = install(&old, [1, 3].into_iter());
        let new = old.clone();
        let b = edit(&new, [site(2)]);
        // Both children cannot be opaque if the root changed.
        let mut forged = TransitionWriter::default();
        forged.fork(1).unwrap();
        forged.shared(&site(1).leaf()).unwrap();
        forged.shared(&site(3).leaf()).unwrap();
        assert!(verify_transition(&a, &b, &forged.into_bytes()).is_none());
        let mut duplicate = TransitionWriter::default();
        duplicate.fork(1).unwrap();
        duplicate.change(None, Some(site(2))).unwrap();
        duplicate.change(None, Some(site(2))).unwrap();
        assert!(verify_transition(&a, &b, &duplicate.into_bytes()).is_none());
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
        install(&huge, 1..=13_000);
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
        let ids = [1, 2, 3, 21, 1 << 63, u64::MAX];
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
        let depth = Tree::open(&old)
            .unwrap()
            .proof(key)
            .unwrap()
            .unwrap()
            .siblings
            .len();
        let new = old.clone();
        let d = Deployment {
            site: [11; 32],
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
            assert_eq!(tree.stats.reads, depth as u64 + 2);
            assert_eq!(tree.stats.writes, 0);
        }
        eprintln!("sitesaaa replacement / 10000 accounts: {depth} forks, {} transition bytes, {} total tree reads",proof.len(),t0.stats.reads+t1.stats.reads);
        let same = transition_proof(&mut t0, &mut Tree::open(&old).unwrap()).unwrap();
        assert!(same.is_empty());
        assert_eq!(t0.stats.reads, depth as u64 + 2);
    }
}
