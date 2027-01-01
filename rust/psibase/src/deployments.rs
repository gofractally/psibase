//! A compressed binary radix tree over the raw account number. The proof
//! sends only the siblings of actual forks, bottom first. Bit 0 of the
//! mask denotes a split on the least significant bit of the account.
use crate::{sha256, AccountNumber, Checksum256 as Hash, CodeEntriesRow, CodeRow, SITE_KIND};
use serde::{Deserialize, Serialize};

pub use crate::DEPLOYMENT_TABLE as TABLE;

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deployment {
    pub account: u64,
    pub site: Hash,
    pub code: Hash,
    pub vm: [u8; 2],
}
impl Deployment {
    pub fn leaf(&self) -> Hash {
        let mut data = [0u8; 75];
        data[0] = 0x40;
        data[1..9].copy_from_slice(&self.account.to_le_bytes());
        data[9..41].copy_from_slice(&self.site[..]);
        data[41..73].copy_from_slice(&self.code[..]);
        data[73..].copy_from_slice(&self.vm);
        sha256(&data)
    }
    pub fn removed(&self) -> bool {
        self.site == [0; 32] && self.code == [0; 32]
    }
}

/// One account's leaf of the tree, as the node holds it and as the root in
/// a block header is made of it (gofractally/psibase#3374): what
/// [`Deployment`] carries and, beside it, the account's code entries of
/// the kinds above [`SITE_KIND`], which `Deployment`, [`Proof`] and the
/// transition format do not carry.
///
/// It is made of two rows of the `native` database and nothing else: the
/// account's code row and its row of code entries (table 34). An account
/// with no code hash and no row of code entries has no leaf.
///
/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, and has no leaf: the
/// numbers 0 to 255 ([`AccountNumber::base`] is the primary: the number
/// with its lowest 8 bits made zero). No name's spelling is one of them;
/// 1 to 255 have a text all the same, the sub-numbers of the null primary
/// (`#aaaaaaaaaaaaa+1` to `#aaaaaaaaaaaaa+255`). A node refuses a code row
/// and a row of code entries of such a number where a block or a state
/// delta writes either, so neither leaves one; a snapshot's rows are held
/// only by the signed hash of the whole state. [`Leaf::of_rows`] gives
/// such a number no leaf whatever rows it is handed, and bytes under the
/// leaf's key of one are no leaf's row ([`Leaf::of_row`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    pub account: u64,
    /// The hash of the entry of kind [`SITE_KIND`]; zero where the account
    /// has none.
    pub site: Hash,
    /// The code row's hash; zero where the account has no code row, or one
    /// with no hash.
    pub code: Hash,
    /// The code row's vm type and vm version; zero where `code` is.
    pub vm: [u8; 2],
    /// The entries of the other kinds (2 to 255), in rising order of kind.
    pub further: Vec<(u8, Hash)>,
}

impl Leaf {
    /// The leaf of the account with this code row and this row of code
    /// entries (each `None` where the account has none), or `None` where
    /// the account has no leaf: it has no code hash and no entry, or its
    /// primary is 0 and it is no account. The row of code entries is one
    /// the check of its form admits ([`CodeEntriesRow::canonical`]).
    pub fn of_rows(
        account: AccountNumber,
        code: Option<&CodeRow>,
        entries: Option<&CodeEntriesRow>,
    ) -> Option<Leaf> {
        if account.base().value == 0 {
            return None;
        }
        let mut leaf = Leaf {
            account: account.value,
            site: [0; 32].into(),
            code: [0; 32].into(),
            vm: [0; 2],
            further: Vec::new(),
        };
        if let Some(row) = code.filter(|row| row.codeHash != [0; 32]) {
            leaf.code = row.codeHash;
            leaf.vm = [row.vmType, row.vmVersion];
        }
        for entry in entries.iter().flat_map(|row| &row.entries) {
            if entry.kind == SITE_KIND {
                leaf.site = entry.hash;
            } else {
                leaf.further.push((entry.kind, entry.hash));
            }
        }
        (!leaf.absent()).then_some(leaf)
    }

    /// Nothing is in it: such an account has no leaf.
    fn absent(&self) -> bool {
        self.site == [0; 32] && self.code == [0; 32] && self.further.is_empty()
    }

