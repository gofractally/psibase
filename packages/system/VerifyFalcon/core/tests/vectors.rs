//! `verify_falcon_core` against the known answers of the library's authors
//! (tests/data/SOURCES.md) and against signatures made here with keys from
//! fixed seeds.

use fn_dsa_comm::shake::{SHA3_256, SHAKE256};
use fn_dsa_comm::{CryptoRng, RngCore, RngError};
use fn_dsa_kgen::{KeyPairGenerator, KeyPairGeneratorStandard, KeyPairGeneratorWeak};
use fn_dsa_sign::{
    sign_key_size, signature_size, vrfy_key_size, SigningKey, SigningKeyStandard, SigningKeyWeak,
    DOMAIN_NONE, HASH_ID_RAW, HASH_ID_SHA3_256,
};
use fn_dsa_vrfy::{compute_mu, hashed_vrfykey_from_vrfykey, DomainContext};
use verify_falcon_core::{verify, verify_message, Error, KEY_SIZE, PROOF_SIZE};

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn data(file: &str) -> String {
    let path = format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// The verifier crate's own known answer for degree 512.
#[test]
fn the_verifiers_known_answer() {
    let text = data("fn_dsa_vrfy_kat_512.txt");
    let field = |name: &str| {
        let line = text
            .lines()
            .find(|line| line.starts_with(&format!("{name} = ")))
            .unwrap();
        hex(&line[name.len() + 3..])
    };
    let (vk, mu, sig) = (field("vk"), field("mu"), field("sig"));
    assert_eq!((vk.len(), sig.len()), (KEY_SIZE, PROOF_SIZE));
    // The file's message representative is the one of this message and
    // context, not pre-hashed: what the verifier here computes.
    assert_eq!(
        compute_mu(
            &hashed_vrfykey_from_vrfykey(&vk),
            &DomainContext(b"context"),
            &HASH_ID_RAW,
            b"message"
        )[..],
        mu[..]
    );
    assert_eq!(verify_message(&vk, b"context", b"message", &sig), Ok(()));
    let refused = Err(Error::InvalidSignature);
    assert_eq!(verify_message(&vk, b"", b"message", &sig), refused);
    assert_eq!(verify_message(&vk, b"contex", b"tmessage", &sig), refused);
    assert_eq!(verify_message(&vk, b"context", b"messagf", &sig), refused);
    assert_eq!(verify_message(&vk, b"context", b"", &sig), refused);
}

/// Answers with the bytes it was made with, as the library's test does.
struct Fixed<'a>(&'a [u8]);
impl CryptoRng for Fixed<'_> {}
impl RngCore for Fixed<'_> {
    fn next_u32(&mut self) -> u32 {
        unimplemented!()
    }
    fn next_u64(&mut self) -> u64 {
        unimplemented!()
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        let (now, rest) = self.0.split_at(dest.len());
        dest.copy_from_slice(now);
        self.0 = rest;
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RngError> {
        self.fill_bytes(dest);
        Ok(())
    }
}

/// The ten vectors of the library for degree 512: each key pair and
/// signature is made here as the library's test makes it, is the library's
/// (its hash is the published one), and is then given to this verifier.
/// The vectors with an even number sign the message itself: accepted. The
/// odd ones sign its SHA3-256 hash, declared as such ("HashFN-DSA"), which
/// this verifier never accepts.
#[test]
fn the_librarys_known_answers_for_degree_512() {
    let text = data("fn_dsa_kat_logn9.txt");
    let expected: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(expected.len(), 10);
    let (mut accepted, mut refused) = (0, 0);
    for (j, expected) in expected.iter().enumerate() {
        let mut seed_kgen = [0u8; 32];
        let mut seed_sign = [0u8; 40];
        let mut sh = SHAKE256::new();
        sh.inject(&[9, j as u8, 0, 0, 0]);
        sh.flip();
        sh.extract(&mut seed_kgen);
        sh.extract(&mut seed_sign);

        let mut sk = [0u8; sign_key_size(9)];
        let mut vk = [0u8; vrfy_key_size(9)];
        let mut sig = [0u8; signature_size(9)];
        KeyPairGeneratorStandard::default().keygen(9, &mut Fixed(&seed_kgen), &mut sk, &mut vk);
        let mut signing = SigningKeyStandard::decode(&sk).unwrap();
        let domain = DomainContext(b"domain");
        let mut hash = SHA3_256::new();
        hash.update(&b"message"[..]);
        let hashed = hash.digest();
        let mut rng = Fixed(&seed_sign);
        if j % 2 == 0 {
            signing.sign(&mut rng, &domain, &HASH_ID_RAW, b"message", &mut sig);
        } else {
            signing.sign(&mut rng, &domain, &HASH_ID_SHA3_256, &hashed, &mut sig);
        }

        let mut hash = SHA3_256::new();
        hash.update(&sk);
        hash.update(&vk);
        hash.update(&sig);
        assert_eq!(hash.digest()[..], hex(expected)[..], "vector {j}");

        let result = verify_message(&vk, b"domain", b"message", &sig);
        if j % 2 == 0 {
            assert_eq!(result, Ok(()), "vector {j}");
            assert_eq!(
                verify_message(&vk, b"", b"message", &sig),
                Err(Error::InvalidSignature)
            );
            accepted += 1;
        } else {
            assert_eq!(result, Err(Error::InvalidSignature), "vector {j}");
            assert_eq!(
                verify_message(&vk, b"domain", &hashed, &sig),
                Err(Error::InvalidSignature),
                "vector {j}"
            );
            refused += 1;
        }
    }
    assert_eq!((accepted, refused), (5, 5));
}

