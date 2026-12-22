//! The fixed wire format and hash transcript shared by the Wasm PoW verifier
//! and the service that decides which claims are authoritative.

use psibase::{AccountNumber, Checksum256};

pub use psibase::verify_wasm::SERVICE as VERIFY_WASM_POW;
pub const SUMMARY_LEN: usize = 13;
pub const CLAIM_LEN: usize = 49;
pub const OUTPUT_LEN: usize = CLAIM_LEN + SUMMARY_LEN + 32;
pub const PROOF_LEN: usize = 8;
pub const MAX_BATCH: usize = 100;
pub const WEIGHT_SCALE: u64 = 10_000;
pub const MAX_WEIGHT: u64 = 1_000 * WEIGHT_SCALE;
pub const MIN_DIFFICULTY: u8 = 4;
pub const MAX_DIFFICULTY: u8 = 24;

const INPUT_DOMAIN: &[u8] = b"psibase-wasm-pow/share-input/v1\0";
const FINAL_DOMAIN: &[u8] = b"psibase-wasm-pow/share-final/v1\0";

/// The verifier checks this work ticket against its proof. The application
/// checks seed and difficulty against policy, owner against the signed action
/// sender, and sequence against the owner's next sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClaimData {
    pub seed: Checksum256,
    pub difficulty: u8,
    pub owner: AccountNumber,
    pub sequence: u64,
}

/// Exactly seed[32], difficulty[1], owner numeric u64 LE, sequence u64 LE.
pub fn encode_claim(claim: &ClaimData) -> [u8; CLAIM_LEN] {
    let mut bytes = [0; CLAIM_LEN];
    bytes[..32].copy_from_slice(&claim.seed);
    bytes[32] = claim.difficulty;
    bytes[33..41].copy_from_slice(&claim.owner.value.to_le_bytes());
    bytes[41..49].copy_from_slice(&claim.sequence.to_le_bytes());
    bytes
}

pub fn decode_claim(bytes: &[u8]) -> Result<ClaimData, &'static str> {
    if bytes.len() != CLAIM_LEN {
        return Err("a Wasm PoW work ticket is exactly 49 bytes");
    }
    let mut seed = [0; 32];
    seed.copy_from_slice(&bytes[..32]);
    Ok(ClaimData {
        seed,
        difficulty: bytes[32],
        owner: AccountNumber::new(u64::from_le_bytes(bytes[33..41].try_into().unwrap())),
        sequence: u64::from_le_bytes(bytes[41..49].try_into().unwrap()),
    })
}

fn validate_batch(count: usize, weight: u64) -> Result<(), &'static str> {
    if !(1..=MAX_BATCH).contains(&count) {
        return Err("a Wasm PoW batch must contain 1 to 100 shares");
    }
    if !(count as u64 * WEIGHT_SCALE..=count as u64 * MAX_WEIGHT).contains(&weight) {
        return Err("Wasm PoW batch weight is outside the possible range");
    }
    Ok(())
}

/// Public conclusion of the generated batch program.
pub fn summary(count: usize, weight: u64, best_nonce: u64) -> [u8; SUMMARY_LEN] {
    validate_batch(count, weight).expect("invalid Wasm PoW batch");
    let mut result = [0; SUMMARY_LEN];
    result[0] = count as u8;
    result[1..5].copy_from_slice(&(weight as u32).to_le_bytes());
    result[5..].copy_from_slice(&best_nonce.to_le_bytes());
    result
}

pub fn parse_summary(bytes: &[u8; SUMMARY_LEN]) -> Result<(usize, u64, u64), &'static str> {
    let count = usize::from(bytes[0]);
    let weight = u32::from_le_bytes(bytes[1..5].try_into().unwrap()) as u64;
    validate_batch(count, weight)?;
    Ok((
        count,
        weight,
        u64::from_le_bytes(bytes[5..].try_into().unwrap()),
    ))
}

pub fn computation_claim(
    program: &Checksum256,
    input: &Checksum256,
    ticket: &ClaimData,
    summary: &[u8; SUMMARY_LEN],
    best_digest: &Checksum256,
) -> [u8; 64] {
    let output = batch_output(ticket, summary, best_digest);
    // Four million fuel per share, including both complete page hashes.
    psibase::verify_wasm::claim(program, input, batch_fuel(summary[0]), &output)
}

pub fn batch_fuel(count: u8) -> u64 {
    u64::from(count) * 4_000_000
}

pub fn program(seed: &Checksum256) -> Vec<u8> {
    let code = pow::generate_batch(seed);
    assert!(code.len() <= psibase::verify_wasm::MAX_CODE);
    code
}

