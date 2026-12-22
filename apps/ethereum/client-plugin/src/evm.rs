//! What the wallet needs of Ethereum that needs no host: a 256-bit amount,
//! an address from a public key, RLP, the EIP-1559 transaction and what is
//! signed of it, the `v` of a signature, the few calls of an ERC20, and
//! JSON-RPC requests and answers.
//!
//! Nothing here holds or sees a private key: a key is the vault's, and what
//! comes here is a public key (to make an address of) and a signature (to
//! find its `v` and put it in the transaction).

use ethrelay_core::keccak;
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ------------------------------------------------------------------ numbers

/// A 256-bit unsigned number, the big end first: an amount on Ethereum, in
/// the coin's smallest part. Two of them compare as their bytes do.
pub type Word = [u8; 32];

pub const ZERO: Word = [0; 32];

/// The number these bytes are (the big end first, at most 32 of them).
pub fn word(bytes: &[u8]) -> Option<Word> {
    if bytes.len() > 32 {
        return None;
    }
    let mut word = ZERO;
    word[32 - bytes.len()..].copy_from_slice(bytes);
    Some(word)
}

pub fn word_of(n: u128) -> Word {
    let mut word = ZERO;
    word[16..].copy_from_slice(&n.to_be_bytes());
    word
}

/// The sum; `None`: it is more than 256 bits hold.
pub fn add(a: &Word, b: &Word) -> Option<Word> {
    let (mut sum, mut carry) = (ZERO, 0u16);
    for at in (0..32).rev() {
        let digit = a[at] as u16 + b[at] as u16 + carry;
        sum[at] = digit as u8;
        carry = digit >> 8;
    }
    (carry == 0).then_some(sum)
}

/// The number without its leading zero bytes: as RLP and JSON-RPC write one.
pub fn minimal(bytes: &[u8]) -> &[u8] {
    let zeros = bytes.iter().take_while(|b| **b == 0).count();
    &bytes[zeros..]
}

/// The number as a `u64`; `None`: it is more.
pub fn small(word: &Word) -> Option<u64> {
    word[..24]
        .iter()
        .all(|b| *b == 0)
        .then(|| u64::from_be_bytes(word[24..].try_into().unwrap()))
}

/// The number as a `u128`; `None`: it is more.
pub fn small_u128(word: &Word) -> Option<u128> {
    word[..16]
        .iter()
        .all(|b| *b == 0)
        .then(|| u128::from_be_bytes(word[16..].try_into().unwrap()))
}

// ---------------------------------------------------------------------- hex

pub fn hex(bytes: &[u8]) -> String {
    ethrelay_core::hex(bytes)
}

/// The bytes of hex digits, two a byte. (No `0x`.)
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    if digits.len() % 2 != 0 {
        return None;
    }
    digits
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

/// An address as it is kept and said: 40 hex digits, lower case, no `0x`.
pub fn address_text(address: &[u8; 20]) -> String {
    hex(address)
}

/// The 20 bytes of an address kept as 40 hex digits.
pub fn address_bytes(text: &str) -> Option<[u8; 20]> {
    unhex(text)?.try_into().ok()
}

/// JSON-RPC's QUANTITY (`0x1a`), as a number. A node's answer: leading
/// zeros are let pass; anything else that is not hex of at most 64 digits
/// is not a quantity.
pub fn quantity(value: &Value) -> Option<Word> {
    let digits = value.as_str()?.strip_prefix("0x")?;
    if digits.is_empty() || digits.len() > 64 {
        return None;
    }
    word(&unhex(&format!("{digits:0>64}"))?)
}

pub fn quantity_small(value: &Value) -> Option<u64> {
    small(&quantity(value)?)
}

/// JSON-RPC's DATA (`0x` and hex, two digits a byte).
pub fn data(value: &Value) -> Option<Vec<u8>> {
    unhex(value.as_str()?.strip_prefix("0x")?)
}

