//! `VerifyProver.hpp`, `VerifyProver.cpp`: a prover that checks a proof it
//! was given, by running the claim's verify service, and returns it.

use crate::block_context::BlockContext;
use crate::db::ConstRevisionPtr;
use crate::error::Result;
use crate::prover::Prover;
use crate::system_context::SystemContext;
use crate::transaction_context::TransactionContext;
use psibase::{BlockHeaderAuthAccount, Claim, TransactionTrace};
use std::cell::RefCell;
use std::rc::Rc;

/// THE STATE A PRODUCER'S CLAIM IS CHECKED ON, AND THE LIST IT STANDS FOR,
/// AS ONE VALUE (doc/consensus/claims-build.md, 5.3, "Where P1's list
/// comes from"): the revision that holds the code, and the `services` of
/// the consensus record whose producers sign. Whoever asks the check hands
/// both, so that none hands a state without its list: the code of a claim
/// and every code it calls is asked of the list before the state is.
#[derive(Clone)]
pub struct ListedState {
    pub revision: ConstRevisionPtr,
    pub services: Rc<[BlockHeaderAuthAccount]>,
}

impl ListedState {
    pub fn new(revision: ConstRevisionPtr, services: &[BlockHeaderAuthAccount]) -> ListedState {
        ListedState {
            revision,
            services: Rc::from(services),
        }
    }
}

pub struct VerifyProver {
    /// A read-only block context on the revision that holds the listed
    /// code: for a block signature, the auth revision of the block
    /// before it.
    pub bc: Rc<BlockContext>,
    /// The list that revision stands for.
    listed: Rc<[BlockHeaderAuthAccount]>,
    pub proof: Vec<u8>,
    /// Rust only: the trace of the last verification.
    pub trace: RefCell<Option<TransactionTrace>>,
}

impl VerifyProver {
    pub fn new(
        system_context: &Rc<SystemContext>,
        on: &ListedState,
        proof: Vec<u8>,
    ) -> Result<VerifyProver> {
        Ok(VerifyProver {
            bc: BlockContext::new_read_only(system_context, on.revision.clone())?,
            listed: on.services.clone(),
            proof,
            trace: RefCell::new(None),
        })
    }
}

impl Prover for VerifyProver {
    /// Fails if the proof does not verify (5.3 of
    /// doc/consensus/claims-build.md, P0 to P4).
    ///
    /// P0: a claim that names no code has exactly the empty proof (L4 of
    /// doc/consensus/header-v2.md): no code is asked, and a proof of any
    /// bytes is refused. It was taken: a block's signature is in no hash,
    /// so anyone handing on a block of a producer without a key could put
    /// bytes there, and every node stored them and sent them on.
    ///
    /// Then the claim's code is run in the listed mode, entered as every
    /// claim's code is (`TransactionContext::exec_verify_proof`): found in
    /// the list before the state (P1, P2), and held to the one byte 01.
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>> {
        if claim.names_no_code() {
            crate::error::check(self.proof.is_empty(), psibase::NO_SERVICE_PROOF)?;
            return Ok(Vec::new());
        }
        let tc = TransactionContext::listed(&self.bc, self.listed.clone());
        let result =
            tc.exec_verify_proof(&psibase::sha256(data), claim.clone(), self.proof.clone());
        if result.is_err() {
            tc.set_failed();
        }
        *self.trace.borrow_mut() = Some(tc.take_trace());
        result?;
        Ok(self.proof.clone())
    }
}
