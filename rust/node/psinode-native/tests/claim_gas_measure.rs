//! A measurement, not a check of the node: what one claim verification
//! costs in gas (the engine's fuel, `INDEX-THREADS.md`, "Limits") for each
//! verify service and key type.
//!
//! The node runs a claim's verify service without a meter
//! (`BlockContext::verify_proof_of`: a `TransactionContext` in
//! `DbMode::verify()` on a read-only block context, then
//! `exec_non_trx_action(0, make_verify(hash, claim, proof))`). Here the
//! same call is made on a system context whose module cache counts fuel
//! (`WasmCache::metered`, the cache of an index thread), with
//! `TransactionContext::fuel` set, and the fuel left is read back.
//!
//! Three numbers for a case:
//! - `gas`: a new transaction context, so a new instance: the module's
//!   `start` export and the action. This is what the node does for every
//!   proof. Operators only: outside an index thread the node charges
//!   nothing for a host call beyond the engine's one gas.
//! - `gas_idx`: the same with the host charges of an index service
//!   (`index_gas.rs`: `HOST_CALL`, `HOST_BYTE`) switched on.
//! - `gas_warm`: the action again on the instance the first call left.
//!
//! Ignored unless asked for; it needs the built services:
//!
//! ```text
//! CLAIM_GAS_WASM_DIR=<build dir with VerifyK1.wasm, VerifyR1.wasm, VerifyBr1.wasm> \
//! CLAIM_GAS_N=1000 CLAIM_GAS_CSV=/tmp/claim-gas.csv \
//! cargo test --release -p psinode-native --test claim_gas_measure -- --ignored --nocapture
//! ```
//!
//! `CLAIM_GAS_N`: random valid signatures for each service (default 1000).
//! `CLAIM_GAS_HILL`: evaluations of the search for an expensive input for
//! each service (default 2000; 0 for none). `CLAIM_GAS_SEED`: the generator's
//! seed. `CLAIM_GAS_ONLY`: the services to measure, by account, with commas.
//! `CLAIM_GAS_TRY_S`: a file of lines `service hex` with values of s for the
//! search to try.
//! The summary is printed; every case is a line of the CSV.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::io::Write;
use std::rc::Rc;
use std::time::Instant;

type B32 = [u8; 32];

// ── The curves, as arithmetic on 32-byte big-endian scalars ────────────────

trait Curve {
    const NAME: &'static str;
    /// AlgorithmIdentifier { id-ecPublicKey, namedCurve } (psibase/verifier.hpp)
    const ALGORITHM: &'static [u8];
    fn reduce(bytes: &B32) -> B32;
    fn add(a: &B32, b: &B32) -> B32;
    fn mul(a: &B32, b: &B32) -> B32;
    fn neg(a: &B32) -> B32;
    /// `None` for zero
    fn inv(a: &B32) -> Option<B32>;
    fn is_high(a: &B32) -> bool;
    /// x of k*G, reduced modulo the group order
    fn rx(k: &B32) -> B32;
    /// d*G encoded: 04 || X || Y or 02/03 || X
    fn point(d: &B32, compressed: bool) -> Vec<u8>;
    /// The verifier's multiplication of the key works on two halves of
    /// u2: u2 = k1 + SPLIT * k2. libsecp256k1 splits by the curve's
    /// endomorphism (lambda); elsewhere the halves are the bits.
    const SPLIT: B32;
}

macro_rules! curve {
    ($name:ident, $krate:ident, $text:literal, $alg:expr, $split:expr) => {
        struct $name;
        impl $name {
            fn scalar(bytes: &B32) -> $krate::Scalar {
                use $krate::elliptic_curve::ops::Reduce;
                <$krate::Scalar as Reduce<$krate::U256>>::reduce_bytes(&(*bytes).into())
            }
            fn bytes(scalar: &$krate::Scalar) -> B32 {
                use $krate::elliptic_curve::PrimeField;
                scalar.to_repr().into()
            }
        }
        impl Curve for $name {
            const NAME: &'static str = $text;
            const ALGORITHM: &'static [u8] = $alg;
            const SPLIT: B32 = $split;
            fn reduce(bytes: &B32) -> B32 {
                Self::bytes(&Self::scalar(bytes))
            }
            fn add(a: &B32, b: &B32) -> B32 {
                Self::bytes(&(Self::scalar(a) + Self::scalar(b)))
            }
            fn mul(a: &B32, b: &B32) -> B32 {
                Self::bytes(&(Self::scalar(a) * Self::scalar(b)))
            }
            fn neg(a: &B32) -> B32 {
                Self::bytes(&(-Self::scalar(a)))
            }
            fn inv(a: &B32) -> Option<B32> {
                Option::<$krate::Scalar>::from(Self::scalar(a).invert()).map(|s| Self::bytes(&s))
            }
            fn is_high(a: &B32) -> bool {
                use $krate::elliptic_curve::scalar::IsHigh;
                bool::from(Self::scalar(a).is_high())
            }
            fn rx(k: &B32) -> B32 {
                use $krate::elliptic_curve::point::AffineCoordinates;
                let point = ($krate::ProjectivePoint::GENERATOR * Self::scalar(k)).to_affine();
                Self::reduce(&point.x().into())
            }
            fn point(d: &B32, compressed: bool) -> Vec<u8> {
                use $krate::elliptic_curve::sec1::ToEncodedPoint;
                ($krate::ProjectivePoint::GENERATOR * Self::scalar(d))
                    .to_affine()
                    .to_encoded_point(compressed)
                    .as_bytes()
                    .to_vec()
            }
        }
    };
}