/// A number as JSON-RPC's QUANTITY.
pub fn quantity_text(bytes: &[u8]) -> String {
    let digits = hex(minimal(bytes));
    match digits.trim_start_matches('0') {
        "" => "0x0".to_string(),
        digits => format!("0x{digits}"),
    }
}

/// Bytes as JSON-RPC's DATA.
pub fn data_text(bytes: &[u8]) -> String {
    format!("0x{}", hex(bytes))
}

// ---------------------------------------------------------------------- RLP

/// RLP of a byte string.
pub fn rlp_bytes(bytes: &[u8]) -> Vec<u8> {
    if bytes.len() == 1 && bytes[0] < 0x80 {
        return bytes.to_vec();
    }
    let mut out = rlp_head(0x80, bytes.len());
    out.extend_from_slice(bytes);
    out
}

/// RLP of an unsigned number: its bytes without leading zeros.
pub fn rlp_number(bytes: &[u8]) -> Vec<u8> {
    rlp_bytes(minimal(bytes))
}

/// RLP of a list of items that are already encoded.
pub fn rlp_list(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = rlp_head(0xc0, items.iter().map(Vec::len).sum());
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

fn rlp_head(base: u8, length: usize) -> Vec<u8> {
    if length < 56 {
        return vec![base + length as u8];
    }
    let size = (length as u64).to_be_bytes();
    let size = minimal(&size);
    let mut out = vec![base + 55 + size.len() as u8];
    out.extend_from_slice(size);
    out
}

// ---------------------------------------------------------- the transaction

/// An EIP-1559 (type 2) transaction with no access list: a transfer of
/// ETH, or a call of a contract (a coin's `transfer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tx {
    pub chain_id: u64,
    pub nonce: u64,
    /// The most it pays a gas beyond the block's base fee, in wei.
    pub tip: Word,
    /// The most it pays a gas in all, in wei.
    pub max_fee: Word,
    /// The most gas it may use.
    pub gas: u64,
    pub to: [u8; 20],
    /// The ETH sent with it, in wei.
    pub value: Word,
    pub data: Vec<u8>,
}

impl Tx {
    /// The nine fields that are signed, each in RLP.
    fn fields(&self) -> Vec<Vec<u8>> {
        vec![
            rlp_number(&self.chain_id.to_be_bytes()),
            rlp_number(&self.nonce.to_be_bytes()),
            rlp_number(&self.tip),
            rlp_number(&self.max_fee),
            rlp_number(&self.gas.to_be_bytes()),
            rlp_bytes(&self.to),
            rlp_number(&self.value),
            rlp_bytes(&self.data),
            rlp_list(&[]),
        ]
    }

    /// WHAT IS SIGNED: the keccak-256 of the type (`02`) and the RLP of the
    /// nine fields.
    pub fn digest(&self) -> Word {
        let mut unsigned = vec![2];
        unsigned.extend_from_slice(&rlp_list(&self.fields()));
        keccak(&unsigned)
    }

    /// The transaction as a node is sent it: the type and the RLP of the
    /// nine fields and the signature (the parity of its point, `r`, `s`).
    pub fn signed(&self, parity: u8, signature: &[u8; 64]) -> Vec<u8> {
        let mut fields = self.fields();
        fields.push(rlp_number(&[parity]));
        fields.push(rlp_number(&signature[..32]));
        fields.push(rlp_number(&signature[32..]));
        let mut signed = vec![2];
        signed.extend_from_slice(&rlp_list(&fields));
        signed
    }
}

/// A transaction's hash: the keccak-256 of the bytes a node is sent.
pub fn hash_of(signed: &[u8]) -> Word {
    keccak(signed)
}

// ------------------------------------------------------ keys and signatures

