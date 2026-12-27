//! What a TRANSACTION's claim names, and where whoever signs reads it
//! (doc/consensus/claims-build.md, 3.4; gofractally/psibase#3275): the id
//! of the checker's code, 8 bytes, never a checker account's number.
//!
//! - The node's list of checkers (`GET /common/checkers`) is held to the
//!   vector file `doc/consensus/vectors/checkers.json`, which every reader
//!   of those bytes is held to.
//! - An account's stored keys are read from `auth-sig`'s query service by
//!   pql. What that service answers, byte for byte, is the pair `narrow`
//!   of each case of
//!   `packages/system/AuthSig/test/vectors/record-pql.json`, written by
//!   the service's own test from the running service; the reader is held
//!   to those bytes in `tests/stored_keys_vector.rs`, not here. HERE the
//!   service is played by psio's own engine over a record of the form the
//!   rule gives, and that answer's bytes are pinned: for what that file
//!   has no case of (a service that answers a key's checker in another
//!   form, an id that is not 8 bytes or names no code, an answer that is
//!   not the record).
//! - A signer is GIVEN the id: the claim it signs for names that id.
#![cfg(not(target_family = "wasm"))]

use psibase::{
    checkers_of_reply, claim_gas, claimed_code_id, generate_k1_private_key, key_ending,
    key_of_hint, key_type, login_action, public_key_pem, sign_login, sign_transaction,
    stored_checker, wif_encode, AccountNumber, Action, AnyPrivateKey, Checker, Checkers, ClaimIds,
    CodeId, KeyType, MethodNumber, NoChecker, NotCheckers, RoleOrder, SigningHead, SignsFor,
    StoredKey, StoredKeys, StoredKeysQuery, TimePointSec, Transaction, VERIFY_384, VERIFY_BR1,
    VERIFY_K1, VERIFY_R1,
};
use std::str::FromStr;

// ------------------------------------------------------------ the vector

fn vector() -> serde_json::Value {
    let path = format!(
        "{}/../../doc/consensus/vectors/checkers.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len() % 2 == 0 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "{text}"
    );
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn text<'a>(case: &'a serde_json::Value, member: &str) -> &'a str {
    case[member]
        .as_str()
        .unwrap_or_else(|| panic!("no text `{member}` in {case}"))
}

/// The bytes of the accepted case of the file whose name starts so.
fn packed_case(name: &str) -> Vec<u8> {
    let file = vector();
    let case = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| text(case, "name").starts_with(name))
        .unwrap_or_else(|| panic!("the vector has no case `{name}`"))
        .clone();
    assert_eq!(text(&case, "outcome"), "accepted");
    unhex(text(&case, "packed"))
}

/// The ids the file gives the three default checker accounts.
const K1_CODE: CodeId = [0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21];
const R1_CODE: CodeId = [0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72];
const P384_CODE: CodeId = [0x19, 0x1c, 0x49, 0xb6, 0x48, 0x64, 0xb6, 0xba];

/// One entry as a node writes it: the account's number, least significant
/// byte first, then the id.
fn entry(account: AccountNumber, code_id: CodeId) -> Vec<u8> {
    [account.value.to_le_bytes(), code_id].concat()
}

#[test]
fn the_reader_of_the_checkers_takes_and_refuses_what_the_vector_says() {
    let file = vector();
    let (mut accepted, mut refused) = (0, 0);
    for case in file["cases"].as_array().unwrap() {
        let name = text(case, "name");
        let read = Checkers::of_bytes(&unhex(text(case, "packed")));
        match text(case, "outcome") {
            "accepted" => {
                let entries: Vec<Checker> = case["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|entry| Checker {
                        account: AccountNumber::new(text(entry, "account").parse().unwrap()),
                        code_id: unhex(text(entry, "codeId")).try_into().unwrap(),
                    })
                    .collect();
                // What the answer says, in its order
                assert_eq!(
                    read.as_ref().map(Checkers::entries),
                    Ok(&entries[..]),
                    "{name}"
                );
                accepted += 1;
            }
            "refused" => {
                assert!(read.is_err(), "{name}: taken as {read:?}");
                refused += 1;
            }
            outcome => panic!("{name}: outcome `{outcome}`"),
        }
    }
    // Both kinds were there: the file was read, and not an empty one.
    assert!(
        accepted >= 5 && refused >= 6,
        "{accepted} accepted, {refused} refused"
    );
}

/// BESIDE THE FILE. Its two cases of an account listed twice have the two
/// entries next to each other: a reader that compared each entry with the
/// one before it would pass them. Here they are apart. And each of the
/// three refusals says which it is.
#[test]
fn an_account_listed_twice_is_refused_wherever_its_entries_are() {
    let apart = [
        entry(VERIFY_K1, K1_CODE),
        entry(VERIFY_R1, R1_CODE),
        entry(VERIFY_384, P384_CODE),
        entry(VERIFY_K1, K1_CODE),
    ]
    .concat();
    assert_eq!(
        Checkers::of_bytes(&apart),
        Err(NotCheckers::Twice { account: VERIFY_K1 })
    );
    // Without the last entry it is a list
    assert_eq!(Checkers::of_bytes(&apart[..48]).unwrap().entries().len(), 3);

    assert_eq!(
        Checkers::of_bytes(&apart[..47]),
        Err(NotCheckers::Size { bytes: 47 })
    );
    // The id of the LAST entry is zero (the file's is in the middle)
    let no_code = [entry(VERIFY_K1, K1_CODE), entry(VERIFY_R1, [0; 8])].concat();
    assert_eq!(
        Checkers::of_bytes(&no_code),
        Err(NotCheckers::NoCode { account: VERIFY_R1 })
    );
}