curve!(
    K1,
    k256,
    "secp256k1",
    &[0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a],
    // lambda
    [
        0x53, 0x63, 0xad, 0x4c, 0xc0, 0x5c, 0x30, 0xe0, 0xa5, 0x26, 0x1c, 0x02, 0x88, 0x12, 0x64, 0x5a, 0x12, 0x2e, 0x22,
        0xea, 0x20, 0x81, 0x66, 0x78, 0xdf, 0x02, 0x96, 0x7c, 0x1b, 0x23, 0xbd, 0x72
    ]
);
curve!(
    R1,
    p256,
    "P-256",
    &[
        0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce,
        0x3d, 0x03, 0x01, 0x07
    ],
    // 2^128
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
);

/// The DER SubjectPublicKeyInfo of an encoded point.
fn spki<C: Curve>(point: &[u8]) -> Vec<u8> {
    let mut out = vec![0x30, (C::ALGORITHM.len() + 3 + point.len()) as u8];
    out.extend_from_slice(C::ALGORITHM);
    out.extend_from_slice(&[0x03, point.len() as u8 + 1, 0x00]);
    out.extend_from_slice(point);
    out
}

/// splitmix64
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn b32(&mut self) -> B32 {
        let mut out = [0u8; 32];
        for chunk in out.chunks_mut(8) {
            chunk.copy_from_slice(&self.next().to_be_bytes());
        }
        out
    }
    /// A scalar in [1, n-1]
    fn scalar<C: Curve>(&mut self) -> B32 {
        loop {
            let s = C::reduce(&self.b32());
            if s != [0u8; 32] {
                return s;
            }
        }
    }
}

fn small(n: u64) -> B32 {
    let mut out = [0u8; 32];
    out[24..].copy_from_slice(&n.to_be_bytes());
    out
}

fn pow2(bit: usize) -> B32 {
    let mut out = [0u8; 32];
    out[31 - bit / 8] = 1 << (bit % 8);
    out
}

fn join(r: &B32, s: &B32) -> Vec<u8> {
    let mut out = r.to_vec();
    out.extend_from_slice(s);
    out
}