/// Fixed-size result returned by the generated two-page program.
pub fn batch_output(
    ticket: &ClaimData,
    summary: &[u8; SUMMARY_LEN],
    best: &Checksum256,
) -> [u8; OUTPUT_LEN] {
    let mut bytes = [0; OUTPUT_LEN];
    bytes[..CLAIM_LEN].copy_from_slice(&encode_claim(ticket));
    bytes[CLAIM_LEN..CLAIM_LEN + SUMMARY_LEN].copy_from_slice(summary);
    bytes[CLAIM_LEN + SUMMARY_LEN..].copy_from_slice(best);
    bytes
}

/// Each new round extends the last nonempty round's winning digest.
pub fn round_seed(
    chain: &Checksum256,
    anchor: &Checksum256,
    round: u64,
    parent: &Checksum256,
) -> Checksum256 {
    let mut bytes = b"psibase-wasmpow/seed/v2\0".to_vec();
    bytes.extend_from_slice(chain);
    bytes.extend_from_slice(anchor);
    bytes.extend_from_slice(&round.to_le_bytes());
    bytes.extend_from_slice(parent);
    psibase::sha256(&bytes)
}

/// Cheap, stateless claim checks for the verifier's public action. Policy
/// can demand a higher difficulty within this supported range.
pub fn validate_claim(claim: &ClaimData) -> Result<(), &'static str> {
    if !(MIN_DIFFICULTY..=MAX_DIFFICULTY).contains(&claim.difficulty) {
        return Err("Wasm PoW difficulty is outside verifier bounds");
    }
    if claim.seed == [0; 32] {
        return Err("Wasm PoW seed is zero");
    }
    if claim.owner.value == 0 {
        return Err("Wasm PoW owner is zero");
    }
    Ok(())
}

/// Encode one nonce. A batch proof concatenates these in numeric order.
pub fn encode_proof(nonce: u64) -> [u8; PROOF_LEN] {
    nonce.to_le_bytes()
}

pub fn decode_proof(bytes: &[u8]) -> Result<u64, &'static str> {
    let bytes: [u8; PROOF_LEN] = bytes
        .try_into()
        .map_err(|_| "a Wasm PoW nonce is exactly 8 bytes")?;
    Ok(u64::from_le_bytes(bytes))
}

/// The last eight bytes of the domain-separated SHA-256 digest, read LE.
/// The full hash is computed even though there is no hash gate. The work
/// ticket binds each execution to an owner and replay-protected sequence.
pub fn work_input(claim: &ClaimData, nonce: u64) -> u64 {
    let mut bytes = Vec::with_capacity(INPUT_DOMAIN.len() + CLAIM_LEN + 8);
    bytes.extend_from_slice(INPUT_DOMAIN);
    bytes.extend_from_slice(&encode_claim(claim));
    bytes.extend_from_slice(&nonce.to_le_bytes());
    let digest = psibase::sha256(&bytes);
    u64::from_le_bytes(digest[24..32].try_into().unwrap())
}

/// Hashes the executed output and actual gas used. The limit is an input to
/// the generated module, but only actual gas is committed in the share hash.
pub fn final_digest(
    claim: &ClaimData,
    nonce: u64,
    output_lo: u64,
    output_hi: u64,
    gas_used: u32,
) -> Checksum256 {
    let mut bytes = Vec::with_capacity(FINAL_DOMAIN.len() + CLAIM_LEN + 8 + 8 + 8 + 4);
    bytes.extend_from_slice(FINAL_DOMAIN);
    bytes.extend_from_slice(&encode_claim(claim));
    bytes.extend_from_slice(&nonce.to_le_bytes());
    bytes.extend_from_slice(&output_lo.to_le_bytes());
    bytes.extend_from_slice(&output_hi.to_le_bytes());
    bytes.extend_from_slice(&gas_used.to_le_bytes());
    psibase::sha256(&bytes)
}

/// `difficulty` counts zero bits from the most significant side of the
/// digest. Zero difficulty intentionally accepts every digest; the app may
/// impose a nonzero minimum.
pub fn meets_difficulty(digest: &Checksum256, difficulty: u8) -> bool {
    let whole = (difficulty / 8) as usize;
    let rest = difficulty % 8;
    if digest[..whole].iter().any(|byte| *byte != 0) {
        return false;
    }
    rest == 0 || digest[whole] >> (8 - rest) == 0
}

