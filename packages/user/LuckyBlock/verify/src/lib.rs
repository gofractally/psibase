//! Wasmi reference miner used only by tests. The node runs a generated
//! batch program in Psizam through the shared computation verifier.
use psibase::sha256 as page_digest;
use psibase::Checksum256;
#[cfg(test)]
use wasm_pow_proof::{
    batch_output, decode_claim, decode_proof, parse_summary, reward_weight, summary,
    validate_claim, CLAIM_LEN, OUTPUT_LEN, PROOF_LEN, SUMMARY_LEN,
};
use wasm_pow_proof::{final_digest, meets_difficulty, work_input, ClaimData};
use wasmi::{core::Trap, Caller, Engine, Extern, ExternType, Linker, Module, Store};

const PAGE_BYTES: usize = 65_536;
const HASH_CALLS: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Execution {
    pub output_lo: u64,
    pub output_hi: u64,
    pub gas_used: u32,
    pub gas_limit: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedShare {
    pub execution: Execution,
    pub digest: Checksum256,
}

struct Program {
    module: Module,
    linker: Linker<u8>,
}

// Each call hashes the complete page as it was immediately before the
// call, including the 32 bytes that will be replaced by the digest.
fn hash_page(
    page: &mut [u8],
    remaining: &mut u8,
    ptr: i32,
    len: i32,
    out: i32,
) -> Result<(), Trap> {
    if *remaining == 0 {
        return Err(Trap::new("unexpected sha256 call"));
    }
    if ptr != 0 || len != PAGE_BYTES as i32 || page.len() != PAGE_BYTES {
        return Err(Trap::new("sha256 requires one complete page"));
    }
    let out = out as usize;
    if out % 32 != 0 || out > PAGE_BYTES - 32 {
        return Err(Trap::new("invalid sha256 output address"));
    }
    *remaining -= 1;
    let digest = page_digest(page);
    page[out..out + 32].copy_from_slice(&digest);
    Ok(())
}

fn compile(seed: &Checksum256) -> Result<Program, &'static str> {
    let bytes = pow::generate(seed);
    if bytes.len() > pow::MAX_MODULE_SIZE {
        return Err("generated Wasm exceeds size limit");
    }
    let module =
        Module::new(&Engine::default(), &bytes[..]).map_err(|_| "cannot decode generated Wasm")?;
    if !module
        .imports()
        .map(|i| (i.module(), i.name()))
        .eq([("env", "sha256")])
    {
        return Err("unexpected generated Wasm imports");
    }
    match module.get_export("memory") {
        Some(ExternType::Memory(ty))
            if ty.initial_pages() == 1.into() && ty.maximum_pages() == Some(1.into()) => {}
        _ => return Err("generated Wasm must export one fixed memory page"),
    }
    let mut linker = Linker::new(module.engine());
    linker
        .func_wrap(
            "env",
            "sha256",
            |mut caller: Caller<'_, u8>, ptr: i32, len: i32, out: i32| {
                let memory = caller
                    .get_export("memory")
                    .and_then(Extern::into_memory)
                    .ok_or_else(|| Trap::new("missing sha256 memory"))?;
                let (page, remaining) = memory.data_and_store_mut(&mut caller);
                hash_page(page, remaining, ptr, len, out)
            },
        )
        .map_err(|_| "cannot link sha256")?;
    Ok(Program { module, linker })
}