/// One call of a verify service.
#[derive(Clone)]
struct Case {
    category: &'static str,
    name: String,
    hash: B32,
    claim: Vec<u8>,
    proof: Vec<u8>,
    /// What the service must answer, where the case knows
    valid: Option<bool>,
    compressed: bool,
    /// u1 = z/s and u2 = r/s, where they exist
    u1: B32,
    u2: B32,
    /// Replaces the action (a case of a malformed action)
    action: Option<(&'static str, Vec<u8>)>,
}

fn case<C: Curve>(
    category: &'static str,
    name: impl Into<String>,
    hash: &B32,
    point: &[u8],
    r: &B32,
    s: &B32,
    valid: Option<bool>,
) -> Case {
    let (u1, u2) = match C::inv(s) {
        Some(w) => (C::mul(&C::reduce(hash), &w), C::mul(r, &w)),
        None => ([0u8; 32], [0u8; 32]),
    };
    Case {
        category,
        name: name.into(),
        hash: *hash,
        claim: spki::<C>(point),
        proof: join(r, s),
        // A hash that is zero modulo the order (u1 = 0) is not held to an
        // answer: verify-br1 refuses what verify-r1 accepts (BearSSL's
        // muladd does not add the point at infinity). Recorded as it ends.
        valid: if C::reduce(hash) == [0u8; 32] { None } else { valid },
        compressed: point.len() == 33,
        u1,
        u2,
        action: None,
    }
}

/// ECDSA with a chosen nonce; s in the low form.
fn sign<C: Curve>(d: &B32, hash: &B32, k: &B32) -> (B32, B32) {
    let r = C::rx(k);
    let s = C::mul(&C::inv(k).unwrap(), &C::add(&C::reduce(hash), &C::mul(&r, d)));
    (r, if C::is_high(&s) { C::neg(&s) } else { s })
}

/// The key for which (rx(k), s) signs `hash`: d = (s k - z) / r. `None`
/// if there is none (d would be zero).
fn key_for<C: Curve>(k: &B32, s: &B32, hash: &B32) -> Option<B32> {
    let r = C::rx(k);
    let d = C::mul(&C::add(&C::mul(s, k), &C::neg(&C::reduce(hash))), &C::inv(&r)?);
    (d != [0u8; 32]).then_some(d)
}

/// A valid low-S signature whose verification computes u1*G + u2*Q with
/// the given u1 and u2 (u2 not zero): s = r/u2, z = u1 s, d = (s k - z)/r.
/// `None` if s would be high or the key zero: try another k.
fn craft<C: Curve>(k: &B32, u1: &B32, u2: &B32) -> Option<(B32, B32, B32, B32)> {
    let r = C::rx(k);
    let s = C::mul(&r, &C::inv(u2)?);
    if s == [0u8; 32] || C::is_high(&s) {
        return None;
    }
    let hash = C::mul(u1, &s);
    let d = key_for::<C>(k, &s, &hash)?;
    Some((d, hash, r, s))
}

fn random_valid<C: Curve>(rng: &mut Rng, category: &'static str, name: String, d: &B32, hash: &B32, compressed: bool) -> Case {
    let k = rng.scalar::<C>();
    let (r, s) = sign::<C>(d, hash, &k);
    case::<C>(category, name, hash, &C::point(d, compressed), &r, &s, Some(true))
}

fn cases<C: Curve>(rng: &mut Rng, n: usize) -> Vec<Case> {
    let mut out = Vec::new();
    let zero = [0u8; 32];

    // Random keys, random hashes; the two encodings of a key in turn
    for i in 0..n {
        let (d, hash) = (rng.scalar::<C>(), rng.b32());
        out.push(random_valid::<C>(rng, "random", format!("{i}"), &d, &hash, i % 2 == 1));
    }
    let fixed = n.min(1000);
    // One key, many hashes
    let d = rng.scalar::<C>();
    for i in 0..fixed {
        let hash = rng.b32();
        out.push(random_valid::<C>(rng, "same-key", format!("{i}"), &d, &hash, false));
    }
    // One hash, many keys
    let hash = rng.b32();
    for i in 0..fixed {
        let d = rng.scalar::<C>();
        out.push(random_valid::<C>(rng, "same-hash", format!("{i}"), &d, &hash, false));
    }
    // One key, one hash, many nonces
    for i in 0..fixed.min(200) {
        out.push(random_valid::<C>(rng, "same-key-and-hash", format!("{i}"), &d, &hash, false));
    }

    // The hash all zeros and all ones
    for (name, hash) in [("hash-00", [0u8; 32]), ("hash-ff", [0xff; 32])] {
        for i in 0..20 {
            let d = rng.scalar::<C>();
            out.push(random_valid::<C>(rng, "special", format!("{name}-{i}"), &d, &hash, i % 2 == 1));
        }
    }
    // Small keys and small nonces
    for v in [1u64, 2, 3, 0xffff_ffff] {
        let (hash, k) = (rng.b32(), rng.scalar::<C>());
        let (r, s) = sign::<C>(&small(v), &hash, &k);
        out.push(case::<C>("special", format!("key-{v}"), &hash, &C::point(&small(v), false), &r, &s, Some(true)));
        let d = rng.scalar::<C>();
        let (r, s) = sign::<C>(&d, &hash, &small(v));
        out.push(case::<C>("special", format!("nonce-{v}"), &hash, &C::point(&d, false), &r, &s, Some(true)));
    }
    // The key n-1 (Q = -G)
    {
        let (hash, k) = (rng.b32(), rng.scalar::<C>());
        let d = C::neg(&small(1));
        let (r, s) = sign::<C>(&d, &hash, &k);
        out.push(case::<C>("special", "key-n-1", &hash, &C::point(&d, false), &r, &s, Some(true)));
    }
    // r with leading zero bytes. On secp256k1 the nonce 1/2 has an r of
    // 166 bits; otherwise by trying nonces.
    {
        let (hash, d) = (rng.b32(), rng.scalar::<C>());
        let k = C::inv(&small(2)).unwrap();
        let (r, s) = sign::<C>(&d, &hash, &k);
        let zeros = r.iter().take_while(|b| **b == 0).count();
        out.push(case::<C>("special", format!("nonce-half-r-zero-bytes-{zeros}"), &hash, &C::point(&d, false), &r, &s, Some(true)));
        for want in [1usize, 2] {
            let tries = if want == 1 { 20_000 } else { 400_000 };
            for _ in 0..tries {
                let k = rng.scalar::<C>();
                if C::rx(&k)[..want].iter().all(|b| *b == 0) {
                    let (r, s) = sign::<C>(&d, &hash, &k);
                    out.push(case::<C>("special", format!("r-zero-bytes-{want}"), &hash, &C::point(&d, false), &r, &s, Some(true)));
                    break;
                }
            }
        }
    }
    // s chosen: small, with leading zero bytes, the largest low s, and high
    {
        let half = {
            // (n-1)/2 = -1/2 - ... : n is odd, so (n-1)/2 = (n-1) * 2^-1 mod n
            C::mul(&C::neg(&small(1)), &C::inv(&small(2)).unwrap())
        };
        let mut chosen: Vec<(String, B32)> = vec![
            ("s-1".into(), small(1)),
            ("s-2".into(), small(2)),
            ("s-3".into(), small(3)),
            ("s-2^64".into(), pow2(64)),
            ("s-2^128".into(), pow2(128)),
            ("s-2^192".into(), pow2(192)),
            ("s-2^247".into(), pow2(247)),
            ("s-half-order".into(), half),
            ("s-half-order-less-1".into(), C::add(&half, &C::neg(&small(1)))),
        ];
        for zeros in [1usize, 2, 4, 8, 16, 24, 31] {
            let mut s = rng.b32();
            s[..zeros].fill(0);
            s[zeros] |= 0x80;
            chosen.push((format!("s-zero-bytes-{zeros}"), s));
        }
        for (name, s) in chosen {
            assert!(!C::is_high(&s), "{name}");
            let (hash, k) = (rng.b32(), rng.scalar::<C>());
            let d = key_for::<C>(&k, &s, &hash).unwrap();
            out.push(case::<C>("special", name, &hash, &C::point(&d, false), &C::rx(&k), &s, Some(true)));
        }
    }
    // u1*G and u2*Q the same point (the addition is a doubling): d = z/r
    {
        let (hash, k) = (rng.b32(), rng.scalar::<C>());
        let d = C::mul(&C::reduce(&hash), &C::inv(&C::rx(&k)).unwrap());
        let (r, s) = sign::<C>(&d, &hash, &k);
        out.push(case::<C>("special", "u1G-equals-u2Q", &hash, &C::point(&d, false), &r, &s, Some(true)));
    }
    // u1 and u2 chosen, every pair of a list of patterns
    {
        let minus1 = C::neg(&small(1));
        let patterns: Vec<(&str, B32)> = vec![
            ("0", zero),
            ("1", small(1)),
            ("2", small(2)),
            ("n-1", minus1),
            ("n-2", C::neg(&small(2))),
            ("2^128-1", {
                let mut v = [0u8; 32];
                v[16..].fill(0xff);
                v
            }),
            ("2^128", pow2(128)),
            ("2^255", C::reduce(&pow2(255))),
            ("ff", C::reduce(&[0xff; 32])),
            ("7f", {
                let mut v = [0xff; 32];
                v[0] = 0x7f;
                C::reduce(&v)
            }),
            ("aa", C::reduce(&[0xaa; 32])),
            ("55", C::reduce(&[0x55; 32])),
            ("33", C::reduce(&[0x33; 32])),
            ("77", C::reduce(&[0x77; 32])),
            ("0f", C::reduce(&[0x0f; 32])),
        ];
        for (name1, u1) in &patterns {
            for (name2, u2) in &patterns {
                if *u2 == zero {
                    continue;
                }
                let made = (0..200).find_map(|_| craft::<C>(&rng.scalar::<C>(), u1, u2));
                let Some((d, hash, r, s)) = made else { continue };
                let compressed = rng.next() & 1 == 1;
                out.push(case::<C>("chosen-u", format!("u1={name1};u2={name2}"), &hash, &C::point(&d, compressed), &r, &s, Some(true)));
            }
        }
    }

    // What does not verify
    for i in 0..10 {
        let (d, hash, k) = (rng.scalar::<C>(), rng.b32(), rng.scalar::<C>());
        let compressed = i % 2 == 1;
        let point = C::point(&d, compressed);
        let (r, s) = sign::<C>(&d, &hash, &k);
        let mut bad = |name: &str, hash: &B32, point: &[u8], r: &B32, s: &B32, valid: Option<bool>| {
            out.push(case::<C>("invalid", format!("{name}-{i}"), hash, point, r, s, valid));
        };
        bad("wrong-key", &hash, &C::point(&rng.scalar::<C>(), compressed), &r, &s, Some(false));
        bad("wrong-hash", &rng.b32(), &point, &r, &s, Some(false));
        let mut flipped = r;
        flipped[31] ^= 1;
        bad("r-low-bit", &hash, &point, &flipped, &s, Some(false));
        let mut flipped = r;
        flipped[1] ^= 1;
        bad("r-high-bit", &hash, &point, &flipped, &s, Some(false));
        let mut flipped = s;
        flipped[31] ^= 1;
        bad("s-low-bit", &hash, &point, &r, &flipped, Some(false));
        // (may make s high: then it ends at the low-S rule)
        let mut flipped = s;
        flipped[1] ^= 1;
        bad("s-high-bit", &hash, &point, &r, &flipped, Some(false));
        bad("high-s", &hash, &point, &r, &C::neg(&s), Some(false));
        bad("r-and-s-random", &hash, &point, &rng.scalar::<C>(), &{
            let s = rng.scalar::<C>();
            if C::is_high(&s) { C::neg(&s) } else { s }
        }, Some(false));
        if i == 0 {
            bad("r-zero", &hash, &point, &zero, &s, Some(false));
            bad("s-zero", &hash, &point, &r, &zero, Some(false));
            bad("r-ff", &hash, &point, &[0xff; 32], &s, Some(false));
            bad("s-ff", &hash, &point, &r, &[0xff; 32], Some(false));
            bad("all-zero", &hash, &point, &zero, &zero, Some(false));
        }
        if i < 2 {
            let valid = case::<C>("invalid", "", &hash, &point, &r, &s, Some(false));
            let mut push = |name: &str, change: &dyn Fn(&mut Case)| {
                let mut c = valid.clone();
                c.name = format!("{name}-{i}");
                change(&mut c);
                out.push(c);
            };
            push("proof-empty", &|c| c.proof.clear());
            push("proof-63", &|c| c.proof.truncate(63));
            push("proof-65", &|c| c.proof.push(0));
            push("proof-4096", &|c| c.proof.resize(4096, 0));
            push("claim-empty", &|c| c.claim.clear());
            push("claim-truncated", &|c| c.claim.truncate(c.claim.len() - 1));
            push("claim-trailing-byte", &|c| c.claim.push(0));
            push("claim-4096", &|c| c.claim.resize(4096, 0));
            push("claim-unused-bits", &|c| {
                let at = 2 + C::ALGORITHM.len() + 2;
                c.claim[at] = 1;
            });
            push("claim-other-curve", &|c| {
                let other: &[u8] = if C::ALGORITHM == K1::ALGORITHM { R1::ALGORITHM } else { K1::ALGORITHM };
                let point = c.claim[2 + C::ALGORITHM.len() + 3..].to_vec();
                let mut claim = vec![0x30, (other.len() + 3 + point.len()) as u8];
                claim.extend_from_slice(other);
                claim.extend_from_slice(&[0x03, point.len() as u8 + 1, 0x00]);
                claim.extend_from_slice(&point);
                c.claim = claim;
            });
            push("point-prefix-hybrid", &|c| {
                let at = 2 + C::ALGORITHM.len() + 3;
                c.claim[at] = if c.claim[at] == 4 { 6 + (c.claim.last().unwrap() & 1) } else { 6 };
            });
            push("point-prefix-00", &|c| {
                let at = 2 + C::ALGORITHM.len() + 3;
                c.claim[at] = 0;
            });
            push("point-x-ff", &|c| {
                let at = 2 + C::ALGORITHM.len() + 3;
                c.claim[at + 1..at + 33].fill(0xff);
            });
            push("point-not-on-curve", &|c| {
                // Uncompressed: another y. Compressed: an x that has no y
                // is found by the service's answer, so several are tried.
                let last = c.claim.len() - 1;
                c.claim[last] ^= 1;
            });
            push("action-not-pssz", &|c| c.action = Some(("verifySys", vec![1, 2, 3])));
            push("action-empty", &|c| c.action = Some(("verifySys", Vec::new())));
            push("action-unknown-method", &|c| c.action = Some(("other", psio::to_pssz(&(c.hash, Claim::default(), c.proof.clone())))));
        }
        if compressed {
            // Compressed points whose x is on no point of the curve (half of all x)
            for j in 0..4 {
                let mut c = case::<C>("invalid", format!("compressed-x-random-{i}-{j}"), &hash, &point, &r, &s, None);
                let at = 2 + C::ALGORITHM.len() + 3;
                c.claim[at + 1..].copy_from_slice(&rng.b32());
                c.claim[at + 1] &= 0x7f;
                out.push(c);
            }
        }
    }
    out
}

// ── The chain: a genesis block with the verify services ────────────────────

/// A `transact` that accepts every call and does nothing.
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64)))
"#;

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    fn new(name: &str, metered: bool, services: &[(AccountNumber, Vec<u8>)]) -> Chain {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let cache = if metered { WasmCache::metered(16, None) } else { WasmCache::new(16, None) };
        let system_context = Rc::new(SystemContext::new(shared.clone(), cache.unwrap()));
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut chain = Chain {
            _scratch: scratch,
            system_context,
            writer,
            revision,
        };
        chain.genesis(services);
        chain
    }

    fn genesis(&mut self, verifiers: &[(AccountNumber, Vec<u8>)]) {
        let service = |name: AccountNumber, flags: u64, code: &[u8]| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code: code.to_vec(),
        };
        let mut services = vec![service(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            &wat::parse_str(TRANSACT_WAT).unwrap(),
        )];
        for (name, code) in verifiers {
            services.push(service(*name, CodeRow::IS_VERIFY, code));
        }
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&GenesisActionData {
                    memo: String::new(),
                    services,
                }),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let bc = BlockContext::new(&self.system_context, self.revision.clone(), self.writer.clone(), true).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let (trace, result) = bc.push_transaction(trx, false, true);
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
    }

    /// The block context the node verifies proofs in (`fork_db.rs`).
    fn verify_context(&self) -> Rc<BlockContext> {
        BlockContext::new_read_only(&self.system_context, self.revision.clone()).unwrap()
    }
}

