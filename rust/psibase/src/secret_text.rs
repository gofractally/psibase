//! 32 secret bytes as one line of text that a person copies, reads out or
//! types: a request's secret, a code that is handed over. Never hex.
//!
//! ```text
//! base58( kind || secret[32] || check[4] )
//! ```
//!
//! - kind is ONE BYTE that says what the secret is a secret OF. Every kind
//!   in use has a line in [`KINDS`], and no byte is there twice: so a
//!   reader that is handed the text of another kind does not take it for
//!   its own, and can say what it is.
//! - check is the first four bytes of SHA-256(SHA-256(kind || secret)): a
//!   wrong or missing character is refused, not acted on.
//! - The alphabet is Bitcoin's base58 (no `0`, `O`, `I`, `l`), as `wif.rs`
//!   has it.
//!
//! It is always 51 characters, and a kind's texts all begin with the same
//! character (see [`KINDS`]); as hex the same would be 64 with no check.
//!
//! THIS IS THE FORM OF A PRIVATE KEY IN BITCOIN'S WALLET IMPORT FORMAT
//! (`wif.rs`) with another first byte, on purpose: a WIF is the kind 0x80
//! (or 0xEF), and the bytes that wallets take for a key are in the table
//! as keys. So [`secret_from_text`] handed a private key says "this is a
//! private key" ([`NotIt::Is`]) instead of using it as a secret, and a
//! tool that reads WIF refuses a secret of any kind here. (A WIF may carry
//! one byte more, 0x01 before the check, for the compressed public key:
//! that form is recognised too. Nothing here reads a key's value; `wif.rs`
//! does that.)
//!
//! THE RULES OF THE TABLE.
//! - A byte is added to [`KINDS`] in the SAME COMMIT that first uses it,
//!   with its owner and what it is a secret of.
//! - NO BYTE THAT A WALLET FORMAT IN WIDE USE TAKES FOR A PRIVATE KEY IS
//!   GIVEN TO A SECRET. Checked, 22 December 2026, against the Bitcoin
//!   wiki's list of address prefixes and the wallets' own tables: Bitcoin
//!   0x80 (Bitcoin Cash and Zcash's transparent keys take the same),
//!   Bitcoin's test networks 0xEF, Litecoin 0xB0, Dogecoin 0x9E, Dash
//!   0xCC. Each is 0x80 or above (by custom, an address's byte plus 0x80),
//!   so A SECRET'S BYTE IS BELOW 0x80.
//! - A SECRET'S BYTE IS NOT BELOW 0x1E, because only from 0x1E up is every
//!   text 51 characters whatever the secret: 0x01 to 0x1C give 50, 0x1D
//!   gives 50 or 51 by the secret, and 0x00 a text that begins with `1`s.
//!   And a kind's texts BEGIN WITH ONE CHARACTER THAT NO KEY BEGINS WITH:
//!   that leaves `2` (0x1E to 0x3A), `3` (0x3C to 0x58) and `4` (0x5A to
//!   0x76). Left alone: 0x3B, 0x59 and 0x77, whose texts begin with one of
//!   two characters by the secret, and 0x78 to 0x7F, whose texts begin
//!   with `5` as a Bitcoin key's does.
//! - The tests hold all of it for every line, and that no byte is listed
//!   twice.
//! - WHAT IS REFUSED IS NEVER REPEATED: a refusal ([`NotIt`]) carries
//!   nothing of the text, so nothing that prints one, in a message or a
//!   log, can show a private key or a secret.
//!
//! This file needs `sha2` and nothing else, so a crate that cannot link
//! `psibase` (a terminal view, a client plugin) takes it by path, as
//! `psibase_vault` takes `wif.rs`.
//!
//! The vectors are `libraries/psibase/common/tests/secret-text-vectors.json`,
//! written by `secret-text-vectors.py` beside them, which shares no code
//! with this file.

use sha2::{Digest, Sha256};

