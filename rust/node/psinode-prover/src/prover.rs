//! The `Prover` interface and the provers that hold no key
//! (`libraries/psibase/native/include/psibase/Prover.hpp`, `src/Prover.cpp`).
//!
//! A prover is asked for the proof of a claim over some data. A prover
//! that does not hold the claim's key answers with an empty proof, which is
//! how a [`CompoundProver`] finds the one that does. A real failure (a
//! device error, no key where one is required) is an `Err`; the C++ throws.

use crate::Error;
use psibase::{AccountNumber, Claim, ClaimKey};
use std::sync::{Arc, RwLock};

/// C++ `psibase::Prover`
pub trait Prover: Send + Sync {
    /// The proof of `claim` over `data`, or an empty vector if this prover
    /// does not hold the claim's key.
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error>;
    /// Returns true if the prover should be removed from its parent: it is
    /// the prover for this claim.
    fn remove(&self, claim: &Claim) -> bool;
    /// Appends the claims this prover can prove (C++ `get(vector<Claim>&)`)
    fn get_claims(&self, out: &mut Vec<Claim>);
    /// Appends the keys that are stored in the node's config file: service
    /// and private key (C++ `get(vector<ClaimKey>&)`). Keys held by a device
    /// are not included.
    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>);
}

/// Whether a prover that holds the key of this claim under `prover_service`
/// signs for it (C++ `answersFor`, `OpenSSLProver.cpp`). The signature does
/// not depend on which service verifies it, so a key answers for every
/// verifier allowed for it: a producer that registers its key under another
/// allowed verifier needs no new key. A prover with no service answers for
/// any.
pub fn answers_for(prover_service: AccountNumber, claim: &Claim) -> bool {
    prover_service == AccountNumber::new(0)
        || claim.service == prover_service
        || psibase::is_allowed_verifier(claim.service, &claim.rawData)
}

/// Fails unless `service` is one of the verifiers allowed for this public
/// key, a DER SubjectPublicKeyInfo: a claim naming any other service would
/// not verify (C++ `checkVerifier`).
pub fn check_verifier(service: AccountNumber, public_key: &[u8]) -> Result<(), Error> {
    if psibase::verifier_for(public_key).is_none() {
        return Err(Error::UnsupportedPublicKey);
    }
    if !psibase::is_allowed_verifier(service, public_key) {
        return Err(Error::WrongVerifier(service));
    }
    Ok(())
}

/// Returns the result from the first prover that returns a proof (C++
/// `CompoundProver`).
///
/// The C++ node shares one of these (`std::shared_ptr<CompoundProver>`)
/// between the consensus code that signs and the HTTP handlers that add and
/// remove keys, all on the chain thread. Here the list is behind a lock so
/// that an `Arc<CompoundProver>` can be shared the same way without that
/// rule.
#[derive(Default)]
pub struct CompoundProver {
    provers: RwLock<Vec<Arc<dyn Prover>>>,
}

impl CompoundProver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&self, prover: Arc<dyn Prover>) {
        self.provers.write().unwrap().push(prover);
    }

    /// Removes this member (C++ `remove(const shared_ptr<Prover>&)`): the
    /// same object, not an equal one.
    pub fn remove_prover(&self, member: &Arc<dyn Prover>) {
        self.provers
            .write()
            .unwrap()
            .retain(|p| !std::ptr::addr_eq(Arc::as_ptr(p), Arc::as_ptr(member)));
    }

    /// Removes every member (C++ `provers.clear()`)
    pub fn clear(&self) {
        self.provers.write().unwrap().clear();
    }

    pub fn len(&self) -> usize {
        self.provers.read().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The members, in the order they were added
    pub fn provers(&self) -> Vec<Arc<dyn Prover>> {
        self.provers.read().unwrap().clone()
    }
}

impl Prover for CompoundProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        for prover in self.provers() {
            let result = prover.prove(data, claim)?;
            if !result.is_empty() {
                return Ok(result);
            }
        }
        Ok(Vec::new())
    }

    fn remove(&self, claim: &Claim) -> bool {
        self.provers.write().unwrap().retain(|p| !p.remove(claim));
        false
    }

    fn get_claims(&self, out: &mut Vec<Claim>) {
        for prover in self.provers() {
            prover.get_claims(out);
        }
    }

    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>) {
        for prover in self.provers() {
            prover.get_claim_keys(out);
        }
    }
}

/// A proof that was already made (C++ `FixedProver`): the answer to every
/// claim.
pub struct FixedProver {
    pub proof: Vec<u8>,
}