// --------------------------------------------------- a key and its type

// AlgorithmIdentifier { id-ecPublicKey, namedCurve }, as the verify
// services have them
const K1: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
const R1: [u8; 21] = [
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];
const P384: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

/// A public key in the form a verify service takes: SEQUENCE { algorithm,
/// BIT STRING compressed point }. `fill` tells one key from another;
/// whether the point is on the curve is not what these tests are about.
fn public_key(algorithm: &[u8], coordinate: usize, fill: u8) -> Vec<u8> {
    let mut key = vec![0x30, (algorithm.len() + 3 + 1 + coordinate) as u8];
    key.extend_from_slice(algorithm);
    key.extend_from_slice(&[0x03, (1 + coordinate + 1) as u8, 0x00, 0x02]);
    key.extend(std::iter::repeat(fill).take(coordinate));
    key
}

fn k1_key(fill: u8) -> Vec<u8> {
    let key = public_key(&K1, 32, fill);
    assert_eq!(key_type(&key), Some(KeyType::Secp256k1));
    key
}

fn r1_key(fill: u8) -> Vec<u8> {
    let key = public_key(&R1, 32, fill);
    assert_eq!(key_type(&key), Some(KeyType::Secp256r1));
    key
}

fn p384_key(fill: u8) -> Vec<u8> {
    let key = public_key(&P384, 48, fill);
    assert_eq!(key_type(&key), Some(KeyType::Secp384r1));
    key
}

#[test]
fn a_signer_takes_the_entry_of_the_default_checker_of_its_keys_type() {
    let list = Checkers::of_bytes(&packed_case("the default checker of each key type")).unwrap();
    assert_eq!(list.for_key(&k1_key(1)), Ok(K1_CODE));
    assert_eq!(list.for_key(&r1_key(1)), Ok(R1_CODE));
    assert_eq!(list.for_key(&p384_key(1)), Ok(P384_CODE));
    // The id is what the node said the account holds: not the account's
    // number, which is what a claim named before.
    assert_ne!(list.for_key(&k1_key(1)), Ok(VERIFY_K1.value.to_le_bytes()));

    // Another checker allowed for the type, holding other code, is not
    // the default: a key of the type takes the default's entry, and none
    // where the default has none.
    let other = [0x0b; 8];
    let with_other = [entry(VERIFY_BR1, other), entry(VERIFY_R1, R1_CODE)].concat();
    assert_eq!(
        Checkers::of_bytes(&with_other).unwrap().for_key(&r1_key(1)),
        Ok(R1_CODE)
    );
    let only_other = Checkers::of_bytes(&entry(VERIFY_BR1, other)).unwrap();
    assert_eq!(
        only_other.for_key(&r1_key(1)),
        Err(NoChecker::NotOnThisChain { checker: VERIFY_R1 })
    );

    // No entry for the type: a plain refusal, for that type only
    let no_k1 = [entry(VERIFY_R1, R1_CODE), entry(VERIFY_384, P384_CODE)].concat();
    let no_k1 = Checkers::of_bytes(&no_k1).unwrap();
    let refusal = no_k1.for_key(&k1_key(1)).unwrap_err();
    assert_eq!(refusal, NoChecker::NotOnThisChain { checker: VERIFY_K1 });
    let words = refusal.to_string();
    assert!(
        words.contains("this chain has no checker for that type of key"),
        "{words}"
    );
    assert!(words.contains("verify-k1"), "{words}");
    assert_eq!(no_k1.for_key(&r1_key(1)), Ok(R1_CODE));

    // The empty list (a valid answer): no key of any type signs here
    let none = Checkers::of_bytes(&packed_case("the empty list")).unwrap();
    for key in [k1_key(1), r1_key(1), p384_key(1)] {
        assert!(matches!(
            none.for_key(&key),
            Err(NoChecker::NotOnThisChain { .. })
        ));
    }

    // Bytes that are no key of a type a verify service takes
    assert_eq!(list.for_key(&[]), Err(NoChecker::NoKeyType));
    assert_eq!(list.for_key(&k1_key(1)[1..]), Err(NoChecker::NoKeyType));
}

#[test]
fn a_node_that_does_not_give_the_list_is_an_error() {
    const PACKED: &str = "application/octet-stream";
    let bytes = packed_case("the default checker of each key type");
    let list = checkers_of_reply(200, Some(PACKED), &bytes).unwrap();
    assert_eq!(list.for_key(&k1_key(1)), Ok(K1_CODE));
    // No checker on this chain is an answer, not an error
    assert_eq!(
        checkers_of_reply(200, Some(PACKED), &[]).unwrap(),
        Checkers::default()
    );

    let says = |result: Result<Checkers, anyhow::Error>| {
        let message = result.unwrap_err().to_string();
        assert!(
            message.contains(
                "the node's /common/checkers does not give the checkers of this chain's keys"
            ),
            "{message}"
        );
        message
    };
    // A node whose services do not have the path yet
    assert!(
        says(checkers_of_reply(404, Some("text/plain"), b"Not found\n"))
            .contains("HTTP 404: Not found")
    );
    assert!(says(checkers_of_reply(500, Some(PACKED), &bytes)).contains("HTTP 500"));
    // The same bytes under another type, or none, are not read
    assert!(
        says(checkers_of_reply(200, Some("application/json"), &bytes))
            .contains("its reply is application/json")
    );
    assert!(says(checkers_of_reply(200, None, &bytes)).contains("of no stated type"));
    // Not the list
    assert!(says(checkers_of_reply(200, Some(PACKED), &bytes[..47]))
        .contains("no whole number of 16-byte entries"));
    assert!(says(checkers_of_reply(
        200,
        Some(PACKED),
        b"The chain has no block yet\n"
    ))
    .contains("its 27 bytes"));
}