const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// kind, secret, check
const BYTES: usize = 1 + 32 + 4;
/// The length of every text of this form whose kind is in [`KINDS`]
pub const TEXT: usize = 51;
/// The longest text that is read at all: a WIF with its flag byte is 52
const MAX_TEXT: usize = 52;

/// One kind of secret that is written in this form
#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    /// The first byte under the base58
    pub byte: u8,
    /// Who chose the byte and reads the text
    pub owner: &'static str,
    /// What the 32 bytes are, as a person is told: "this is ..."
    pub what: &'static str,
    /// Whether it is a private key of a wallet format. A key is listed so
    /// that it is KNOWN and refused by name; nothing here writes one.
    pub key: bool,
    /// The character every text of this kind begins with (a key with the
    /// flag for its compressed public key is a character longer and begins
    /// with another: that is not this one)
    pub first: char,
}

/// A Favor request's secret: whoever holds it may use the request
pub const FAVOR_REQUEST: u8 = 0x46;
/// A private key in Bitcoin's wallet import format
pub const WIF_MAINNET: u8 = 0x80;
/// A private key in Bitcoin's wallet import format, of a test network
pub const WIF_TESTNET: u8 = 0xef;

/// EVERY KIND IN USE, and every byte a wallet takes for a key (see the
/// rules of the table at the head of this file).
pub const KINDS: &[Kind] = &[
    Kind {
        byte: FAVOR_REQUEST,
        owner: "Favor",
        what: "the secret of a request in Favor",
        key: false,
        first: '3',
    },
    Kind {
        byte: WIF_MAINNET,
        owner: "Bitcoin's wallet import format (psibase/wif.hpp)",
        what: "a private key",
        key: true,
        first: '5',
    },
    Kind {
        byte: WIF_TESTNET,
        owner: "Bitcoin's wallet import format, test networks (psibase/wif.hpp)",
        what: "a private key",
        key: true,
        first: '9',
    },
    Kind {
        byte: 0xb0,
        owner: "Litecoin's wallets",
        what: "a private key",
        key: true,
        first: '6',
    },
    Kind {
        byte: 0x9e,
        owner: "Dogecoin's wallets",
        what: "a private key",
        key: true,
        first: '6',
    },
    Kind {
        byte: 0xcc,
        owner: "Dash's wallets",
        what: "a private key",
        key: true,
        first: '7',
    },
];

/// The line of [`KINDS`] for a byte, if it has one
pub fn kind(byte: u8) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.byte == byte)
}

/// Why a text is not the secret that was asked for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotIt {
    /// A character that this form never has (`0`, `O`, `I`, `l`, a space
    /// inside, anything that is not a letter or a digit)
    Character,
    /// Too short or too long to be a secret of any kind
    Length,
    /// The check at its end does not fit the rest: a character is wrong,
    /// missing or added
    Check,
    /// It is whole and well formed, and it is a secret of ANOTHER kind:
    /// which one, so the person can be told ("this is a private key")
    Is(&'static Kind),
    /// It is whole and well formed, of a kind that has no line in [`KINDS`]
    Unknown(u8),
}

impl std::fmt::Display for NotIt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotIt::Character => f.write_str("it has a character that is never in one"),
            NotIt::Length => f.write_str("it is not the length of one"),
            NotIt::Check => f.write_str("a character in it is wrong or missing"),
            NotIt::Is(kind) => write!(f, "it is {}", kind.what),
            NotIt::Unknown(_) => f.write_str("it is a code of some other kind"),
        }
    }
}

impl std::error::Error for NotIt {}

fn is_space(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\r' | '\n')
}

fn digit(ch: u8) -> Option<u8> {
    ALPHABET.iter().position(|c| *c == ch).map(|i| i as u8)
}

fn check_bytes(payload: &[u8]) -> [u8; 4] {
    let digest = Sha256::digest(Sha256::digest(payload));
    [digest[0], digest[1], digest[2], digest[3]]
}

