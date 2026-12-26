//! THE MAKER AND THE READER HELD TO AUTH-SIG'S OWN VECTOR
//! (gofractally/psibase#3275).
//!
//! `../test/vectors/record-pql.json` is what the query service's own test
//! wrote from the running service: for each case the request that asks for
//! an account's record and the whole body of the answer, beside the record
//! in plain members. This crate's maker must write that request and its
//! reader must read that answer as that record, for every case. Neither
//! side is bent to the other here: a case the reader does not read as the
//! file says is a finding about one of them.
//!
//! An account's number is taken from its name by the client plugins' own
//! codec, which has no part in the bytes of the file.

use auth_sig_record::{
    read, request, ChangeKind, Key, NotRecord, Pending, PriorOwner, Record, State, Time,
};
use psibase_client_plugin::AccountNumber;
use serde_json::Value;

const VECTOR: &str = include_str!("../../test/vectors/record-pql.json");

fn cases() -> Vec<Value> {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    file["cases"].as_array().expect("`cases`").clone()
}

fn case(account: &str) -> Value {
    cases()
        .into_iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"))
}

/// A member that must be there: a case without it is not read as if it
/// were null.
fn member<'a>(of: &'a Value, name: &str) -> &'a Value {
    of.get(name)
        .unwrap_or_else(|| panic!("no member `{name}` in {of}"))
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    member(of, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is not text in {of}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex: {text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn number(name: &str) -> u64 {
    AccountNumber::from_text(name)
        .unwrap_or_else(|| panic!("`{name}` is no account"))
        .value
}

fn name(number: u64) -> String {
    AccountNumber::new(number).text()
}

/// None: the member is null.
fn optional<'a>(of: &'a Value, name: &str) -> Option<&'a Value> {
    Some(member(of, name)).filter(|value| !value.is_null())
}

fn u32_of(value: &Value) -> u32 {
    u32::try_from(value.as_u64().expect("a number")).expect("32 bits")
}

fn key_of(key: &Value) -> Key {
    Key {
        checker: unhex(text(key, "checker"))
            .try_into()
            .expect("a checker is 8 bytes"),
        key: unhex(text(key, "key")),
        seq: member(key, "seq").as_u64().expect("`seq`"),
    }
}

/// A time of the file, read by psio's own reader of RFC 3339 text.
fn time_of(text: &str) -> Time {
    let point = psio::time::TimePoint::<psio::time::Seconds>::from_rfc3339(text).expect("a time");
    let time = Time::of_seconds(point.ticks()).expect("a time with a text");
    // The text the crate writes for it is the file's.
    assert_eq!(time.text(), text);
    time
}

fn state_of(name: &str) -> State {
    let state = match name {
        "normal" => State::Normal,
        "paused" => State::Paused,
        "frozen" => State::Frozen,
        other => panic!("the file has a state `{other}`"),
    };
    assert_eq!(state.name(), name);
    state
}

fn kind_of(name: &str) -> ChangeKind {
    let kind = match name {
        "ownerKeys" => ChangeKind::OwnerKeys,
        "partner" => ChangeKind::Partner,
        "delays" => ChangeKind::Delays,
        other => panic!("the file has a kind `{other}`"),
    };
    assert_eq!(kind.name(), name);
    kind
}

/// The record of a case, from its plain members; None: it has no record.
fn record_of(case: &Value) -> Option<Record> {
    let record = optional(case, "record")?;
    Some(Record {
        account: number(text(record, "account")),
        owner: key_of(member(record, "owner")),
        active: key_of(member(record, "active")),
        partner: optional(record, "partner").map(|p| number(p.as_str().expect("a name"))),
        pause_seconds: u32_of(member(record, "pauseSeconds")),
        freeze_seconds: u32_of(member(record, "freezeSeconds")),
        state: state_of(text(record, "state")),
        state_since: optional(record, "stateSince").map(|t| time_of(t.as_str().expect("a time"))),
        state_until: optional(record, "stateUntil").map(|t| time_of(t.as_str().expect("a time"))),
        pending: optional(record, "pending").map(|pending| Pending {
            kind: kind_of(text(pending, "kind")),
            owner: optional(pending, "owner").map(key_of),
            active: optional(pending, "active").map(key_of),
            partner: optional(pending, "partner").map(|p| number(p.as_str().expect("a name"))),
            pause_seconds: optional(pending, "pauseSeconds").map(u32_of),
            freeze_seconds: optional(pending, "freezeSeconds").map(u32_of),
            requested: time_of(text(pending, "requested")),
        }),
        prior_owners: member(record, "priorOwners")
            .as_array()
            .expect("`priorOwners`")
            .iter()
            .map(|prior| PriorOwner {
                key: key_of(prior),
                expires: time_of(text(prior, "expires")),
                paused: member(prior, "paused").as_bool().expect("`paused`"),
            })
            .collect(),
        next_request_id: u32_of(member(record, "nextRequestId")),
    })
}

