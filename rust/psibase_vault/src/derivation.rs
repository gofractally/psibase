//! Key derivation for passkey accounts: suite 3 (gofractally/psibase#2275,
//! section 4; gofractally/psibase#2554). The same functions, to the byte,
//! as the browser's vault page has
//! (`packages/user/Vault/ui/src/passkey/account-keys.ts` and
//! `signer-rules.ts`); both are held to one file of vectors made apart from
//! either (`packages/user/Vault/vectors/derivation-v3.json`).
//!
//! Every input is fixed-width binary; every result of `H` is 64 bytes.
//!
//! ```text
//! H(purpose, fields...) = SHA-512( u32le(3) || u8(purpose) || chainId[32] || fields... )
//!
//! The root, what everything of one person on one network is made of: 64 bytes
//!   a passkey that answers : W    = SHA-512( "psibase/vault/passkey-secret/v1\n" || answer[32] ),
//!                            `answer`: the passkey's answer to its ONE PRF input; no network is in W
//!                            root = H(1, W[64])      this network's root of the passkey
//!   a secret key, typed    : root = the 64 bytes typed, as they are
//!   a passkey's password   : root = the 64 bytes of the password, as they are (a passkey that
//!                            answers nothing works with a password of 64 random bytes)
//! A secret key is the root of ONE network, written as 128 hex characters; the secret key
//! shown for a person is their root on this network. It opens their accounts here without
//! the passkey and nothing of theirs on any other network.
//! owner seed  = H(3, root[64],      account u64le, ownerSeq  u64le)
//! active seed = H(4, ownerSeed[64], account u64le, activeSeq u64le)
//! guest seed  = H(2, root[64])
//! type seed   = H(9, seed[64], typeLabel u64le)     typeLabel: the account number of the
//!                                                   service that verifies keys of the type
//! private key = the type's own rule, from the type seed alone ([`signer`])
//!
//! The root's other uses, each the LEADING 32 BYTES of its H:
//! list locator = H(5, root)            list key     = H(6, root)
//! vault wrap   = H(7, root, account)   vault secret = H(8, root, account)
//! ```
//!
//! `account` is the account's number, not its name. Nothing here stores
//! anything, and nothing here is reached by a request of the module: a
//! terminal is handed the vault secret and the account's signing key
//! ([`crate::roots`]), not a passkey's answers.

use sha2::{Digest, Sha512};

pub const SUITE: u32 = 3;

/// The passkey's PRF input: the one input asked of it.
pub const PRF_INPUT: &str = "psibase/prf/application-key/v1";

/// What a passkey's answer is hashed with to make W ([`passkey_secret`]).
pub const PASSKEY_SECRET_LABEL: &str = "psibase/vault/passkey-secret/v1\n";

/// What each use of `H` is for.
pub mod purpose {
    pub const ROOT: u8 = 1;
    pub const GUEST: u8 = 2;
    pub const OWNER: u8 = 3;
    pub const ACTIVE: u8 = 4;
    pub const LIST_LOCATOR: u8 = 5;
    pub const LIST_KEY: u8 = 6;
    pub const VAULT_WRAP: u8 = 7;
    pub const VAULT_SECRET: u8 = 8;
    pub const TYPE_SEED: u8 = 9;
}

/// The key types: each is named by the account number of the service that
/// verifies its keys, and that number is the type's label in [`type_seed`].
/// Computed from the name, so a change of the account coding cannot leave
/// an old number here.
pub mod verifier {
    /// `verify-k1`: secp256k1.
    pub const K1: u64 = crate::account_number::account_number_from_str("verify-k1");
    /// `verify-r1`: P-256.
    pub const R1: u64 = crate::account_number::account_number_from_str("verify-r1");
    /// `verify-384`: P-384.
    pub const P384: u64 = crate::account_number::account_number_from_str("verify-384");
}

/// A passkey's secret W, a root, a seed: 64 bytes.
pub type Wide = [u8; 64];

fn h(chain_id: &[u8; 32], purpose: u8, fields: &[&[u8]]) -> Wide {
    let mut hash = Sha512::new();
    hash.update(SUITE.to_le_bytes());
    hash.update([purpose]);
    hash.update(chain_id);
    for field in fields {
        hash.update(field);
    }
    hash.finalize().into()
}

/// A use of the root that is a 32-byte secret or locator: the leading 32
/// bytes of its `H`; the rest is wiped.
fn leading32(mut wide: Wide) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&wide[..32]);
    wide.fill(0);
    out
}