    /// The leaf's row of table 33: the site hash, the code hash, the vm
    /// type and version (66 bytes: what the row is while the account has
    /// no entry of a further kind), then each further entry as its kind
    /// and its hash (33 bytes each).
    pub fn row(&self) -> Vec<u8> {
        let mut row = Vec::with_capacity(66 + 33 * self.further.len());
        row.extend_from_slice(&self.site[..]);
        row.extend_from_slice(&self.code[..]);
        row.extend_from_slice(&self.vm);
        for (kind, hash) in &self.further {
            row.push(*kind);
            row.extend_from_slice(&hash[..]);
        }
        row
    }

    /// The leaf's hash: of `40`, the account number least significant
    /// byte first, and the row. With no further entry that is
    /// [`Deployment::leaf`], byte for byte.
    pub fn hash(&self) -> Hash {
        let mut data = Vec::with_capacity(75 + 33 * self.further.len());
        data.push(0x40);
        data.extend_from_slice(&self.account.to_le_bytes());
        data.extend_from_slice(&self.row());
        sha256(&data)
    }

    /// The leaf that `row` is under the key of `account`, or why the bytes
    /// are not the row of a leaf: the one form [`Leaf::row`] writes, under
    /// the key of a number that is an account.
    pub fn of_row(account: u64, row: &[u8]) -> Result<Leaf, &'static str> {
        if row.len() < 66 || (row.len() - 66) % 33 != 0 {
            return Err("invalid deployment leaf length");
        }
        if AccountNumber::new(account).base().value == 0 {
            return Err("deployment leaf of no account");
        }
        let leaf = Leaf {
            account,
            site: row[..32].try_into().unwrap(),
            code: row[32..64].try_into().unwrap(),
            vm: row[64..66].try_into().unwrap(),
            further: row[66..]
                .chunks_exact(33)
                .map(|entry| (entry[0], entry[1..].try_into().unwrap()))
                .collect(),
        };
        if leaf.absent() {
            return Err("empty deployment leaf");
        }
        if leaf.code == [0; 32] && leaf.vm != [0; 2] {
            return Err("deployment leaf has a vm and no code");
        }
        let mut before = SITE_KIND;
        for (kind, hash) in &leaf.further {
            if *kind <= before {
                return Err("deployment leaf's further kinds do not rise from 2");
            }
            if *hash == [0; 32] {
                return Err("deployment leaf has a further entry with no hash");
            }
            before = *kind;
        }
        Ok(leaf)
    }

    /// What [`Deployment`] carries of the leaf, or `None` where the leaf
    /// has an entry of a further kind: a proof or a transition made of a
    /// `Deployment` would not hash to such a leaf.
    pub fn deployment(&self) -> Option<Deployment> {
        self.further.is_empty().then_some(Deployment {
            account: self.account,
            site: self.site,
            code: self.code,
            vm: self.vm,
        })
    }
}

impl From<Deployment> for Leaf {
    fn from(d: Deployment) -> Leaf {
        Leaf {
            account: d.account,
            site: d.site,
            code: d.code,
            vm: d.vm,
            further: Vec::new(),
        }
    }
}

pub fn branch(bit: u8, left: &Hash, right: &Hash) -> Hash {
    let mut bytes = [0; 66];
    bytes[0] = 0x41;
    bytes[1] = bit;
    bytes[2..34].copy_from_slice(&left[..]);
    bytes[34..].copy_from_slice(&right[..]);
    sha256(&bytes)
}
pub fn empty() -> Hash {
    sha256(&[0x42])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub deployment: Deployment,
    pub mask: u64,
    pub siblings: Vec<Hash>,
}
impl Proof {
    /// Whether this is the proof of `account`'s leaf under `root`.
    ///
    /// The number 0 is refused: it is the floor of this form and of the
    /// transition's, in which accounts rise strictly from it. The form
    /// has a place for every other number, the numbers 1 to 255 among
    /// them, which are no account. What keeps those out is the tree: no
    /// tree a node makes has a leaf for one ([`Leaf::of_rows`]), so no
    /// proof of one checks against the root of a block header.
    pub fn verify(&self, account: u64, root: &Hash) -> bool {
        if account == 0
            || account != self.deployment.account
            || self.deployment.removed()
            || self.siblings.len() != self.mask.count_ones() as usize
        {
            return false;
        }
        let mut h = self.deployment.leaf();
        let mut mask = self.mask;
        for other in &self.siblings {
            let bit = mask.trailing_zeros() as u8;
            mask &= mask - 1;
            h = if account & (1 << bit) == 0 {
                branch(bit, &h, other)
            } else {
                branch(bit, other, &h)
            };
        }
        &h == root
    }
}

/// The wire limit bounds both parsing work and generation work. An oversized
/// change requires a new signed snapshot instead of a partial notification.
pub const MAX_TRANSITION_BYTES: usize = 512 * 1024;

