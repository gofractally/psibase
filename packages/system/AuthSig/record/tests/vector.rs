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
//! THE PAIR OF A CASE THAT THIS CRATE IS HELD TO IS `prepared`: the query
//! whose text names no account, the account its parameter. The case's
//! first pair (`request`, `answer`) is the same selection with the account
//! written in the text, which this crate does not ask.
//!
//! TWO MORE PAIRS ARE HELD HERE, both of `recovery`, a chain of its own
//! in the file: which sets of new keys wait for an account's partner, by
//! their ids (`requests`), and the whole record with those ids, asked in
//! one request (`recordWithRequests`). What the second says of a record is
//! held to what `recovery.records` has for the account.
//!
//! An account's number is taken from its name by the client plugins' own
//! codec, which has no part in the bytes of the file. How the file's plain
//! members are read is `common/mod.rs`, for this and for `lists.rs`.

mod common;

use auth_sig_record::{
    ids_request, read, read_ids, read_with_ids, request, with_ids_request, ChangeKind, Key,
    NotRecord, State, Time, WithIds,
};
use common::{file, hex, member, name, number, record_of, text, u32_of, unhex};
use serde_json::Value;

fn cases() -> Vec<Value> {
    file()["cases"].as_array().expect("`cases`").clone()
}

fn case(account: &str) -> Value {
    cases()
        .into_iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"))
}

/// The pair of `case` this crate is held to: its `request` and `answer`.
fn pair(case: &Value) -> &Value {
    member(case, "prepared")
}

/// The whole body of the answer of the case for `account`.
fn answer(account: &str) -> Vec<u8> {
    unhex(text(pair(&case(account)), "answer"))
}

/// THE FAULTS THIS CATCHES: a request that is not, byte for byte, the one
/// the service's own test sent (another selection, the account's number in
/// another place or order, the account written into the query where the
/// file gives it as the query's parameter); and a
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
            text(pair(case), "request"),
            "the request of: {said}"
        );
        let read = read(account, &unhex(text(pair(case), "answer")));
        assert_eq!(read, Ok(record_of(case)), "the answer of: {said}");
        records.extend(read.unwrap());
    }
    // What the cases are there for is in what was read: one account
    // without a record; prior owner keys, of two different hashes; a
    // pending change with both keys, of a third hash; a key whose hash is
    // not the one of its account's other key.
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

/// THE FAULTS THIS CATCHES: a request for an account's sets of new keys
/// that is not, byte for byte, the one the service's own test sent (the
/// account written into the query and not given as its parameter; another
/// selection); a reader that counts another number of sets than the
/// service stores, or tells them in another order; "no record" and "no set
/// waits" taken for each other.
#[test]
fn an_accounts_sets_of_new_keys_are_asked_and_read_by_id_as_the_vector_has_them() {
    let part = member(member(&file(), "recovery"), "requests").clone();
    let cases = member(&part, "cases").as_array().expect("`cases`");
    assert_eq!(cases.len(), 3, "the cases of the file");
    let mut read = Vec::new();
    for case in cases {
        let said = text(case, "name");
        assert_eq!(
            hex(&ids_request(number(text(case, "account")))),
            text(case, "request"),
            "the request of: {said}"
        );
        let ids: Option<Vec<u32>> = member(case, "ids")
            .as_array()
            .map(|ids| ids.iter().map(u32_of).collect());
        assert_eq!(
            read_ids(&unhex(text(case, "answer"))),
            Ok(ids.clone()),
            "the answer of: {said}"
        );
        read.push(ids);
    }
    // What the cases are there for: no record; a record and no set; two
    // sets whose ids are not in a row.
    assert_eq!(read, [None, Some(vec![]), Some(vec![1, 3])]);
}