/// W of a passkey's answer: the 32 bytes the passkey gave, made 64. No
/// network is in it; [`passkey_root`] is its root on one network. W is never
/// shown and never typed: a secret key is a root.
pub fn passkey_secret(answer: &[u8; 32]) -> Wide {
    let mut hash = Sha512::new();
    hash.update(PASSKEY_SECRET_LABEL.as_bytes());
    hash.update(answer);
    hash.finalize().into()
}

/// A network's root as a secret key is written: 128 small hex characters.
/// `root`: the root of the network the key is shown on (of a passkey,
/// [`passkey_root`]), never a passkey's W.
pub fn exported_secret_key(root: &Wide) -> String {
    root.iter().map(|b| format!("{b:02x}")).collect()
}

/// THE ROOT A SECRET KEY IS, as the key is typed: its 64 bytes as they are,
/// the root of the network it is typed on, with nothing hashed and no
/// network's id put to them (never the input of [`passkey_root`]). Hex
/// digits, with spaces, line ends, capitals and a leading `0x` as a person
/// pastes them; nothing where what is left is not exactly 128 hex digits.
pub fn typed_secret_key(text: &str) -> Option<Wide> {
    let text = text.trim_start();
    let text = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    let digits: Vec<u8> = text
        .chars()
        .filter_map(|c| c.to_digit(16).map(|d| d as u8))
        .collect();
    if digits.len() != 128 {
        return None;
    }
    let mut out = [0u8; 64];
    for (byte, pair) in out.iter_mut().zip(digits.chunks(2)) {
        *byte = (pair[0] << 4) | pair[1];
    }
    Some(out)
}

/// The root of a passkey on one network. `secret`: W, the passkey's answer
/// made 64 bytes ([`passkey_secret`]). A typed secret key and a passkey's
/// password do not come through here: they are roots ([`typed_secret_key`]).
pub fn passkey_root(chain_id: &[u8; 32], secret: &Wide) -> Wide {
    h(chain_id, purpose::ROOT, &[secret])
}

pub fn guest_seed(chain_id: &[u8; 32], root: &Wide) -> Wide {
    h(chain_id, purpose::GUEST, &[root])
}

pub fn owner_seed(chain_id: &[u8; 32], root: &Wide, account: u64, owner_seq: u64) -> Wide {
    h(
        chain_id,
        purpose::OWNER,
        &[root, &account.to_le_bytes(), &owner_seq.to_le_bytes()],
    )
}

pub fn active_seed(chain_id: &[u8; 32], owner_seed: &Wide, account: u64, active_seq: u64) -> Wide {
    h(
        chain_id,
        purpose::ACTIVE,
        &[
            owner_seed,
            &account.to_le_bytes(),
            &active_seq.to_le_bytes(),
        ],
    )
}

/// One seed's key of one type: `type_label` is one of [`verifier`]'s.
pub fn type_seed(chain_id: &[u8; 32], seed: &Wide, type_label: u64) -> Wide {
    h(
        chain_id,
        purpose::TYPE_SEED,
        &[seed, &type_label.to_le_bytes()],
    )
}

pub fn list_locator(chain_id: &[u8; 32], root: &Wide) -> [u8; 32] {
    leading32(h(chain_id, purpose::LIST_LOCATOR, &[root]))
}

pub fn list_key(chain_id: &[u8; 32], root: &Wide) -> [u8; 32] {
    leading32(h(chain_id, purpose::LIST_KEY, &[root]))
}

/// The key an account's vault secret is wrapped under.
pub fn vault_wrap_key(chain_id: &[u8; 32], root: &Wide, account: u64) -> [u8; 32] {
    leading32(h(
        chain_id,
        purpose::VAULT_WRAP,
        &[root, &account.to_le_bytes()],
    ))
}

/// P, the vault secret of an account from its passkey: what
/// [`crate::roots`] is handed and every app key starts from.
pub fn vault_secret(chain_id: &[u8; 32], root: &Wide, account: u64) -> [u8; 32] {
    leading32(h(
        chain_id,
        purpose::VAULT_SECRET,
        &[root, &account.to_le_bytes()],
    ))
}

/// THE IN-MODULE RULE OF EACH KEY TYPE: a private key from a TYPE SEED and
/// nothing else. Each function takes only the 64 bytes, so that it can be
/// lifted out, unchanged, into the loadable signer module of its key type:
/// nothing here knows a network, an account, a purpose or a passkey, and
/// nothing here uses a curve (an order is a number).
///
/// ```text
/// stream(n)        = the first n bytes of SHA-512(typeSeed || u8(0)) || SHA-512(typeSeed || u8(1)) || ...
/// secp256k1, P-256 : d = (int_be(stream(48)) mod (n - 1)) + 1, as 32 bytes big-endian
/// P-384            : d = (int_be(stream(72)) mod (n - 1)) + 1, as 48 bytes big-endian
/// ```
///
/// The result is never 0 and always below n: every type seed gives a
/// private key, with no counter and nothing tried again.
pub mod signer {
    use sha2::{Digest, Sha512};