/// THE FAULTS THIS CATCHES: a request that is not, byte for byte, the one
/// the service's own test sent (another selection, the account's number in
/// another place or order, parameters where the file has none); and a
/// reader that reads the service's answer otherwise than the file's plain
/// members say (a member skipped, two keys swapped, a checker taken from
/// elsewhere, a record made up where there is none).
#[test]
fn an_accounts_record_is_asked_and_read_as_auth_sigs_own_vector_has_it() {
    let cases = cases();
    assert_eq!(cases.len(), 5, "the cases of the file");
    let mut records = Vec::new();
    for case in &cases {
        let account = number(text(case, "account"));
        let said = text(case, "name");
        assert_eq!(
            hex(&request(account)),
            text(case, "request"),
            "the request of: {said}"
        );
        let read = read(account, &unhex(text(case, "answer")));
        assert_eq!(read, Ok(record_of(case)), "the answer of: {said}");
        records.extend(read.unwrap());
    }
    // What the cases are there for is in what was read: one account
    // without a record; prior owner keys, of two different ids; a pending
    // change with both keys, of a third id; a key whose id is not the one
    // of its account's other key.
    assert_eq!(records.len(), 4);
    let with_prior: Vec<_> = records
        .iter()
        .filter(|r| !r.prior_owners.is_empty())
        .collect();
    assert_eq!(with_prior.len(), 1);
    let prior = &with_prior[0].prior_owners;
    assert_eq!(prior.len(), 2);
    assert_ne!(prior[0].key.checker, prior[1].key.checker);
    assert_eq!((prior[0].paused, prior[1].paused), (false, true));
    let pending: Vec<_> = records.iter().filter_map(|r| r.pending.as_ref()).collect();
    assert_eq!(pending.len(), 1);
    let (owner, active) = (
        pending[0].owner.as_ref().unwrap(),
        pending[0].active.as_ref().unwrap(),
    );
    assert_ne!(owner.key, active.key);
    assert!(records.iter().all(|r| r.owner.checker != owner.checker));
    assert_eq!(
        records
            .iter()
            .filter(|r| r.owner.checker != r.active.checker)
            .count(),
        1
    );
    assert_eq!(
        records.iter().filter(|r| r.state == State::Paused).count(),
        1
    );
    assert_eq!(records.iter().filter(|r| r.partner.is_some()).count(), 2);
}

/// `answer` with the `nth` place where the 8 bytes `id` stand made 8 zero
/// bytes.
fn without_id(answer: &[u8], id: &str, nth: usize) -> Vec<u8> {
    let id = unhex(id);
    let at = answer
        .windows(8)
        .enumerate()
        .filter(|(_, window)| *window == id.as_slice())
        .map(|(at, _)| at)
        .nth(nth)
        .expect("the id is in the answer that many times");
    let mut out = answer.to_vec();
    out[at..at + 8].fill(0);
    out
}

