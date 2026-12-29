//! A computation claim can be reused anywhere its statement is true.
//! Applications check that statement and enforce authorization and replay policy.
#![allow(non_snake_case)]
use psibase::{host_sha256 as sha256, verify_wasm::*};

fn verify(
    claim: &[u8],
    proof: &[u8],
    run: impl FnOnce(&Request<'_>) -> Vec<u8>,
) -> Result<(), &'static str> {
    if claim.len() != 64 {
        return Err("verify-wasm requires a 64-byte claim");
    }
    let request = Request::parse(proof)?;
    if request_hash(&sha256(request.code), &sha256(request.input), request.fuel) != claim[..32] {
        return Err("wrong verify-wasm program, input or budget");
    }
    let result = run(&request);
    if result.len() > MAX_OUTPUT || sha256(&result) != claim[32..] {
        return Err("wrong verify-wasm result");
    }
    Ok(())
}

#[psibase::service(name = "verify-wsm")]
pub mod service {
    use psibase::*;

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) {
        let _ = transactionHash;
        if claim.service != verify_wasm::SERVICE {
            abort_message("wrong computation verifier");
        }
        super::verify(&claim.rawData, &proof, |request| {
            // SAFETY: parse has bounded both slices. They remain live for this synchronous call.
            let size = unsafe {
                native_raw::verifyWasm(
                    request.code.as_ptr(),
                    request.code.len() as u32,
                    request.input.as_ptr(),
                    request.input.len() as u32,
                    request.fuel,
                )
            };
            if size as usize > verify_wasm::MAX_OUTPUT {
                abort_message("verify-wasm result too large");
            }
            get_result_bytes(size)
        })
        .unwrap_or_else(|msg| abort_message(msg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proof_binds_program_budget_input_and_output() {
        let req = Request {
            code: b"code",
            input: b"input",
            fuel: 50,
        };
        let claim = claim(&sha256(req.code), &sha256(req.input), req.fuel, b"result");
        let proof = req.proof().unwrap();
        assert!(verify(&claim, &proof, |_| b"result".to_vec()).is_ok());
        assert!(verify(&claim, &proof, |_| b"wrong".to_vec()).is_err());
        for i in 0..proof.len() {
            let mut bad = proof.clone();
            bad[i] ^= 1;
            assert!(verify(&claim, &bad, |_| panic!("mismatch reached execution")).is_err());
        }
        assert!(verify(&claim[..63], &proof, |_| unreachable!()).is_err());
        assert!(Request::parse(&[0u8; 11]).is_err());
        assert!(Request {
            fuel: MAX_FUEL + 1,
            ..req
        }
        .proof()
        .is_err());
        assert!(Request {
            input: &vec![0; MAX_INPUT + 1],
            ..req
        }
        .proof()
        .is_err());
    }
}