/// Reuse the compiled code but isolate memory and mutable globals per nonce.
fn execute_module(
    program: &Program,
    claim: &ClaimData,
    nonce: u64,
) -> Result<Execution, &'static str> {
    // The store's hash budget is zero outside run(), including all getters.
    let mut store = Store::new(program.module.engine(), 0u8);
    let instance = program
        .linker
        .instantiate(&mut store, &program.module)
        .map_err(|_| "cannot instantiate generated Wasm")?
        .ensure_no_start(&mut store)
        .map_err(|_| "cannot instantiate generated Wasm")?;
    let gas_limit = instance
        .get_typed_func::<(), i32>(&store, "gas_limit")
        .map_err(|_| "generated Wasm has no gas limit")?
        .call(&mut store, ())
        .map_err(|_| "cannot read generated gas limit")?;
    let gas_limit = u32::try_from(gas_limit).map_err(|_| "invalid generated gas limit")?;
    if gas_limit == 0 || gas_limit > pow::MAX_GAS as u32 {
        return Err("generated gas limit exceeds bound");
    }

    let input = work_input(claim, nonce);
    let run = instance
        .get_typed_func::<(i64, i32), i64>(&store, "run")
        .map_err(|_| "generated Wasm has no run function")?;
    let gas_used = instance
        .get_typed_func::<(), i32>(&store, "gas_used")
        .map_err(|_| "generated Wasm has no gas meter")?;
    let completed = instance
        .get_typed_func::<(), i32>(&store, "completed")
        .map_err(|_| "generated Wasm has no completion flag")?;
    let output_hi = instance
        .get_typed_func::<(), i64>(&store, "output_hi")
        .map_err(|_| "generated Wasm has no high output")?;
    *store.data_mut() = HASH_CALLS;
    let output_lo = run
        .call(&mut store, (input as i64, gas_limit as i32))
        .map_err(|_| "generated Wasm execution failed")? as u64;
    if *store.data() != 0 {
        return Err("generated Wasm skipped a sha256 call");
    }
    let gas_used = gas_used
        .call(&mut store, ())
        .map_err(|_| "cannot read generated gas meter")?;
    let completed = completed
        .call(&mut store, ())
        .map_err(|_| "cannot read generated completion flag")?;
    let output_hi = output_hi
        .call(&mut store, ())
        .map_err(|_| "cannot read generated high output")? as u64;
    let gas_used = u32::try_from(gas_used).map_err(|_| "invalid generated gas used")?;
    if completed != 1 || gas_used == 0 || gas_used > gas_limit {
        return Err("generated Wasm did not complete within gas limit");
    }
    Ok(Execution {
        output_lo,
        output_hi,
        gas_used,
        gas_limit,
    })
}

pub fn execute(claim: &ClaimData, nonce: u64) -> Result<Execution, &'static str> {
    execute_module(&compile(&claim.seed)?, claim, nonce)
}

fn verify_nonce(
    program: &Program,
    claim: &ClaimData,
    nonce: u64,
) -> Result<VerifiedShare, &'static str> {
    check_output(claim, nonce, execute_module(program, claim, nonce)?)
}

fn check_output(
    claim: &ClaimData,
    nonce: u64,
    execution: Execution,
) -> Result<VerifiedShare, &'static str> {
    let digest = final_digest(
        claim,
        nonce,
        execution.output_lo,
        execution.output_hi,
        execution.gas_used,
    );
    if !meets_difficulty(&digest, claim.difficulty) {
        return Err("Wasm PoW share does not meet difficulty");
    }
    Ok(VerifiedShare { execution, digest })
}

pub fn verify_ticket(claim: &ClaimData, nonce: u64) -> Result<VerifiedShare, &'static str> {
    verify_nonce(&compile(&claim.seed)?, claim, nonce)
}