const GAS: u64 = 1 << 40;

struct Run {
    gas: u64,
    error: Option<String>,
    ns: u64,
    /// The time of making the instance and of its `start`, inside `ns`
    instantiate_ns: u64,
    start_ns: u64,
}

fn action(service: AccountNumber, case: &Case) -> Action {
    match &case.action {
        Some((method, data)) => Action {
            sender: AccountNumber::default(),
            service,
            method: MethodNumber::from(*method),
            rawData: data.clone(),
        },
        None => psibase::make_verify(
            &case.hash,
            &Claim {
                service,
                rawData: case.claim.clone(),
            },
            &case.proof,
        ),
    }
}

/// `BlockContext::verify_proof_of` from the transaction context on, with
/// the fuel set if `metered`. `mode` is `DbMode::verify()`, or that with
/// the host charges of an index service.
fn run(bc: &Rc<BlockContext>, mode: DbMode, metered: bool, action: Action) -> Run {
    let began = Instant::now();
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode);
    if metered {
        tc.fuel.set(Some(GAS));
    }
    let result = tc.exec_non_trx_action(0, action);
    assert!(tc.subjective_data.borrow().is_empty());
    if result.is_err() {
        tc.set_failed();
    }
    let ns = began.elapsed().as_nanos() as u64;
    Run {
        gas: if metered { GAS - tc.fuel.get().unwrap() } else { 0 },
        error: result.err().map(|e| e.what().to_string()),
        ns,
        instantiate_ns: tc.instantiate_time.get().as_nanos() as u64,
        start_ns: tc.start_time.get().as_nanos() as u64,
    }
}

