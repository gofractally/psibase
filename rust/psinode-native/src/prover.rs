//! `Prover.hpp`: what makes the proof of a claim over some data. A block
//! producer signs with one (plan T21); a node that applies a received block
//! uses [`FixedProver`], which hands back the signature the block came with.

use crate::error::Result;
use psibase::Claim;

pub trait Prover {
    /// The proof of `claim` over `data`.
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>>;
}

/// C++ `FixedProver`: the proof is already known.
pub struct FixedProver {
    pub proof: Vec<u8>,
}

impl FixedProver {
    pub fn new(proof: Vec<u8>) -> FixedProver {
        FixedProver { proof }
    }
}

impl Prover for FixedProver {
    fn prove(&self, _data: &[u8], _claim: &Claim) -> Result<Vec<u8>> {
        Ok(self.proof.clone())
    }
}