    const fn unhex<const N: usize>(text: &str) -> [u8; N] {
        let text = text.as_bytes();
        assert!(text.len() == 2 * N);
        let mut out = [0u8; N];
        let mut i = 0;
        while i < 2 * N {
            let digit = match text[i] {
                c @ b'0'..=b'9' => c - b'0',
                c @ b'a'..=b'f' => c - b'a' + 10,
                _ => panic!("not hex"),
            };
            out[i / 2] = (out[i / 2] << 4) | digit;
            i += 1;
        }
        out
    }

    /// The orders of the three groups, big-endian.
    pub const SECP256K1_ORDER: [u8; 32] =
        unhex("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141");
    pub const P256_ORDER: [u8; 32] =
        unhex("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551");
    pub const P384_ORDER: [u8; 48] = unhex(
        "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
    );

    fn stream<const W: usize>(type_seed: &[u8; 64]) -> [u8; W] {
        let mut out = [0u8; W];
        for (i, chunk) in out.chunks_mut(64).enumerate() {
            let mut hash = Sha512::new();
            hash.update(type_seed);
            hash.update([i as u8]);
            let mut block: [u8; 64] = hash.finalize().into();
            chunk.copy_from_slice(&block[..chunk.len()]);
            block.fill(0);
        }
        out
    }

    /// `wide` (big-endian, as long as it likes) as a private key of a group
    /// of order `order`: (wide mod (order - 1)) + 1, big-endian. Never 0,
    /// always below the order. One bit at a time, with no branch on the
    /// bits: r = 2r + bit, less (order - 1) where that is not below it.
    pub fn reduce_wide<const N: usize>(wide: &[u8], order: &[u8; N]) -> [u8; N] {
        // m = order - 1 (an order is odd: the last byte takes it).
        let mut m = *order;
        m[N - 1] -= 1;
        let mut r = [0u8; N];
        for byte in wide {
            for bit in (0..8).rev() {
                let mut carry = (byte >> bit) & 1;
                for limb in r.iter_mut().rev() {
                    let doubled = (u16::from(*limb) << 1) | u16::from(carry);
                    *limb = doubled as u8;
                    carry = (doubled >> 8) as u8;
                }
                let mut less = [0u8; N];
                let mut borrow = 0u8;
                for i in (0..N).rev() {
                    let (first, under) = r[i].overflowing_sub(m[i]);
                    let (second, under_again) = first.overflowing_sub(borrow);
                    less[i] = second;
                    borrow = u8::from(under | under_again);
                }
                // (2r + bit) - m is taken where 2r + bit is not below m:
                // it ran over N bytes, or the subtraction did not borrow.
                let take = 0u8.wrapping_sub(carry | (1 - borrow));
                for i in 0..N {
                    r[i] = (less[i] & take) | (r[i] & !take);
                }
            }
        }
        // r <= order - 2, so r + 1 does not run over.
        let mut carry = 1u8;
        for limb in r.iter_mut().rev() {
            let (sum, over) = limb.overflowing_add(carry);
            *limb = sum;
            carry = u8::from(over);
        }
        r
    }

    /// secp256k1 (the `verify-k1` service's keys): 32 bytes.
    pub fn secp256k1_private_key(type_seed: &[u8; 64]) -> [u8; 32] {
        let mut wide: [u8; 48] = stream(type_seed);
        let key = reduce_wide(&wide, &SECP256K1_ORDER);
        wide.fill(0);
        key
    }

    /// P-256 (the `verify-r1` service's keys): 32 bytes.
    pub fn p256_private_key(type_seed: &[u8; 64]) -> [u8; 32] {
        let mut wide: [u8; 48] = stream(type_seed);
        let key = reduce_wide(&wide, &P256_ORDER);
        wide.fill(0);
        key
    }

    /// P-384 (the `verify-384` service's keys): 48 bytes.
    pub fn p384_private_key(type_seed: &[u8; 64]) -> [u8; 48] {
        let mut wide: [u8; 72] = stream(type_seed);
        let key = reduce_wide(&wide, &P384_ORDER);
        wide.fill(0);
        key
    }
}

/// The secp256k1 private key of a seed: its type seed under
/// [`verifier::K1`], by that type's rule. What an account's owner and
/// active keys and the guest key are today.
pub fn k1_private_key(chain_id: &[u8; 32], seed: &Wide) -> [u8; 32] {
    let mut typed = type_seed(chain_id, seed, verifier::K1);
    let key = signer::secp256k1_private_key(&typed);
    typed.fill(0);
    key
}
