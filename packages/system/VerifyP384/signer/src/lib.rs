//! The signer module of the `verify-384` key type (gofractally/psibase#2554).
//!
//! One file, `signer.wasm`, is loaded by the Vault in a browser and by the
//! command line. It is a plain wasm module with no import and no start
//! function. A loader makes a fresh instance for every call, writes the
//! inputs into memory it gets from `alloc`, and copies the result out.
//!
//! ```text
//! exports: memory
//!          alloc(len: u32) -> u32                       (0: no room; there is no free)
//!          version() -> u32                             (1)
//!          public_key(seed, seed_len) -> u64
//!          sign(seed, seed_len, txid, txid_len) -> u64
//!          public_key_of_secret(secret, secret_len) -> u64
//!          sign_with_secret(secret, secret_len, txid, txid_len) -> u64
//! result:  (ptr << 32) | len, or a refusal: ptr = 0 and len = the code
//! ```
//!
//! - seed: the 64-byte type seed of this key type. The private key is taken
//!   from it by [`secret_of_seed`].
//! - secret: the raw private key, 48 bytes big-endian, in [1, n-1] (a key
//!   file's key; the command line reads the PEM container itself).
//! - public key: the DER SubjectPublicKeyInfo with the compressed point, 72
//!   bytes, exactly as a claim carries it.
//! - proof: r || s, 96 bytes, low-S, ECDSA with SHA-384 over the 32-byte
//!   transaction id, the nonce by RFC 6979: no randomness is used.
//!
//! The seed entries make the secret and then run the secret entries' code,
//! so the two sign identically.
#![cfg_attr(target_family = "wasm", no_std)]

use p384::ecdsa::signature::Signer;
use p384::ecdsa::{Signature, SigningKey};
use p384::elliptic_curve::bigint::{Encoding, NonZero, U384, U576};
use p384::elliptic_curve::sec1::ToEncodedPoint;
use p384::elliptic_curve::Curve;
use sha2::{Digest, Sha512};

/// The interface version `version()` answers
pub const VERSION: u32 = 1;

pub const SEED_SIZE: usize = 64;
pub const TXID_SIZE: usize = 32;
pub const SECRET_SIZE: usize = 48;
pub const PUBLIC_KEY_SIZE: usize = 72;
pub const PROOF_SIZE: usize = 96;

/// Why a call was refused: the code a loader sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Refusal {
    /// The seed is not 64 bytes
    Seed = 1,
    /// The transaction id is not 32 bytes
    Txid = 2,
    /// This type cannot make a key from this seed (P-384 never answers it:
    /// every seed gives a key)
    NoKey = 3,
    /// A fault inside the module
    Internal = 4,
    /// The secret is not a private key of this type
    Secret = 5,
}

/// The first 72 bytes of SHA-512(seed || 0) || SHA-512(seed || 1): 192 bits
/// more than the group order, so that the reduction's bias is below 2^-192.
fn stream(seed: &[u8; SEED_SIZE]) -> [u8; 72] {
    let mut out = [0u8; 72];
    let mut at = 0;
    let mut counter = 0u8;
    while at < out.len() {
        let block = Sha512::new()
            .chain_update(seed)
            .chain_update([counter])
            .finalize();
        let take = core::cmp::min(block.len(), out.len() - at);
        out[at..at + take].copy_from_slice(&block[..take]);
        at += take;
        counter += 1;
    }
    out
}

/// (int_be(wide) mod (n - 1)) + 1, 48 bytes big-endian: always in [1, n-1].
pub fn reduce(wide: [u8; 72]) -> [u8; SECRET_SIZE] {
    let wide = U576::from_be_bytes(wide);
    let order = p384::NistP384::ORDER;
    let mut modulus = [0u8; 72];
    modulus[24..].copy_from_slice(&order.wrapping_sub(&U384::ONE).to_be_bytes());
    let modulus = NonZero::new(U576::from_be_bytes(modulus)).unwrap();
    let reduced = wide.rem(&modulus).wrapping_add(&U576::ONE).to_be_bytes();
    let mut secret = [0u8; SECRET_SIZE];
    secret.copy_from_slice(&reduced[24..]);
    secret
}

/// The private key of a type seed: `reduce` of the seed's stream.
pub fn secret_of_seed(seed: &[u8; SEED_SIZE]) -> [u8; SECRET_SIZE] {
    reduce(stream(seed))
}

fn signing_key(secret: &[u8]) -> Result<SigningKey, Refusal> {
    if secret.len() != SECRET_SIZE {
        return Err(Refusal::Secret);
    }
    // from_slice refuses zero and anything not below n
    SigningKey::from_slice(secret).map_err(|_| Refusal::Secret)
}

// SEQUENCE { AlgorithmIdentifier { id-ecPublicKey, secp384r1 }, BIT STRING }
// up to the point: what verify-384's `ec_point` requires before 49 bytes.
const SPKI_HEADER: [u8; 23] = [
    0x30, 0x46, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
    0x81, 0x04, 0x00, 0x22, 0x03, 0x32, 0x00,
];

