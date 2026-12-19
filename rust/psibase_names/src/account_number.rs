use crate::name_encoder;

pub const MIN_ACCOUNT_NAME_LENGTH: u8 = 1;
pub const MAX_ACCOUNT_NAME_LENGTH: u8 = 24;

const CHARS: &[u8; 37] = b"-0123456789abcdefghijklmnopqrstuvwxyz";
const HASH_FLAG: u64 = 1 << 63;
const PAYLOAD_MASK: u64 = (1 << name_encoder::BITS) - 1;

const fn digit(c: u8) -> u8 {
    match c {
        b'-' => 1,
        b'0'..=b'9' => c - b'0' + 2,
        b'a'..=b'z' => c - b'a' + 12,
        _ => 0,
    }
}

pub(crate) const fn valid_base(bytes: &[u8], len: usize) -> bool {
    if len == 0 || len > MAX_ACCOUNT_NAME_LENGTH as usize || bytes[len - 1] == b'-' {
        return false;
    }
    let mut i = 0;
    while i < len {
        let c = bytes[i];
        if digit(c) == 0 || (c == b'-' && (i == 0 || bytes[i - 1] == b'-')) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether this is a canonical primary account spelling. Empty names,
/// hash literals and numbered subaccounts are never primary spellings.
pub const fn is_account_name(s: &str) -> bool {
    valid_base(s.as_bytes(), s.len())
}

/// The account row's lossless base-38 field. Zero is reserved for invalid
/// input. Digits 1..37 follow ASCII order and 0 pads to 24 places on the right.
pub const fn pack_account_name(s: &str) -> u128 {
    if !is_account_name(s) {
        return 0;
    }
    let mut value = 0u128;
    let mut i = 0;
    while i < MAX_ACCOUNT_NAME_LENGTH as usize {
        value *= 38;
        if i < s.len() {
            value += digit(s.as_bytes()[i]) as u128;
        }
        i += 1;
    }
    value
}

/// Decode a full name from the account row. Malformed values, including
/// nonzero digits after padding, yield an empty string.
pub fn unpack_account_name(mut value: u128) -> String {
    let mut bytes = [0u8; MAX_ACCOUNT_NAME_LENGTH as usize];
    let mut len = 0;
    for i in (0..bytes.len()).rev() {
        let d = (value % 38) as usize;
        value /= 38;
        if d != 0 {
            bytes[i] = CHARS[d - 1];
            if len == 0 {
                len = i + 1;
            }
        }
    }
    if value != 0 || !valid_base(&bytes, len) {
        return String::new();
    }
    String::from_utf8(bytes[..len].to_vec()).unwrap()
}

// XXH64 (xxHash, 64 bits) with seed 0: the hash of a name whose arithmetic
// code does not fit. PSIO's method codec uses the same function. It is
// written out here because the vault compiles this module stand-alone and
// the coder must be a const fn. Hash exactly the canonical base spelling.
const fn xxh64(bytes: &[u8], len: usize) -> u64 {
    const P1: u64 = 0x9e37_79b1_85eb_ca87;
    const P2: u64 = 0xc2b2_ae3d_27d4_eb4f;
    const P3: u64 = 0x1656_67b1_9e37_79f9;
    const P4: u64 = 0x85eb_ca77_c2b2_ae63;
    const P5: u64 = 0x27d4_eb2f_1656_67c5;
    const fn read(bytes: &[u8], at: usize, n: usize) -> u64 {
        let mut word = 0u64;
        let mut j = 0;
        while j < n {
            word |= (bytes[at + j] as u64) << (j * 8);
            j += 1;
        }
        word
    }
    const fn round(acc: u64, input: u64) -> u64 {
        acc.wrapping_add(input.wrapping_mul(P2))
            .rotate_left(31)
            .wrapping_mul(P1)
    }
    const fn merge(acc: u64, lane: u64) -> u64 {
        (acc ^ round(0, lane)).wrapping_mul(P1).wrapping_add(P4)
    }
    let mut i = 0;
    let mut h = if len >= 32 {
        let mut v1 = P1.wrapping_add(P2);
        let mut v2 = P2;
        let mut v3 = 0u64;
        let mut v4 = 0u64.wrapping_sub(P1);
        while i + 32 <= len {
            v1 = round(v1, read(bytes, i, 8));
            v2 = round(v2, read(bytes, i + 8, 8));
            v3 = round(v3, read(bytes, i + 16, 8));
            v4 = round(v4, read(bytes, i + 24, 8));
            i += 32;
        }
        let h = v1
            .rotate_left(1)
            .wrapping_add(v2.rotate_left(7))
            .wrapping_add(v3.rotate_left(12))
            .wrapping_add(v4.rotate_left(18));
        merge(merge(merge(merge(h, v1), v2), v3), v4)
    } else {
        P5
    };
    h = h.wrapping_add(len as u64);
    while i + 8 <= len {
        h ^= round(0, read(bytes, i, 8));
        h = h.rotate_left(27).wrapping_mul(P1).wrapping_add(P4);
        i += 8;
    }
    if i + 4 <= len {
        h ^= read(bytes, i, 4).wrapping_mul(P1);
        h = h.rotate_left(23).wrapping_mul(P2).wrapping_add(P3);
        i += 4;
    }
    while i < len {
        h ^= (bytes[i] as u64).wrapping_mul(P5);
        h = h.rotate_left(11).wrapping_mul(P1);
        i += 1;
    }
    h ^= h >> 33;
    h = h.wrapping_mul(P2);
    h ^= h >> 29;
    h = h.wrapping_mul(P3);
    h ^ (h >> 32)
}

/// XXH64 with seed 0 (for tests and tools that check this coder against a
/// reference implementation).
pub const fn account_hash(bytes: &[u8]) -> u64 {
    xxh64(bytes, bytes.len())
}

// The diagnostic form spells the entire primary (including the low zero
// byte) as "#" and 13 characters of lower-case RFC 4648 base32 (a-z, 2-7):
// the u64 big-endian, the first character its top 4 bits, each of the other
// twelve 5 bits. It is the form PSIO writes for a method number that has no
// readable name. The numbered suffix always remains outside it. An ID has
// one text form: a primary that has a spelling is never written this way,
// so the literal of an arithmetic code that decodes is refused.
const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

const fn hash_literal(bytes: &[u8], len: usize) -> Option<u64> {
    if len != 14 {
        return None;
    }
    let mut i = 1;
    let mut value = 0u64;
    while i < len {
        let d = match bytes[i] {
            b'a'..=b'z' => bytes[i] - b'a',
            b'2'..=b'7' => bytes[i] - b'2' + 26,
            _ => return None,
        };
        if i == 1 && d > 15 {
            return None;
        }
        value = (value << 5) | d as u64;
        i += 1;
    }
    if value & 255 != 0 {
        return None;
    }
    if value & HASH_FLAG == 0 && name_encoder::decode_bytes(value >> 8).is_some() {
        return None;
    }
    Some(value)
}

/// Compute the 64-bit account ID from a canonical spelling or a tagged
/// diagnostic literal, optionally followed by +1 through +255. The empty
/// sentinel and any malformed text map to zero.
pub const fn account_number_from_str(s: &str) -> u64 {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_ACCOUNT_NAME_LENGTH as usize + 4 {
        return 0;
    }
    let mut len = 0;
    while len < bytes.len() && bytes[len] != b'+' {
        len += 1;
    }
    let mut sub = 0u64;
    if len < bytes.len() {
        let mut i = len + 1;
        if i == bytes.len() || bytes[i] == b'0' {
            return 0;
        }
        while i < bytes.len() {
            if !bytes[i].is_ascii_digit() {
                return 0;
            }
            sub = sub * 10 + (bytes[i] - b'0') as u64;
            if sub > 255 {
                return 0;
            }
            i += 1;
        }
    }
    if bytes[0] == b'#' {
        // The null primary has no spelling: its subaccounts are written
        // with the literal, and the literal alone stays the null account.
        return match hash_literal(bytes, len) {
            Some(base) => base | sub,
            None => 0,
        };
    }
    if !valid_base(bytes, len) {
        return 0;
    }
    let base = match name_encoder::encode(bytes, len) {
        Some(code) => code << 8,
        None => HASH_FLAG | ((xxh64(bytes, len) & PAYLOAD_MASK) << 8),
    };
    base | sub
}

fn hash_text(base: u64) -> String {
    let mut text = String::with_capacity(18);
    text.push('#');
    text.push(BASE32[(base >> 60) as usize] as char);
    let mut shift = 60;
    while shift > 0 {
        shift -= 5;
        text.push(BASE32[((base >> shift) & 31) as usize] as char);
    }
    text
}

/// Render an ID without consulting the account table. Return its canonical
/// spelling when reversible and the "#" base32 form otherwise: for hashed IDs and
/// for an arithmetic payload that is no spelling's code. Only the null
/// sentinel is the empty string, so every other ID has text that parses back.
pub fn account_number_to_string(value: u64) -> String {
    if value == 0 {
        return String::new();
    }
    let base = value & !255;
    let mut name = match name_encoder::decode(base >> 8) {
        Some(decoded) if base & HASH_FLAG == 0 => decoded,
        _ => hash_text(base),
    };
    let sub = value & 255;
    if sub != 0 {
        name.push('+');
        name.push_str(&sub.to_string());
    }
    name
}
