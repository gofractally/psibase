//! Usage: cargo run --release -- path/to/fixture.json [valid_claim_count]

use psibase_wasm_pow_native::{Challenge, Proof, Rejection, RoundVerifier, Verification};
use serde_json::Value;
use std::{error::Error, fs, time::Instant};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn measure_repeated(
    verifier: &RoundVerifier,
    challenge: &Challenge,
    proof: &Proof,
    count: usize,
    expected: Verification,
) -> Result<f64, Box<dyn Error>> {
    let repeated = vec![(challenge, proof); count.min(1024)];
    let start = Instant::now();
    let mut done = 0;
    while done < count {
        let size = (count - done).min(repeated.len());
        if verifier
            .verify_claims(&repeated[..size])?
            .iter()
            .any(|result| *result != expected)
        {
            return Err("batch verification result did not match expected outcome".into());
        }
        done += size;
    }
    Ok(start.elapsed().as_secs_f64() * 1_000.0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("usage: native FIXTURE.json [count]")?;
    let count = args
        .next()
        .map_or(Ok(1usize), |value| value.parse::<usize>())?;
    if args.next().is_some() || !(1..=100_000).contains(&count) {
        return Err("count must be 1..=100000".into());
    }
    let fixture: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let challenge = Challenge::from_json(&fixture["challenge"].to_string())?;
    let proof = Proof::from_json(&fixture["proof"].to_string())?;

    let start = Instant::now();
    let verifier = RoundVerifier::new(challenge.round, challenge.seed)?;
    let compilation_ms = start.elapsed().as_secs_f64() * 1_000.0;
    if verifier.verify(&challenge, &proof)? != Verification::Valid {
        return Err("fixture proof did not verify".into());
    }
    let verification_ms =
        measure_repeated(&verifier, &challenge, &proof, count, Verification::Valid)?;

    let mut wrong_output = proof.clone();
    wrong_output.output_lo ^= 1;
    let gate_pass_invalid_ms = measure_repeated(
        &verifier,
        &challenge,
        &wrong_output,
        count,
        Verification::Rejected(Rejection::Claim),
    )?;

    // The zero-gate fixture admits every nonce. There is no gate-reject
    // path to benchmark in that mode.
    let gate_rejection_ms = if challenge.gate_bits == 0 {
        None
    } else {
        let mut bad_gate = proof;
        let found = (0..1000).any(|nonce| {
            bad_gate.nonce = nonce;
            verifier.verify(&challenge, &bad_gate).ok()
                == Some(Verification::Rejected(Rejection::Gate))
        });
        if !found {
            return Err("could not find a gate-rejected benchmark nonce".into());
        }
        Some(measure_repeated(
            &verifier,
            &challenge,
            &bad_gate,
            count,
            Verification::Rejected(Rejection::Gate),
        )?)
    };

    let per_claim_us = |ms: f64| ms * 1_000.0 / count as f64;
    println!(
        "{}",
        serde_json::json!({
            "benchmark": "Synthetic repeated proof with cached module, per-claim context hashing and up to 4 workers. Times measure amortized throughput.",
            "moduleHash": hex(&verifier.module_hash()),
            "gasLimit": verifier.gas_limit(),
            "compilationMs": compilation_ms,
            "count": count,
            "validBatchMs": verification_ms,
            "amortizedValidUsPerClaim": per_claim_us(verification_ms),
            "gatePassInvalidBatchMs": gate_pass_invalid_ms,
            "amortizedGatePassInvalidUsPerClaim": per_claim_us(gate_pass_invalid_ms),
            "gateRejectBatchMs": gate_rejection_ms,
            "amortizedGateRejectUsPerClaim": gate_rejection_ms.map(per_claim_us),
        })
    );
    Ok(())
}
