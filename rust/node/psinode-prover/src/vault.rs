//! The prover of a key in the node's vault (`psinode/VAULT.md`): the
//! node's block-signing key, `node.block-signing`.
//!
//! While the vault is locked (or the node has none) it lists no key and
//! proves nothing: the node syncs and validates and does not produce.
//! Nothing of it is in the config file.

use crate::prover::{answers_for, HeldKey, Prover};
use crate::Error;
use psibase::{Claim, ClaimKey};
use psinode_vault::{NodeVault, State};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// The label of the key a node signs blocks with.
pub const BLOCK_SIGNING: &str = "node.block-signing";

pub struct VaultProver {
    vault: Arc<Mutex<NodeVault>>,
    label: String,
}

impl VaultProver {
    pub fn new(vault: Arc<Mutex<NodeVault>>, label: &str) -> VaultProver {
        VaultProver {
            vault,
            label: label.to_string(),
        }
    }

    /// The key's public half as a claim's `rawData`, while the vault is
    /// unlocked. The key is made at the first ask.
    fn public(&self) -> Option<Vec<u8>> {
        let mut vault = self.vault.lock().unwrap_or_else(|e| e.into_inner());
        if vault.state() != State::Unlocked {
            return None;
        }
        vault.ensure_key(&self.label).ok()?;
        vault.spki(&self.label, None).ok()
    }

    /// The node's key, while the vault is unlocked: its type, by the first
    /// of the names the type has, and its public half. A key and no claim.
    pub fn key(&self) -> Option<HeldKey> {
        let spki = self.public()?;
        let service = *psibase::allowed_verifiers(&spki).first()?;
        Some(HeldKey {
            service,
            rawData: spki,
        })
    }
}

impl Prover for VaultProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        match self.public() {
            // (a key answers for its claim under any code)
            Some(spki) if answers_for(&spki, claim) => {}
            _ => return Ok(Vec::new()),
        }
        let digest = Sha256::digest(data);
        let mut vault = self.vault.lock().unwrap_or_else(|e| e.into_inner());
        // Locked between the two looks: no proof, as for a key not held.
        Ok(vault.sign(&self.label, None, &digest).unwrap_or_default())
    }

    /// A key of the vault is not removed by forgetting its prover.
    fn remove(&self, _claim: &Claim) -> bool {
        false
    }

    fn get_keys(&self, out: &mut Vec<HeldKey>) {
        out.extend(self.key());
    }

    /// Never in the config file.
    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::pkcs8::DecodePublicKey;

    #[test]
    fn the_vaults_key_signs_while_the_vault_is_unlocked() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Arc::new(Mutex::new(NodeVault::open(dir.path()).unwrap()));
        let prover = VaultProver::new(vault.clone(), BLOCK_SIGNING);
        let keys = |prover: &VaultProver| {
            let mut out = Vec::new();
            prover.get_keys(&mut out);
            out
        };
        // No vault: no key
        assert!(keys(&prover).is_empty());

        vault
            .lock()
            .unwrap()
            .unlock_with_secret(b"c", "admin", &[1; 32])
            .unwrap();
        let held = keys(&prover).pop().expect("a key");
        assert!(psibase::is_allowed_verifier(held.service, &held.rawData));
        // A claim for the key, as a chain would have it: under some code
        let claim = Claim {
            verifier: psibase::sha256(b"some checker's code"),
            rawData: held.rawData.clone(),
        };
        let proof = prover.prove(b"a block's signed part", &claim).unwrap();
        // What the chain's verifier checks: ECDSA over SHA-256 of the data
        let key = p256::ecdsa::VerifyingKey::from_public_key_der(&claim.rawData).unwrap();
        let signature = p256::ecdsa::Signature::from_slice(&proof).unwrap();
        key.verify(b"a block's signed part", &signature).unwrap();
        assert!(signature.normalize_s().is_none(), "low s");
        // Another key's claim: not this prover's
        let other = Claim {
            verifier: claim.verifier,
            rawData: vec![1, 2, 3],
        };
        assert!(prover.prove(b"data", &other).unwrap().is_empty());
        // No private key leaves it, and it is not removed
        let mut at_rest = Vec::new();
        prover.get_claim_keys(&mut at_rest);
        assert!(at_rest.is_empty());
        assert!(!prover.remove(&claim));

        // Locked: no key, no proof. Unlocked again: the same key.
        vault.lock().unwrap().lock();
        assert!(keys(&prover).is_empty());
        assert!(prover.prove(b"data", &claim).unwrap().is_empty());
        vault
            .lock()
            .unwrap()
            .unlock_with_secret(b"c", "admin", &[1; 32])
            .unwrap();
        assert_eq!(keys(&prover), [held]);
    }
}
