//! A PUBLIC KEY AS A PERSON HANDS ONE OVER: its text, the bytes the text
//! holds, and which kind of key the bytes are. For `new_account`, which
//! sends a key's bytes to the chain and must first know that they are a
//! key.
//!
//! WHY THIS IS HERE. The chain's library tells a key's kind from its bytes
//! (`psibase::verifier::key_type`), and the older plugin compares keys
//! with the two curves' own libraries. This module links neither: it is
//! built for wasm32-unknown-unknown with no chain crate in it, and none of
//! the crates it links reads a key. So the same small rule is written
//! here, for the two kinds of key an account is made on from here, and it
//! is held to its own tests (`tests/key.rs`).
//!
//! THE BYTES OF A KEY are a DER SubjectPublicKeyInfo, and for a key on a
//! named curve they are FIXED but for the point:
//!
//! ```text
//! 30 LL                     SEQUENCE, LL bytes follow
//!    30 .. 06 07 .. 06 ..   AlgorithmIdentifier { id-ecPublicKey, curve }
//!    03 MM 00               BIT STRING, MM bytes follow, no unused bits
//!       the point           04 X Y (65 bytes), or 02/03 X (33 bytes)
//! ```
//!
//! Every length fits one byte. Nothing else that a DER reader would let
//! pass is a key here: no byte after the point, no unused bits, no other
//! spelling of a length or of the curve's name. That is the chain's own
//! rule for these two curves (`psibase::verifier::ec_point`), with ONE
//! thing more: the point's first byte must be the one its length has (04
//! for 65 bytes, 02 or 03 for 33). The chain's rule lets that byte be
//! anything and leaves the point to the key's checker, which refuses
//! what is no point (the library says so of the mixed form, 06 and 07):
//! the chain would store such a key, and an account on it could never
//! sign in. WHETHER THE POINT IS ON THE CURVE is not looked at, here or
//! by the chain when it stores a key: that needs the curve's arithmetic.
//!
//! P-384, which the chain's library also knows, is not one of the two:
//! what makes accounts here takes the keys `psicl key public` prints.

/// The kinds of key an account is made on from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyType {
    /// P-256 (secp256r1, prime256v1).
    P256,
    /// secp256k1.
    Secp256k1,
}

/// `AlgorithmIdentifier { id-ecPublicKey, prime256v1 }`, in DER.
const P256_ALGORITHM: [u8; 21] = [
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];
/// `AlgorithmIdentifier { id-ecPublicKey, secp256k1 }`, in DER.
const K1_ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];

/// How many bytes a coordinate of a point is, on either curve.
const COORDINATE: usize = 32;
/// A point written whole: 04, X, Y.
const WHOLE: usize = 1 + 2 * COORDINATE;
/// A point written short: 02 (Y is even) or 03 (Y is odd), X.
const SHORT: usize = 1 + COORDINATE;

impl KeyType {
    pub const ALL: [KeyType; 2] = [KeyType::P256, KeyType::Secp256k1];

    fn algorithm(self) -> &'static [u8] {
        match self {
            KeyType::P256 => &P256_ALGORITHM,
            KeyType::Secp256k1 => &K1_ALGORITHM,
        }
    }

    /// Where the point starts in a key of this kind: after the outer
    /// SEQUENCE's two bytes, the algorithm, and the BIT STRING's two bytes
    /// and its count of unused bits.
    fn head(self) -> usize {
        2 + self.algorithm().len() + 3
    }
}

/// Whether `spki` is, exactly, the SubjectPublicKeyInfo of a key of
/// `kind`: see the head of this file.
fn is_key_of(spki: &[u8], kind: KeyType) -> bool {
    let algorithm = kind.algorithm();
    let head = kind.head();
    let Some(point) = spki.get(head..) else {
        return false;
    };
    let formed = match (point.len(), point.first()) {
        (WHOLE, Some(0x04)) => true,
        (SHORT, Some(0x02 | 0x03)) => true,
        _ => false,
    };
    formed
        && spki[0] == 0x30
        && usize::from(spki[1]) == spki.len() - 2
        && spki[2..2 + algorithm.len()] == *algorithm
        && spki[head - 3] == 0x03
        && usize::from(spki[head - 2]) == point.len() + 1
        && spki[head - 1] == 0x00
}

/// The kind of the key whose SubjectPublicKeyInfo is exactly `spki`. None:
/// the bytes are no key of the two kinds (a key of another kind, a key cut
/// short or with something after it, a point in a form no checker takes).
pub fn key_type(spki: &[u8]) -> Option<KeyType> {
    KeyType::ALL.into_iter().find(|kind| is_key_of(spki, *kind))
}