/// The action twice in one transaction context: what the second call, on
/// the instance the first left, uses. `None` if the first fails.
fn run_warm(bc: &Rc<BlockContext>, action: Action) -> Option<u64> {
    let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::verify());
    tc.exec_again(GAS, action.clone()).ok()?;
    tc.exec_again(GAS, action).ok()?;
    Some(GAS - tc.fuel.get().unwrap())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name).ok().map_or(default, |v| v.parse().unwrap())
}

fn percentile(sorted: &[u64], per_mille_10: u64) -> u64 {
    // per_mille_10: 9990 is p99.9
    let at = ((sorted.len() as u64 - 1) * per_mille_10 + 9_999) / 10_000;
    sorted[at as usize]
}

struct Measurement<'a> {
    metered: &'a Rc<BlockContext>,
    unmetered: &'a Rc<BlockContext>,
    csv: &'a mut dyn Write,
}

impl Measurement<'_> {
    fn measure<C: Curve>(&mut self, service: &str, n: usize, hill: usize, rng: &mut Rng) {
        let account: AccountNumber = service.parse().unwrap();
        let index_rules = DbMode {
            index: Some(2),
            ..DbMode::verify()
        };
        let cases = cases::<C>(rng, n);
        let detail = n.min(1000);
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        let mut random = Vec::new();
        let (mut ns_metered, mut ns_unmetered, mut ns_instantiate, mut ns_start) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut warm_differs = std::collections::BTreeMap::<i64, usize>::new();
        let mut host_differs = std::collections::BTreeMap::<i64, usize>::new();
        let mut by_error = std::collections::BTreeMap::<String, Vec<u64>>::new();
        for case in &cases {
            let act = action(account, case);
            let metered = run(self.metered, DbMode::verify(), true, act.clone());
            let unmetered = run(self.unmetered, DbMode::verify(), false, act.clone());
            assert_eq!(metered.error, unmetered.error, "{service} {} {}", case.category, case.name);
            if let Some(valid) = case.valid {
                assert_eq!(
                    metered.error.is_none(),
                    valid,
                    "{service} {} {}: {:?}",
                    case.category,
                    case.name,
                    metered.error
                );
            }
            // The other two numbers, for the first of a large category only
            let nth = seen.entry(case.category).or_default();
            *nth += 1;
            let (mut warm, mut with_host) = (None, None);
            if *nth <= detail {
                with_host = Some(run(self.metered, index_rules, true, act.clone()));
                warm = run_warm(self.metered, act.clone());
                if let Some(warm) = warm {
                    *warm_differs.entry(metered.gas as i64 - warm as i64).or_default() += 1;
                }
                let with_host = with_host.as_ref().unwrap();
                assert_eq!(with_host.error, metered.error);
                *host_differs.entry(with_host.gas as i64 - metered.gas as i64).or_default() += 1;
            }
            if metered.gas != run(self.metered, DbMode::verify(), true, act).gas {
                panic!("{service} {} {}: the same call used another amount of gas", case.category, case.name);
            }
            if case.category == "random" {
                random.push(metered.gas);
            }
            if metered.error.is_none() {
                ns_metered.push(metered.ns);
                ns_unmetered.push(unmetered.ns);
                ns_instantiate.push(unmetered.instantiate_ns);
                ns_start.push(unmetered.start_ns);
            } else if let Some(error) = &metered.error {
                by_error.entry(error.clone()).or_default().push(metered.gas);
            }
            writeln!(
                self.csv,
                "{service},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                C::NAME,
                case.category,
                case.name,
                metered.error.as_deref().unwrap_or("").replace(',', ";"),
                metered.gas,
                warm.map_or(String::new(), |g| g.to_string()),
                with_host.as_ref().map_or(String::new(), |r| r.gas.to_string()),
                metered.ns,
                unmetered.ns,
                u8::from(case.compressed),
                act_len(account, case),
                if case.proof.len() == 64 { hex(&case.proof[..32]) } else { String::new() },
                if case.proof.len() == 64 { hex(&case.proof[32..]) } else { String::new() },
                hex(&case.u1),
                hex(&case.u2),
            )
            .unwrap();
        }

        let found = self.search::<C>(service, account, hill, rng);

        random.sort_unstable();
        println!("== {service} ({}) ==", C::NAME);
        println!(
            "random valid, n={}: min {} median {} p99 {} p99.9 {} max {} distinct {}",
            random.len(),
            random[0],
            percentile(&random, 5_000),
            percentile(&random, 9_900),
            percentile(&random, 9_990),
            random[random.len() - 1],
            {
                let mut d = random.clone();
                d.dedup();
                d.len()
            }
        );
        for line in &found {
            println!("{line}");
        }
        println!("gas of a new instance less gas of the action on a kept instance (the start), value: cases {warm_differs:?}");
        println!("gas with an index service's host charges less gas without, value: cases {host_differs:?}");
        for (name, times) in [
            ("metered", &mut ns_metered),
            ("unmetered", &mut ns_unmetered),
            ("  of which making the instance (unmetered)", &mut ns_instantiate),
            ("  of which start (unmetered)", &mut ns_start),
        ] {
            times.sort_unstable();
            println!(
                "ns a valid verification, {name}: min {} median {} p90 {} max {}",
                times[0],
                percentile(times, 5_000),
                percentile(times, 9_000),
                times[times.len() - 1]
            );
        }
        println!("what fails, by the service's message: cases, least and most gas");
        for (error, gas) in &by_error {
            println!("  {:>5} {:>9} {:>9}  {error}", gas.len(), gas.iter().min().unwrap(), gas.iter().max().unwrap());
        }
    }
}