// ----------------------------------------- the id a signer is given

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

fn stored(key: &[u8], checker: CodeId) -> StoredKey {
    StoredKey {
        key: key.to_vec(),
        checker,
    }
}

/// An account's record: its owner key, its active key, its replaced owner
/// keys.
fn record(name: &str, owner: StoredKey, active: StoredKey, prior: Vec<StoredKey>) -> StoredKeys {
    StoredKeys {
        account: account(name),
        owner,
        active,
        prior_owners: prior,
    }
}

/// Ids of code no checker account holds any more: what a key was stored
/// with before its checker's account was given other code.
const OLD: CodeId = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
const OLDER: CodeId = [0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10];

#[test]
fn a_key_stored_for_an_account_that_signs_takes_the_id_in_its_record() {
    let now = Checkers::of_bytes(&packed_case("the default checker of each key type")).unwrap();
    let (owner, active, prior, other) = (k1_key(1), k1_key(2), k1_key(3), k1_key(4));
    let alice = record(
        "alice",
        stored(&owner, OLD),
        stored(&active, K1_CODE),
        vec![stored(&prior, OLDER)],
    );
    let ids = ClaimIds::new(now.clone(), vec![alice.clone()]);

    // The id stored with the key, though the checker's account holds
    // other code now: it is never worked out from the account.
    assert_eq!(ids.checker_of(&owner), Ok(OLD));
    assert_eq!(ids.checker_of(&active), Ok(K1_CODE));
    assert_eq!(ids.checker_of(&prior), Ok(OLDER));
    // A key the account does not hold: what its type's checker holds now
    assert_eq!(ids.checker_of(&other), Ok(K1_CODE));
    assert_eq!(ids.checker_of(&r1_key(1)), Ok(R1_CODE));

    // A stored key needs nothing of the node's list: a chain whose list
    // has no checker of the type any more still takes its claim.
    let no_list = ClaimIds::new(Checkers::default(), vec![alice.clone()]);
    assert_eq!(no_list.checker_of(&owner), Ok(OLD));
    // And a key that is not stored has no id there: refused, not named
    // by the checker account's number.
    assert_eq!(
        no_list.checker_of(&other),
        Err(NoChecker::NotOnThisChain { checker: VERIFY_K1 })
    );
    // With no record read, every key is one no service stored
    assert_eq!(
        ClaimIds::new(now.clone(), vec![]).checker_of(&owner),
        Ok(K1_CODE)
    );

    // Two accounts sign with one key. Stored with one id for both: that
    // id. With two: one claim cannot count for both, and nothing is
    // guessed.
    let carol = record("carol", stored(&owner, OLD), stored(&other, OLD), vec![]);
    let any = RoleOrder::ActiveFirst;
    assert_eq!(
        stored_checker(&owner, &[alice.clone(), carol.clone()], any),
        Ok(Some(OLD))
    );
    assert_eq!(
        stored_checker(&prior, &[alice.clone(), carol.clone()], any),
        Ok(Some(OLDER))
    );
    assert_eq!(
        stored_checker(&r1_key(9), &[alice.clone(), carol.clone()], any),
        Ok(None)
    );
    let dave = record("dave", stored(&owner, K1_CODE), stored(&other, OLD), vec![]);
    let refusal = NoChecker::StoredWithTwoIds {
        key: owner.clone(),
        first: account("alice"),
        second: account("dave"),
        has_key_of: false,
    };
    assert_eq!(
        stored_checker(&owner, &[alice.clone(), carol, dave.clone()], any),
        Err(refusal.clone())
    );
    assert_eq!(
        ClaimIds::new(now.clone(), vec![alice.clone(), dave.clone()]).checker_of(&owner),
        Err(refusal.clone())
    );
    // The stop names the two accounts and the key, by its ending. A tool
    // that has no option to name an account is told of none.
    let words = refusal.to_string();
    assert!(words.contains("`alice` and `dave`"), "{words}");
    assert!(
        words.contains(&format!("`...{}`", key_ending(&owner))),
        "{words}: the key is not named"
    );
    assert!(!words.contains("--key-of"), "{words}");

    // A tool that has the option is told of it as the way out among
    // senders, and it is one: the account whose record is to decide is
    // named, alone, and the claim names the id that account holds the key
    // with.
    let senders = [account("alice"), account("dave")];
    let with_the_option = SignsFor::of_accounts(&senders, &[]).with_key_of();
    let records = vec![alice.clone(), dave.clone()];
    let stop = ClaimIds::of(&with_the_option, records.clone(), now.clone())
        .checker_of(&owner)
        .unwrap_err();
    assert!(stop.to_string().contains("`alice` and `dave`"), "{stop}");
    assert!(stop.to_string().contains("--key-of ACCOUNT"), "{stop}");
    for (named, id) in [("alice", OLD), ("dave", K1_CODE)] {
        let signs_for = SignsFor::of_accounts(&senders, &[account(named)]).with_key_of();
        assert_eq!(
            ClaimIds::of(&signs_for, records.clone(), now.clone()).checker_of(&owner),
            Ok(id),
            "{named}"
        );
    }
}

