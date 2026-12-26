//! A compressed binary radix tree over the raw account number. The proof
//! sends only the siblings of actual forks, bottom first. Bit 0 of the
//! mask denotes a split on the least significant bit of the account.
use crate::{sha256, Checksum256 as Hash};
use serde::{Deserialize, Serialize};

pub const TABLE: u16 = 30;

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