/// THE FAULT THIS CATCHES: an answer that tells no set of new keys read as
/// "no set waits" or as "no record", so that a frozen account whose sets
/// could not be read is said to have asked for nothing.
#[test]
fn what_tells_no_set_of_new_keys_is_refused_and_never_read_as_none_waiting() {
    let why = read_ids(b"\x01permission denied: only bob is told").unwrap_err();
    assert_eq!(
        why,
        NotRecord::Refused("permission denied: only bob is told".to_string())
    );
    assert!(why.permission_denied());
    assert_eq!(
        read_ids(&failed("the table could not be read")),
        Err(NotRecord::Failed {
            at: "account".to_string(),
            why: "the table could not be read".to_string()
        })
    );
    assert_eq!(read_ids(&[2]), Err(NotRecord::OtherDefinitions));
    let of_ids = |account: &str| {
        let part = member(member(&file(), "recovery"), "requests").clone();
        let case = member(&part, "cases")
            .as_array()
            .expect("`cases`")
            .iter()
            .find(|case| case["account"] == account)
            .expect("the case")
            .clone();
        unhex(text(&case, "answer"))
    };
    let two = of_ids("frank");
    for bytes in [
        Vec::new(),
        vec![3],
        vec![0, 0, 0, 0, 0],
        two[..two.len() - 1].to_vec(),
        [two.as_slice(), &[0]].concat(),
        // The whole record of an account is not its sets of new keys.
        answer("alice"),
    ] {
        match read_ids(&bytes) {
            Err(NotRecord::NotAnAnswer(_)) => {}
            other => panic!("{} read as {other:?}", hex(&bytes)),
        }
    }
}

/// The cases of the file for the record asked with the ids of its sets.
fn with_ids_cases() -> Vec<Value> {
    let part = member(member(&file(), "recovery"), "recordWithRequests").clone();
    member(&part, "cases").as_array().expect("`cases`").clone()
}

/// The whole body of the answer of that pair's case for `account`.
fn with_ids_answer(account: &str) -> Vec<u8> {
    let case = with_ids_cases()
        .into_iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"));
    unhex(text(&case, "answer"))
}

/// The record `recovery.records` has for `account`, from its plain
/// members; None: that chain stores no such account.
fn stored_record(account: &str) -> Option<auth_sig_record::Record> {
    let recovery = member(&file(), "recovery").clone();
    member(&recovery, "records")
        .as_array()
        .expect("`records`")
        .iter()
        .find(|held| held["record"]["account"] == account)
        .map(|held| record_of(held).expect("an account of `records` has a record"))
}

/// The case of that pair that a test of its own holds
/// ([`a_pending_change_is_read_with_the_record_and_its_ids_as_the_vector_has_it`]):
/// a paused account with a change that is pending.
const PENDING: &str = "grace";

/// One case of that pair, held to the file: the maker's request is the
/// case's, byte for byte, and the reader reads the case's answer as the
/// record `recovery.records` has for the account, with the case's ids.
/// What was read.
fn held_to_its_case(case: &Value) -> Option<WithIds> {
    let said = text(case, "name");
    let account = text(case, "account");
    assert_eq!(
        hex(&with_ids_request(number(account))),
        text(case, "request"),
        "the request of: {said}"
    );
    let ids: Option<Vec<u32>> = member(case, "ids")
        .as_array()
        .map(|ids| ids.iter().map(u32_of).collect());
    // The file says "no record" in both places or in neither.
    let record = stored_record(account);
    assert_eq!(record.is_some(), ids.is_some(), "{said}");
    let expected = record.zip(ids).map(|(record, ids)| WithIds { record, ids });
    let answered = read_with_ids(number(account), &unhex(text(case, "answer")));
    assert_eq!(answered, Ok(expected), "the answer of: {said}");
    answered.unwrap()
}