/// An action of `service` named `method`, sent by `sender`.
fn action(sender: &str, service: &str, method: &str) -> Action {
    Action {
        sender: account(sender),
        service: account(service),
        method: MethodNumber::from(method),
        rawData: vec![].into(),
    }
}

/// One record can hold a key twice, in two roles, under two ids: the key
/// was stored again after its checker's account was given other code. A
/// claim names one id, and `auth-sig` counts it only for the roles stored
/// under that id. So which id a signer takes follows what the transaction
/// does.
#[test]
fn a_key_one_record_holds_under_two_ids_takes_the_id_its_transaction_can_use() {
    let (key, other) = (k1_key(1), k1_key(2));
    // The active key, and a replaced owner key still in its window
    let both = record(
        "bob",
        stored(&other, OLD),
        stored(&key, K1_CODE),
        vec![stored(&other, K1_CODE), stored(&key, OLDER)],
    );
    // An action the active key may send: the id of the active role. A
    // replaced owner key sends none of those.
    assert_eq!(both.checker_of(&key, RoleOrder::ActiveFirst), Some(K1_CODE));
    // `pause`, `freeze`, `proposeRecovery`: the id of the replaced owner's
    // role. The active key sends none of the three, and a claim holds
    // only the roles stored under the id it names.
    assert_eq!(both.checker_of(&key, RoleOrder::ReplacedFirst), Some(OLDER));
    // The owner key's id first, whatever the transaction does
    for order in [RoleOrder::ActiveFirst, RoleOrder::ReplacedFirst] {
        assert_eq!(both.checker_of(&other, order), Some(OLD));
        assert_eq!(both.checker_of(&k1_key(3), order), None);
    }

    // Which transactions are of the second kind: those whose actions are
    // ONLY the three, of `auth-sig`.
    let owners = |method: &str| action("bob", "auth-sig", method);
    for only in [
        vec![owners("freeze")],
        vec![owners("pause")],
        vec![owners("proposeRecovery")],
        vec![owners("pause"), owners("freeze")],
    ] {
        assert_eq!(RoleOrder::of_actions(&only), RoleOrder::ReplacedFirst);
    }
    for ordinary in [
        vec![],
        vec![action("bob", "tokens", "credit")],
        // one of the three beside another action
        vec![owners("freeze"), action("bob", "tokens", "credit")],
        // another action of `auth-sig`
        vec![owners("setActive")],
        vec![owners("requestOwnerChange")],
        // an action of that name of another service
        vec![action("bob", "tokens", "freeze")],
    ] {
        assert_eq!(RoleOrder::of_actions(&ordinary), RoleOrder::ActiveFirst);
    }

    // And so the id of the claim: read for the transaction that is formed
    let ids = |actions: &[Action]| {
        ClaimIds::of(
            &SignsFor::of_actions(actions, &[]),
            vec![both.clone()],
            Checkers::default(),
        )
        .checker_of(&key)
    };
    assert_eq!(ids(&[owners("freeze")]), Ok(OLDER));
    assert_eq!(ids(&[action("bob", "tokens", "credit")]), Ok(K1_CODE));
    assert_eq!(
        ids(&[owners("freeze"), action("bob", "tokens", "credit")]),
        Ok(K1_CODE)
    );
}

/// Whose records are read, and whose decides. An account a person named
/// as the holder of a key decides for that key; the senders' records are
/// looked at only for a key no named account holds.
#[test]
fn an_account_named_as_a_keys_holder_decides_before_the_senders() {
    let sent_by = |sender: &str| action(sender, "tokens", "credit");
    let named = |names: &[&str]| names.iter().map(|name| account(name)).collect::<Vec<_>>();

    // The records asked: the accounts named, then the senders; each once
    let actions = [
        sent_by("root"),
        sent_by("alice"),
        sent_by("root"),
        sent_by("bob"),
    ];
    assert_eq!(
        SignsFor::of_actions(&actions, &[]).accounts(),
        named(&["root", "alice", "bob"])
    );
    let signs_for = SignsFor::of_actions(&actions, &named(&["prod", "alice", "prod"]));
    assert_eq!(signs_for.named, named(&["prod", "alice"]));
    assert_eq!(signs_for.senders, named(&["root", "bob"]));
    assert_eq!(
        signs_for.accounts(),
        named(&["prod", "alice", "root", "bob"])
    );
    assert_eq!(
        SignsFor::of_actions(&[], &named(&["prod"])).accounts(),
        named(&["prod"])
    );
    assert!(SignsFor::of_actions(&[], &[]).accounts().is_empty());
    assert_eq!(
        SignsFor::of_accounts(&named(&["alice", "bob", "alice"]), &named(&["bob"])),
        SignsFor {
            named: named(&["bob"]),
            senders: named(&["alice"]),
            order: RoleOrder::ActiveFirst,
            has_key_of: false,
        }
    );

    // `sam` left `auth-sig` for an owner, `olga`; `auth-sig` still holds
    // sam's record, with the key under code its checker no longer holds.
    let (key, other) = (k1_key(1), k1_key(2));
    let sam = record("sam", stored(&key, OLD), stored(&key, OLD), vec![]);
    let olga = record("olga", stored(&key, K1_CODE), stored(&key, K1_CODE), vec![]);
    let now = Checkers::of_bytes(&packed_case("the default checker of each key type")).unwrap();
    let read = |senders: &[&str], names: &[&str], key: &[u8]| {
        let actions: Vec<Action> = senders.iter().map(|sender| sent_by(sender)).collect();
        ClaimIds::of(
            &SignsFor::of_actions(&actions, &named(names)),
            vec![sam.clone(), olga.clone()],
            now.clone(),
        )
        .checker_of(key)
    };
    // Named: olga's record decides, and sam's is not held against it
    assert_eq!(read(&["sam"], &["olga"], &key), Ok(K1_CODE));
    assert_eq!(read(&["sam", "olga"], &["olga"], &key), Ok(K1_CODE));
    assert_eq!(read(&["sam"], &["sam"], &key), Ok(OLD));
    // Not named: the sender's own record, as it is
    assert_eq!(read(&["sam"], &[], &key), Ok(OLD));
    // A named account that does not hold the key decides nothing for it
    assert_eq!(read(&["sam"], &["bob"], &key), Ok(OLD));
    // A record that was read for neither group is not looked at
    assert_eq!(read(&["bob"], &[], &key), Ok(K1_CODE));
    assert_eq!(read(&["bob"], &[], &other), Ok(K1_CODE));
    // Two of ONE group that hold the key under different ids: one claim
    // cannot count for both, among the named and among the senders
    let two = |first: &str, second: &str| {
        Err(NoChecker::StoredWithTwoIds {
            key: key.clone(),
            first: account(first),
            second: account(second),
            has_key_of: false,
        })
    };
    assert_eq!(read(&["bob"], &["olga", "sam"], &key), two("olga", "sam"));
    assert_eq!(read(&["sam", "olga"], &[], &key), two("sam", "olga"));
}