/// A public key of one of the two kinds, with the bytes it was read from.
///
/// Two of these are compared as KEYS ([`PublicKey::same_key`]), never as
/// bytes, so the type has no `==`: one key has two spellings.
#[derive(Debug, Clone)]
pub struct PublicKey {
    spki: Vec<u8>,
    kind: KeyType,
}

impl PublicKey {
    /// The key whose SubjectPublicKeyInfo is exactly `spki`; none: see
    /// [`key_type`].
    pub fn of_spki(spki: Vec<u8>) -> Option<PublicKey> {
        key_type(&spki).map(|kind| PublicKey { spki, kind })
    }

    /// The key's bytes, as they were given: what the chain is sent.
    pub fn spki(&self) -> &[u8] {
        &self.spki
    }

    /// The same, owned.
    pub fn into_spki(self) -> Vec<u8> {
        self.spki
    }

    pub fn kind(&self) -> KeyType {
        self.kind
    }

    /// The point's X, and whether its Y is odd: what says which point of
    /// the curve it is, in either spelling. Written whole, Y is there and
    /// its last byte says it; written short, the first byte does.
    fn x_and_parity(&self) -> (&[u8], bool) {
        let point = &self.spki[self.kind.head()..];
        let odd = match point.len() {
            WHOLE => point[WHOLE - 1] & 1 == 1,
            _ => point[0] == 0x03,
        };
        (&point[1..1 + COORDINATE], odd)
    }

    /// WHETHER TWO KEYS ARE ONE KEY: the same point of the same curve,
    /// whether each is written whole or short. A curve has two points
    /// with a given X, and their Y differ in whether they are odd, so X
    /// and that say which point it is: no arithmetic is needed. (For bytes
    /// that are a point of the curve. Two that are none are compared the
    /// same way, and the chain is sent neither as the other.)
    pub fn same_key(&self, other: &PublicKey) -> bool {
        self.kind == other.kind && self.x_and_parity() == other.x_and_parity()
    }
}

/// Why a text is no public key of the two kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoKey {
    /// It is not a block from `-----BEGIN PUBLIC KEY-----` to
    /// `-----END PUBLIC KEY-----`.
    NoBlock,
    /// It is such a block, and what is inside is not base64.
    NotBase64,
    /// It is such a block of base64, and the bytes are no P-256 and no
    /// secp256k1 key: a key of another kind, or no key.
    OtherKind,
}

const BEGIN: &str = "-----BEGIN PUBLIC KEY-----";
const END: &str = "-----END PUBLIC KEY-----";

/// The white space a key's text may have anywhere around the block and
/// inside it: what the chain's library skips when it reads a key's text.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// The bytes base64 `text` says, white space skipped. RFC 4648's own
/// alphabet, padded to a multiple of four characters, and nothing loose:
/// padding only at the end, and no bits left over that are not zero. So
/// one text says one string of bytes and no other text says the same.
fn base64(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text
        .bytes()
        .filter(|byte| !is_space(char::from(*byte)))
        .collect();
    if digits.len() % 4 != 0 {
        return None;
    }
    let padding = digits
        .iter()
        .rev()
        .take(2)
        .take_while(|digit| **digit == b'=')
        .count();
    let mut bytes = Vec::with_capacity(digits.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0u32);
    for digit in &digits[..digits.len() - padding] {
        let value = match digit {
            b'A'..=b'Z' => digit - b'A',
            b'a'..=b'z' => digit - b'a' + 26,
            b'0'..=b'9' => digit - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    (bits == 0).then_some(bytes)
}

/// THE KEY A TEXT SAYS: the text `psicl key public <name>` prints, a PEM
/// block from `-----BEGIN PUBLIC KEY-----` to `-----END PUBLIC KEY-----`
/// with the base64 of a key's bytes inside.
///
/// White space and line breaks do not matter, around the block or anywhere
/// inside it: a text that came in a JSON string, was pasted on one line,
/// or has another system's line ends is the same key. The two frame lines
/// are as they are printed. Anything before the block or after it makes
/// the text no key: nothing is searched for a block.
pub fn of_pem(text: &str) -> Result<PublicKey, NoKey> {
    let inside = text
        .trim_matches(is_space)
        .strip_prefix(BEGIN)
        .and_then(|rest| rest.strip_suffix(END))
        .ok_or(NoKey::NoBlock)?;
    let spki = base64(inside).ok_or(NoKey::NotBase64)?;
    PublicKey::of_spki(spki).ok_or(NoKey::OtherKind)
}
