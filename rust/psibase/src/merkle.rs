//! The incremental Merkle tree of `psibase/crypto.hpp`.
//!
//! An empty tree is the zero hash. A leaf is `sha256(00 || pssz(value))`.
//! An inner node is `sha256(01 || lhs || rhs)`. The tree has the minimum
//! depth for its number of leaves, and left subtrees are filled first.

use crate::{sha256, Checksum256};

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Merkle {
    /// The number of leaves pushed.
    pub i: u64,
    pub stack: Vec<Checksum256>,
}

impl Merkle {
    /// The root of all the leaves pushed so far.
    pub fn root(&self) -> Checksum256 {
        let mut iter = self.stack.iter().rev();
        let Some(last) = iter.next() else {
            return [0u8; 32].into();
        };
        let mut result = *last;
        for node in iter {
            result = Self::combine(node, &result);
        }
        result
    }

    /// Appends a leaf at the right edge of the tree.
    pub fn push<T: psio::pssz::PsszPack<psio::pssz::Pssz> + ?Sized>(&mut self, value: &T) {
        self.push_impl(Self::hash_leaf(value));
    }

    pub fn hash_leaf<T: psio::pssz::PsszPack<psio::pssz::Pssz> + ?Sized>(value: &T) -> Checksum256 {
        let mut data = vec![0u8];
        data.extend_from_slice(&psio::to_pssz(value));
        sha256(&data)
    }

    pub fn combine(lhs: &Checksum256, rhs: &Checksum256) -> Checksum256 {
        let mut buf = [0u8; 65];
        buf[0] = 1;
        buf[1..33].copy_from_slice(&lhs[..]);
        buf[33..].copy_from_slice(&rhs[..]);
        sha256(&buf)
    }

    pub fn push_impl(&mut self, hash: Checksum256) {
        self.stack.push(hash);
        let mut x = self.i;
        while x & 1 != 0 {
            let rhs = self.stack.pop().unwrap();
            let lhs = self.stack.last_mut().unwrap();
            *lhs = Self::combine(lhs, &rhs);
            x >>= 1;
        }
        self.i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree written directly from the comment in `crypto.hpp`: the left
    /// subtree is the largest power of two that leaves a non-empty right.
    fn naive(leaves: &[Checksum256]) -> Checksum256 {
        match leaves.len() {
            0 => [0u8; 32].into(),
            1 => leaves[0],
            n => {
                let mut left = 1;
                while left * 2 < n {
                    left *= 2;
                }
                Merkle::combine(&naive(&leaves[..left]), &naive(&leaves[left..]))
            }
        }
    }

    #[test]
    fn matches_the_definition() {
        let leaves: Vec<Checksum256> = (0u32..70).map(|i| Merkle::hash_leaf(&i)).collect();
        let mut merkle = Merkle::default();
        assert_eq!(merkle.root(), [0u8; 32]);
        for n in 0..leaves.len() {
            merkle.push(&(n as u32));
            assert_eq!(merkle.root(), naive(&leaves[..=n]), "{} leaves", n + 1);
            assert_eq!(merkle.i, n as u64 + 1);
            assert_eq!(merkle.stack.len(), (n as u64 + 1).count_ones() as usize);
        }
    }

    #[test]
    fn leaf_and_node_are_domain_separated() {
        let leaf = Merkle::hash_leaf(&7u32);
        assert_eq!(leaf, sha256(&[0, 7, 0, 0, 0]));
        let node = Merkle::combine(&[1; 32].into(), &[2; 32].into());
        let mut preimage = vec![1u8];
        preimage.extend_from_slice(&[1; 32]);
        preimage.extend_from_slice(&[2; 32]);
        assert_eq!(node, sha256(&preimage));
    }
}