fn a_key() -> AnyPrivateKey {
    let key = generate_k1_private_key();
    AnyPrivateKey::from_str(&wif_encode(&key.secret, key.compressed, key.network).unwrap()).unwrap()
}

fn a_head() -> SigningHead {
    let mut id = [0x11; 32];
    id[..4].copy_from_slice(&387u32.to_be_bytes());
    SigningHead::of_block(
        387,
        &id,
        TimePointSec::from_ticks(1_800_000_000),
        claim_gas::DEFAULT_PAIR,
    )
}

fn a_transaction(head: &SigningHead) -> Transaction {
    Transaction {
        tapos: head.hash_tapos(),
        actions: vec![login_action(
            account("alice"),
            account("tokens"),
            "any action",
            0,
        )],
        claims: vec![],
    }
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[test]
fn a_transactions_claim_names_the_id_its_key_was_given() {
    let (key, second) = (a_key(), a_key());
    let head = a_head();
    let keys = [key.checked_by(OLD), second.checked_by(K1_CODE)];
    let signed = sign_transaction(a_transaction(&head), &head, &keys).unwrap();
    let packed = signed.transaction.bytes();
    let transaction: Transaction = psio::from_pssz(packed).unwrap();

    assert_eq!(transaction.claims.len(), 2);
    assert_eq!(signed.proofs.len(), 2);
    for (claim, (key, id)) in transaction
        .claims
        .iter()
        .zip([(&key, OLD), (&second, K1_CODE)])
    {
        // The 8 bytes a node reads as the id of the code that checks
        assert_eq!(claimed_code_id(claim), id);
        assert_eq!(claim.rawData[..], key.public_key()[..]);
        // In the packed transaction they are the id's bytes, in its order
        assert!(contains(packed, &id), "{}", hex(packed));
    }
    // What a claim named before: the number of the key type's checker
    // account. No byte of it is in the transaction.
    assert!(key_type(&key.public_key()) == Some(KeyType::Secp256k1));
    assert!(
        !contains(packed, &VERIFY_K1.value.to_le_bytes()),
        "{}",
        hex(packed)
    );

    // A sign-in is signed with the same keys: its claims name the ids too
    let signed = sign_login(a_transaction(&head), head.pair(), &keys[..1]).unwrap();
    let transaction: Transaction = psio::from_pssz(signed.transaction.bytes()).unwrap();
    assert_eq!(claimed_code_id(&transaction.claims[0]), OLD);

    // From what a tool read to the keys as they sign: the stored id for
    // the key the account holds, the list's for the other.
    let now = Checkers::of_bytes(&packed_case("the default checker of each key type")).unwrap();
    let alice = record(
        "alice",
        stored(&key.public_key(), OLD),
        stored(&k1_key(7), OLD),
        vec![],
    );
    let ids = ClaimIds::new(now, vec![alice.clone()]);
    let read = ids.keys(&[key.clone(), second.clone()]).unwrap();
    assert_eq!((read[0].checker(), read[1].checker()), (OLD, K1_CODE));
    assert_eq!(claimed_code_id(&read[0].claim()), OLD);
    assert_eq!(read[1].claim().rawData[..], second.public_key()[..]);
    // A key with no id to read signs nothing
    assert_eq!(
        ClaimIds::new(Checkers::default(), vec![alice])
            .keys(&[key, second])
            .unwrap_err(),
        NoChecker::NotOnThisChain { checker: VERIFY_K1 }
    );
}

/// What a person gave a key's checker as, `VERIFIER=KEY`, is not a form
/// of a key that signs any more: the id is in the account's record.
#[test]
fn a_key_that_signs_is_given_alone() {
    let key = generate_k1_private_key();
    let wif = wif_encode(&key.secret, key.compressed, key.network).unwrap();
    assert!(AnyPrivateKey::from_str(&wif).is_ok());
    let refusal = AnyPrivateKey::from_str(&format!("verify-k1={wif}"))
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("give the key alone"), "{refusal}");
    // The refusal does not repeat the key
    assert!(!refusal.contains(&wif), "{refusal}");
}