/// The public key of the private key `secret`, as a claim carries it.
pub fn public_key_of_secret(secret: &[u8]) -> Result<[u8; PUBLIC_KEY_SIZE], Refusal> {
    let key = signing_key(secret)?;
    let point = key.verifying_key().as_affine().to_encoded_point(true);
    let point = point.as_bytes();
    if point.len() != PUBLIC_KEY_SIZE - SPKI_HEADER.len() {
        return Err(Refusal::Internal);
    }
    let mut out = [0u8; PUBLIC_KEY_SIZE];
    out[..SPKI_HEADER.len()].copy_from_slice(&SPKI_HEADER);
    out[SPKI_HEADER.len()..].copy_from_slice(point);
    Ok(out)
}

/// The proof of the private key `secret` over the transaction id.
pub fn sign_with_secret(secret: &[u8], txid: &[u8]) -> Result<[u8; PROOF_SIZE], Refusal> {
    let key = signing_key(secret)?;
    if txid.len() != TXID_SIZE {
        return Err(Refusal::Txid);
    }
    // SHA-384 of the id, nonce by RFC 6979
    let signature: Signature = key.try_sign(txid).map_err(|_| Refusal::Internal)?;
    // (r, n - s) is as valid as (r, s); verify-384 takes only the low one.
    let signature = signature.normalize_s().unwrap_or(signature);
    let mut out = [0u8; PROOF_SIZE];
    out.copy_from_slice(&signature.to_bytes());
    Ok(out)
}

fn seed(seed: &[u8]) -> Result<[u8; SECRET_SIZE], Refusal> {
    let seed: &[u8; SEED_SIZE] = seed.try_into().map_err(|_| Refusal::Seed)?;
    Ok(secret_of_seed(seed))
}

/// The public key of a type seed.
pub fn public_key(type_seed: &[u8]) -> Result<[u8; PUBLIC_KEY_SIZE], Refusal> {
    public_key_of_secret(&seed(type_seed)?)
}

/// The proof of a type seed's key over the transaction id.
pub fn sign(type_seed: &[u8], txid: &[u8]) -> Result<[u8; PROOF_SIZE], Refusal> {
    // The seed is judged first, then the id, whichever entry is used.
    let secret = seed(type_seed)?;
    sign_with_secret(&secret, txid)
}

/// The module's exports. An instance serves one call: `alloc` hands out a
/// fixed area and nothing is ever freed.
#[cfg(target_family = "wasm")]
mod module {
    use super::*;
    use core::ptr::addr_of_mut;

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! {
        // A trap: the loader reads it as a refusal.
        core::arch::wasm32::unreachable()
    }

    // Inputs are at most a seed and an id, a result at most a proof.
    const AREA_SIZE: usize = 1024;
    static mut AREA: [u8; AREA_SIZE] = [0; AREA_SIZE];
    static mut USED: usize = 0;

    fn take(len: usize) -> *mut u8 {
        // One thread, and no call is made while another runs.
        unsafe {
            let used = USED;
            if len > AREA_SIZE - used {
                return core::ptr::null_mut();
            }
            USED = used + len;
            (addr_of_mut!(AREA) as *mut u8).add(used)
        }
    }

    #[no_mangle]
    pub extern "C" fn alloc(len: u32) -> u32 {
        take(len as usize) as u32
    }

    #[no_mangle]
    pub extern "C" fn version() -> u32 {
        VERSION
    }

    unsafe fn input<'a>(ptr: u32, len: u32) -> &'a [u8] {
        // A range outside the memory traps when it is read.
        core::slice::from_raw_parts(ptr as usize as *const u8, len as usize)
    }

    fn output<const N: usize>(result: Result<[u8; N], Refusal>) -> u64 {
        match result {
            Ok(bytes) => {
                let ptr = take(N);
                if ptr.is_null() {
                    return Refusal::Internal as u64;
                }
                unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, N) };
                ((ptr as u64) << 32) | N as u64
            }
            Err(refusal) => refusal as u64,
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn public_key(seed: u32, seed_len: u32) -> u64 {
        output(super::public_key(input(seed, seed_len)))
    }

    #[no_mangle]
    pub unsafe extern "C" fn sign(seed: u32, seed_len: u32, txid: u32, txid_len: u32) -> u64 {
        output(super::sign(input(seed, seed_len), input(txid, txid_len)))
    }

    #[no_mangle]
    pub unsafe extern "C" fn public_key_of_secret(secret: u32, secret_len: u32) -> u64 {
        output(super::public_key_of_secret(input(secret, secret_len)))
    }

    #[no_mangle]
    pub unsafe extern "C" fn sign_with_secret(
        secret: u32,
        secret_len: u32,
        txid: u32,
        txid_len: u32,
    ) -> u64 {
        output(super::sign_with_secret(
            input(secret, secret_len),
            input(txid, txid_len),
        ))
    }
}