/// The address of a public key (33 bytes compressed, or 65): the last 20
/// bytes of the keccak-256 of the point's two coordinates.
pub fn address_of_key(key: &[u8]) -> Option<[u8; 20]> {
    let key = secp256k1::PublicKey::from_slice(key).ok()?;
    keccak(&key.serialize_uncompressed()[1..])[12..]
        .try_into()
        .ok()
}

/// The address of the key in BIP32's 78 bytes (an extended public key: the
/// key is its last 33).
pub fn address_of_xpub(xpub: &[u8]) -> Option<[u8; 20]> {
    if xpub.len() != 78 {
        return None;
    }
    address_of_key(&xpub[45..])
}

/// ETHEREUM'S `v` OF A SIGNATURE THE VAULT MADE (r then s, with no recovery
/// id): the signature is recovered with both ids, and the one that gives
/// `address` is kept. `Err`: neither does (it is not a signature of that
/// address over that digest), or its `s` is in the upper half, which
/// Ethereum refuses.
pub fn parity(digest: &Word, signature: &[u8; 64], address: &[u8; 20]) -> Result<u8, String> {
    use secp256k1::ecdsa::{RecoverableSignature, RecoveryId, Signature};
    let plain =
        Signature::from_compact(signature).map_err(|_| "the signature is not one".to_string())?;
    let mut low = plain;
    low.normalize_s();
    if low != plain {
        return Err("the signature's s is in the upper half, which Ethereum refuses".to_string());
    }
    let message = secp256k1::Message::from_digest(*digest);
    let secp = secp256k1::Secp256k1::verification_only();
    for parity in 0..2u8 {
        let id = RecoveryId::from_i32(parity as i32).expect("0 or 1");
        let Ok(recoverable) = RecoverableSignature::from_compact(signature, id) else {
            continue;
        };
        let Ok(key) = secp.recover_ecdsa(&message, &recoverable) else {
            continue;
        };
        if keccak(&key.serialize_uncompressed()[1..])[12..] == address[..] {
            return Ok(parity);
        }
    }
    Err("the signature is not this address's".to_string())
}

// ------------------------------------------------------------------- ERC20

/// The selectors of the ERC20 calls the wallet makes (the first four bytes
/// of the keccak-256 of each signature; a test holds them to that).
pub const BALANCE_OF: [u8; 4] = [0x70, 0xa0, 0x82, 0x31];
pub const DECIMALS: [u8; 4] = [0x31, 0x3c, 0xe5, 0x67];
pub const SYMBOL: [u8; 4] = [0x95, 0xd8, 0x9b, 0x41];
pub const NAME: [u8; 4] = [0x06, 0xfd, 0xde, 0x03];
pub const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];

/// `balanceOf(address)`.
pub fn balance_of(holder: &[u8; 20]) -> Vec<u8> {
    let mut data = BALANCE_OF.to_vec();
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(holder);
    data
}

/// `transfer(address,uint256)`.
pub fn transfer(to: &[u8; 20], amount: &Word) -> Vec<u8> {
    let mut data = TRANSFER.to_vec();
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(to);
    data.extend_from_slice(amount);
    data
}

/// The most characters of what a contract says of itself that are kept.
pub const MAX_SAID: usize = 64;

/// A character that is kept of what a contract says of itself: a letter
/// or a digit of any script, a mark of the keyboard's, a sign of a
/// currency (the `₮` of `USD₮0`), or a space. So nothing that is not seen
/// or that moves what is seen is kept: no control character, no order
/// override (U+202E turns the text after it around), no joiner or space
/// of no width, no accent stacked on a letter, no private-use character
/// and no picture.
fn kept(c: char) -> bool {
    c.is_alphanumeric()
        || c == ' '
        || c.is_ascii_punctuation()
        || ('\u{20a0}'..='\u{20cf}').contains(&c)
}