/// The line for a push that a node refused says which key signed as a key
/// no account holds, and the accounts `auth-sig` was asked about, with a
/// record or without one. A key
/// whose id came from a record is not spoken of. A tool that has the
/// option to name an account is told of it, or, where an account was
/// named with it, that the account does not hold the key; a tool without
/// the option is told of none.
#[test]
fn a_key_that_signed_as_no_accounts_key_is_named_with_the_accounts_asked_about() {
    let now = Checkers::of_bytes(&packed_case("the default checker of each key type")).unwrap();
    let (alices, prods) = (a_key(), a_key());
    let stored_key = stored(&alices.public_key(), OLD);
    let alice = record("alice", stored_key.clone(), stored_key, vec![]);
    let both = [alices.clone(), prods.clone()];
    // The line for what a tool read, given what it says of the transaction
    // and the keys it signs with (`alice`'s is in her record, where that
    // was read; the other is in none)
    let read = |signs_for: SignsFor, signing: &[AnyPrivateKey]| {
        let keys = ClaimIds::of(&signs_for, vec![alice.clone()], now.clone())
            .keys(signing)
            .unwrap();
        let held_by_alice = signs_for.accounts().contains(&account("alice"));
        for key in &keys {
            let alices_own = key.claim().rawData == alices.public_key();
            assert_eq!(key.from_the_list(), !(alices_own && held_by_alice));
        }
        key_of_hint(&keys).unwrap()
    };

    // The ending is the end of what `psibase key show KEY` prints
    let ending = key_ending(&prods.public_key());
    assert_eq!(ending.chars().count(), 8);
    assert!(
        public_key_pem(&prods.public_key()).contains(&format!("{ending}\n-----END PUBLIC KEY")),
        "{ending}"
    );

    // `alice` sends, with a tool that has the option, and no account was
    // named: the key, her account, and how to name the key's account. The
    // option reaches the keys `auth-sig` holds, and the line does not
    // promise more: a shared account's member keys are not read.
    let hint = read(
        SignsFor::of_accounts(&[account("alice")], &[]).with_key_of(),
        &both,
    );
    assert!(hint.contains(&format!("`...{ending}`")), "{hint}");
    assert!(!hint.contains(&key_ending(&alices.public_key())), "{hint}");
    assert!(
        hint.contains("auth-sig holds it for none of the accounts it was asked about (`alice`)"),
        "{hint}"
    );
    assert!(
        hint.contains("If auth-sig holds it for another account"),
        "{hint}"
    );
    assert!(hint.contains("--key-of ACCOUNT"), "{hint}");
    assert!(hint.contains("auth-multi"), "{hint}");
    assert!(!hint.contains('\n'), "{hint}: more than one line");

    // `carol` was named as the holder and does not hold the key (she has
    // no record; `alice`, named too, holds another key): the line says
    // that of both, and does not ask for an account to be named. It says
    // that `auth-sig` was asked about them, which is so of `carol` and of
    // `root` too: neither has a record, and none is said to have been
    // read.
    let named = [account("carol"), account("alice")];
    let said = read(
        SignsFor::of_accounts(&[account("root")], &named).with_key_of(),
        &both,
    );
    assert!(said.contains(&format!("`...{ending}`")), "{said}");
    assert!(
        said.contains("it was asked about (`carol`, `alice`, named with --key-of; `root`)"),
        "{said}"
    );
    assert!(!said.contains("records were read"), "{said}");
    assert!(!said.contains("--key-of ACCOUNT"), "{said}");
    assert!(!said.contains('\n'), "{said}: more than one line");

    // A tool asks about fewer accounts than send its transactions
    // (`burst-transfer`: the funder and the named ones; `root` and the
    // accounts it makes send too): the line names the accounts that were
    // asked about, and says nothing of senders.
    let funded = SignsFor::of_accounts(&[account("funder")], &[account("carol")]).with_key_of();
    let said = read(funded, std::slice::from_ref(&prods));
    assert!(
        said.contains("it was asked about (`carol`, named with --key-of; `funder`)"),
        "{said}"
    );
    assert!(!said.contains("sender"), "{said}");

    // A tool without the option (a load tool, a program with one key):
    // the key and the accounts asked about, and nothing of an option.
    let said = read(SignsFor::of_accounts(&[account("alice")], &[]), &both);
    assert!(said.contains(&format!("`...{ending}`")), "{said}");
    assert!(said.contains("it was asked about (`alice`)"), "{said}");
    assert!(!said.contains("--key-of"), "{said}");
    assert!(!said.contains("option"), "{said}");

    // Every key's id came from a record: there is no line
    let ids = ClaimIds::new(now.clone(), vec![alice.clone()]);
    let keys = ids.keys(std::slice::from_ref(&alices)).unwrap();
    assert_eq!(key_of_hint(&keys), None);
    // A key given its id by hand (a test, a program) is not one of the list
    assert_eq!(key_of_hint(&[prods.checked_by(OLD)]), None);
}

// ------------------------------------- the record, read from auth-sig by pql

