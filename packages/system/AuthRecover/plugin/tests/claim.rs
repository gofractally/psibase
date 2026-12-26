//! What a claim for a key under `auth-recover` names as its checker
//! (`src/claim.rs`), asked directly on the host: no plugin host, no node.

#[path = "../src/claim.rs"]
mod claim;

use claim::checker_of;
use psibase::Checkers;

/// What a node answers `GET /common/checkers` in the named case of the
/// vectors that hold every reader of it
/// (doc/consensus/vectors/checkers.json), read by the library's reader.
fn checkers(case: &str) -> Checkers {
    let file = include_str!("../../../../../doc/consensus/vectors/checkers.json");
    let named = format!("\"name\": \"{case}\"");
    let rest = &file[file.find(&named).expect("the case of the vectors")..];
    let packed = "\"packed\": \"";
    let rest = &rest[rest.find(packed).expect("the case's bytes") + packed.len()..];
    let hex = &rest[..rest.find('"').unwrap()];
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect();
    Checkers::of_bytes(&bytes).unwrap()
}

/// A key's DER SubjectPublicKeyInfo: the type's fixed head, and a point
/// (which no reader here examines).
fn key(head: &[u8]) -> Vec<u8> {
    let mut der = head.to_vec();
    der.push(0x04);
    der.extend([0x5a; 64]);
    der
}

/// A P-256 key.
fn p256() -> Vec<u8> {
    key(&[
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ])
}

/// A secp256k1 key.
fn k1() -> Vec<u8> {
    key(&[
        0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
        0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
    ])
}

const THREE: &str =
    "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three ids";

/// THE FAULT THIS CATCHES: a claim for a key under `auth-recover` (which
/// stores no id with a key) under anything but the id
/// of the code that the default checker account of the key's type holds
/// now, as the node lists it: under that account's NUMBER (what a claim
/// named before), under another type's checker, or under the id of another
/// account that is allowed for the type.
#[test]
fn a_keys_claim_names_the_code_its_types_default_checker_holds_now() {
    let list = checkers(THREE);
    let r1 = psibase::verifier_for(&p256()).expect("a P-256 key has a checker");
    assert_eq!(r1.to_string(), "verify-r1");
    // The entry of `verify-r1` in the list: the second of the three.
    let id = checker_of(&list, &p256()).unwrap();
    assert_eq!(id, [0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72]);
    assert_ne!(id, r1.value.to_le_bytes(), "the account's number is no id");
    // Another type of key, another account's entry.
    assert_eq!(
        checker_of(&list, &k1()).unwrap(),
        [0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21]
    );

    // The id is whatever the node lists NOW for that account, not a
    // constant: in this list `verify-r1` holds other code.
    assert_eq!(
        checker_of(&checkers("one entry"), &p256()).unwrap(),
        [0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21]
    );
}

/// THE FAULT THIS CATCHES: a claim made where the chain has no checker for
/// the key's type, or for bytes that are no key: under a made-up id (the
/// account's number, zeros, another account's entry). No claim is made,
/// and the words say why.
#[test]
fn no_claim_is_made_where_the_chain_lists_no_checker_for_the_key() {
    // Only `verify-r1` is listed: a secp256k1 key has no checker here.
    assert_eq!(
        checker_of(&checkers("one entry"), &k1()).unwrap_err(),
        "this chain has no checker for that type of key (its node lists no code for \
         `verify-k1`): no transaction can be signed with such a key here"
    );
    // No checker of keys at all.
    assert!(checker_of(&checkers("the empty list"), &p256()).is_err());
    assert!(checker_of(&Checkers::default(), &p256()).is_err());
    // Bytes that are not a key of a type any checker takes.
    assert_eq!(
        checker_of(&checkers(THREE), b"verify-r1").unwrap_err(),
        "no verify service takes this kind of key"
    );
}