/// THE FAULTS THIS CATCHES: a request for an account's record with the ids
/// of its sets of new keys that is not, byte for byte, the one the
/// service's own test sent (another selection or order of it; the sets
/// asked whole, or not asked); a reader that reads the record otherwise
/// than the file's plain members have it for the account, counts another
/// number of sets than the service stores or tells them in another order;
/// and "no record" told where there is one, or a record where there is
/// none.
#[test]
fn an_accounts_record_is_asked_and_read_with_the_ids_of_its_sets_as_the_vector_has_them() {
    let cases = with_ids_cases();
    // Every case of the file is held: three here, the fourth by its own
    // test.
    let accounts: Vec<&str> = cases.iter().map(|case| text(case, "account")).collect();
    assert_eq!(
        accounts,
        ["nobody", "heidi", "frank", PENDING],
        "the cases of the file"
    );
    let read: Vec<Option<WithIds>> = cases
        .iter()
        .filter(|case| case["account"] != PENDING)
        .map(held_to_its_case)
        .collect();
    // What the cases are there for: no record; a record in use, and no
    // set; a frozen account with an owner key that was replaced and two
    // sets whose ids are not in a row.
    //
    // HELD IN AN ARRAY, NOT IN A VECTOR. A vector of these is a block of
    // the heap whose first element is `None`, and of a `None` only its mark
    // (at offset 8) is written: the element's first eight bytes have no
    // value, and compiled code may store anything there. Built for size
    // (opt-level "s") it stores a register that the allocator's `malloc`
    // has just left, and on macOS 26 (arm64) that register holds the mark
    // the system allocator keeps in the first word of a FREE block. The
    // allocator then takes the block for one that is free already and ends
    // the process when the vector is dropped ("pointer being freed was not
    // allocated"), in a program without a fault of its own. An array is no
    // block of the heap: nothing of it is given to `free`. (Issue 3556.)
    assert_eq!(read.len(), 3, "the cases held here");
    let told: [Option<(State, usize, &[u32])>; 3] = std::array::from_fn(|at| {
        read[at].as_ref().map(|read| {
            (
                read.record.state,
                read.record.prior_owners.len(),
                &read.ids[..],
            )
        })
    });
    assert_eq!(
        told,
        [
            None,
            Some((State::Normal, 0, &[][..])),
            Some((State::Frozen, 1, &[1, 3][..]))
        ]
    );
}

/// THE FAULT THIS CATCHES: a change that is pending lost, or read
/// otherwise than the file's plain members have it, where the record is
/// read with the ids of its sets (the three cases above have none
/// pending); and a request for a paused account that is not the file's.
#[test]
fn a_pending_change_is_read_with_the_record_and_its_ids_as_the_vector_has_it() {
    let case = with_ids_cases()
        .into_iter()
        .find(|case| case["account"] == PENDING)
        .expect("the case");
    let read = held_to_its_case(&case).expect("the account has a record");
    // What the case is there for.
    assert_eq!((read.record.state, &read.ids[..]), (State::Paused, &[][..]));
    let pending = read.record.pending.expect("what is pending");
    assert_eq!(
        (
            pending.kind,
            pending.pause_seconds,
            pending.freeze_seconds,
            pending.requested.text().as_str()
        ),
        (
            ChangeKind::Delays,
            Some(172_800),
            Some(1_209_600),
            "2099-12-31T00:00:00Z"
        )
    );
}

/// THE FAULTS THIS CATCHES: an answer that is no record with its ids read
/// as "no record", or as a record of which no set waits (a refused
/// request, a field that failed, other definitions, bytes cut short or
/// with more after them); the answer of one of the crate's other two
/// queries taken for this one's (a record read WITHOUT its sets told as a
/// record of which none waits; the ids alone told as a record); the record
/// of one account handed on as the record of another; and a key with a
/// hash of 32 zero bytes handed on, where the record is read with its ids.
#[test]
fn what_is_no_record_with_its_ids_is_refused_and_never_read_as_a_record_or_as_none() {
    let frank = number("frank");
    let answer = with_ids_answer("frank");

    let why = read_with_ids(frank, b"\x01permission denied: only bob is told").unwrap_err();
    assert_eq!(
        why,
        NotRecord::Refused("permission denied: only bob is told".to_string())
    );
    assert!(why.permission_denied());
    assert_eq!(
        read_with_ids(frank, &failed("the table could not be read")),
        Err(NotRecord::Failed {
            at: "account".to_string(),
            why: "the table could not be read".to_string()
        })
    );
    assert_eq!(read_with_ids(frank, &[2]), Err(NotRecord::OtherDefinitions));

    let ids_alone = {
        let part = member(member(&file(), "recovery"), "requests").clone();
        let case = member(&part, "cases")
            .as_array()
            .expect("`cases`")
            .iter()
            .find(|case| case["account"] == "frank")
            .expect("the case")
            .clone();
        unhex(text(&case, "answer"))
    };
    for bytes in [
        Vec::new(),
        vec![3],
        vec![0, 0, 0, 0, 0],
        answer[..answer.len() - 1].to_vec(),
        [answer.as_slice(), &[0]].concat(),
        // A record that was read without its sets is not a record of
        // which no set waits; and the ids alone are no record.
        self::answer("alice"),
        ids_alone,
    ] {
        for asked in [frank, number("alice")] {
            match read_with_ids(asked, &bytes) {
                Err(NotRecord::NotAnAnswer(_)) => {}
                other => panic!("{} read as {other:?}", hex(&bytes)),
            }
        }
    }

    // The record of frank, where heidi's was asked.
    let heidi = number("heidi");
    assert_eq!(
        read_with_ids(heidi, &answer),
        Err(NotRecord::AnotherAccount {
            asked: heidi,
            answered: frank
        })
    );

    // frank's three keys have one hash: the owner key, the active key and
    // the owner key that was replaced, in the answer's order.
    for (nth, key) in ["owner", "active", "priorOwners"].into_iter().enumerate() {
        assert_eq!(
            read_with_ids(frank, &without_hash(&answer, R1, nth)),
            Err(NotRecord::NoCode { key }),
            "the key numbered {nth}"
        );
    }
}