/// Bytes as a C++ query service answers them (psio's `hex`).
#[derive(Clone, Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(transparent)]
pub struct Bytes(pub Vec<u8>);
psio::graphql_scalar!(Bytes as "Bytes");

/// The 8 bytes of a code id.
#[derive(Clone, Debug, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
#[psio(transparent)]
pub struct Id(pub [u8; 8]);
psio::graphql_scalar!(Id as "CodeId");

/// `auth-sig`'s query service, as far as a signer asks it: `account(name)`
/// with the record's keys. `$member: $ty` is how it names a key's checker.
macro_rules! auth_sig {
    ($module:ident, $member:ident: $ty:ty) => {
        mod $module {
            use super::*;

            #[derive(Clone, psio::GraphqlObject)]
            pub struct AuthKey {
                pub key: Bytes,
                pub $member: $ty,
            }

            #[derive(Clone, psio::GraphqlObject)]
            pub struct AccountStatus {
                pub owner: AuthKey,
                pub active: AuthKey,
                pub prior_owners: Vec<AuthKey>,
            }

            pub struct Query(pub Vec<(AccountNumber, AccountStatus)>);

            #[psio::graphql_object]
            impl Query {
                fn account(&self, name: AccountNumber) -> Option<AccountStatus> {
                    self.0
                        .iter()
                        .find(|(account, _)| *account == name)
                        .map(|(_, status)| status.clone())
                }
            }
        }
    };
}

// The form of the rule: the id stored with the key, 8 bytes
auth_sig!(by_id, checker: Id);
// The form of before: the checker's account
auth_sig!(by_account, verifier: AccountNumber);
// An id in text
auth_sig!(id_in_text, checker: String);
// A number where the id is, and the checker's account under the id's name
auth_sig!(id_as_number, checker: u64);
auth_sig!(account_as_checker, checker: AccountNumber);
// Bytes of any length where the id is
auth_sig!(any_bytes, checker: Bytes);

/// A service that fails where it is asked for the record.
mod failing {
    use super::*;

    pub struct Query;

    #[psio::graphql_object]
    impl Query {
        fn account(&self, name: AccountNumber) -> Result<Option<by_id::AccountStatus>, String> {
            Err(format!("the table of `{name}` is closed"))
        }
    }
}

/// What a service publishes at `GET /pql-schema`.
fn published<Q: psio::graphql::Object>() -> Vec<u8> {
    psio::graphql::service::published_schema::<Q>().unwrap().0
}

/// What a service answers a `POST /pql`.
fn answered<Q: psio::graphql::Object>(service: &Q, body: &[u8]) -> Vec<u8> {
    psio::graphql::service::answer(service, body, &psio::graphql::Limits::default())
}

fn alices_record() -> (by_id::Query, StoredKeys) {
    let (owner, active, prior) = (k1_key(1), r1_key(2), p384_key(3));
    let key = |key: &[u8], id: CodeId| by_id::AuthKey {
        key: Bytes(key.to_vec()),
        checker: Id(id),
    };
    let service = by_id::Query(vec![(
        account("alice"),
        by_id::AccountStatus {
            owner: key(&owner, OLD),
            active: key(&active, R1_CODE),
            prior_owners: vec![key(&prior, OLDER), key(&owner, K1_CODE)],
        },
    )]);
    let read = record(
        "alice",
        stored(&owner, OLD),
        stored(&active, R1_CODE),
        vec![stored(&prior, OLDER), stored(&owner, K1_CODE)],
    );
    (service, read)
}

/// What the service of `alices_record` answers when asked for `alice`:
/// the bytes, as psio's engine wrote them. A reader that reads these reads
/// what a service of the rule's form answers.
const ALICES_ANSWER: &str = concat!(
    // tag 0 (the query ran), 339 bytes of data, then each record's offsets
    "005301000004000000040000000c0000000c000000540000009f0000000c0000000c000000",
    // the owner key's checker (OLD), then the key (secp256k1)
    "0123456789abcdef",
    "3036301006072a8648ce3d020106052b8104000a0322000201010101010101010101010101010101",
    "01010101010101010101010101010101",
    // offsets
    "0c0000000c000000",
    // the active key's checker (R1_CODE), then the key (P-256)
    "98a79e4eef215b72",
    "3039301306072a8648ce3d020106082a8648ce3d0301070322000202020202020202020202020202",
    "02020202020202020202020202020202020202",
    // offsets
    "08000000600000000c0000000c000000",
    // a replaced owner key's checker (OLDER), then the key (P-384)
    "fedcba9876543210",
    "3046301006072a8648ce3d020106052b810400220332000203030303030303030303030303030303",
    "0303030303030303030303030303030303030303030303030303030303030303",
    // offsets
    "0c0000000c000000",
    // the owner key again, replaced once under another checker (K1_CODE)
    "93a44bbb96c75121",
    "3036301006072a8648ce3d020106052b8104000a0322000201010101010101010101010101010101",
    "01010101010101010101010101010101",
);

