//! The `Prover` interface and the provers that hold no key
//! (`libraries/psibase/native/include/psibase/Prover.hpp`, `src/Prover.cpp`).
//!
//! A prover is asked for the proof of a claim over some data. A prover
//! that does not hold the claim's key answers with an empty proof, which is
//! how a [`CompoundProver`] finds the one that does. A real failure (a
//! device error, no key where one is required) is an `Err`; the C++ throws.
//!
//! A PROVER NAMES ITS KEY AND NO CODE (doc/consensus/claims-build.md,
//! 5.5). A claim names the code that checks it by that code's hash, and a
//! hash is a chain's: a prover has no chain and cannot know one. So what a
//! prover lists is keys ([`HeldKey`]), it forms no claim, and it answers
//! for a claim whose `rawData` is its key whatever code the claim names
//! ([`answers_for`]). A claim is formed where a chain is at hand.

use crate::Error;
use psibase::{AccountNumber, Claim, ClaimKey};
use std::sync::{Arc, RwLock};

/// A key a prover holds, as the prover lists it: the public half.
///
/// `service` names THE KEY'S TYPE AND NO CODE, as it does in a key at rest
/// ([`ClaimKey`]): the word is the account name the type's standard checker
/// has. `rawData` is the public key, a DER SubjectPublicKeyInfo: what a
/// claim for this key has as its `rawData`.
///
/// IT IS A KEY AND NO CLAIM, and nothing may hand it on as one: whoever
/// forms a claim for it reads the hash of the checker's code on the chain
/// the claim is for. These are the bytes the node's call for its keys
/// answers (`/native/admin/keys`).
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::JsonText)]
#[allow(non_snake_case)]
pub struct HeldKey {
    pub service: AccountNumber,
    pub rawData: Vec<u8>,
}

/// C++ `psibase::Prover`
pub trait Prover: Send + Sync {
    /// The proof of `claim` over `data`, or an empty vector if this prover
    /// does not hold the claim's key.
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error>;
    /// Returns true if the prover should be removed from its parent: it is
    /// the prover for this claim.
    fn remove(&self, claim: &Claim) -> bool;
    /// Appends the keys this prover holds, each by its public half. (The
    /// C++ `get(vector<Claim>&)` gives claims.)
    fn get_keys(&self, out: &mut Vec<HeldKey>);
    /// Appends the keys that are stored in the node's config file: service
    /// and private key (C++ `get(vector<ClaimKey>&)`). Keys held by a device
    /// are not included.
    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>);
}

/// Whether a prover that holds `public_key` signs for this claim: the
/// claim's `rawData` is the key, WHATEVER CODE THE CLAIM NAMES. The claim
/// is the chain's record of the producer, taken with a proof made by the
/// same key, and the key signs the same bytes under any checker.
///
/// Not for a claim that names no code: such a claim has the empty proof
/// and no other (`header-v2.md`, L4), so a signature would lose the block.
pub fn answers_for(public_key: &[u8], claim: &Claim) -> bool {
    !claim.names_no_code() && claim.rawData == public_key
}

/// Fails unless `service` is one of the names of this public key's type: a
/// key at rest names its type by the account name of a checker allowed for
/// it (C++ `checkVerifier`). The key is a DER SubjectPublicKeyInfo.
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

    fn get_keys(&self, out: &mut Vec<HeldKey>) {
        for prover in self.provers() {
            prover.get_keys(out);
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
    fn get_keys(&self, _out: &mut Vec<HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {}
}

/// Fails if it cannot produce a proof (C++ `CheckedProver`), unless the
/// claim names no code: such a claim needs none.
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
        if result.is_empty() && !claim.names_no_code() {
            return Err(Error::NoKey(psio::json::encode::<psio::json::IJson, _>(
                claim,
            )));
        }
        Ok(result)
    }
    fn remove(&self, claim: &Claim) -> bool {
        self.next.remove(claim)
    }
    fn get_keys(&self, out: &mut Vec<HeldKey>) {
        self.next.get_keys(out)
    }
    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>) {
        self.next.get_claim_keys(out)
    }
}

/// What a [`VerifyProver`] runs: the execution of a claim's code.
///
/// **The execution layer implements this** (the task that ports
/// `TransactionContext::execVerifyProof`, plan T12): it enters the code the
/// claim names by its hash, with the action `verifySys` and
/// `pssz(VerifyArgs{transaction_hash, claim, proof})`
/// (`psibase::make_verify`), in `DbMode::verify_listed()` (a producer's
/// claim names code the consensus record lists; `DbMode::verify()` is the
/// mode of a transaction's claim, which names code the chain holds)
/// against the block context's state, and fails unless the code returns the
/// one byte 01 (an abort fails too). This crate does not depend on the VM.
pub trait ProofVerifier: Send + Sync {
    fn exec_verify_proof(
        &self,
        transaction_hash: &psibase::Checksum256,
        claim: &Claim,
        proof: &[u8],
    ) -> Result<(), Error>;
}

/// "Proves" by verifying (C++ `VerifyProver`): returns the proof it was
/// given if the claim's code accepts it over `sha256(data)`. A claim that
/// names no code is accepted without running anything and has the empty
/// proof.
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
        // A claim that names no code has exactly the empty proof (L4 of
        // doc/consensus/header-v2.md).
        if claim.names_no_code() {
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
    fn get_keys(&self, _out: &mut Vec<HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {}
}

/// A [`ProofVerifier`] that checks ECDSA signatures natively with the rules
/// of the three verify services ([`crate::keys::verify_prehashed`]). It
/// checks a KEY and runs no claim's code: the key's type is asked of the
/// key's own bytes, and the code the claim names is not looked at.
///
/// **Not for a node**: a node must run the code the claim names, which is
/// what the chain agreed on. This is the stand-in for tests and tools that
/// have no VM, and for a node's check of its own keys at start.
pub struct NativeEcdsaVerifier;

impl ProofVerifier for NativeEcdsaVerifier {
    fn exec_verify_proof(
        &self,
        transaction_hash: &psibase::Checksum256,
        claim: &Claim,
        proof: &[u8],
    ) -> Result<(), Error> {
        if psibase::key_type(&claim.rawData).is_none() {
            return Err(Error::Verify("unsupported public key".into()));
        }
        crate::keys::verify_prehashed(&claim.rawData, transaction_hash, proof)
            .map_err(|e| Error::Verify(e.to_string()))
    }
}