#[cfg(test)]
fn verify_submission(raw_data: &[u8], proof: &[u8]) -> Result<(), &'static str> {
    if raw_data.len() != OUTPUT_LEN {
        return Err("wrong batch output size");
    }
    let summary = raw_data[CLAIM_LEN..CLAIM_LEN + SUMMARY_LEN]
        .try_into()
        .unwrap();
    let (count, weight, best_nonce) = parse_summary(summary)?;
    if proof.len() != CLAIM_LEN + count * PROOF_LEN {
        return Err("Wasm PoW proof length does not match the batch count");
    }
    let (ticket, bytes) = proof.split_at(CLAIM_LEN);
    let ticket = decode_claim(ticket)?;
    validate_claim(&ticket)?;
    // Reject malformed batches and repeated work before running the worker.
    let mut nonces = Vec::with_capacity(count);
    for bytes in bytes.chunks_exact(PROOF_LEN) {
        let nonce = decode_proof(bytes)?;
        if nonces.last().is_some_and(|last| *last >= nonce) {
            return Err("Wasm PoW nonces must be in strictly increasing order");
        }
        nonces.push(nonce);
    }
    if nonces.binary_search(&best_nonce).is_err() {
        return Err("Wasm PoW winning nonce is missing from the proof");
    }

    // Check the claimed winner first so an invalid commitment costs one run.
    let program = compile(&ticket.seed)?;
    let verify = |nonce| verify_nonce(&program, &ticket, nonce);
    let best = verify(best_nonce)?.digest;
    if batch_output(&ticket, summary, &best) != raw_data {
        return Err("Wasm PoW winner commitment does not match the proof");
    }
    let mut total = reward_weight(&best, ticket.difficulty);
    for nonce in nonces {
        if nonce == best_nonce {
            continue;
        }
        let digest = verify(nonce)?.digest;
        // Reward weights can tie through rounding or capping. Use all 256
        // bits, with the smaller numeric nonce breaking an exact digest tie.
        if (digest, nonce) < (best, best_nonce) {
            return Err("Wasm PoW batch contains a better share");
        }
        total += reward_weight(&digest, ticket.difficulty);
    }
    if total != weight {
        return Err("Wasm PoW batch weight does not match the proof");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::AccountNumber;
    use wasm_pow_proof::{encode_claim, encode_proof, MAX_BATCH};

    fn encode_batch(
        ticket: &ClaimData,
        count: usize,
        weight: u64,
        winner: u64,
        digest: &Checksum256,
    ) -> [u8; OUTPUT_LEN] {
        batch_output(ticket, &summary(count, weight, winner), digest)
    }

    fn public_ticket() -> ClaimData {
        ClaimData {
            seed: [1; 32],
            difficulty: 4,
            owner: AccountNumber::new(1),
            sequence: 7,
        }
    }

    fn proof_bytes(nonces: &[u64]) -> Vec<u8> {
        let mut bytes = encode_claim(&public_ticket()).to_vec();
        bytes.extend(nonces.iter().copied().flat_map(encode_proof));
        bytes
    }

    #[test]
    fn sha256_hashes_before_overwriting_either_end_of_the_page() {
        let mut page = vec![0; PAGE_BYTES];
        page[0] = 0x11;
        page[PAGE_BYTES - 1] = 0x22;
        let mut remaining = 2;
        let mut expected = page.clone();
        for out in [PAGE_BYTES - 32, 0] {
            let digest = psibase::sha256(&expected);
            expected[out..out + 32].copy_from_slice(&digest);
            hash_page(&mut page, &mut remaining, 0, 65_536, out as i32).unwrap();
            assert_eq!(page, expected);
        }
        assert_eq!(remaining, 0);
        assert!(hash_page(&mut page, &mut remaining, 0, 65_536, 0).is_err());
        assert_eq!(page, expected);
    }

    #[test]
    fn sha256_rejects_malformed_ranges_without_writing() {
        let mut bytes = vec![0x33; PAGE_BYTES + 1];
        let mut remaining = 2;
        for (ptr, len, out) in [
            (1, 65_536, 0),
            (-1, 65_536, 0),
            (0, 65_535, 0),
            (0, -1, 0),
            (0, 65_536, 1),
            (0, 65_536, -32),
            (0, 65_536, 65_536),
            (0, 65_536, i32::MIN),
        ] {
            assert!(hash_page(&mut bytes[..PAGE_BYTES], &mut remaining, ptr, len, out).is_err());
        }
        for size in [0, PAGE_BYTES - 1, PAGE_BYTES + 1] {
            assert!(hash_page(&mut bytes[..size], &mut remaining, 0, 65_536, 0).is_err());
        }
        assert_eq!(remaining, 2);
        assert!(bytes.iter().all(|&byte| byte == 0x33));
    }

    #[test]
    fn a_completed_run_must_use_the_entire_hash_budget() {
        let claim = public_ticket();
        let mut program = compile(&claim.seed).unwrap();
        // A stub that consumes no budget simulates a run skipping the hashes.
        program.linker = Linker::new(program.module.engine());
        program
            .linker
            .func_wrap("env", "sha256", |_: i32, _: i32, _: i32| {})
            .unwrap();
        assert_eq!(
            execute_module(&program, &claim, 0),
            Err("generated Wasm skipped a sha256 call")
        );
    }

    #[test]
    fn generated_zero_seed_executes_and_nonce_changes_result() {
        let claim = ClaimData {
            seed: [0; 32],
            difficulty: 0,
            owner: AccountNumber::new(1),
            sequence: 0,
        };
        let first = verify_ticket(&claim, 0).unwrap();
        let next = verify_ticket(&claim, 1).unwrap();
        assert_ne!(first.digest, next.digest);
        assert!((1..=first.execution.gas_limit).contains(&first.execution.gas_used));
    }

    #[test]
    fn ticket_vector() {
        // Low-difficulty transcript vector for browser interop. The public
        // batch program rejects difficulty 1.
        let claim = ClaimData {
            seed: [0; 32],
            difficulty: 1,
            owner: AccountNumber::new(1),
            sequence: 7,
        };
        assert_eq!(work_input(&claim, 0), 14_042_636_008_553_281_362);
        let share = verify_ticket(&claim, 0).unwrap();
        assert_eq!(share.execution.output_lo, 4_871_138_963_046_951_400);
        assert_eq!(share.execution.output_hi, 4_755_069_618_058_073_600);
        assert_eq!(share.execution.gas_used, 1_656_350);
        assert_eq!(share.execution.gas_limit, 1_664_278);
        assert_eq!(
            share.digest,
            [
                0x01, 0xb0, 0x20, 0x16, 0xa2, 0x9f, 0x84, 0xe3, 0x68, 0x24, 0xae, 0x34, 0x2c, 0x72,
                0x4a, 0xa5, 0xbc, 0xa0, 0x75, 0x97, 0xcf, 0x7e, 0x99, 0xae, 0x26, 0x27, 0x66, 0xc7,
                0xb4, 0x17, 0x7d, 0x33,
            ]
        );
    }

    #[test]
    fn public_ticket_vector() {
        // This vector also passes the batch program bounds.
        let claim = public_ticket();
        assert!(wasm_pow_proof::validate_claim(&claim).is_ok());
        assert_eq!(work_input(&claim, 14), 9_646_282_161_908_152_533);
        let share = verify_ticket(&claim, 14).unwrap();
        assert_eq!(share.execution.output_lo, 12_102_948_571_084_305_122);
        assert_eq!(share.execution.output_hi, 10_510_541_776_063_265_598);
        assert_eq!(share.execution.gas_used, 1_960_486);
        assert_eq!(share.execution.gas_limit, 1_972_630);
        assert_eq!(
            share.digest,
            [
                0x0e, 0x47, 0xb4, 0x1c, 0xae, 0x2c, 0x61, 0x64, 0x3d, 0x43, 0xa9, 0xd9, 0xf5, 0x73,
                0x81, 0xd5, 0x56, 0x0c, 0xc1, 0xdc, 0x0f, 0x87, 0x1d, 0x60, 0x20, 0xef, 0x5b, 0xfb,
                0xd8, 0xf8, 0x96, 0xe0,
            ]
        );

        let proof = proof_bytes(&[14]);
        assert_eq!(reward_weight(&share.digest, claim.difficulty), 11_204);
        let submission = encode_batch(&claim, 1, 11_204, 14, &share.digest);
        assert_eq!(verify_submission(&submission, &proof), Ok(()));
        assert!(verify_submission(&submission[..submission.len() - 1], &proof).is_err());
    }

    const BEST_OF_THREE: Checksum256 = [
        0x05, 0x3f, 0x57, 0x61, 0x8d, 0x17, 0x24, 0xa6, 0xf6, 0x22, 0x6c, 0xe4, 0x23, 0x12, 0xfe,
        0x08, 0x38, 0x56, 0xca, 0xca, 0x6d, 0x47, 0x95, 0xee, 0x59, 0x1f, 0x47, 0x0d, 0x8a, 0x8c,
        0xaf, 0xec,
    ];

    #[test]
    fn browser_batch_vectors_agree_through_the_maximum_count() {
        // First 100 qualifying nonces from checks/app-vectors.mjs with
        // collect(1, 4, 100), scored independently in V8 with BigInt.
        let nonces: [u64; MAX_BATCH] = [
            14, 20, 21, 27, 32, 35, 57, 61, 72, 93, 97, 107, 121, 123, 139, 146, 154, 179, 201,
            208, 210, 217, 235, 237, 241, 253, 307, 331, 334, 390, 398, 412, 443, 449, 459, 476,
            478, 488, 491, 501, 546, 552, 562, 568, 585, 604, 622, 629, 648, 653, 683, 700, 715,
            758, 784, 790, 818, 826, 850, 855, 884, 949, 964, 974, 979, 990, 992, 1001, 1003, 1004,
            1020, 1038, 1067, 1073, 1080, 1096, 1097, 1106, 1135, 1149, 1155, 1163, 1245, 1255,
            1275, 1279, 1300, 1330, 1333, 1344, 1346, 1375, 1431, 1457, 1458, 1489, 1491, 1508,
            1511, 1522,
        ];
        let best = [
            0x00, 0x53, 0x39, 0x33, 0xa4, 0x04, 0xc3, 0x8f, 0x5c, 0x74, 0xe0, 0x41, 0x58, 0x7f,
            0x6d, 0x0a, 0x00, 0x7d, 0xda, 0xb3, 0xf5, 0x66, 0x3e, 0x08, 0xd6, 0xdd, 0x12, 0x20,
            0xb4, 0xec, 0xf4, 0x01,
        ];
        let ticket = public_ticket();
        let batch = encode_batch(&ticket, 3, 56_598, 20, &BEST_OF_THREE);
        assert_eq!(
            verify_submission(&batch, &proof_bytes(&nonces[..3])),
            Ok(())
        );
        let full = encode_batch(&ticket, MAX_BATCH, 5_164_400, 648, &best);
        assert_eq!(verify_submission(&full, &proof_bytes(&nonces)), Ok(()));
    }

    #[test]
    fn winner_must_be_present_authentic_and_best_even_with_correct_totals() {
        let ticket = public_ticket();
        let proof = proof_bytes(&[14, 20, 21]);
        let absent = encode_batch(&ticket, 3, 56_598, 27, &BEST_OF_THREE);
        assert_eq!(
            verify_submission(&absent, &proof),
            Err("Wasm PoW winning nonce is missing from the proof")
        );
        let mut forged = BEST_OF_THREE;
        forged[31] ^= 1;
        let mismatch = encode_batch(&ticket, 3, 56_598, 20, &forged);
        assert_eq!(
            verify_submission(&mismatch, &proof),
            Err("Wasm PoW winner commitment does not match the proof")
        );
        // The witness supplies the ticket. A signed claim for a different
        // owner cannot borrow this valid witness or even its authentic winner.
        let other = ClaimData {
            owner: AccountNumber::new(2),
            ..ticket
        };
        let substituted = encode_batch(&other, 3, 56_598, 20, &BEST_OF_THREE);
        assert_eq!(
            verify_submission(&substituted, &proof),
            Err("Wasm PoW winner commitment does not match the proof")
        );
        // A valid share with its genuine digest still loses to nonce 20.
        let weaker = verify_ticket(&ticket, 14).unwrap();
        let wrong_best = encode_batch(&ticket, 3, 56_598, 14, &weaker.digest);
        assert_eq!(
            verify_submission(&wrong_best, &proof),
            Err("Wasm PoW batch contains a better share")
        );
    }

    #[test]
    fn batch_rejects_forged_totals_and_nonqualifying_or_reused_work() {
        let ticket = public_ticket();
        let proof = proof_bytes(&[14, 20, 21]);
        for forged in [56_597, 56_599] {
            let claim = encode_batch(&ticket, 3, forged, 20, &BEST_OF_THREE);
            assert_eq!(
                verify_submission(&claim, &proof),
                Err("Wasm PoW batch weight does not match the proof")
            );
        }
        // Both valid shares sum to the declared weight, but nonce 0 misses.
        let with_miss = encode_batch(&ticket, 3, 41_695, 20, &BEST_OF_THREE);
        assert_eq!(
            verify_submission(&with_miss, &proof_bytes(&[0, 14, 20])),
            Err("Wasm PoW share does not meet difficulty")
        );

        let batch = encode_batch(&ticket, 3, 56_598, 20, &BEST_OF_THREE);
        for list in [[14, 20, 20], [21, 20, 14]] {
            assert_eq!(
                verify_submission(&batch, &proof_bytes(&list)),
                Err("Wasm PoW nonces must be in strictly increasing order")
            );
        }
    }

    #[test]
    fn proof_length_must_match_the_count_exactly() {
        let claim = encode_batch(&public_ticket(), 3, 56_598, 20, &BEST_OF_THREE);
        for len in [
            0,
            24,
            CLAIM_LEN,
            CLAIM_LEN + 23,
            CLAIM_LEN + 25,
            CLAIM_LEN + (MAX_BATCH + 1) * PROOF_LEN,
        ] {
            assert_eq!(
                verify_submission(&claim, &vec![0; len]),
                Err("Wasm PoW proof length does not match the batch count")
            );
        }
    }
}