/// THE FAULT THIS CATCHES: a key handed on with an id of 8 zero bytes,
/// which name no code, so that a claim would be made for no checker at
/// all. Whichever key of the record has it, the record is refused whole,
/// and the refusal says which key.
#[test]
fn a_key_whose_stored_id_is_8_zero_bytes_is_refused_in_words() {
    let answer = |account: &str| unhex(text(&case(account), "answer"));
    // erin: the owner key and the active key have different ids.
    let erin = number("erin");
    let refused = |answer: Vec<u8>, account: u64| read(account, &answer).unwrap_err();
    assert_eq!(
        refused(without_id(&answer("erin"), "1234567890123456", 0), erin),
        NotRecord::NoCode { key: "owner" }
    );
    let active = refused(without_id(&answer("erin"), "98a79e4eef215b72", 0), erin);
    assert_eq!(active, NotRecord::NoCode { key: "active" });
    assert_eq!(
        active.words(name),
        "the id stored with the key `active` is 8 zero bytes, which name no code"
    );
    assert!(!active.permission_denied());
    // dave: the two keys of the pending change, which alone have their id.
    let dave = number("dave");
    assert_eq!(
        refused(without_id(&answer("dave"), "191c49b64864b6ba", 0), dave),
        NotRecord::NoCode {
            key: "pending.owner"
        }
    );
    assert_eq!(
        refused(without_id(&answer("dave"), "191c49b64864b6ba", 1), dave),
        NotRecord::NoCode {
            key: "pending.active"
        }
    );
    // carol: the first of the prior owner keys, which alone has its id.
    assert_eq!(
        refused(
            without_id(&answer("carol"), "93a44bbb96c75121", 0),
            number("carol")
        ),
        NotRecord::NoCode { key: "priorOwners" }
    );
}

/// An answer that says a field failed: no data, and the error.
fn failed(message: &str) -> Vec<u8> {
    let errors = vec![psio::graphql::FieldError {
        message: message.to_string(),
        path: vec![0],
    }];
    let mut answer = vec![0, 0, 0, 0, 0];
    answer.extend(psio::pssz::to_pssz(&errors));
    answer
}

/// THE FAULTS THIS CATCHES: an answer that is no record read as "the
/// account has no record" (a refused request, a field that failed, other
/// definitions, bytes cut short or with more after them); a refusal that
/// loses the service's reason; "you may not be told" not told apart from
/// the other refusals; and the record of one account handed on as the
/// record of another.
#[test]
fn what_is_no_record_is_refused_in_words_and_never_read_as_no_record() {
    let alice = number("alice");
    let answer = unhex(text(&case("alice"), "answer"));

    let mut refused = vec![1];
    refused.extend(b"permission denied: only bob is told");
    let why = read(alice, &refused).unwrap_err();
    assert_eq!(
        why,
        NotRecord::Refused("permission denied: only bob is told".to_string())
    );
    assert!(why.permission_denied());
    assert_eq!(why.reason(), Some("permission denied: only bob is told"));
    assert_eq!(
        why.words(name),
        "the account service refused: permission denied: only bob is told"
    );
    let why = read(alice, b"\x01the query is too large").unwrap_err();
    assert!(!why.permission_denied());

    let why = read(alice, &failed("permission denied: sign in as bob")).unwrap_err();
    assert_eq!(
        why,
        NotRecord::Failed {
            at: "account".to_string(),
            why: "permission denied: sign in as bob".to_string()
        }
    );
    assert!(why.permission_denied());
    assert_eq!(
        why.words(name),
        "the account service could not answer `account`: permission denied: sign in as bob"
    );
    assert!(!read(alice, &failed("the table could not be read"))
        .unwrap_err()
        .permission_denied());

    assert_eq!(read(alice, &[2]), Err(NotRecord::OtherDefinitions));
    assert!(!NotRecord::OtherDefinitions.permission_denied());

    // Bytes that are no answer, or not this query's: none, a tag nobody
    // answers, the answer cut short, the answer with a byte after it, and
    // an answer with neither data nor a field that failed.
    for bytes in [
        Vec::new(),
        vec![3],
        answer[..answer.len() - 1].to_vec(),
        [answer.as_slice(), &[0]].concat(),
        vec![0, 0, 0, 0, 0],
    ] {
        match read(alice, &bytes) {
            Err(NotRecord::NotAnAnswer(_)) => {}
            other => panic!("{} read as {other:?}", hex(&bytes)),
        }
    }

    // The record of alice, where bob's was asked.
    let bob = number("bob");
    let why = read(bob, &answer).unwrap_err();
    assert_eq!(
        why,
        NotRecord::AnotherAccount {
            asked: bob,
            answered: alice
        }
    );
    assert_eq!(
        why.words(name),
        "the account service answered the record of `alice`, not of `bob`"
    );
}