/// A scalar with a bit set every `w` bits from bit `from`, below bit `to`.
fn dense(w: usize, from: usize, to: usize) -> B32 {
    let mut out = [0u8; 32];
    let mut bit = from;
    while bit < to {
        out[31 - bit / 8] |= 1 << (bit % 8);
        bit += w;
    }
    out
}

fn flip(rng: &mut Rng, value: &mut B32, bits: usize) {
    for _ in 0..1 + rng.next() % 3 {
        let bit = (rng.next() % bits as u64) as usize;
        value[31 - bit / 8] ^= 1 << (bit % 8);
    }
}

impl Measurement<'_> {
    /// A search for the input that costs most. The verifier computes
    /// 1/s, u1 = z/s, u2 = r/s and u1*G + u2*Q; each is searched with the
    /// others held, which a signature that need not be valid allows:
    /// r = u2 s and z = u1 s for any s, u1, u2 and key. Such a call runs
    /// the whole verification and ends "signature invalid". Then valid
    /// signatures with the u1 and u2 found (their s is whatever the nonce
    /// gives) and with the s and u1 found (their u2 is).
    fn search<C: Curve>(&mut self, service: &str, account: AccountNumber, evals: usize, rng: &mut Rng) -> Vec<String> {
        let mut lines = Vec::new();
        if evals == 0 {
            return lines;
        }
        let bc = self.metered.clone();
        let mut csv_rows = Vec::<String>::new();
        let mut eval = |category: &'static str, s: &B32, u1: &B32, u2: &B32, point: &[u8]| -> u64 {
            let (hash, r) = (C::mul(u1, s), C::mul(u2, s));
            let c = case::<C>(category, "", &hash, point, &r, s, None);
            let got = run(&bc, DbMode::verify(), true, action(account, &c));
            csv_rows.push(format!(
                "{service},{},{category},,{},{},,,,,1,,{},{},{},{}",
                C::NAME,
                got.error.as_deref().map_or("", |e| e.rsplit(": ").next().unwrap()),
                got.gas,
                hex(&r),
                hex(s),
                hex(u1),
                hex(u2)
            ));
            got.gas
        };
        let u2_of = |k1: &B32, k2: &B32| C::add(k1, &C::mul(&C::SPLIT, k2));
        let low = |rng: &mut Rng| {
            let s = rng.scalar::<C>();
            if C::is_high(&s) { C::neg(&s) } else { s }
        };
        let mut point = C::point(&rng.scalar::<C>(), true);
        let mut s = low(rng);

        // What a random s, a random key cost, everything else held
        let (u1r, u2r) = (rng.scalar::<C>(), rng.scalar::<C>());
        let sweep = (evals / 8).max(1);
        let by_s: Vec<u64> = (0..sweep).map(|_| eval("sweep-s", &low(rng), &u1r, &u2r, &point)).collect();
        let by_key: Vec<u64> = (0..sweep).map(|_| eval("sweep-key", &s, &u1r, &u2r, &C::point(&rng.scalar::<C>(), true))).collect();
        let by_u1: Vec<u64> = (0..sweep).map(|_| eval("sweep-u1", &s, &rng.scalar::<C>(), &u2r, &point)).collect();
        let by_u2: Vec<u64> = (0..sweep).map(|_| eval("sweep-u2", &s, &u1r, &rng.scalar::<C>(), &point)).collect();
        for (name, gas) in [("s", &by_s), ("the key", &by_key), ("u1", &by_u1), ("u2", &by_u2)] {
            let mut sorted = gas.clone();
            sorted.sort_unstable();
            lines.push(format!(
                "only {name} varies, n={}: min {} median {} max {} (range {})",
                sorted.len(),
                sorted[0],
                percentile(&sorted, 5_000),
                sorted[sorted.len() - 1],
                sorted[sorted.len() - 1] - sorted[0]
            ));
        }

        // Patterns: a bit every w bits (the densest non-adjacent form of
        // window w), over 128 and over 256 bits, and windows that all carry
        let mut halves: Vec<B32> = Vec::new();
        let mut fulls: Vec<B32> = Vec::new();
        for w in 2..=9 {
            for from in 0..w {
                halves.push(dense(w, from, 128));
                fulls.push(C::reduce(&dense(w, from, 256)));
            }
        }
        for byte in [0x80u8, 0xff, 0xaa, 0x55, 0x11, 0x21, 0x42, 0x84] {
            let mut half = [0u8; 32];
            half[16..].fill(byte);
            halves.push(half);
            let mut carried = half;
            carried[31] |= 1;
            halves.push(carried);
            fulls.push(C::reduce(&[byte; 32]));
        }
        let mut u1s: Vec<B32> = fulls.clone();
        let mut u2s: Vec<(B32, B32)> = Vec::new();
        for h in &halves {
            u1s.push(C::add(h, &C::mul(&pow2(128), h)));
            u2s.push((*h, *h));
        }
        for f in &fulls {
            let (mut k1, mut k2) = ([0u8; 32], [0u8; 32]);
            k1[16..].copy_from_slice(&f[16..]);
            k2[16..].copy_from_slice(&f[..16]);
            u2s.push((k1, k2));
        }
        let (mut u1, mut best) = (u1r, 0u64);
        for candidate in &u1s {
            let gas = eval("search-any", &s, candidate, &u2r, &point);
            if gas > best {
                (u1, best) = (*candidate, gas);
            }
        }
        let (mut k1, mut k2) = (u2r, [0u8; 32]);
        best = 0;
        for (c1, c2) in &u2s {
            let u2 = u2_of(c1, c2);
            if u2 == [0u8; 32] {
                continue;
            }
            let gas = eval("search-any", &s, &u1, &u2, &point);
            if gas > best {
                (k1, k2, best) = (*c1, *c2, gas);
            }
        }
        lines.push(format!("search, any input: the best of the patterns {best}"));
        // u1, and u2 by its halves, a few bits at a time
        for _ in 0..evals {
            let (mut t1, mut c1, mut c2) = (u1, k1, k2);
            match rng.next() % 3 {
                0 => flip(rng, &mut t1, 256),
                1 => flip(rng, &mut c1, 129),
                _ => flip(rng, &mut c2, 129),
            }
            let (t1, u2) = (C::reduce(&t1), u2_of(&c1, &c2));
            if u2 == [0u8; 32] {
                continue;
            }
            let gas = eval("search-any", &s, &t1, &u2, &point);
            if gas >= best {
                (u1, k1, k2, best) = (t1, c1, c2, gas);
            }
        }
        let u2 = u2_of(&k1, &k2);
        lines.push(format!("search, any input: after u1 and u2 {best}"));
        // s
        for _ in 0..evals {
            let mut t = s;
            flip(rng, &mut t, 256);
            let t = C::reduce(&t);
            if t == [0u8; 32] || C::is_high(&t) {
                continue;
            }
            let gas = eval("search-any", &t, &u1, &u2, &point);
            if gas >= best {
                (s, best) = (t, gas);
            }
        }
        lines.push(format!("search, any input: after s {best}"));
        // Values of s made outside (a file of lines "service hex")
        if let Ok(path) = std::env::var("CLAIM_GAS_TRY_S") {
            let (mut tried, mut most) = (0, 0u64);
            for line in std::fs::read_to_string(path).unwrap().lines() {
                let Some((which, text)) = line.split_once(' ') else { continue };
                if which != service {
                    continue;
                }
                let mut t = [0u8; 32];
                for (i, byte) in t.iter_mut().enumerate() {
                    *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
                }
                assert!(t != [0u8; 32] && C::reduce(&t) == t && !C::is_high(&t), "{line}");
                let gas = eval("search-any", &t, &u1, &u2, &point);
                tried += 1;
                most = most.max(gas);
                if gas >= best {
                    (s, best) = (t, gas);
                }
            }
            lines.push(format!("search, any input: {tried} given values of s, the most {most}; now {best}"));
        }
        // the key
        for _ in 0..evals / 4 {
            let candidate = C::point(&rng.scalar::<C>(), true);
            let gas = eval("search-any", &s, &u1, &u2, &candidate);
            if gas > best {
                (point, best) = (candidate, gas);
            }
        }
        lines.push(format!(
            "search, any input ({} evaluations): max {best} (ends \"signature invalid\") at s={} u1={} u2={} key={}",
            3 * evals + evals / 4,
            hex(&s),
            hex(&u1),
            hex(&u2),
            hex(&point)
        ));
        drop(eval);

        // Valid signatures: u1 and u2 as found, s by the nonce; then s and
        // u1 as found, u2 by the nonce
        let mut valid_best = (0u64, String::new());
        let mut try_valid = |this: &mut Self, c: Case| {
            let got = run(&this.metered, DbMode::verify(), true, action(account, &c));
            assert_eq!(got.error, None, "{service} search");
            csv_rows.push(format!(
                "{service},{},search-valid,{},,{},,,,,1,,{},{},{},{}",
                C::NAME,
                c.name,
                got.gas,
                hex(&c.proof[..32]),
                hex(&c.proof[32..]),
                hex(&c.u1),
                hex(&c.u2)
            ));
            if got.gas > valid_best.0 {
                valid_best = (got.gas, format!("hash={} claim={} proof={}", hex(&c.hash), hex(&c.claim), hex(&c.proof)));
            }
        };
        for _ in 0..evals / 2 {
            if let Some((d, hash, r, s)) = craft::<C>(&rng.scalar::<C>(), &u1, &u2) {
                try_valid(self, case::<C>("search-valid", "u1-u2", &hash, &C::point(&d, true), &r, &s, Some(true)));
            }
        }
        for _ in 0..evals / 2 {
            let (k, hash) = (rng.scalar::<C>(), C::mul(&u1, &s));
            if let Some(d) = key_for::<C>(&k, &s, &hash) {
                try_valid(self, case::<C>("search-valid", "s-u1", &hash, &C::point(&d, true), &C::rx(&k), &s, Some(true)));
            }
        }
        lines.push(format!("search, valid signatures ({evals} tried): max {} at {}", valid_best.0, valid_best.1));
        for row in csv_rows {
            writeln!(self.csv, "{row}").unwrap();
        }
        lines
    }
}