// ---------------------------------------------------------------------
// Signatures made here: a key from a fixed seed, over a 32-byte id.

const ID: [u8; 32] = [0x5a; 32];

/// SHAKE256 of a seed
struct Seeded(SHAKE256);
impl Seeded {
    fn new(seed: &[u8]) -> Seeded {
        let mut sh = SHAKE256::new();
        sh.inject(seed);
        sh.flip();
        Seeded(sh)
    }
}
impl CryptoRng for Seeded {}
impl RngCore for Seeded {
    fn next_u32(&mut self) -> u32 {
        unimplemented!()
    }
    fn next_u64(&mut self) -> u64 {
        unimplemented!()
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        self.0.extract(dest);
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RngError> {
        self.fill_bytes(dest);
        Ok(())
    }
}

/// A key of degree 2^logn from `seed`, and its signature over `message`
/// with the empty context, not pre-hashed
fn signed(logn: u32, seed: &[u8], message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut rng = Seeded::new(seed);
    let mut sk = vec![0u8; sign_key_size(logn)];
    let mut vk = vec![0u8; vrfy_key_size(logn)];
    let mut sig = vec![0u8; signature_size(logn)];
    if logn >= 9 {
        KeyPairGeneratorStandard::default().keygen(logn, &mut rng, &mut sk, &mut vk);
        let mut signing = SigningKeyStandard::decode(&sk).unwrap();
        signing
            .sign(&mut rng, &DOMAIN_NONE, &HASH_ID_RAW, message, &mut sig)
            .unwrap();
    } else {
        KeyPairGeneratorWeak::default().keygen(logn, &mut rng, &mut sk, &mut vk);
        let mut signing = SigningKeyWeak::decode(&sk).unwrap();
        signing
            .sign(&mut rng, &DOMAIN_NONE, &HASH_ID_RAW, message, &mut sig)
            .unwrap();
    }
    (vk, sig)
}

#[test]
fn a_signature_over_the_id_and_every_single_bit_changed() {
    let (key, proof) = signed(9, b"verify-fn5 test key", &ID);
    assert_eq!((key.len(), proof.len()), (897, 666));
    assert_eq!(verify(&key, &ID, &proof), Ok(()));

    for bit in 0..256 {
        let mut id = ID;
        id[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(verify(&key, &id, &proof), Err(Error::InvalidSignature));
    }
    // (the last bytes of a signature are padding, which has to be zero)
    assert_eq!(proof[665], 0);
    for bit in 0..proof.len() * 8 {
        let mut changed = proof.clone();
        changed[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            verify(&key, &ID, &changed),
            Err(Error::InvalidSignature),
            "bit {bit} of the proof"
        );
    }
    for bit in 0..key.len() * 8 {
        let mut changed = key.clone();
        changed[bit / 8] ^= 1 << (bit % 8);
        assert!(
            verify(&changed, &ID, &proof).is_err(),
            "bit {bit} of the key"
        );
    }
}

#[test]
fn another_keys_signature_and_another_message() {
    let (key, proof) = signed(9, b"verify-fn5 test key", &ID);
    let (other_key, other_proof) = signed(9, b"another key", &ID);
    assert_eq!(verify(&other_key, &ID, &other_proof), Ok(()));
    let refused = Err(Error::InvalidSignature);
    assert_eq!(verify(&key, &ID, &other_proof), refused);
    assert_eq!(verify(&other_key, &ID, &proof), refused);
    // The id is the whole message: not a prefix of it, and not with a context
    let (_, longer) = signed(9, b"verify-fn5 test key", &[0x5a; 33]);
    assert_eq!(verify(&key, &ID, &longer), refused);
    assert_eq!(verify_message(&key, b"", &[0x5a; 33], &longer), Ok(()));
    assert_eq!(verify_message(&key, b"x", &ID, &proof), refused);
    assert_eq!(verify_message(&key, b"\0", &ID, &proof), refused);
    // A context longer than the scheme has is refused, not a panic
    assert_eq!(verify_message(&key, &[0; 256], &ID, &proof), refused);
}

#[test]
fn proofs_and_keys_of_every_wrong_length() {
    let (key, proof) = signed(9, b"verify-fn5 test key", &ID);
    for length in 0..proof.len() {
        assert_eq!(
            verify(&key, &ID, &proof[..length]),
            Err(Error::InvalidSignature)
        );
    }
    for extra in [1, 2, 614, 5000] {
        let mut long = proof.clone();
        long.resize(proof.len() + extra, 0);
        assert_eq!(verify(&key, &ID, &long), Err(Error::InvalidSignature));
    }
    for length in 0..key.len() {
        assert_eq!(
            verify(&key[..length], &ID, &proof),
            Err(Error::UnsupportedKey)
        );
    }
    for extra in [1, 2, 896, 5000] {
        let mut long = key.clone();
        long.resize(key.len() + extra, 0);
        assert_eq!(verify(&long, &ID, &proof), Err(Error::UnsupportedKey));
    }
}

/// Degree 512 only: a key and signature of FN-DSA-1024, valid as such, and
/// of the library's test degrees are refused, in their own lengths and cut
/// or padded to this degree's.
#[test]
fn other_degrees_are_refused() {
    let (key, proof) = signed(9, b"verify-fn5 test key", &ID);
    for logn in [10, 8, 2] {
        let (other_key, other_proof) = signed(logn, b"another degree", &ID);
        assert_eq!(other_key[0], logn as u8);
        assert_eq!(
            verify(&other_key, &ID, &other_proof),
            Err(Error::InvalidSignature)
        );
        assert_eq!(
            verify(&other_key, &ID, &proof),
            Err(Error::UnsupportedKey),
            "degree 2^{logn}"
        );
        assert_eq!(
            verify(&key, &ID, &other_proof),
            Err(Error::InvalidSignature)
        );
        let mut resized = other_key.clone();
        resized.resize(KEY_SIZE, 0);
        assert_eq!(verify(&resized, &ID, &proof), Err(Error::UnsupportedKey));
        let mut resized = other_proof.clone();
        resized.resize(PROOF_SIZE, 0);
        assert_eq!(verify(&key, &ID, &resized), Err(Error::InvalidSignature));
    }
    // The first byte of the key and of the signature say the degree
    for header in [0x00, 0x08, 0x0a, 0x19, 0x89, 0xff] {
        let mut changed = key.clone();
        changed[0] = header;
        assert_eq!(verify(&changed, &ID, &proof), Err(Error::UnsupportedKey));
    }
    for header in [0x00, 0x09, 0x29, 0x38, 0x3a, 0xb9] {
        let mut changed = proof.clone();
        changed[0] = header;
        assert_eq!(verify(&key, &ID, &changed), Err(Error::InvalidSignature));
    }
}

/// A coefficient of a key is 14 bits (packed from the low bits up) and has
/// to be below the modulus, 12289.
#[test]
fn a_key_with_a_coefficient_not_below_the_modulus() {
    let (key, proof) = signed(9, b"verify-fn5 test key", &ID);
    // The key with this first coefficient: the 14 bits after the header byte
    let with_first = |first: u16| {
        let mut changed = key.clone();
        changed[1] = first as u8;
        changed[2] = (changed[2] & 0xc0) | (first >> 8) as u8;
        changed
    };
    let own = key[1] as u16 | ((key[2] & 0x3f) as u16) << 8;
    assert_eq!(with_first(own), key);
    for first in [12289, 12290, 16383] {
        assert_eq!(
            verify(&with_first(first), &ID, &proof),
            Err(Error::InvalidKey),
            "{first}"
        );
    }
    // The largest coefficient makes a key, though not this one
    assert_ne!(own, 12288);
    assert_eq!(
        verify(&with_first(12288), &ID, &proof),
        Err(Error::InvalidSignature)
    );
}