#[test]
fn an_accounts_stored_keys_are_asked_by_pql_and_read_with_their_ids() {
    let (service, alices) = alices_record();
    let alice = account("alice");
    let query = StoredKeysQuery::of_schema(&published::<by_id::Query>()).unwrap();

    // The account is asked by its number: the request ends with its 8 bytes
    let body = query.request(alice).unwrap();
    assert!(body.ends_with(&alice.value.to_le_bytes()), "{}", hex(&body));
    assert_ne!(body, query.request(account("bob")).unwrap());

    let answer = answered(&service, &body);
    assert_eq!(hex(&answer), ALICES_ANSWER);
    let read = query.read(alice, &unhex(ALICES_ANSWER)).unwrap();
    assert_eq!(read, Some(alices.clone()));
    // Every id came as its 8 bytes: they are in the answer, in order
    for id in [OLD, R1_CODE, OLDER, K1_CODE] {
        assert!(contains(&answer, &id));
    }

    // An account `auth-sig` has no record of: nothing, and no error
    let bob = account("bob");
    let answer = answered(&service, &query.request(bob).unwrap());
    assert_eq!(query.read(bob, &answer).unwrap(), None);

    // What was read is what a signer is given: the stored id of each key
    let ids = ClaimIds::new(Checkers::default(), vec![alices]);
    assert_eq!(ids.checker_of(&k1_key(1)), Ok(OLD));
    assert_eq!(ids.checker_of(&r1_key(2)), Ok(R1_CODE));
    assert_eq!(ids.checker_of(&p384_key(3)), Ok(OLDER));
}

#[test]
fn a_service_that_does_not_answer_a_keys_checker_as_an_id_is_not_read() {
    let refused = |published: &[u8]| match StoredKeysQuery::of_schema(published) {
        Ok(_) => panic!("read"),
        Err(e) => e.to_string(),
    };
    // The form of before: the checker's account under `verifier`
    let words = refused(&published::<by_account::Query>());
    assert!(words.contains("`key`, `checker`"), "{words}");
    // Under the id's own name, what is no id: text is not parsed, a
    // number is not taken for 8 bytes, an account's name or number is not
    // an id. Each is refused for what `checker` is answered as.
    let not_bytes = |published: &[u8]| match StoredKeysQuery::of_schema(published) {
        Ok(_) => "read".to_string(),
        Err(e) => {
            let words = e.to_string();
            let reason = words.contains("does not answer `owner { checker }` as bytes")
                && words.contains("never from text, a number or an account");
            if reason {
                "refused as no bytes".to_string()
            } else {
                words
            }
        }
    };
    assert_eq!(
        [
            ("text", not_bytes(&published::<id_in_text::Query>())),
            ("a number", not_bytes(&published::<id_as_number::Query>())),
            (
                "an account",
                not_bytes(&published::<account_as_checker::Query>())
            ),
        ],
        [
            ("text", "refused as no bytes".to_string()),
            ("a number", "refused as no bytes".to_string()),
            ("an account", "refused as no bytes".to_string()),
        ]
    );
    // Not a schema
    refused(b"");
    refused(b"<html>404</html>");
}

#[test]
fn an_id_that_is_not_8_bytes_or_names_no_code_is_refused() {
    let alice = account("alice");
    let query = StoredKeysQuery::of_schema(&published::<any_bytes::Query>()).unwrap();
    let read = |checker: &[u8]| {
        let key = |checker: &[u8]| any_bytes::AuthKey {
            key: Bytes(k1_key(1)),
            checker: Bytes(checker.to_vec()),
        };
        let service = any_bytes::Query(vec![(
            alice,
            any_bytes::AccountStatus {
                owner: key(&OLD),
                active: key(&OLD),
                prior_owners: vec![key(&OLD), key(checker)],
            },
        )]);
        query.read(alice, &answered(&service, &query.request(alice).unwrap()))
    };
    assert_eq!(
        read(&K1_CODE).unwrap().unwrap().prior_owners[1],
        stored(&k1_key(1), K1_CODE)
    );
    for bad in [&K1_CODE[..7], &[K1_CODE, K1_CODE].concat()[..9], &[]] {
        let words = read(bad).unwrap_err().to_string();
        assert!(words.contains("an id is 8 bytes"), "{words}");
    }
    let words = read(&[0; 8]).unwrap_err().to_string();
    assert!(words.contains("name no code"), "{words}");
}

#[test]
fn an_answer_that_is_not_the_record_is_an_error_and_never_no_record() {
    let (service, alices) = alices_record();
    let alice = account("alice");
    let query = StoredKeysQuery::of_schema(&published::<by_id::Query>()).unwrap();
    let body = query.request(alice).unwrap();
    let answer = answered(&service, &body);
    assert_eq!(query.read(alice, &answer).unwrap(), Some(alices));
    let refused = |answer: &[u8]| query.read(alice, answer).unwrap_err().to_string();

    // Cut short, longer, or not an answer at all
    refused(&answer[..answer.len() - 1]);
    refused(&[&answer[..], &[0]].concat());
    refused(b"");
    refused(b"<html>502</html>");
    // The service refused the question
    let words = refused(&[&[1u8][..], b"not a pql request"].concat());
    assert!(words.contains("not a pql request"), "{words}");
    // The service has other code than the schema was read from: here, a
    // service that answers the checker in another type
    let other = any_bytes::Query(vec![]);
    assert_eq!(answered(&other, &body), [2]);
    refused(&[2]);

    // A service that failed to read the record answers "null" with its
    // reason. That is an error: read as "no record" it would send a
    // stored key to the node's list for its id.
    let query = StoredKeysQuery::of_schema(&published::<failing::Query>()).unwrap();
    let answer = answered(&failing::Query, &query.request(alice).unwrap());
    let words = query.read(alice, &answer).unwrap_err().to_string();
    assert!(words.contains("the table of `alice` is closed"), "{words}");
}