/// THE FAULT THIS CATCHES: a state the service does not have, read as one
/// it has. The state is one byte of the answer, at the same place in every
/// record (the record's members before it have fixed sizes).
#[test]
fn a_state_the_service_does_not_name_is_refused() {
    const STATE_AT: usize = 45;
    let dave = number("dave");
    let mut answer = unhex(text(&case("dave"), "answer"));
    assert_eq!(
        unhex(text(&case("alice"), "answer"))[STATE_AT],
        State::Normal.number()
    );
    assert_eq!(answer[STATE_AT], State::Paused.number());
    answer[STATE_AT] = State::Frozen.number();
    assert_eq!(read(dave, &answer).unwrap().unwrap().state, State::Frozen);
    answer[STATE_AT] = 3;
    let why = read(dave, &answer).unwrap_err();
    assert_eq!(why, NotRecord::NoSuchState(3));
    assert_eq!(
        why.words(name),
        "a state numbered 3, which is none of normal, paused, frozen"
    );
    assert_eq!(ChangeKind::of_number(3), None);
    assert_eq!(Time::of_seconds(253_402_300_800), None);
    assert_eq!(
        Time::of_seconds(253_402_300_799).unwrap().text(),
        "9999-12-31T23:59:59Z"
    );
}

/// The enumerators of the scalar `scalar` of the published schema, as the
/// field `field` of the type `object` has it.
fn enumerators(object: &str, field: &str, scalar: &str) -> Vec<(String, u64)> {
    use psio::graphql::{FieldType, GqlSchema};
    use psio::pssz_schema_ir::AnyValue;
    let schema = GqlSchema::from_bytes(include_bytes!("../../schema.bin")).expect("the schema");
    let object = schema
        .objects
        .iter()
        .find(|o| o.name == object)
        .expect("the type");
    let slot = object
        .slots
        .iter()
        .flatten()
        .find(|slot| slot.name == field)
        .expect("the field");
    let FieldType::Leaf { name, wire } = &slot.ty else {
        panic!("`{field}` is no scalar");
    };
    assert_eq!(name, scalar);
    let AnyValue::Custom(custom) = &schema.ir.resolve(wire).expect("the wire type").value else {
        panic!("`{scalar}` is not a named scalar");
    };
    let AnyValue::Enum(named) = &custom.r#type.value else {
        panic!("`{scalar}` is not an enumeration");
    };
    named
        .members
        .iter()
        .map(|m| (m.name.clone(), m.value as u64))
        .collect()
}

/// THE FAULT THIS CATCHES: a state or a kind of change named or numbered
/// otherwise than the service's published schema has it, so that `paused`
/// is said of an account that is frozen.
#[test]
fn states_and_kinds_are_numbered_and_named_as_the_published_schema_has_them() {
    assert_eq!(
        enumerators("AccountStatus", "state", "AccountState"),
        State::ALL.map(|s| (s.name().to_string(), u64::from(s.number())))
    );
    assert_eq!(
        enumerators("PendingChange", "kind", "ChangeKind"),
        ChangeKind::ALL.map(|k| (k.name().to_string(), u64::from(k.number())))
    );
    for state in State::ALL {
        assert_eq!(State::of_number(state.number()), Some(state));
    }
    for kind in ChangeKind::ALL {
        assert_eq!(ChangeKind::of_number(kind.number()), Some(kind));
    }
}

/// THE FAULT THIS CATCHES: a key's text that is not the text the chain's
/// libraries write for the same bytes. The pair is the one both of them
/// are held to (libraries/psibase/common/tests/rust-twins.json); base64's
/// three endings are RFC 4648's own examples.
#[test]
fn a_keys_text_is_the_pem_text_the_chains_libraries_write() {
    let twins: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../libraries/psibase/common/tests/rust-twins.json"
        ))
        .expect("the twins file"),
    )
    .expect("JSON");
    let keys: Vec<&Value> = twins["vectors"]
        .as_array()
        .expect("`vectors`")
        .iter()
        .filter(|vector| vector["type"] == "SubjectPublicKeyInfo")
        .collect();
    assert!(!keys.is_empty());
    let key = |der: Vec<u8>| Key {
        checker: [1; 8],
        key: der,
        seq: 0,
    };
    for vector in keys {
        let pem: String = serde_json::from_str(text(vector, "ijson")).expect("JSON text");
        assert_eq!(key(unhex(text(vector, "pssz"))).pem(), pem);
    }
    for (bytes, base64) in [
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(
            key(bytes.as_bytes().to_vec()).pem(),
            format!("-----BEGIN PUBLIC KEY-----\n{base64}\n-----END PUBLIC KEY-----\n")
        );
    }
}
