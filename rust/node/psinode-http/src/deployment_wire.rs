//! Shared PSSZ representation of a single deployment receipt.
//!
//! Decode with `psibase::exact_pssz::<Envelope>`. The envelope is transport
//! only. Verify the canonical signed header against the enrolled producer
//! before checking the account and branch against its deployment root.

use psibase::deployments::{Deployment, Proof};
use psibase::psio;

pub const MIME: &str = "application/pssz";

/// No producer data is learned from an untrusted receipt. The summary route
/// omits the proof. Account-specific requests must return one.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(crate = "psibase::psio")]
pub struct Envelope {
    pub chain: [u8; 32],
    pub header: Vec<u8>,
    pub signature: Vec<u8>,
    pub proof: Option<WireProof>,
}

/// One binary message of the deployment stream. The head is a signed summary
/// (no account proof). A missing `before` resets the stream: re-establish
/// membership under the new root if it differs. Otherwise require the last
/// trusted root and verify the complete transition, including an empty one.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(crate = "psibase::psio")]
pub struct Update {
    pub head: Envelope,
    pub before: Option<[u8; 32]>,
    pub transition: Vec<u8>,
}

/// Fixed-width leaf and fork mask followed by only the siblings needed for
/// the requested path. Bit positions are recovered from the mask, bottom up.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(crate = "psibase::psio", definition_will_not_change)]
pub struct WireProof {
    pub account: u64,
    pub site: [u8; 32],
    pub code: [u8; 32],
    pub vm: [u8; 2],
    pub mask: u64,
    pub siblings: Vec<[u8; 32]>,
}

impl From<Proof> for WireProof {
    fn from(proof: Proof) -> Self {
        let Deployment {
            account,
            site,
            code,
            vm,
        } = proof.deployment;
        Self {
            account,
            site: site.into(),
            code: code.into(),
            vm,
            mask: proof.mask,
            siblings: proof.siblings.into_iter().map(Into::into).collect(),
        }
    }
}

impl WireProof {
    pub fn into_proof(self) -> Proof {
        Proof {
            deployment: Deployment {
                account: self.account,
                site: self.site.into(),
                code: self.code.into(),
                vm: self.vm,
            },
            mask: self.mask,
            siblings: self.siblings.into_iter().map(Into::into).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{deployments::branch, exact_pssz};
    use psio::to_pssz;

    #[test]
    fn exact_summary_and_account_receipt() {
        let mut receipt = Envelope {
            chain: [7; 32],
            header: vec![1; 250],
            signature: vec![2; 64],
            proof: None,
        };
        let summary = to_pssz(&receipt);
        assert_eq!(exact_pssz::<Envelope>(&summary).unwrap(), receipt);
        let leaf = Deployment {
            account: 9,
            site: [3; 32].into(),
            code: [4; 32].into(),
            vm: [1, 2],
        };
        let sibling = [5; 32];
        let root = branch(3, &sibling.into(), &leaf.leaf());
        let proof = Proof {
            deployment: leaf,
            mask: 8,
            siblings: vec![sibling.into()],
        };
        receipt.proof = Some(proof.clone().into());
        let bytes = to_pssz(&receipt);
        let decoded = exact_pssz::<Envelope>(&bytes).unwrap();
        assert_eq!(decoded, receipt);
        let received = decoded.proof.unwrap().into_proof();
        assert_eq!(received, proof);
        assert!(received.verify(9, &root));
        assert!(!received.verify(8, &root));
        // One sibling and the fixed fields, with at most 12 bytes of framing.
        assert!(bytes.len() <= summary.len() + 82 + 32 + 12);
        assert!(exact_pssz::<Envelope>(&bytes[..bytes.len() - 1]).is_err());
        let mut extra = bytes;
        extra.push(0);
        assert!(exact_pssz::<Envelope>(&extra).is_err());
    }

    #[test]
    fn sibling_cost_is_one_hash_per_fork() {
        let mut p = WireProof {
            account: u64::MAX,
            site: [1; 32],
            code: [2; 32],
            vm: [3, 4],
            mask: 0,
            siblings: vec![],
        };
        let first = to_pssz(&p);
        p.mask = u64::MAX;
        p.siblings = vec![[6; 32]; 64];
        let bytes = to_pssz(&p);
        assert_eq!(bytes.len(), first.len() + 64 * 32);
        assert_eq!(exact_pssz::<WireProof>(&bytes).unwrap(), p);
    }
}