/// The hashes the file's keys are stored with: of the code `verify-r1`,
/// `verify-k1` and `verify-384` hold in it, and one that is made up.
const R1: &str = "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";
const K1: &str = "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476";
const P384: &str = "191c49b64864b6bae37c2a7fbb0251431b9f430d6b729697ef690b036898e7ad";
const MADE_UP: &str = "1234567890123456123456789012345612345678901234561234567890123456";

/// `answer` with the `nth` place where the 32 bytes `hash` stand made 32
/// zero bytes.
fn without_hash(answer: &[u8], hash: &str, nth: usize) -> Vec<u8> {
    let hash = unhex(hash);
    assert_eq!(hash.len(), 32);
    let at = answer
        .windows(32)
        .enumerate()
        .filter(|(_, window)| *window == hash.as_slice())
        .map(|(at, _)| at)
        .nth(nth)
        .expect("the hash is in the answer that many times");
    let mut out = answer.to_vec();
    out[at..at + 32].fill(0);
    out
}

/// THE FAULT THIS CATCHES: a key handed on with a hash of 32 zero bytes,
/// which name no code, so that a claim would be made for no checker at
/// all. Whichever key of the record has it, the record is refused whole,
/// and the refusal says which key.
#[test]
fn a_key_whose_stored_hash_is_32_zero_bytes_is_refused_in_words() {
    // erin: the owner key and the active key have different hashes.
    let erin = number("erin");
    let refused = |answer: Vec<u8>, account: u64| read(account, &answer).unwrap_err();
    assert_eq!(
        refused(without_hash(&answer("erin"), MADE_UP, 0), erin),
        NotRecord::NoCode { key: "owner" }
    );
    let active = refused(without_hash(&answer("erin"), R1, 0), erin);
    assert_eq!(active, NotRecord::NoCode { key: "active" });
    assert_eq!(
        active.words(name),
        "the hash stored with the key `active` is 32 zero bytes, which name no code"
    );
    assert!(!active.permission_denied());
    // dave: the two keys of the pending change, which alone have their hash.
    let dave = number("dave");
    assert_eq!(
        refused(without_hash(&answer("dave"), P384, 0), dave),
        NotRecord::NoCode {
            key: "pending.owner"
        }
    );
    assert_eq!(
        refused(without_hash(&answer("dave"), P384, 1), dave),
        NotRecord::NoCode {
            key: "pending.active"
        }
    );
    // carol: the first of the prior owner keys, which alone has its hash.
    assert_eq!(
        refused(without_hash(&answer("carol"), K1, 0), number("carol")),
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
    let answer = answer("alice");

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
    let alice = answer("alice");
    let mut answer = answer("dave");
    assert_eq!(alice[STATE_AT], State::Normal.number());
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
        checker: [1; 32],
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