/// WHAT A CONTRACT ANSWERED AS TEXT (`symbol()`, `name()`): an ABI string,
/// or, as some old coins answer, 32 bytes with zeros after the text. A
/// STRANGER'S WORD: cut to [`MAX_SAID`] characters, with nothing in it
/// that is not a letter, a digit, a mark or a space ([`kept`]). `None`:
/// it answered no text. Two coins can still say the same words, or words
/// that look the same in two scripts: a coin is told from another by its
/// contract's address, never by what it says.
pub fn said(answer: &[u8]) -> Option<String> {
    let text = if answer.len() == 32 {
        let end = answer.iter().position(|b| *b == 0).unwrap_or(32);
        &answer[..end]
    } else {
        let offset = small(&word(answer.get(..32)?)?)? as usize;
        let length = small(&word(answer.get(offset..offset.checked_add(32)?)?)?)? as usize;
        let start = offset.checked_add(32)?;
        answer.get(start..start.checked_add(length)?)?
    };
    let text: String = String::from_utf8_lossy(text)
        .chars()
        .filter(|c| kept(*c))
        .take(MAX_SAID)
        .collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The most decimal places a coin may say it has: a 256-bit amount has at
/// most 78 digits.
pub const MAX_DECIMALS: u64 = 77;

/// What a contract answered to `decimals()`: one word, at most
/// [`MAX_DECIMALS`]. `None`: it answered no such number.
pub fn decimals(answer: &[u8]) -> Option<u8> {
    if answer.len() != 32 {
        return None;
    }
    small(&word(answer)?)
        .filter(|n| *n <= MAX_DECIMALS)
        .map(|n| n as u8)
}

// ---------------------------------------------------------------- JSON-RPC

/// One JSON-RPC request.
pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// `eth_call` of `data` on the contract `to`, at the latest block.
pub fn call(id: u64, to: &[u8; 20], data: &[u8]) -> Value {
    request(
        id,
        "eth_call",
        json!([{ "to": data_text(to), "data": data_text(data) }, "latest"]),
    )
}

/// The requests as BATCHES: each the body of one HTTP request, a JSON list
/// of at most `max_calls` requests and at most `max_bytes` bytes, in the
/// order given.
pub fn batches(requests: &[Value], max_bytes: usize, max_calls: usize) -> Vec<Vec<u8>> {
    let mut bodies = vec![];
    let (mut body, mut count) = (Vec::new(), 0);
    for request in requests {
        let text = request.to_string();
        // (The list's brackets, and the comma before this request.)
        if count > 0 && (count == max_calls || body.len() + text.len() + 2 > max_bytes) {
            body.push(b']');
            bodies.push(std::mem::take(&mut body));
            count = 0;
        }
        body.push(if count == 0 { b'[' } else { b',' });
        body.extend_from_slice(text.as_bytes());
        count += 1;
    }
    if count > 0 {
        body.push(b']');
        bodies.push(body);
    }
    bodies
}

/// The most of a node's own words that are passed on.
pub const MAX_NODE_WORDS: usize = 200;

/// A node's words, as they are passed on to a person: a stranger's, so
/// cut to [`MAX_NODE_WORDS`] characters and with no control character.
pub fn node_words(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NODE_WORDS)
        .collect::<String>()
        .trim()
        .to_string()
}

