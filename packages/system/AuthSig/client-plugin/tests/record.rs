//! THE ONE READ OF AN ACCOUNT'S RECORD (`status`), against a played host
//! that answers what auth-sig's own vector has: no node and no broker.
//!
//! The plugin asks the host one compiled query of its own service
//! (`host::query_as`, `application/x-pql`) and, where there is a record, the
//! node's list of checkers. The host here answers the query with the bytes
//! the query service's own test wrote from the running service
//! (packages/system/AuthSig/test/vectors/record-pql.json: the file itself,
//! no copy of its cases), and checks that what it was asked is, byte for
//! byte, the file's request: the one of the pair `prepared` of a case,
//! where the account is the query's parameter. What the plugin then tells
//! a screen is compared with the file's plain members.
//!
//! The bytes themselves have one maker and one reader, the crate
//! `auth-sig-record`, held to the same file by its own tests. What is held
//! here is the plugin's part: that it asks that request and nothing else
//! of the service, and what it makes of the record and of each refusal.

use auth_sig_client_plugin::__dispatcher as plugin;
use auth_sig_client_plugin::api::api::args as method;
use auth_sig_client_plugin::api::{KeyInfo, Pending, Status};
use auth_sig_client_plugin::ending;
use psibase_client_plugin::envelope::{ERROR, HOST, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as played;
use psibase_client_plugin::{kind, AccountNumber, Error};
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

fn member<'a>(of: &'a Value, name: &str) -> &'a Value {
    of.get(name)
        .unwrap_or_else(|| panic!("no member `{name}` in {of}"))
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    member(of, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is not text in {of}"))
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex: {text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn number(name: &str) -> u64 {
    AccountNumber::from_text(name).unwrap().value
}

/// The ids of the vector's keys that a checker account holds now, in these
/// tests, and the account that does (the ids are those of
/// doc/consensus/vectors/code-id.json). Nobody holds the other two ids of
/// the file.
const HELD: [(&str, &str); 2] = [
    ("verify-k1", "93a44bbb96c75121"),
    ("verify-r1", "98a79e4eef215b72"),
];

/// The node's list of checkers, as a node answers it: 16 bytes an entry.
fn checkers() -> Vec<u8> {
    HELD.iter()
        .flat_map(|(account, id)| [number(account).to_le_bytes().to_vec(), unhex(id)].concat())
        .collect()
}

/// What the played host says to the plugin's query.
enum Service<'a> {
    /// The service's answer, as the host hands it over.
    Answers(&'a [u8]),
    /// The call fails, in these words.
    Fails(&'a str),
}

/// What the plugin asked the host in one call of it: each call's method
/// and, of a query, its content type and body.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Query { content_type: String, body: Vec<u8> },
    Checkers,
}

/// One call of the plugin's method `method` by its own view, `user` signed
/// in, the host answering a query as `service` says and the list of
/// checkers as it is above. The answer, and what the host was asked.
fn call(
    user: &str,
    method: &str,
    body: Vec<u8>,
    service: Service,
) -> (Result<Vec<u8>, Error>, Vec<Asked>) {
    played::reset();
    played::login(plugin, user, "auth-sig", "c0ffee");
    played::sent();
    played::request(plugin, "auth-sig/view", 7, method, body);
    let mut asked = Vec::new();
    for _ in 0..10 {
        for envelope in played::sent() {
            if envelope.in_reply_to == Some(7) {
                let answer = match envelope.method.as_str() {
                    OK => Ok(envelope.body),
                    ERROR => Err(Error::new(
                        psio::from_pssz::<String>(&envelope.body).expect("a failure's message"),
                    )),
                    other => panic!("answered with `{other}`"),
                };
                return (answer, asked);
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    let query: args::query = psio::from_pssz(&envelope.body).expect("a query");
                    asked.push(Asked::Query {
                        content_type: query.request.content_type,
                        body: query.request.body,
                    });
                    match service {
                        Service::Answers(bytes) => played::reply(
                            plugin,
                            envelope.request,
                            OK,
                            psio::to_pssz(&bytes.to_vec()),
                        ),
                        Service::Fails(words) => played::reply(
                            plugin,
                            envelope.request,
                            ERROR,
                            psio::to_pssz(&words.to_string()),
                        ),
                    }
                }
                (HOST, "key_checkers") => {
                    asked.push(Asked::Checkers);
                    played::reply(plugin, envelope.request, OK, psio::to_pssz(&checkers()));
                }
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

/// `status(account)`, asked by `user`.
fn status(user: &str, account: &str, service: Service) -> (Result<Status, Error>, Vec<Asked>) {
    let body = psio::to_pssz(&method::status {
        account: account.to_string(),
    });
    let (answer, asked) = call(user, "status", body, service);
    (
        answer.map(|bytes| psio::from_pssz(&bytes).expect("a status")),
        asked,
    )
}

/// The one query the plugin may ask for `case`: the `request` of the file's
/// pair `prepared`, as a compiled query.
fn the_request(case: &Value) -> Asked {
    Asked::Query {
        content_type: host::PQL.to_string(),
        body: unhex(text(member(case, "prepared"), "request")),
    }
}

/// A key as a screen is told it, from the file's plain members: its
/// checker's 8 bytes, the account that holds that code now (none: no name),
/// its number, and the end of its text.
fn key_info(key: &Value) -> KeyInfo {
    let checker = text(key, "checker");
    let der = unhex(text(key, "key"));
    let pem = auth_sig_record::Key {
        checker: [1; 8],
        key: der,
        seq: 0,
    }
    .pem();
    KeyInfo {
        checker: unhex(checker),
        checker_account: HELD
            .iter()
            .find(|(_, id)| *id == checker)
            .map_or_else(String::new, |(account, _)| account.to_string()),
        sequence: member(key, "seq").as_u64().expect("`seq`"),
        ending: ending(&pem),
    }
}

/// What a screen is told of a case, from the file's plain members.
fn told(case: &Value) -> Status {
    let account = text(case, "account").to_string();
    let record = member(case, "record");
    if record.is_null() {
        return Status {
            account,
            ..Status::default()
        };
    }
    let name = |of: &Value, member_name: &str| {
        member(of, member_name)
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let seconds = |of: &Value, member_name: &str| {
        u32::try_from(member(of, member_name).as_u64().unwrap_or(0)).expect("32 bits")
    };
    let pending = member(record, "pending");
    Status {
        account,
        found: true,
        state: text(record, "state").to_string(),
        until: name(record, "stateUntil"),
        sign_in: key_info(member(record, "active")),
        owner: key_info(member(record, "owner")),
        partner: name(record, "partner"),
        pause_seconds: seconds(record, "pauseSeconds"),
        freeze_seconds: seconds(record, "freezeSeconds"),
        pending: (!pending.is_null()).then(|| Pending {
            kind: text(pending, "kind").to_string(),
            partner: name(pending, "partner"),
            pause_seconds: seconds(pending, "pauseSeconds"),
            freeze_seconds: seconds(pending, "freezeSeconds"),
            requested: text(pending, "requested").to_string(),
        }),
        // Not asked with one account's record: not read, which is not 0.
        recovery_requests: None,
    }
}

/// THE FAULTS THIS CATCHES: the plugin asking the service anything but the
/// request of the file (other bytes; the text door; a second question), or
/// telling a screen something else than the file's plain members say of
/// the answer (the owner key as the sign-in key, a key under another
/// checker's name, a record where there is none). Where there is no record
/// the list of checkers is not asked for.
#[test]
fn an_accounts_status_is_what_the_vectors_answer_says() {
    let cases = cases();
    assert_eq!(cases.len(), 5);
    for case in &cases {
        let account = text(case, "account");
        let answer = unhex(text(case, "answer"));
        let (status, asked) = status("zoe", account, Service::Answers(&answer));
        let said = text(case, "name");
        assert_eq!(status.as_ref().ok(), Some(&told(case)), "{said}");
        let mut expected = vec![the_request(case)];
        if !member(case, "record").is_null() {
            expected.push(Asked::Checkers);
        }
        assert_eq!(asked, expected, "{said}");
    }

    // What the cases say, in so many words, of three of them.
    let of = |account: &str| {
        status(
            "zoe",
            account,
            Service::Answers(&unhex(text(&case(account), "answer"))),
        )
        .0
        .unwrap()
    };
    let nobody = of("nobody");
    assert!(!nobody.found && nobody.sign_in.checker.is_empty());
    let dave = of("dave");
    assert_eq!(
        (dave.state.as_str(), dave.until.as_str()),
        ("paused", "2100-01-01T00:00:00Z")
    );
    let pending = dave.pending.expect("what is pending");
    assert_eq!(
        (pending.kind.as_str(), pending.requested.as_str()),
        ("ownerKeys", "2099-12-31T00:00:00Z")
    );
    // erin: the sign-in key is the ACTIVE key, under the code `verify-r1`
    // holds; the owner key is stored with an id whose code nobody holds.
    let erin = of("erin");
    assert_eq!(
        (
            erin.sign_in.checker.as_slice(),
            erin.sign_in.checker_account.as_str(),
            erin.sign_in.sequence,
            erin.sign_in.ending.as_str()
        ),
        (&unhex("98a79e4eef215b72")[..], "verify-r1", 2, "LCwsLCwg")
    );
    assert_eq!(
        (
            erin.owner.checker.as_slice(),
            erin.owner.checker_account.as_str(),
            erin.owner.sequence,
            erin.owner.ending.as_str()
        ),
        (&unhex("1234567890123456")[..], "", 1, "KysrKysg")
    );
}

/// THE FAULT THIS CATCHES: the signed-in account's own status asked under
/// another name, or not asked. With no account named, the record asked for
/// is the one of who is signed in.
#[test]
fn with_no_account_named_the_signed_in_accounts_record_is_asked() {
    let alice = case("alice");
    let answer = unhex(text(&alice, "answer"));
    let (own, asked) = status("alice", "", Service::Answers(&answer));
    assert_eq!(own.ok(), Some(told(&alice)));
    assert_eq!(asked, [the_request(&alice), Asked::Checkers]);
    // Nobody signed in, and nobody named: nothing is asked.
    let (nobodys, asked) = status("", "", Service::Answers(&answer));
    let why = nobodys.unwrap_err();
    assert_eq!(
        (why.kind(), why.text()),
        (kind::NOT_SIGNED_IN, "sign in first")
    );
    assert!(asked.is_empty());
}

/// `answer` with the first place where the 8 bytes `id` stand made 8 zero
/// bytes.
fn without_id(answer: &[u8], id: &str) -> Vec<u8> {
    let id = unhex(id);
    let at = answer
        .windows(8)
        .position(|window| window == id.as_slice())
        .expect("the id is in the answer");
    let mut out = answer.to_vec();
    out[at..at + 8].fill(0);
    out
}

/// THE FAULTS THIS CATCHES: something that is no record told as "this
/// account has no record" or as a record; "you may not be told" not told
/// apart from the other refusals (it is the failure `not-signed-in`, in
/// the service's own words); a key whose stored id is 8 zero bytes shown
/// as a key; and a failure of the host said in other words than its own.
/// After a refusal nothing more is asked: not the list of checkers, and
/// not the same question by another door.
#[test]
fn what_is_no_record_fails_the_read_in_words() {
    let erin = case("erin");
    let answer = unhex(text(&erin, "answer"));
    let refused = |service: Service| {
        let (status, asked) = status("zoe", "erin", service);
        assert_eq!(asked, [the_request(&erin)]);
        status.expect_err("no record was read")
    };
    let said = |why: &Error| (why.kind().to_string(), why.text().to_string());
    let plain = |text: &str| (kind::PLUGIN.to_string(), text.to_string());

    // The sign-in key's id is 8 zero bytes.
    let why = refused(Service::Answers(&without_id(&answer, "98a79e4eef215b72")));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the id stored with the key `active` is 8 \
             zero bytes, which name no code"
        )
    );

    // The service refused the request: who asks may not be told.
    let why = refused(Service::Answers(
        b"\x01permission denied: only the partner is told",
    ));
    assert_eq!(
        said(&why),
        (
            kind::NOT_SIGNED_IN.to_string(),
            "permission denied: only the partner is told".to_string()
        )
    );
    // It refused for another reason; and it has other definitions.
    let why = refused(Service::Answers(b"\x01the query is too large"));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the account service refused: the query is too \
             large"
        )
    );
    let why = refused(Service::Answers(&[2]));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the account service defines a record otherwise \
             than this was built for"
        )
    );
    // Bytes that are no answer: none at all, and the answer cut short.
    for bytes in [&[][..], &answer[..answer.len() - 1]] {
        let why = refused(Service::Answers(bytes));
        assert_eq!(why.kind(), kind::PLUGIN);
        assert!(
            why.text().starts_with(
                "the account's record cannot be read: what the account service answered is no \
                 answer to the query ("
            ),
            "{}",
            why.text()
        );
    }
    // Another account's record: alice's, where erin's was asked.
    let why = refused(Service::Answers(&unhex(text(&case("alice"), "answer"))));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the account service answered the record of \
             `alice`, not of `erin`"
        )
    );
    // The host could not ask: its own words and kind.
    let why = refused(Service::Fails("host: the node answered 503"));
    assert_eq!(
        (why.kind(), why.to_string().as_str()),
        (kind::HOST, "host: the node answered 503")
    );
}

/// THE FAULT THIS CATCHES: a partner's lists answered from bytes nobody
/// holds a reader to. The vector has their cases and not yet the bytes of
/// them (the service's own test writes those), so the two reads are
/// refused in words and the service is asked nothing.
#[test]
fn a_partners_lists_are_refused_in_words_until_the_vector_has_them() {
    for (method, body) in [
        ("partner_of", psio::to_pssz(&method::partner_of {})),
        ("waiting", psio::to_pssz(&method::waiting {})),
    ] {
        let (answer, asked) = call("bob", method, body, Service::Answers(&[2]));
        let why = answer.expect_err("a list nobody read");
        assert_eq!(
            (why.kind(), why.text()),
            (
                kind::PLUGIN,
                "a recovery partner's lists cannot be read by this build yet"
            ),
            "{method}"
        );
        assert!(asked.is_empty(), "{method}: {asked:?}");
    }
}