impl FixedProver {
    pub fn new(proof: Vec<u8>) -> Self {
        FixedProver { proof }
    }
}

impl Prover for FixedProver {
    fn prove(&self, _data: &[u8], _claim: &Claim) -> Result<Vec<u8>, Error> {
        Ok(self.proof.clone())
    }
    fn remove(&self, _claim: &Claim) -> bool {
        false
    }
    fn get_claims(&self, _out: &mut Vec<Claim>) {}
    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {}
}

/// Fails if it cannot produce a proof (C++ `CheckedProver`), unless the
/// claim has no service: such a claim needs none.
pub struct CheckedProver {
    pub next: Arc<dyn Prover>,
}

impl CheckedProver {
    pub fn new(next: Arc<dyn Prover>) -> Self {
        CheckedProver { next }
    }
}

impl Prover for CheckedProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        let result = self.next.prove(data, claim)?;
        if result.is_empty() && claim.service != AccountNumber::new(0) {
            return Err(Error::NoKey(psio::json::encode::<psio::json::IJson, _>(
                claim,
            )));
        }
        Ok(result)
    }
    fn remove(&self, claim: &Claim) -> bool {
        self.next.remove(claim)
    }
    fn get_claims(&self, out: &mut Vec<Claim>) {
        self.next.get_claims(out)
    }
    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>) {
        self.next.get_claim_keys(out)
    }
}

/// What a [`VerifyProver`] runs: the execution of a claim's verify service.
///
/// **The execution layer implements this** (the task that ports
/// `TransactionContext::execVerifyProof`, plan T12): it runs `Action{sender:
/// 0, service: claim.service, method: "verifySys", rawData:
/// pssz(VerifyArgs{transaction_hash, claim, proof})}` in
/// `DbMode::verify_listed()` (a producer's claim names a listed verify
/// service by its account; `DbMode::verify()` is the mode of a
/// transaction's claim, which names code by its id) against the block
/// context's state and fails unless the service returns the one byte 01
/// (an abort fails too). This crate does not depend on the VM.
pub trait ProofVerifier: Send + Sync {
    fn exec_verify_proof(
        &self,
        transaction_hash: &psibase::Checksum256,
        claim: &Claim,
        proof: &[u8],
    ) -> Result<(), Error>;
}

/// "Proves" by verifying (C++ `VerifyProver`): returns the proof it was
/// given if the claim's verify service accepts it over `sha256(data)`. A
/// claim with no service is accepted without running anything and has the
/// empty proof.
///
/// In C++ this holds a `BlockContext&`; here it holds whatever implements
/// [`ProofVerifier`] for that block context.
pub struct VerifyProver<V: ProofVerifier> {
    pub verifier: V,
    pub proof: Vec<u8>,
}

impl<V: ProofVerifier> VerifyProver<V> {
    pub fn new(verifier: V, proof: Vec<u8>) -> Self {
        VerifyProver { verifier, proof }
    }
}

impl<V: ProofVerifier> Prover for VerifyProver<V> {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        // A claim that names no service has exactly the empty proof (L4
        // of doc/consensus/header-v2.md).
        if claim.service == AccountNumber::new(0) {
            if !self.proof.is_empty() {
                return Err(Error::Verify(psibase::NO_SERVICE_PROOF.to_string()));
            }
            return Ok(Vec::new());
        }
        self.verifier
            .exec_verify_proof(&psibase::sha256(data), claim, &self.proof)?;
        Ok(self.proof.clone())
    }
    fn remove(&self, _claim: &Claim) -> bool {
        false
    }
    fn get_claims(&self, _out: &mut Vec<Claim>) {}
    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {}
}

/// A [`ProofVerifier`] that checks ECDSA signatures natively with the rules
/// of the three verify services ([`crate::keys::verify_prehashed`]).
///
/// **Not for a node**: a node must run the services' wasm, which is what the
/// chain agreed on (they can be replaced by a transaction). This is the
/// stand-in for tests and tools that have no VM.
pub struct NativeEcdsaVerifier;

impl ProofVerifier for NativeEcdsaVerifier {
    fn exec_verify_proof(
        &self,
        transaction_hash: &psibase::Checksum256,
        claim: &Claim,
        proof: &[u8],
    ) -> Result<(), Error> {
        if !psibase::is_allowed_verifier(claim.service, &claim.rawData) {
            return Err(Error::Verify("unsupported public key".into()));
        }
        crate::keys::verify_prehashed(&claim.rawData, transaction_hash, proof)
            .map_err(|e| Error::Verify(e.to_string()))
    }
}
