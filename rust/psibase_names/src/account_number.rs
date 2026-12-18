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

// The raw SeaHash used by PSIO's method codec. It is private there, and the
// vault compiles this module stand-alone. Account names need at most three
// little-endian words. Hash exactly the canonical base spelling.
const fn seahash(bytes: &[u8], len: usize) -> u64 {
    const fn mix(mut x: u64) -> u64 {
        const P: u64 = 0x6eed_0e9d_a4d9_4a4f;
        x = x.wrapping_mul(P);
        x ^= (x >> 32) >> (x >> 60);
        x.wrapping_mul(P)
    }
    let mut state = [
        0x16f1_1fe8_9b0d_677c,
        0xb480_a793_d8e6_c86c,
        0x6fe2_e5aa_f078_ebc9,
        0x14f9_94a4_c525_9381,
    ];
    let mut i = 0;
    while i < len {
        let mut word = 0;
        let mut j = 0;
        while j < 8 && i + j < len {
            word |= (bytes[i + j] as u64) << (j * 8);
            j += 1;
        }
        state[i / 8] = mix(state[i / 8] ^ word);
        i += 8;
    }
    mix(state[0] ^ state[1] ^ state[2] ^ state[3] ^ len as u64)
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
        None => HASH_FLAG | ((seahash(bytes, len) & PAYLOAD_MASK) << 8),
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