/// Return floor(2^(256 - difficulty) * WEIGHT_SCALE / (H + 1)), capped at
/// MAX_WEIGHT, where H is the full big-endian digest. A miss has zero weight.
pub fn reward_weight(digest: &Checksum256, difficulty: u8) -> u64 {
    if !meets_difficulty(digest, difficulty) {
        return 0;
    }
    // Use nine big-endian words to keep all bits of the scaled target and
    // product, including the carry above bit 255 at low difficulties.
    let mut h = [0u32; 8];
    for (word, bytes) in h.iter_mut().zip(digest.chunks_exact(4)) {
        *word = u32::from_be_bytes(bytes.try_into().unwrap());
    }
    let shift = 256 - usize::from(difficulty);
    let index = 8 - shift / 32;
    let scale = WEIGHT_SCALE << (shift % 32);
    let mut target = [0u32; 9];
    target[index] = scale as u32;
    if index > 0 {
        target[index - 1] = (scale >> 32) as u32;
    }

    // Find the largest units satisfying (H + 1) * units <= target. Starting
    // the carry at units adds the extra one even when H is all ones.
    let mut low = WEIGHT_SCALE;
    let mut high = MAX_WEIGHT + 1;
    while high - low > 1 {
        let units = (low + high) / 2;
        let mut product = [0u32; 9];
        let mut carry = units;
        for i in (0..8).rev() {
            let value = u64::from(h[i]) * units + carry;
            product[i + 1] = value as u32;
            carry = value >> 32;
        }
        product[0] = carry as u32;
        if product <= target {
            low = units;
        } else {
            high = units;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_wire_formats_reject_any_extra_byte() {
        let claim = ClaimData {
            seed: [0x5a; 32],
            difficulty: 13,
            owner: AccountNumber::new(0x0102_0304_0506_0708),
            sequence: 0x1112_1314_1516_1718,
        };
        let bytes = encode_claim(&claim);
        assert_eq!(decode_claim(&bytes), Ok(claim));
        assert_eq!(&bytes[33..41], &[8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(&bytes[41..49], &[24, 23, 22, 21, 20, 19, 18, 17]);
        assert!(decode_claim(&bytes[..48]).is_err());
        assert!(decode_claim(&[bytes.as_slice(), &[0]].concat()).is_err());

        let summary = summary(2, 0x0102_0304, 27);
        assert_eq!(&summary[..5], &[2, 4, 3, 2, 1]);
        assert_eq!(&summary[5..], &27u64.to_le_bytes());
        assert_eq!(parse_summary(&summary).unwrap(), (2, 0x0102_0304, 27));
        let output = batch_output(&claim, &summary, &[7; 32]);
        assert_eq!(output.len(), 94);
        assert_eq!(&output[..49], &bytes);
        assert_eq!(&output[49..62], &summary);
        assert_eq!(&output[62..], &[7; 32]);

        let proof = encode_proof(0x0102_0304_0506_0708);
        assert_eq!(proof, [8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(decode_proof(&proof), Ok(0x0102_0304_0506_0708));
        assert!(decode_proof(&proof[..7]).is_err());
        assert!(decode_proof(&[proof.as_slice(), &[0]].concat()).is_err());
    }

    #[test]
    fn batch_count_and_weight_bounds() {
        for count in 1..=MAX_BATCH {
            let min = count as u64 * WEIGHT_SCALE;
            let max = count as u64 * MAX_WEIGHT;
            for weight in [min, max] {
                let bytes = summary(count, weight, 7);
                let decoded = parse_summary(&bytes).unwrap();
                assert_eq!((decoded.0, decoded.1), (count, weight));
            }
            for invalid in [min - 1, max + 1] {
                let mut bytes = summary(count, min, 7);
                bytes[1..5].copy_from_slice(&(invalid as u32).to_le_bytes());
                assert!(parse_summary(&bytes).is_err());
            }
        }
        for invalid in [0, MAX_BATCH as u8 + 1, 255] {
            let mut bytes = summary(1, MAX_WEIGHT, 7);
            bytes[0] = invalid;
            assert!(parse_summary(&bytes).is_err());
        }
    }

    #[test]
    fn parent_anchor_and_winner_are_bound_to_the_work() {
        let seed = round_seed(&[1; 32], &[2; 32], 10, &[3; 32]);
        assert_ne!(seed, round_seed(&[1; 32], &[2; 32], 10, &[4; 32]));
        assert_ne!(seed, round_seed(&[1; 32], &[5; 32], 10, &[3; 32]));
        let ticket = ClaimData {
            seed,
            difficulty: 4,
            owner: AccountNumber::new(1),
            sequence: 0,
        };
        let make = |claim: &ClaimData, n, w, nonce, d| {
            computation_claim(&[8; 32], &[9; 32], claim, &summary(n, w, nonce), &[d; 32])
        };
        let hash = make(&ticket, 1, 20_000, 42, 1);
        assert_ne!(hash, make(&ticket, 2, 20_000, 42, 1));
        assert_ne!(hash, make(&ticket, 1, 20_001, 42, 1));
        assert_ne!(hash, make(&ticket, 1, 20_000, 43, 1));
        assert_ne!(hash, make(&ticket, 1, 20_000, 42, 2));
        assert_ne!(
            hash,
            make(
                &ClaimData {
                    sequence: 1,
                    ..ticket
                },
                1,
                20_000,
                42,
                1
            )
        );
    }

    #[test]
    fn leading_zero_bits_are_most_significant_first() {
        let mut digest = [0; 32];
        digest[0] = 0x01;
        assert!(meets_difficulty(&digest, 7));
        assert!(!meets_difficulty(&digest, 8));
        assert!(meets_difficulty(&digest, 0));
        assert!(!meets_difficulty(&[0xff; 32], 1));
    }

    #[test]
    fn fractional_reward_boundaries_at_every_supported_difficulty() {
        for difficulty in MIN_DIFFICULTY..=MAX_DIFFICULTY {
            // Independent bytewise long division gives the first digest
            // that no longer qualifies for each fixed-point weight.
            let exponent = 256 - usize::from(difficulty);
            let mut target = [0u8; 36];
            let offset = 32 - exponent / 8;
            let scale = (WEIGHT_SCALE as u32) << (exponent % 8);
            target[offset..offset + 4].copy_from_slice(&scale.to_be_bytes());
            for units in [
                10_000, 10_001, 11_204, 14_903, 19_999, 20_000, 30_491, 50_000, 100_000, 250_000,
                1_000_000, 9_999_999, 10_000_000, 10_000_001,
            ] {
                let mut quotient = target;
                let mut remainder = 0;
                for byte in &mut quotient {
                    let value = (remainder << 8) + u64::from(*byte);
                    *byte = (value / units) as u8;
                    remainder = value % units;
                }
                assert_eq!(quotient[..4], [0; 4]);
                let mut boundary: Checksum256 = quotient[4..].try_into().unwrap();
                let previous = if units == WEIGHT_SCALE { 0 } else { units - 1 };
                assert_eq!(reward_weight(&boundary, difficulty), previous);
                for byte in boundary.iter_mut().rev() {
                    let (next, borrow) = byte.overflowing_sub(1);
                    *byte = next;
                    if !borrow {
                        break;
                    }
                }
                assert_eq!(reward_weight(&boundary, difficulty), units.min(MAX_WEIGHT));
            }
        }
    }

    #[test]
    fn reward_weight_respects_carry_and_extreme_difficulties() {
        assert_eq!(reward_weight(&[0xff; 32], 0), WEIGHT_SCALE);
        assert_eq!(reward_weight(&[0xff; 32], 1), 0);
        assert_eq!(reward_weight(&[0; 32], 0), MAX_WEIGHT);
        for difficulty in 208..=255 {
            let target = 1u64 << (256 - usize::from(difficulty));
            for h in [0, 1, 2, 3, 11, target / 3, target - 1, target] {
                let mut digest = [0; 32];
                digest[24..].copy_from_slice(&h.to_be_bytes());
                let expected = if h >= target {
                    0
                } else {
                    (target * WEIGHT_SCALE / (h + 1)).min(MAX_WEIGHT)
                };
                assert_eq!(reward_weight(&digest, difficulty), expected);
            }
        }
    }

    #[test]
    fn work_input_binds_ticket_owner_and_sequence() {
        let claim = ClaimData {
            seed: [0; 32],
            difficulty: 1,
            owner: AccountNumber::new(1),
            sequence: 7,
        };
        let original = work_input(&claim, 0);
        assert_ne!(
            original,
            work_input(
                &ClaimData {
                    owner: AccountNumber::new(2),
                    ..claim
                },
                0
            )
        );
        assert_ne!(
            original,
            work_input(
                &ClaimData {
                    sequence: 8,
                    ..claim
                },
                0
            )
        );
        assert_ne!(original, work_input(&claim, 1));
    }

    #[test]
    fn public_claim_bounds_are_checked_before_work() {
        let claim = ClaimData {
            seed: [1; 32],
            difficulty: MIN_DIFFICULTY,
            owner: AccountNumber::new(1),
            sequence: 0,
        };
        assert_eq!(validate_claim(&claim), Ok(()));
        assert!(validate_claim(&ClaimData {
            difficulty: MIN_DIFFICULTY - 1,
            ..claim
        })
        .is_err());
        assert!(validate_claim(&ClaimData {
            difficulty: MAX_DIFFICULTY + 1,
            ..claim
        })
        .is_err());
        assert!(validate_claim(&ClaimData {
            seed: [0; 32],
            ..claim
        })
        .is_err());
        assert!(validate_claim(&ClaimData {
            owner: AccountNumber::new(0),
            ..claim
        })
        .is_err());
    }
}
