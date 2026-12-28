//! WHAT THE ONE READER DOES WITH EACH SHAPE OF A CLAIM'S BYTES, AT ALL THREE
//! DOORS (doc/consensus/claims-build.md, H.2, "What a reader takes"). A
//! claim is formed in one form: 36 as a u32, the 32 bytes, 36 again,
//! rawData. It is read by the format's own reader of a record, which takes
//! more than that form and refuses the rest. Every shape here is put where
//! the claim of the vectors' first transaction stands, and handed to the
//! three doors a transaction comes in by, which are one reader:
//!
//! - `psio::from_pssz::<Transaction>`: the reader a node reads a
//!   transaction with before it checks a claim
//!   (`psinode_native::block_context::read_transaction`);
//! - `psio::from_pssz::<SignedTransaction>` of the record that is pushed
//!   around it, which looks inside the transaction it carries;
//! - `psibase::exact_pssz` of the list of transactions a block carries:
//!   the reader at the door of a block that comes from a peer, which holds
//!   the block to exactness and not the inside of a transaction.
//!
//! And to psio's exact reader of a transaction (`decode_strict`), which no
//! node reads a transaction with: it is here to show where the two readers
//! part, at a fixed part that is longer than 36.
//!
//! THE TABLE BELOW PINS WHAT WAS FOUND BY A RUN, as text: a reader that
//! takes a shape it refused, refuses one it took, or words a refusal
//! another way fails this test, and the texts that state the rule
//! (`doc/consensus/vectors/signed-transaction.json`, `rule`; the cases
//! `refused` and `takenLonger`) are then looked at again.

use psibase::{SignedTransaction, Transaction};
use psio::pssz::{Nested, Pssz};
use serde_json::Value;

