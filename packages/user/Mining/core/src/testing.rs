//! Proofs made for tests: a header mined at an easy target, a coinbase
//! with the mark, a pool's proof. For this crate's tests, the service's
//! and the pool program's.

use super::*;

/// A header with this root that meets the target.
pub fn mine(root: &Hash, target: &Target) -> Vec<u8> {
    mine_salted(root, target, 0)
}

/// The same, with the header's time field set: another header for the
/// same root.
pub fn mine_salted(root: &Hash, target: &Target, time: u32) -> Vec<u8> {
    let mut header = vec![0u8; 80];
    header[0] = 1;
    header[68..72].copy_from_slice(&time.to_le_bytes());
    header[ROOT_AT..ROOT_AT + 32].copy_from_slice(root);
    for nonce in 0u32.. {
        header[76..].copy_from_slice(&nonce.to_le_bytes());
        if meets(&sha256d(&header), target) {
            return header;
        }
    }
    unreachable!()
}

/// A coinbase with this script.
pub fn coinbase(script: &[u8]) -> Vec<u8> {
    let mut tx = vec![1, 0, 0, 0, 1];
    tx.extend_from_slice(&[0; 32]);
    tx.extend_from_slice(&[0xff; 4]);
    tx.push(script.len() as u8);
    tx.extend_from_slice(script);
    tx.extend_from_slice(&[0xff; 4]);
    tx.extend_from_slice(&[0, 0, 0, 0, 0]);
    tx
}

pub fn tag(root: &Hash, size: u32, nonce: u32) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend(root.iter().rev());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&nonce.to_le_bytes());
    out
}

/// A pool's proof of `commitment` for a chain's number, in a tree of 4
/// auxiliary chains, with a path of two above the coinbase.
pub fn pool_proof(commitment: &Hash, chain: u32, target: &Target) -> PoolProof {
    let (height, nonce) = (2u32, 5u32);
    let place = slot(nonce, chain, height);
    let mut leaves = [[1u8; 32], [2u8; 32], [3u8; 32], [4u8; 32]];
    leaves[place as usize] = *commitment;
    let (l, r) = (node(&leaves[0], &leaves[1]), node(&leaves[2], &leaves[3]));
    let aux_path = vec![leaves[(place ^ 1) as usize], if place < 2 { r } else { l }];
    let mut script = vec![3, 1, 2, 3];
    script.extend(tag(&node(&l, &r), 4, nonce));
    let coinbase = coinbase(&script);
    let tx_path = vec![[9u8; 32], [8u8; 32]];
    let root = climb(&sha256d(&coinbase), &tx_path, 0);
    PoolProof {
        header: mine(&root, target),
        coinbase,
        txPath: tx_path,
        auxPath: aux_path,
    }
}

/// A direct proof of `commitment`.
pub fn direct_proof(commitment: &Hash, target: &Target) -> DirectProof {
    DirectProof {
        header: mine(commitment, target),
    }
}

/// What `submitauxblock` is given for a pool's proof (the serialized
/// auxiliary proof of work), as hex.
pub fn auxpow_hex(proof: &PoolProof, chain_index: u32) -> String {
    let mut out = proof.coinbase.clone();
    out.extend_from_slice(&[0; 32]);
    out.push(proof.txPath.len() as u8);
    proof.txPath.iter().for_each(|h| out.extend_from_slice(h));
    out.extend_from_slice(&[0; 4]);
    out.push(proof.auxPath.len() as u8);
    proof.auxPath.iter().for_each(|h| out.extend_from_slice(h));
    out.extend_from_slice(&chain_index.to_le_bytes());
    out.extend_from_slice(&proof.header);
    hex(&out)
}