fn act_len(account: AccountNumber, case: &Case) -> usize {
    psio::to_pssz(&action(account, case)).len()
}

#[test]
#[ignore = "a measurement: needs CLAIM_GAS_WASM_DIR"]
fn claim_verification_gas() {
    let dir = std::path::PathBuf::from(std::env::var("CLAIM_GAS_WASM_DIR").expect("CLAIM_GAS_WASM_DIR"));
    let n = env_usize("CLAIM_GAS_N", 1000);
    let hill = env_usize("CLAIM_GAS_HILL", 2000);
    let seed = env_usize("CLAIM_GAS_SEED", 1) as u64;
    let only = std::env::var("CLAIM_GAS_ONLY").ok();
    let services: Vec<(AccountNumber, Vec<u8>)> = [("verify-k1", "VerifyK1.wasm"), ("verify-r1", "VerifyR1.wasm"), ("verify-br1", "VerifyBr1.wasm")]
        .iter()
        .map(|(account, file)| (account.parse().unwrap(), std::fs::read(dir.join(file)).unwrap()))
        .collect();
    let metered = Chain::new("claim-gas-metered", true, &services);
    let unmetered = Chain::new("claim-gas-unmetered", false, &services);
    let (metered_bc, unmetered_bc) = (metered.verify_context(), unmetered.verify_context());

    let mut csv: Box<dyn Write> = match std::env::var("CLAIM_GAS_CSV") {
        Ok(path) => Box::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap())),
        Err(_) => Box::new(std::io::sink()),
    };
    writeln!(csv, "service,curve,category,name,error,gas,gas_warm,gas_idx,ns_metered,ns_unmetered,compressed,action_bytes,r,s,u1,u2").unwrap();
    let mut m = Measurement {
        metered: &metered_bc,
        unmetered: &unmetered_bc,
        csv: &mut *csv,
    };
    let wanted = |name: &str| only.as_deref().is_none_or(|only| only.split(',').any(|o| o == name));
    if wanted("verify-k1") {
        m.measure::<K1>("verify-k1", n, hill, &mut Rng(seed));
    }
    if wanted("verify-r1") {
        m.measure::<R1>("verify-r1", n, hill, &mut Rng(seed));
    }
    if wanted("verify-br1") {
        m.measure::<R1>("verify-br1", n, hill, &mut Rng(seed));
    }
    csv.flush().unwrap();
}