// Preorder of the compressed radix tree of the union of the two key sets.
//   00..3f   fork on this bit, left and right subtrees follow
//   40       the same nonempty subtree in both revisions, then its hash
//   41..4f   account (LE64), then the fields named by the low four bits:
//            old site, old code + VM, new site, new code + VM.
// Missing fields are zero. No fields on one side means absence on that side.
// An unchanged root always has a zero-byte proof.
const SHARED: u8 = 0x40;

/// Encoder for the node's two-revision traversal. Every method fails on
/// overflow, in which case the caller must discard the whole proof.
#[derive(Default)]
pub struct TransitionWriter(Vec<u8>);

impl TransitionWriter {
    pub fn fork(&mut self, bit: u8) -> Option<()> {
        if bit >= 64 || self.0.len() >= MAX_TRANSITION_BYTES {
            return None;
        }
        self.0.push(bit);
        Some(())
    }

    pub fn shared(&mut self, hash: &Hash) -> Option<()> {
        if self.0.len() + 33 > MAX_TRANSITION_BYTES {
            return None;
        }
        self.0.push(SHARED);
        self.0.extend_from_slice(&hash[..]);
        Some(())
    }

    pub fn change(&mut self, old: Option<Deployment>, new: Option<Deployment>) -> Option<()> {
        let account = old.or(new)?.account;
        if account == 0 || old == new {
            return None;
        }
        let tag = self.0.len();
        self.0.push(SHARED);
        self.0.extend_from_slice(&account.to_le_bytes());
        for (d, bit) in [(old, 1), (new, 4)] {
            let Some(d) = d else { continue };
            if d.account != account || d.removed() {
                return None;
            }
            if d.site != [0; 32] {
                self.0[tag] |= bit;
                self.0.extend_from_slice(&d.site[..]);
            }
            if d.code != [0; 32] {
                self.0[tag] |= bit << 1;
                self.0.extend_from_slice(&d.code[..]);
                self.0.extend_from_slice(&d.vm);
            } else if d.vm != [0; 2] {
                return None;
            }
        }
        (self.0.len() <= MAX_TRANSITION_BYTES).then_some(())
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

// In either revision a fork with just one child disappears. A vacant side
// is distinct from the hash of the empty directory until the root is folded.
fn combine(bit: u8, left: Option<Hash>, right: Option<Hash>) -> Option<Hash> {
    match (left, right) {
        (Some(l), Some(r)) => Some(branch(bit, &l, &r)),
        _ => left.or(right),
    }
}

struct TransitionReader<'a> {
    input: &'a [u8],
    changed: Vec<(u64, Option<Deployment>)>,
}

impl TransitionReader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, rest) = self.input.split_at_checked(N)?;
        self.input = rest;
        bytes.try_into().ok()
    }
    fn deployment(&mut self, account: u64, flags: u8) -> Option<Option<Deployment>> {
        if flags == 0 {
            return Some(None);
        }
        let mut d = Deployment {
            account,
            ..Default::default()
        };
        if flags & 1 != 0 {
            d.site = Hash(self.take()?);
            if d.site == [0; 32] {
                return None;
            }
        }
        if flags & 2 != 0 {
            d.code = Hash(self.take()?);
            if d.code == [0; 32] {
                return None;
            }
            d.vm = self.take()?;
        }
        Some(Some(d))
    }

    fn visit(&mut self, limit: u8, mask: u64, path: u64) -> Option<(Option<Hash>, Option<Hash>)> {
        let [tag] = self.take()?;
        if tag == SHARED {
            let hash = Some(Hash(self.take()?));
            return Some((hash, hash));
        }
        let (old, new) = if tag < limit {
            // Strictly decreasing fork bits bound recursion to 64 levels.
            let bit = 1u64 << tag;
            let first = self.changed.len();
            let (l0, l1) = self.visit(tag, mask | bit, path)?;
            let (r0, r1) = self.visit(tag, mask | bit, path | bit)?;
            // All exposed keys under a fork share the prefix above its bit,
            // even when a fork is absent from both individual trees.
            if (self.changed.get(first)?.0 ^ self.changed.last()?.0) >> tag > 1 {
                return None;
            }
            (combine(tag, l0, r0), combine(tag, l1, r1))
        } else if (0x41..=0x4f).contains(&tag) {
            let a = u64::from_le_bytes(self.take()?);
            if a & mask != path || a <= self.changed.last().map_or(0, |entry| entry.0) {
                return None;
            }
            let old = self.deployment(a, tag & 3)?;
            let new = self.deployment(a, (tag >> 2) & 3)?;
            self.changed.push((a, new));
            (old.map(|d| d.leaf()), new.map(|d| d.leaf()))
        } else {
            return None;
        };
        // No alternate encoding by expanding any unchanged subtree.
        (old != new).then_some((old, new))
    }
}

