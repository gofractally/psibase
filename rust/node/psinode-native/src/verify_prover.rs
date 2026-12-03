//! `VerifyProver.hpp`, `VerifyProver.cpp`: a prover that checks a proof it
//! was given, by running the claim's verify service, and returns it.

use crate::block_context::BlockContext;
use crate::db_mode::DbMode;
use crate::error::Result;
use crate::prover::Prover;
use crate::transaction_context::TransactionContext;
use psibase::{Claim, SignedTransaction, TransactionTrace};
use std::cell::RefCell;
use std::rc::Rc;

pub struct VerifyProver {
    /// A read-only block context on the revision that holds the verify
    /// services: for a block signature, the auth revision of the block
    /// before it.
    pub bc: Rc<BlockContext>,
    pub proof: Vec<u8>,
    /// Rust only: the trace of the last verification.
    pub trace: RefCell<Option<TransactionTrace>>,
}

impl VerifyProver {
    pub fn new(bc: Rc<BlockContext>, proof: Vec<u8>) -> VerifyProver {
        VerifyProver {
            bc,
            proof,
            trace: RefCell::new(None),
        }
    }
}

impl Prover for VerifyProver {
    /// Fails if the proof does not verify. A claim that names no service is
    /// not checked and has the empty proof.
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>> {
        if claim.service == psibase::AccountNumber::default() {
            return Ok(Vec::new());
        }
        let tc = TransactionContext::new(
            &self.bc,
            Rc::new(SignedTransaction::default()),
            DbMode::verify(),
        );
        let result = tc.exec_verify_proof(&psibase::sha256(data), claim.clone(), self.proof.clone());
        if result.is_err() {
            tc.set_failed();
        }
        *self.trace.borrow_mut() = Some(tc.take_trace());
        result?;
        Ok(self.proof.clone())
    }
}
