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

/// C++ `CheckedProver`: fails if it cannot produce a proof, unless the claim
/// names no service (a chain whose producers have no key). `next` is the
/// node's prover (`psinode-prover`'s `CompoundProver`, through the node);
/// `None` is a node without keys.
pub struct CheckedProver {
    pub next: Option<std::rc::Rc<dyn Prover>>,
}

impl Prover for CheckedProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>> {
        let result = match &self.next {
            Some(next) => next.prove(data, claim)?,
            None => Vec::new(),
        };
        if result.is_empty() && claim.service != psibase::AccountNumber::default() {
            return Err(crate::error::Error::msg(format!(
                "No key found for {}",
                psio::to_ijson(claim)
            )));
        }
        Ok(result)
    }
}
