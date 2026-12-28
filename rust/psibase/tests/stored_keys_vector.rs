//! The library's reader of an account's stored keys
//! (`psibase::StoredKeysQuery`: what signs for an account asks `auth-sig`'s
//! query service through it), held to bytes that service itself answered
//! (gofractally/psibase#3275).
//!
//! The file is `packages/system/AuthSig/test/vectors/record-pql.json`. Its
//! bytes are written by the service's own test
//! (`packages/system/AuthSig/test/src/AuthSig-pql-test.cpp`) from the
//! running service, and that test holds the service to them; nothing here
//! writes them. Each case says in `record` what is stored for its account,
//! in plain members, and has under `narrow` the request and the answer of
//! the selection this reader asks. So the service and the reader are held
//! to ONE file, each from its own side.
//!
//! The query is compiled here against `packages/system/AuthSig/schema.bin`,
//! which the same test holds to the schema the service publishes.
#![cfg(not(target_family = "wasm"))]

use psibase::{AccountNumber, StoredKey, StoredKeys, StoredKeysQuery};
use serde_json::Value;

/// A file of the `auth-sig` package, in the source tree.
fn auth_sig(file: &str) -> String {
    format!(
        "{}/../../packages/system/AuthSig/{file}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn vector() -> Value {
    let path = auth_sig("test/vectors/record-pql.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The file's bytes are lower-case hex.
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

/// A member that is there: one that is absent is not read as null.
fn member<'a>(of: &'a Value, name: &str) -> &'a Value {
    of.get(name)
        .unwrap_or_else(|| panic!("no member `{name}` in {of}"))
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    member(of, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is not text in {of}"))
}

/// A key in the file's plain members: `key` is its DER bytes, `checker`
/// the 32 bytes stored with it, the hash of its checker's code.
fn stored(key: &Value) -> StoredKey {
    StoredKey {
        key: unhex(text(key, "key")),
        checker: unhex(text(key, "checker"))
            .try_into()
            .unwrap_or_else(|given: Vec<u8>| panic!("a checker of {} bytes in {key}", given.len())),
    }
}

/// What a case says is stored for its account, as the reader gives it.
/// `None`: the case's `record` is null, the account has no record.
fn stored_keys(account: AccountNumber, case: &Value) -> Option<StoredKeys> {
    let record = member(case, "record");
    if record.is_null() {
        return None;
    }
    assert_eq!(text(record, "account"), text(case, "account"));
    let prior_owners = member(record, "priorOwners")
        .as_array()
        .unwrap_or_else(|| panic!("`priorOwners` is no list in {record}"));
    Some(StoredKeys {
        account,
        owner: stored(member(record, "owner")),
        active: stored(member(record, "active")),
        prior_owners: prior_owners.iter().map(stored).collect(),
    })
}

/// Fails when the request the library makes for an account differs by one
/// byte from the one the service's test compiled and sent (another
/// selection, another order of its members, the account in another form
/// than its number), or when the reader does not give, for the answer the
/// service wrote, exactly what the case says is stored: the owner key, the
/// active key and each replaced owner key, each with the 32 bytes of its
/// checker's hash, and nothing for the account that has no record.
#[test]
fn stored_keys_are_asked_and_read_as_auth_sigs_own_vector_has_them() {
    let path = auth_sig("schema.bin");
    let schema = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let query = StoredKeysQuery::of_schema(&schema).unwrap_or_else(|e| panic!("{path}: {e:#}"));

    let file = vector();
    let cases = member(&file, "cases")
        .as_array()
        .unwrap_or_else(|| panic!("`cases` is no list"));
    // no record; owner and active; prior owner keys; a pending change; a
    // key stored with another id than its type's default checker holds
    assert_eq!(cases.len(), 5);

    let (mut without_record, mut with_prior_owners) = (0, 0);
    for case in cases {
        let name = text(case, "name");
        let account = AccountNumber::from_exact(text(case, "account"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let narrow = member(case, "narrow");

        // What is asked: the bytes the service was sent
        let request = query
            .request(account)
            .unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert_eq!(
            hex(&request),
            text(narrow, "request"),
            "{name}: the request"
        );

        // What is read from the bytes the service answered
        let answer = unhex(text(narrow, "answer"));
        let read = query
            .read(account, &answer)
            .unwrap_or_else(|e| panic!("{name}: the answer is not read: {e:#}"));
        let held = stored_keys(account, case);
        assert_eq!(read, held, "{name}: what is read from the answer");

        match &held {
            None => without_record += 1,
            Some(keys) if !keys.prior_owners.is_empty() => with_prior_owners += 1,
            Some(_) => {}
        }
    }
    // The file still has the cases this reading is held by
    assert_eq!((without_record, with_prior_owners), (1, 1));
}