/// WHAT A NODE ANSWERED TO A BATCH: by each request's id, its result, or
/// the node's refusal of it in the node's words. `Err`: the answer is not
/// a batch's answer at all, in words.
pub fn answers(body: &[u8]) -> Result<BTreeMap<u64, Result<Value, String>>, String> {
    let answer: Value =
        serde_json::from_slice(body).map_err(|_| "its answer is not JSON".to_string())?;
    let refusal = |answer: &Value| {
        answer.get("error").map(|error| {
            node_words(
                error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("no reason given"),
            )
        })
    };
    let list = match answer {
        Value::Array(list) => list,
        // (A node that takes no batch answers one refusal for all of it.)
        other => {
            return Err(match refusal(&other) {
                Some(why) => format!("it refused the request: {why}"),
                None => "its answer is not a batch's".to_string(),
            })
        }
    };
    let mut found = BTreeMap::new();
    for mut item in list {
        let Some(id) = item.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let said = match refusal(&item) {
            Some(why) => Err(why),
            None => Ok(item
                .get_mut("result")
                .map(Value::take)
                .unwrap_or(Value::Null)),
        };
        found.insert(id, said);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_256_bits_exactly() {
        assert_eq!(word(&[1, 0]), Some(word_of(256)));
        assert_eq!(word(&[0; 33]), None);
        assert_eq!(add(&word_of(u128::MAX), &word_of(1)).unwrap()[15], 1);
        let most = [0xff; 32];
        assert_eq!(add(&most, &ZERO), Some(most));
        assert_eq!(add(&most, &word_of(1)), None, "more than 256 bits hold");
        assert!(word_of(2) > word_of(1) && word_of(1 << 100) > word_of(u64::MAX as u128));
        assert_eq!(small(&word_of(7)), Some(7));
        assert_eq!(small(&word_of(1 << 64)), None);
        assert_eq!(minimal(&[0, 0, 5, 0]), &[5, 0]);
        assert_eq!(minimal(&[0, 0]), &[] as &[u8]);
    }

    #[test]
    fn a_quantity_and_data_are_read_and_written_as_json_rpc_has_them() {
        assert_eq!(quantity(&json!("0x0")), Some(ZERO));
        assert_eq!(quantity(&json!("0x1a")), Some(word_of(26)));
        assert_eq!(quantity(&json!("0x01a")), Some(word_of(26)));
        assert_eq!(
            quantity(&json!(format!("0x{}", "f".repeat(64)))),
            Some([0xff; 32])
        );
        for bad in [
            json!("0x"),
            json!("1a"),
            json!("0xzz"),
            json!(26),
            json!(null),
            json!(format!("0x{}", "f".repeat(65))),
        ] {
            assert_eq!(quantity(&bad), None, "{bad}");
        }
        assert_eq!(quantity_small(&json!("0xffffffffffffffff")), Some(u64::MAX));
        assert_eq!(quantity_small(&json!("0x10000000000000000")), None);
        assert_eq!(data(&json!("0x")), Some(vec![]));
        assert_eq!(data(&json!("0x00ff")), Some(vec![0, 255]));
        assert_eq!(data(&json!("0x0")), None);
        assert_eq!(data(&json!("00ff")), None);
        assert_eq!(quantity_text(&ZERO), "0x0");
        assert_eq!(quantity_text(&word_of(26)), "0x1a");
        assert_eq!(quantity_text(&21000u64.to_be_bytes()), "0x5208");
        assert_eq!(data_text(&[0, 255]), "0x00ff");
        assert_eq!(
            quantity(&json!(quantity_text(&[0xab; 32]))),
            Some([0xab; 32])
        );
    }

    /// RLP's own examples (the Ethereum wiki's): a byte, a string, the
    /// empty string and list, zero, 1024, a list, a string of 56 bytes.
    #[test]
    fn rlp_is_as_ethereum_writes_it() {
        assert_eq!(rlp_bytes(b"dog"), [0x83, b'd', b'o', b'g']);
        assert_eq!(rlp_bytes(&[]), [0x80]);
        assert_eq!(rlp_bytes(&[0x0f]), [0x0f]);
        assert_eq!(rlp_bytes(&[0x80]), [0x81, 0x80]);
        assert_eq!(rlp_number(&0u64.to_be_bytes()), [0x80]);
        assert_eq!(rlp_number(&1024u64.to_be_bytes()), [0x82, 0x04, 0x00]);
        assert_eq!(rlp_list(&[]), [0xc0]);
        assert_eq!(
            rlp_list(&[rlp_bytes(b"cat"), rlp_bytes(b"dog")]),
            [0xc8, 0x83, b'c', b'a', b't', 0x83, b'd', b'o', b'g']
        );
        let long = b"Lorem ipsum dolor sit amet, consectetur adipisicing elit";
        let encoded = rlp_bytes(long);
        assert_eq!(encoded[..2], [0xb8, 0x38]);
        assert_eq!(&encoded[2..], long);
        let list = rlp_list(&[encoded.clone()]);
        assert_eq!(list[..2], [0xf8, 58]);
    }

    #[test]
    fn the_selectors_are_the_keccak_of_their_signatures() {
        for (selector, signature) in [
            (BALANCE_OF, "balanceOf(address)"),
            (DECIMALS, "decimals()"),
            (SYMBOL, "symbol()"),
            (NAME, "name()"),
            (TRANSFER, "transfer(address,uint256)"),
        ] {
            assert_eq!(selector, keccak(signature.as_bytes())[..4], "{signature}");
        }
        let to = [0x11; 20];
        let data = transfer(&to, &word_of(5));
        assert_eq!(data.len(), 68);
        assert_eq!(data[..4], TRANSFER);
        assert_eq!(data[4..16], [0; 12]);
        assert_eq!(data[16..36], to);
        assert_eq!(data[36..], word_of(5));
        assert_eq!(balance_of(&to).len(), 36);
    }

    fn abi_string(text: &[u8]) -> Vec<u8> {
        let mut answer = word_of(32).to_vec();
        answer.extend_from_slice(&word_of(text.len() as u128));
        answer.extend_from_slice(text);
        answer.resize(64 + text.len().next_multiple_of(32), 0);
        answer
    }

    #[test]
    fn what_a_contract_says_is_a_strangers_word() {
        assert_eq!(said(&abi_string(b"USDT")).as_deref(), Some("USDT"));
        assert_eq!(
            said(&abi_string(b"Tether USD")).as_deref(),
            Some("Tether USD")
        );
        // An old coin's 32 bytes.
        let mut fixed = [0u8; 32];
        fixed[..3].copy_from_slice(b"MKR");
        assert_eq!(said(&fixed).as_deref(), Some("MKR"));
        // Cut, and with no control character (a new line, an escape).
        let long = "x".repeat(500);
        assert_eq!(said(&abi_string(long.as_bytes())).unwrap().len(), MAX_SAID);
        assert_eq!(
            said(&abi_string(b"A\nB\x1b[31mC\0")).as_deref(),
            Some("AB[31mC")
        );
        // Nothing that is not seen, or that moves what is seen: an order
        // override, a space of no width, a joiner, a byte-order mark, a
        // soft hyphen, a stacked accent, a private-use character, a
        // picture, a space that is not the space. Bytes that are no text
        // leave nothing behind either.
        assert_eq!(
            said(&abi_string("US\u{202e}DT\u{200b}".as_bytes())).as_deref(),
            Some("USDT")
        );
        assert_eq!(
            said(&abi_string(
                "\u{feff}U\u{200d}S\u{ad}D\u{301}T\u{e000}\u{1f680}\u{2066}".as_bytes()
            ))
            .as_deref(),
            Some("USDT")
        );
        assert_eq!(
            said(&abi_string("Tether\u{a0}USD\u{2028}".as_bytes())).as_deref(),
            Some("TetherUSD")
        );
        assert_eq!(said(&abi_string(b"US\xff\xfeDT")).as_deref(), Some("USDT"));
        assert_eq!(said(&abi_string("\u{202e}\u{200b}".as_bytes())), None);
        // What is kept: a currency's sign, another script's letters and
        // digits, the keyboard's marks.
        assert_eq!(
            said(&abi_string("USD\u{20ae}0".as_bytes())).as_deref(),
            Some("USD\u{20ae}0")
        );
        assert_eq!(
            said(&abi_string("\u{6cf0}\u{9054}\u{5e63} 2.0 (v2)".as_bytes())).as_deref(),
            Some("\u{6cf0}\u{9054}\u{5e63} 2.0 (v2)")
        );
        // No text at all: nothing, an empty string, a length that lies, an
        // offset that points nowhere.
        assert_eq!(said(&[]), None);
        assert_eq!(said(&abi_string(b"")), None);
        assert_eq!(said(&abi_string(b"   ")), None);
        let mut lies = abi_string(b"USDT");
        lies[63] = 200;
        assert_eq!(said(&lies), None);
        let mut nowhere = abi_string(b"USDT");
        nowhere[..32].copy_from_slice(&[0xff; 32]);
        assert_eq!(said(&nowhere), None);

        assert_eq!(decimals(&word_of(6)), Some(6));
        assert_eq!(decimals(&word_of(0)), Some(0));
        assert_eq!(decimals(&word_of(77)), Some(77));
        assert_eq!(decimals(&word_of(78)), None);
        assert_eq!(decimals(&[0xff; 32]), None);
        assert_eq!(decimals(&[]), None);
        assert_eq!(decimals(&[6]), None);
    }

    #[test]
    fn requests_are_batched_under_both_bounds_and_in_order() {
        let requests: Vec<Value> = (0..25)
            .map(|id| request(id, "eth_getBalance", json!(["0x00", "latest"])))
            .collect();
        let one = requests[0].to_string().len();
        // By count.
        let bodies = batches(&requests, 1 << 20, 10);
        assert_eq!(bodies.len(), 3);
        let ids = |body: &[u8]| -> Vec<u64> {
            let list: Vec<Value> = serde_json::from_slice(body).unwrap();
            list.iter().map(|r| r["id"].as_u64().unwrap()).collect()
        };
        assert_eq!(ids(&bodies[0]), (0..10).collect::<Vec<_>>());
        assert_eq!(ids(&bodies[2]), (20..25).collect::<Vec<_>>());
        // By bytes: three requests and their brackets and commas fit, a
        // fourth does not.
        let cap = 3 * one + 4 + 5;
        let bodies = batches(&requests, cap, 1000);
        assert!(bodies.iter().all(|body| body.len() <= cap));
        assert_eq!(ids(&bodies[0]).len(), 3);
        let all: Vec<u64> = bodies.iter().flat_map(|body| ids(body)).collect();
        assert_eq!(all, (0..25).collect::<Vec<_>>());
        // One request larger than the bound is a batch of its own (the
        // host refuses it: nothing here cuts a request).
        assert_eq!(batches(&requests[..2], 10, 1000).len(), 2);
        assert!(batches(&[], 100, 100).is_empty());
    }

    #[test]
    fn a_batchs_answer_is_read_by_id() {
        let body = br#"[{"jsonrpc":"2.0","id":2,"result":"0x5"},{"jsonrpc":"2.0","id":1,"error":{"code":3,"message":"execution reverted: balance","data":"0x08c3"}},{"id":3,"result":null},{"result":"0x1"}]"#;
        let found = answers(body).unwrap();
        assert_eq!(found[&2], Ok(json!("0x5")));
        assert_eq!(found[&1], Err("execution reverted: balance".to_string()));
        assert_eq!(found[&3], Ok(Value::Null));
        assert_eq!(found.len(), 3);
        assert!(answers(b"<html>").unwrap_err().contains("not JSON"));
        assert!(answers(b"{}").unwrap_err().contains("not a batch's"));
        let said = answers(
            br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"batch too large"}}"#,
        )
        .unwrap_err();
        assert_eq!(said, "it refused the request: batch too large");
        // A node's words are a stranger's.
        let long = format!(
            r#"[{{"id":1,"error":{{"message":"{}\u0007"}}}}]"#,
            "y".repeat(900)
        );
        let found = answers(long.as_bytes()).unwrap();
        assert_eq!(found[&1].clone().unwrap_err().len(), MAX_NODE_WORDS);
    }
}
