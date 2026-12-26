//! A compressed binary radix tree over the raw account number. The proof
//! sends only the siblings of actual forks, bottom first. Bit 0 of the
//! mask denotes a split on the least significant bit of the account.
use crate::{sha256, Checksum256 as Hash};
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
        data[9..41].copy_from_slice(&self.site);
        data[41..73].copy_from_slice(&self.code);
        data[73..].copy_from_slice(&self.vm);
        sha256(&data)
    }
    pub fn removed(&self) -> bool {
        self.site == [0; 32] && self.code == [0; 32]
    }
}
pub fn branch(bit: u8, left: &Hash, right: &Hash) -> Hash {
    let mut bytes = [0; 66];
    bytes[0] = 0x41;
    bytes[1] = bit;
    bytes[2..34].copy_from_slice(left);
    bytes[34..].copy_from_slice(right);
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
        self.0.extend_from_slice(hash);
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
                self.0.extend_from_slice(&d.site);
            }
            if d.code != [0; 32] {
                self.0[tag] |= bit << 1;
                self.0.extend_from_slice(&d.code);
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
            d.site = self.take()?;
            if d.site == [0; 32] {
                return None;
            }
        }
        if flags & 2 != 0 {
            d.code = self.take()?;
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
            let hash = Some(self.take()?);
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
            site: [3; 32],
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
}