fn vectors(name: &str) -> Value {
    let path = format!(
        "{}/../../doc/consensus/vectors/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn hex(v: &Value) -> Vec<u8> {
    let s = v.as_str().unwrap_or_else(|| panic!("not text: {v}"));
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn u32le(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap().to_le_bytes()
}

/// One shape of a claim's bytes: the size of the fixed part, the 32 bytes,
/// what stands in the fixed part after them, what stands after the fixed
/// part.
fn shape(fixed: usize, hash: &[u8], slots: &[u8], after: &[u8]) -> Vec<u8> {
    [&u32le(fixed)[..], hash, slots, after].concat()
}

/// What a reader made of the bytes: the claims' rawData in hex, or the
/// reader's words.
fn outcome<E: std::fmt::Display>(read: Result<Transaction, E>, hash: &[u8]) -> String {
    match read {
        Ok(transaction) => {
            let claims: Vec<String> = transaction
                .claims
                .iter()
                .map(|claim| {
                    // (the claim as JSON: no member is named here by its
                    // Rust name)
                    let claim = serde_json::to_value(claim).unwrap();
                    let code = claim["verifier"].as_str().unwrap_or("?").to_lowercase();
                    let named = if code == psio::to_hex_lower(hash) {
                        "the hash"
                    } else {
                        "OTHER CODE"
                    };
                    format!(
                        "{named}, rawData `{}`",
                        claim["rawData"].as_str().unwrap_or("?").to_lowercase()
                    )
                })
                .collect();
            format!("taken: {}", claims.join("; "))
        }
        Err(why) => format!("refused: {why}"),
    }
}

#[test]
fn what_the_readers_do_with_each_shape_of_a_claim() {
    let file = vectors("signed-transaction.json");
    let first = hex(&file["transactions"][0]["transaction"]);
    let claim = hex(&file["claim"][0]["packed"]);
    let hash = hex(&file["claim"][0]["verifier"]);
    assert_eq!(hash.len(), 32);
    // The claim of the first transaction is its last bytes, the one item
    // of its list of claims: the list is one offset (4) and the item.
    assert!(
        first.ends_with(&claim),
        "the first transaction's claim is not the first `claim` case"
    );
    let before = &first[..first.len() - claim.len()];
    assert!(before.ends_with(&4u32.to_le_bytes()));
    let data: &[u8] = &[0xd1, 0xd2];
    let gap: &[u8] = &[0xee, 0xee];

    // name, the claim's bytes
    let shapes: Vec<(&str, Vec<u8>)> = vec![
        (
            "fixed 36, offset 36: the form",
            shape(36, &hash, &u32le(36), data),
        ),
        (
            "fixed 36, offset 36, no rawData",
            shape(36, &hash, &u32le(36), &[]),
        ),
        ("fixed 0", shape(0, &hash, &u32le(36), data)),
        ("fixed 12", shape(12, &hash, &u32le(36), data)),
        ("fixed 13", shape(13, &hash, &u32le(36), data)),
        ("fixed 32", shape(32, &hash, &u32le(36), data)),
        (
            "fixed 32, nothing after the hash",
            shape(32, &hash, &[], &[]),
        ),
        ("fixed 35", shape(35, &hash, &u32le(36), data)),
        (
            "fixed 37",
            shape(37, &hash, &u32le(37), &[&[0][..], data].concat()),
        ),
        (
            "fixed 40, offsets 40 and 40",
            shape(40, &hash, &[u32le(40), u32le(40)].concat(), data),
        ),
        (
            "fixed 40, offsets 40 and 42 (the end)",
            shape(40, &hash, &[u32le(40), u32le(42)].concat(), data),
        ),
        (
            "fixed 40, offsets 40 and 41",
            shape(40, &hash, &[u32le(40), u32le(41)].concat(), data),
        ),
        (
            "fixed 40, offset 36 and four bytes",
            shape(40, &hash, &[u32le(36), [0xee; 4]].concat(), data),
        ),
        (
            "fixed 40, offset 40 and four bytes that are no offset",
            shape(40, &hash, &[u32le(40), [0xee; 4]].concat(), data),
        ),
        (
            "fixed 40, offset 40 and four zero bytes",
            shape(40, &hash, &[u32le(40), [0; 4]].concat(), data),
        ),
        (
            "fixed 44, offsets 44, 44 and 46",
            shape(44, &hash, &[u32le(44), u32le(44), u32le(46)].concat(), data),
        ),
        (
            "fixed 36, offset 38 (a gap of two bytes)",
            shape(36, &hash, &u32le(38), &[gap, data].concat()),
        ),
        (
            "fixed 36, offset 32 (into the fixed part)",
            shape(36, &hash, &u32le(32), data),
        ),
        ("fixed 36, offset 35", shape(36, &hash, &u32le(35), data)),
        ("fixed 36, offset 0", shape(36, &hash, &u32le(0), data)),
        (
            "fixed 36, offset 40 (past the end)",
            shape(36, &hash, &u32le(40), data),
        ),
        (
            "fixed 36, offset 36, two bytes more after rawData",
            shape(36, &hash, &u32le(36), &[data, gap].concat()),
        ),
        ("fixed 36, cut inside the hash", {
            let mut cut = shape(36, &hash, &[], &[]);
            cut.truncate(20);
            cut
        }),
        ("two bytes", vec![0x24, 0x00]),
    ];

    let mut table = String::new();
    for (name, claim) in &shapes {
        let transaction = [before, &claim[..]].concat();
        let node = outcome(psio::from_pssz::<Transaction>(&transaction), &hash);
        // the record that is pushed, with one proof
        let pushed = psio::to_pssz(&SignedTransaction {
            transaction: Nested::unchecked(transaction.clone()),
            proofs: vec![vec![0xaa; 3]],
            subjectiveData: None,
        });
        let pushed = match psio::from_pssz::<SignedTransaction>(&pushed) {
            Ok(read) => {
                assert_eq!(read.transaction.bytes(), &transaction[..]);
                "taken".to_string()
            }
            Err(why) => format!("refused: {why}"),
        };
        // the list of transactions a block carries
        let list = psio::to_pssz(&vec![Nested::<Transaction>::unchecked(transaction.clone())]);
        let block = match psibase::exact_pssz::<Vec<Nested<Transaction>>>(&list) {
            Ok(_) => "taken".to_string(),
            Err(why) => format!("refused: {why}"),
        };
        let exact = outcome(
            psio::pssz::decode_strict::<Pssz, Transaction>(&transaction),
            &hash,
        );
        table += &format!(
            "{name}\n    a transaction read: {node}\n    the pushed record: {pushed}\n    \
             in a block's list: {block}\n    psio's exact reader: {exact}\n"
        );
    }
    println!("{table}");
    assert_eq!(table, EXPECTED, "the table printed above is what was found");
}

/// (A raw text: each line as the test writes it.)
const EXPECTED: &str = r"fixed 36, offset 36: the form
    a transaction read: taken: the hash, rawData `d1d2`
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: taken: the hash, rawData `d1d2`
fixed 36, offset 36, no rawData
    a transaction read: taken: the hash, rawData ``
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: taken: the hash, rawData ``
fixed 0
    a transaction read: refused: pssz: required record field missing
    the pushed record: refused: pssz: required record field missing
    in a block's list: refused: pssz: required record field missing
    psio's exact reader: refused: pssz: required record field missing
fixed 12
    a transaction read: refused: pssz: header cuts a known field
    the pushed record: refused: pssz: header cuts a known field
    in a block's list: refused: pssz: header cuts a known field
    psio's exact reader: refused: pssz: header cuts a known field
fixed 13
    a transaction read: refused: pssz: header cuts a known field
    the pushed record: refused: pssz: header cuts a known field
    in a block's list: refused: pssz: header cuts a known field
    psio's exact reader: refused: pssz: header cuts a known field
fixed 32
    a transaction read: refused: pssz: required record field missing
    the pushed record: refused: pssz: required record field missing
    in a block's list: refused: pssz: required record field missing
    psio's exact reader: refused: pssz: required record field missing
fixed 32, nothing after the hash
    a transaction read: refused: pssz: required record field missing
    the pushed record: refused: pssz: required record field missing
    in a block's list: refused: pssz: required record field missing
    psio's exact reader: refused: pssz: required record field missing
fixed 35
    a transaction read: refused: pssz: header cuts a known field
    the pushed record: refused: pssz: header cuts a known field
    in a block's list: refused: pssz: header cuts a known field
    psio's exact reader: refused: pssz: header cuts a known field
fixed 37
    a transaction read: refused: pssz: partial unknown optional slot
    the pushed record: refused: pssz: partial unknown optional slot
    in a block's list: refused: pssz: partial unknown optional slot
    psio's exact reader: refused: pssz: partial unknown optional slot
fixed 40, offsets 40 and 40
    a transaction read: taken: the hash, rawData ``
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: refused: pssz: unknown fields rejected by exact reader
fixed 40, offsets 40 and 42 (the end)
    a transaction read: taken: the hash, rawData `d1d2`
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: refused: pssz: unknown fields rejected by exact reader
fixed 40, offsets 40 and 41
    a transaction read: taken: the hash, rawData `d1`
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: refused: pssz: unknown fields rejected by exact reader
fixed 40, offset 36 and four bytes
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 40, offset 40 and four bytes that are no offset
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 40, offset 40 and four zero bytes
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 44, offsets 44, 44 and 46
    a transaction read: taken: the hash, rawData ``
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: refused: pssz: unknown fields rejected by exact reader
fixed 36, offset 38 (a gap of two bytes)
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 36, offset 32 (into the fixed part)
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 36, offset 35
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 36, offset 0
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 36, offset 40 (past the end)
    a transaction read: refused: pssz: invalid record payload offset
    the pushed record: refused: pssz: invalid record payload offset
    in a block's list: refused: pssz: invalid record payload offset
    psio's exact reader: refused: pssz: invalid record payload offset
fixed 36, offset 36, two bytes more after rawData
    a transaction read: taken: the hash, rawData `d1d2eeee`
    the pushed record: taken
    in a block's list: taken
    psio's exact reader: taken: the hash, rawData `d1d2eeee`
fixed 36, cut inside the hash
    a transaction read: refused: pssz: record fixed region truncated
    the pushed record: refused: pssz: record fixed region truncated
    in a block's list: refused: pssz: record fixed region truncated
    psio's exact reader: refused: pssz: record fixed region truncated
two bytes
    a transaction read: refused: pssz: record header truncated
    the pushed record: refused: pssz: record header truncated
    in a block's list: refused: pssz: record header truncated
    psio's exact reader: refused: pssz: record header truncated
";