/// The text of a secret of the kind `byte`: one of [`KINDS`] that is not a
/// key (the caller names its own constant, as Favor names
/// [`FAVOR_REQUEST`]). A private key is written by `wif.rs`, which also
/// checks that it is one; the tests write a key's byte with this only to
/// hold the two encoders to each other. (`byte` is never 0x00: no kind is,
/// and its text would lack the `1` that stands for a leading zero byte.)
pub fn secret_text(byte: u8, secret: &[u8; 32]) -> String {
    let mut bytes = [0u8; BYTES];
    bytes[0] = byte;
    bytes[1..33].copy_from_slice(secret);
    let sum = check_bytes(&bytes[..33]);
    bytes[33..].copy_from_slice(&sum);

    // Repeated division by 58; digits come out least significant first
    let mut digits = Vec::with_capacity(TEXT);
    let mut start = 0;
    while start < BYTES {
        let mut remainder = 0u32;
        for b in bytes[start..].iter_mut() {
            let value = remainder * 256 + *b as u32;
            *b = (value / 58) as u8;
            remainder = value % 58;
        }
        digits.push(ALPHABET[remainder as usize]);
        while start < BYTES && bytes[start] == 0 {
            start += 1;
        }
    }
    // (No leading zero byte to write as a '1': no kind is 0x00.)
    digits.reverse();
    bytes.fill(0);
    String::from_utf8(digits).expect("base58 is ASCII")
}

/// Reads the text of a secret of the kind `expecting`, and gives its 32
/// bytes, or why it is not one. ASCII white space (space, tab, CR, LF) is
/// ignored at the ends, as a pasted line has it, and is a wrong character
/// anywhere else.
///
/// A text of ANOTHER kind is never read as this one: [`NotIt::Is`] says
/// which it is. A private key in a wallet's format, with or without the
/// flag byte for its compressed public key, is `NotIt::Is` of its line
/// (`key`, "a private key").
///
/// A caller reads what a person typed with this BEFORE it asks anything of
/// anybody, so that what is refused here has gone nowhere.
pub fn secret_from_text(expecting: u8, text: &str) -> Result<[u8; 32], NotIt> {
    let text = text.trim_matches(is_space).as_bytes();
    if text.iter().any(|ch| digit(*ch).is_none()) {
        return Err(NotIt::Character);
    }
    // (Longer, and the number below would not fit what holds it. Nothing at
    // all is a number of no bytes: the wrong length, further down.)
    if text.len() > MAX_TEXT {
        return Err(NotIt::Length);
    }

    // The number, big-endian, right-aligned. 52 base58 digits are below
    // 2^305 and this holds 312 bits.
    let mut number = [0u8; BYTES + 2];
    for ch in text {
        let mut carry = digit(*ch).unwrap() as u32;
        for b in number.iter_mut().rev() {
            carry += *b as u32 * 58;
            *b = carry as u8;
            carry >>= 8;
        }
    }
    // The bytes are the number without its leading zeros, preceded by one
    // zero byte for each leading '1' of the text
    let first = number.iter().position(|b| *b != 0).unwrap_or(number.len());
    let zeros = text.iter().take_while(|ch| **ch == b'1').count();
    let size = zeros + (number.len() - first);

    let result = if size != BYTES && size != BYTES + 1 {
        Err(NotIt::Length)
    } else {
        let bytes = &number[number.len() - size..];
        let (payload, check) = bytes.split_at(size - 4);
        if check_bytes(payload) != *check {
            Err(NotIt::Check)
        } else if size == BYTES + 1 {
            // One byte more than a secret: only a private key with the
            // flag for its compressed public key has that form.
            match kind(payload[0]) {
                Some(found) if found.key && payload[33] == 0x01 => Err(NotIt::Is(found)),
                _ => Err(NotIt::Length),
            }
        } else if payload[0] == expecting {
            let mut secret = [0u8; 32];
            secret.copy_from_slice(&payload[1..33]);
            Ok(secret)
        } else {
            match kind(payload[0]) {
                Some(found) => Err(NotIt::Is(found)),
                None => Err(NotIt::Unknown(payload[0])),
            }
        }
    };
    number.fill(0);
    result
}