/// Check an exhaustive deployment change against two authenticated roots.
/// An opaque subtree contributes the *same digest* to both roots. Every
/// other leaf must expose its account and both values to reproduce the two
/// commitments. Results are sorted by account and contain its new value
/// (None on removal). None for the whole result means the proof is invalid.
pub fn verify_transition(
    before: &Hash,
    after: &Hash,
    proof: &[u8],
) -> Option<Vec<(u64, Option<Deployment>)>> {
    if before == after {
        return proof.is_empty().then(Vec::new);
    }
    if proof.len() > MAX_TRANSITION_BYTES {
        return None;
    }
    let mut reader = TransitionReader {
        input: proof,
        changed: Vec::new(),
    };
    let (old, new) = reader.visit(64, 0, 0)?;
    (reader.input.is_empty()
        && old.unwrap_or_else(empty) == *before
        && new.unwrap_or_else(empty) == *after)
        .then_some(reader.changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_branch_position_and_vm_are_bound() {
        let d = Deployment {
            account: 7,
            site: [3; 32].into(),
            ..Default::default()
        };
        let e = Deployment { account: 11, ..d };
        let root = branch(3, &d.leaf(), &e.leaf());
        let p = Proof {
            deployment: e,
            mask: 8,
            siblings: vec![d.leaf()],
        };
        assert!(p.verify(11, &root));
        assert!(!p.verify(7, &root));
        for mask in [0, 1, 3, u64::MAX] {
            assert!(!Proof { mask, ..p.clone() }.verify(11, &root))
        }
        assert!(!Proof {
            deployment: Deployment { vm: [0, 1], ..e },
            ..p
        }
        .verify(11, &root));
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The leaves of doc/consensus/vectors/deployment-tree.json: the leaf
    /// made of each case's rows has the file's row and the file's hash,
    /// reads back from its row, and an account the file gives no leaf has
    /// none: one without a code hash and without entries, and a number
    /// whose primary is 0 whatever its rows. While a leaf has no entry of
    /// a further kind it is the `Deployment`'s, byte for byte, and its row
    /// is 66 bytes.
    #[test]
    fn a_leaf_is_as_the_vectors_say() {
        let file: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/deployment-tree.json"
        )))
        .unwrap();
        let cases = file["leaves"].as_array().unwrap();
        let (mut plain, mut extended, mut none) = (0, 0, 0);
        let mut no_account = Vec::new();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let account =
                AccountNumber::new(case["account"].as_str().unwrap().parse::<u64>().unwrap());
            let code = case["codeRow"].as_object().map(|row| CodeRow {
                codeNum: account,
                flags: 0,
                codeHash: unhex(row["codeHash"].as_str().unwrap()).try_into().unwrap(),
                vmType: row["vmType"].as_u64().unwrap() as u8,
                vmVersion: row["vmVersion"].as_u64().unwrap() as u8,
            });
            let entries: Vec<crate::CodeEntry> = case["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| crate::CodeEntry {
                    kind: entry["kind"].as_u64().unwrap() as u8,
                    hash: unhex(entry["hash"].as_str().unwrap()).try_into().unwrap(),
                })
                .collect();
            let entries = (!entries.is_empty()).then(|| CodeEntriesRow { account, entries });
            // (a row of entries the vectors give is one the check admits)
            if let Some(row) = &entries {
                let key = psio::to_key(&crate::code_entries_key(account));
                assert_eq!(
                    CodeEntriesRow::canonical(&key, &psio::to_pssz(row)).as_ref(),
                    Ok(row),
                    "{name}"
                );
            }
            let leaf = Leaf::of_rows(account, code.as_ref(), entries.as_ref());
            assert_eq!(leaf.is_some(), case["hasLeaf"].as_bool().unwrap(), "{name}");
            let Some(leaf) = leaf else {
                none += 1;
                if account.base().value == 0 {
                    // (it has a code row with a hash: it is the number
                    // that leaves it no leaf)
                    assert!(code.is_some_and(|row| row.codeHash != [0; 32]), "{name}");
                    no_account.push(account.value);
                }
                continue;
            };
            let row = unhex(case["row"].as_str().unwrap());
            assert_eq!(leaf.row(), row, "{name}");
            assert_eq!(
                leaf.hash().to_vec(),
                unhex(case["hash"].as_str().unwrap()),
                "{name}"
            );
            assert_eq!(
                Leaf::of_row(account.value, &row).as_ref(),
                Ok(&leaf),
                "{name}"
            );
            match leaf.deployment() {
                Some(deployment) => {
                    plain += 1;
                    assert_eq!(row.len(), 66, "{name}");
                    assert_eq!(deployment.leaf(), leaf.hash(), "{name}");
                    assert_eq!(Leaf::from(deployment), leaf, "{name}");
                    assert!(!deployment.removed(), "{name}");
                }
                None => {
                    extended += 1;
                    assert_eq!(row.len(), 66 + 33 * leaf.further.len(), "{name}");
                }
            }
        }
        assert_eq!((plain, extended, none), (9, 4, 5));
        assert_eq!(no_account, [0, 1, 255]);
    }

    /// The bytes that are not the row of a leaf: each one rule away from a
    /// row that is.
    #[test]
    fn a_row_of_another_form_is_not_a_leaf() {
        const ALICE: u64 = 0x700;
        let leaf = Leaf {
            account: ALICE,
            site: [1; 32].into(),
            code: [2; 32].into(),
            vm: [0, 1],
            further: vec![(2, [3; 32].into()), (7, [4; 32].into())],
        };
        let row = leaf.row();
        assert_eq!(row.len(), 132);
        assert_eq!(Leaf::of_row(ALICE, &row), Ok(leaf.clone()));
        let refused = |account: u64, row: &[u8], why: &str| {
            assert_eq!(Leaf::of_row(account, row), Err(why), "{row:02x?}");
        };
        // A number whose primary is 0 is no account: under its key there
        // is no leaf's row. 256 is the first number that is one.
        for number in [0, 1, 255] {
            refused(number, &row, "deployment leaf of no account");
        }
        assert_eq!(
            Leaf::of_row(256, &row),
            Ok(Leaf {
                account: 256,
                ..leaf.clone()
            })
        );
        for len in [0, 65, 67, 98, 131, 133] {
            let mut other = row.clone();
            other.resize(len, 9);
            refused(ALICE, &other, "invalid deployment leaf length");
        }
        refused(ALICE, &[0; 66], "empty deployment leaf");
        // a vm with no code
        let mut other = row.clone();
        other[32..64].fill(0);
        refused(ALICE, &other, "deployment leaf has a vm and no code");
        // kinds 0 and 1 are not further kinds; kinds rise strictly
        let rising = "deployment leaf's further kinds do not rise from 2";
        for (at, kind) in [(66, 0), (66, 1), (99, 2), (99, 1)] {
            let mut other = row.clone();
            other[at] = kind;
            refused(ALICE, &other, rising);
        }
        let mut other = row.clone();
        other[100..132].fill(0);
        refused(
            ALICE,
            &other,
            "deployment leaf has a further entry with no hash",
        );
        // a further entry alone is a leaf
        let alone = Leaf {
            site: [0; 32].into(),
            code: [0; 32].into(),
            vm: [0; 2],
            further: vec![(255, [5; 32].into())],
            ..leaf
        };
        assert_eq!(Leaf::of_row(ALICE, &alone.row()), Ok(alone.clone()));
        assert_eq!(alone.deployment(), None);
    }

    #[test]
    fn a_proof_in_json_has_its_hashes_as_64_hex_digits() {
        let proof = Proof {
            deployment: Deployment {
                account: 7,
                site: std::array::from_fn(|i| 0xf0u8.wrapping_add(7 * i as u8)).into(),
                code: [0xab; 32].into(),
                vm: [1, 2],
            },
            mask: 5,
            siblings: vec![[0x01; 32].into(), [0xfe; 32].into()],
        };
        let json = format!(
            r#"{{"deployment":{{"account":7,"site":"F0F7FE050C131A21282F363D444B525960676E757C838A91989FA6ADB4BBC2C9","code":"{}","vm":[1,2]}},"mask":5,"siblings":["{}","{}"]}}"#,
            "AB".repeat(32),
            "01".repeat(32),
            "FE".repeat(32)
        );
        assert_eq!(serde_json::to_string(&proof).unwrap(), json);
        assert_eq!(serde_json::from_str::<Proof>(&json).unwrap(), proof);
        assert_eq!(
            serde_json::from_str::<Proof>(&json.to_lowercase()).unwrap(),
            proof
        );
    }
}
