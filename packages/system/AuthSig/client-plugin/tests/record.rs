//! THE ONE READ OF AN ACCOUNT'S RECORD (`status`), against a played host
//! that answers what auth-sig's own vector has: no node and no broker.
//!
//! The plugin asks the host one compiled query of its own service
//! (`host::query_as`, `application/x-pql`) and, where there is a record, the
//! node's list of checkers. The host here answers the query with the bytes
//! the query service's own test wrote from the running service
//! (packages/system/AuthSig/test/vectors/record-pql.json: the file itself,
//! no copy of its cases), and checks that what it was asked is, byte for
//! byte, the file's request: the one of a case of
//! `recovery.recordWithRequests`, which asks the whole record and, with
//! it, the ids of the sets of new keys that wait for the account's
//! partner. ONE request: how many sets wait is told with the record, and
//! nothing is asked a second time for it. What the plugin then tells a
//! screen is compared with the file's plain members: the record
//! `recovery.records` has for the account, and how many ids the case has.
//!
//! A PARTNER'S TWO LISTS (`partner_of`, `waiting`), with the same played
//! host: it answers the pages the file has for a case (`recovery.lists`),
//! in their order, and what it was asked is held to the crate's own maker
//! run beside the plugin, page after page. (The plugin asks
//! `auth_sig_record::PAGE` accounts to a page and the file's cases were
//! asked 10, 2 and 1, so its requests are not bytes of the file: the size
//! is one parameter of the prepared query, and the maker is held to the
//! file by the crate's own test.)
//!
//! The bytes themselves have one maker and one reader, the crate
//! `auth-sig-record`, held to the same file by its own tests. What is held
//! here is the plugin's part: that it asks those requests and nothing else
//! of the service, that it reads a list to its end, and what it makes of
//! the records and of each refusal.

use auth_sig_client_plugin::__dispatcher as plugin;
use auth_sig_client_plugin::api::api::args as method;
use auth_sig_client_plugin::api::{KeyInfo, Pending, Status};
use auth_sig_client_plugin::ending;
use auth_sig_record::{List, Listing};
use psibase_client_plugin::envelope::{ERROR, HOST, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::testing as played;
use psibase_client_plugin::{kind, AccountNumber, Error};
use serde_json::Value;

const VECTOR: &str = include_str!("../../test/vectors/record-pql.json");

/// The cases `status` is held to: an account's record asked with the ids
/// of its sets of new keys (`recovery.recordWithRequests`).
fn cases() -> Vec<Value> {
    member(member(&recovery(), "recordWithRequests"), "cases")
        .as_array()
        .expect("`cases`")
        .clone()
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

/// WHAT A PERSON READS where the service said that whoever asks may not be
/// told: these words and no others, with the account that was asked about.
/// They are written out here, not taken from what is tested.
fn not_signed_in_as(account: &str) -> String {
    format!("You are not signed in as {account}.")
}

fn number(name: &str) -> u64 {
    AccountNumber::from_text(name).unwrap().value
}

/// The hashes of the vector's keys that a checker account holds now, in
/// these tests, and the account that does (the hashes are those of
/// doc/consensus/vectors/checkers.json). Nobody holds the other two hashes
/// of the file.
const HELD: [(&str, &str); 2] = [
    (
        "verify-k1",
        "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476",
    ),
    ("verify-r1", R1),
];
/// The hash the file's keys are mostly stored with: of the code `verify-r1`
/// holds in it.
const R1: &str = "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";

/// The node's list of checkers, as a node answers it: 40 bytes an entry,
/// the account's number and the hash of the code it holds.
fn checkers() -> Vec<u8> {
    HELD.iter()
        .flat_map(|(account, hash)| [number(account).to_le_bytes().to_vec(), unhex(hash)].concat())
        .collect()
}

/// What the played host says to a query of the plugin.
#[derive(Clone, Copy)]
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
/// in, the host answering every query as `service` says and the list of
/// checkers as it is above. The answer, and what the host was asked.
fn call(
    user: &str,
    method: &str,
    body: Vec<u8>,
    service: Service,
) -> (Result<Vec<u8>, Error>, Vec<Asked>) {
    call_in_turn(user, method, body, &[service])
}

/// The same, the host answering the plugin's queries in turn as `turns`
/// say, the last of them for every query after it too.
fn call_in_turn(
    user: &str,
    method: &str,
    body: Vec<u8>,
    turns: &[Service],
) -> (Result<Vec<u8>, Error>, Vec<Asked>) {
    played::reset();
    played::login(plugin, user, "auth-sig", "c0ffee");
    played::sent();
    played::request(plugin, "auth-sig/view", 7, method, body);
    let mut asked = Vec::new();
    let mut queries = 0;
    for _ in 0..20 {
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
                    let turn = turns[queries.min(turns.len() - 1)];
                    queries += 1;
                    match turn {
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

/// The one query the plugin may ask for `case`: the case's `request`, as a
/// compiled query.
fn the_request(case: &Value) -> Asked {
    Asked::Query {
        content_type: host::PQL.to_string(),
        body: unhex(text(case, "request")),
    }
}

/// A key as a screen is told it, from the file's plain members: its
/// checker's 32 bytes, the account that holds that code now (none: no name),
/// its number, and the end of its text.
fn key_info(key: &Value) -> KeyInfo {
    let checker = text(key, "checker");
    let der = unhex(text(key, "key"));
    let pem = auth_sig_record::Key {
        checker: [1; 32],
        key: der,
        seq: 0,
    }
    .pem();
    KeyInfo {
        checker: unhex(checker),
        checker_account: HELD
            .iter()
            .find(|(_, hash)| *hash == checker)
            .map_or_else(String::new, |(account, _)| account.to_string()),
        sequence: member(key, "seq").as_u64().expect("`seq`"),
        ending: ending(&pem),
    }
}

/// What `recovery.records` stores for `account`: its record and its sets
/// of new keys, in plain members.
fn stored(account: &str) -> Value {
    member(&recovery(), "records")
        .as_array()
        .expect("`records`")
        .iter()
        .find(|held| held["record"]["account"] == account)
        .unwrap_or_else(|| panic!("the file stores no `{account}`"))
        .clone()
}

/// What a screen is told of a case, from the file's plain members: the
/// record the file stores for the case's account, and HOW MANY ids the
/// case has (a number: 0 where no set waits). A case whose `ids` are null
/// has no record, and nothing is said of it but that.
fn told(case: &Value) -> Status {
    let account = text(case, "account").to_string();
    let Some(ids) = member(case, "ids").as_array() else {
        return Status {
            account,
            ..Status::default()
        };
    };
    let sets = u32::try_from(ids.len()).expect("32 bits");
    told_of(
        account.clone(),
        member(&stored(&account), "record"),
        Some(sets),
    )
}

/// What a screen is told of `record`, a record of the file in its plain
/// members, under the name `account`. `sets`: how many sets of new keys
/// were read with it; none: no record was read (it is said of no record).
fn told_of(account: String, record: &Value, sets: Option<u32>) -> Status {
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
        recovery_requests: sets,
    }
}

/// THE FAULTS THIS CATCHES: the plugin asking the service anything but the
/// request of the file (other bytes; the text door; the record asked
/// WITHOUT the sets that wait; a second question for them), or telling a
/// screen something else than the file's plain members say of the answer
/// (the owner key as the sign-in key, a key under another checker's name,
/// a record where there is none; another number of waiting sets than the
/// service stores, or no number where they were read). Where there is no
/// record the list of checkers is not asked for.
#[test]
fn an_accounts_status_is_what_the_vectors_answer_says() {
    let cases = cases();
    // Every case of the file is held: three here, the fourth by its own
    // test.
    let accounts: Vec<&str> = cases.iter().map(|case| text(case, "account")).collect();
    assert_eq!(accounts, ["nobody", "heidi", "frank", PENDING]);
    for case in cases.iter().filter(|case| case["account"] != PENDING) {
        let account = text(case, "account");
        let answer = unhex(text(case, "answer"));
        let (status, asked) = status("zoe", account, Service::Answers(&answer));
        let said = text(case, "name");
        assert_eq!(status.as_ref().ok(), Some(&told(case)), "{said}");
        // ONE request of the service, whatever it answers.
        let mut expected = vec![the_request(case)];
        if !member(case, "ids").is_null() {
            expected.push(Asked::Checkers);
        }
        assert_eq!(asked, expected, "{said}");
    }

    // What the cases say, in so many words.
    let of = |account: &str| {
        status(
            "zoe",
            account,
            Service::Answers(&unhex(text(&case(account), "answer"))),
        )
        .0
        .unwrap()
    };
    // nobody: no record, and so no number of sets either.
    let nobody = of("nobody");
    assert!(!nobody.found && nobody.sign_in.checker.is_empty());
    assert_eq!(nobody.recovery_requests, None);
    // heidi: in use. The sign-in key is the ACTIVE key, each key with its
    // own number and ending; no set waits, which is the number 0, read.
    let heidi = of("heidi");
    assert_eq!((heidi.state.as_str(), heidi.until.as_str()), ("normal", ""));
    assert_eq!(
        (
            heidi.sign_in.checker.as_slice(),
            heidi.sign_in.checker_account.as_str(),
            heidi.sign_in.sequence,
            heidi.sign_in.ending.as_str()
        ),
        (&unhex(R1)[..], "verify-r1", 2, "QkJCQkJA")
    );
    assert_eq!(
        (heidi.owner.sequence, heidi.owner.ending.as_str()),
        (1, "QUFBQUFA")
    );
    assert_eq!(heidi.recovery_requests, Some(0));
    // frank: frozen, and two sets of new keys wait for `pat`.
    let frank = of("frank");
    assert_eq!(
        (
            frank.state.as_str(),
            frank.partner.as_str(),
            frank.sign_in.sequence,
            frank.sign_in.ending.as_str(),
            frank.owner.sequence,
            frank.owner.ending.as_str()
        ),
        ("frozen", "pat", 5, "RkZGRkZA", 4, "RUVFRUVA")
    );
    assert_eq!(frank.recovery_requests, Some(2));
}

/// The case of the file that a test of its own holds
/// ([`an_accounts_status_tells_a_pending_change_as_the_vectors_answer_says`]):
/// a paused account with a change that is pending.
const PENDING: &str = "grace";

/// THE FAULT THIS CATCHES: a change that is pending not told, or told
/// otherwise than the record has it (another kind, the record's own waits
/// in place of the ones asked for, another time), where `status` reads
/// the record with the ids of its sets: the three cases above have no
/// change pending.
#[test]
fn an_accounts_status_tells_a_pending_change_as_the_vectors_answer_says() {
    let grace = case(PENDING);
    let answer = unhex(text(&grace, "answer"));
    let (status, asked) = status("zoe", PENDING, Service::Answers(&answer));
    assert_eq!(status.as_ref().ok(), Some(&told(&grace)));
    assert_eq!(asked, [the_request(&grace), Asked::Checkers]);
    // In so many words: paused, no set waits (the number 0, read), and
    // the waits that were asked for are not the record's own.
    let status = status.unwrap();
    assert_eq!(
        (
            status.state.as_str(),
            status.until.as_str(),
            status.recovery_requests
        ),
        ("paused", "2100-01-01T00:00:00Z", Some(0))
    );
    let pending = status.pending.expect("what is pending");
    assert_eq!(
        (
            pending.kind.as_str(),
            pending.pause_seconds,
            pending.freeze_seconds,
            pending.requested.as_str()
        ),
        ("delays", 172800, 1209600, "2099-12-31T00:00:00Z")
    );
    assert_ne!(
        (pending.pause_seconds, pending.freeze_seconds),
        (status.pause_seconds, status.freeze_seconds)
    );
}

/// THE FAULT THIS CATCHES: the signed-in account's own status asked under
/// another name, or not asked. With no account named, the record asked for
/// is the one of who is signed in.
#[test]
fn with_no_account_named_the_signed_in_accounts_record_is_asked() {
    let heidi = case("heidi");
    let answer = unhex(text(&heidi, "answer"));
    let (own, asked) = status("heidi", "", Service::Answers(&answer));
    assert_eq!(own.ok(), Some(told(&heidi)));
    assert_eq!(asked, [the_request(&heidi), Asked::Checkers]);
    // Nobody signed in, and nobody named: nothing is asked.
    let (nobodys, asked) = status("", "", Service::Answers(&answer));
    let why = nobodys.unwrap_err();
    assert_eq!(
        (why.kind(), why.text()),
        (kind::NOT_SIGNED_IN, "sign in first")
    );
    assert!(asked.is_empty());
}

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

/// The answer the file has to the record asked WITHOUT the sets that wait
/// (`cases`, the pair `prepared`), for `account`.
fn answer_without_sets(account: &str) -> Vec<u8> {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    let case = member(&file, "cases")
        .as_array()
        .expect("`cases`")
        .iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"))
        .clone();
    unhex(text(member(&case, "prepared"), "answer"))
}

/// THE FAULTS THIS CATCHES: something that is no record told as "this
/// account has no record" or as a record; a record that was answered
/// WITHOUT the sets that wait told as one of which none waits (a count
/// that was not read is not 0); "you may not be told" not told apart from
/// the other refusals (it is the failure `not-signed-in`), or told in the
/// service's sentence, which is no sentence for a person (the words are
/// the plugin's own: [`not_signed_in_as`]); a key whose stored hash is 32
/// zero bytes shown as a key; and a failure of the host said in other
/// words than its own.
/// After a refusal nothing more is asked: not the list of checkers, and
/// not the same question by another door.
#[test]
fn what_is_no_record_fails_the_read_in_words() {
    let frank = case("frank");
    let answer = unhex(text(&frank, "answer"));
    let refused = |service: Service| {
        let (status, asked) = status("zoe", "frank", service);
        assert_eq!(asked, [the_request(&frank)]);
        status.expect_err("no record was read")
    };
    let said = |why: &Error| (why.kind().to_string(), why.text().to_string());
    let plain = |text: &str| (kind::PLUGIN.to_string(), text.to_string());

    // The sign-in key's hash is 32 zero bytes (frank's keys have one hash:
    // the owner key's is its first place in the answer, the sign-in key's
    // its second).
    let why = refused(Service::Answers(&without_hash(&answer, R1, 1)));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the hash stored with the key `active` is 32 \
             zero bytes, which name no code"
        )
    );

    // The service refused the request: who asks may not be told. The
    // kind says so, and the words are for a person: the account that was
    // asked about, and nothing of the service's sentence.
    let why = refused(Service::Answers(
        b"\x01permission denied: only the partner is told",
    ));
    assert_eq!(
        said(&why),
        (kind::NOT_SIGNED_IN.to_string(), not_signed_in_as("frank"))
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
    // Bytes that are no answer to what was asked: none at all, the answer
    // cut short, and the answer to the record asked without its sets (of
    // an account that has a record: it is not told as a record of which
    // no set waits).
    let without_sets = answer_without_sets("alice");
    for bytes in [&[][..], &answer[..answer.len() - 1], &without_sets[..]] {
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
    // Another account's record: heidi's, where frank's was asked.
    let why = refused(Service::Answers(&unhex(text(&case("heidi"), "answer"))));
    assert_eq!(
        said(&why),
        plain(
            "the account's record cannot be read: the account service answered the record of \
             `heidi`, not of `frank`"
        )
    );
    // The host could not ask: its own words and kind.
    let why = refused(Service::Fails("host: the node answered 503"));
    assert_eq!(
        (why.kind(), why.to_string().as_str()),
        (kind::HOST, "host: the node answered 503")
    );
}

// -------------------------------------------------------- a partner's lists

fn recovery() -> Value {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    member(&file, "recovery").clone()
}

/// The cases of the file for the list `field` answers.
fn list_cases(field: &str) -> Vec<Value> {
    member(&recovery(), "lists")
        .as_array()
        .expect("`lists`")
        .iter()
        .find(|part| part["field"] == field)
        .unwrap_or_else(|| panic!("the file has no list `{field}`"))["cases"]
        .as_array()
        .expect("`cases`")
        .clone()
}

/// The whole bodies of the answers to the pages of `case`, in order.
fn pages_of(case: &Value) -> Vec<Vec<u8>> {
    member(case, "pages")
        .as_array()
        .expect("`pages`")
        .iter()
        .map(|page| unhex(text(page, "answer")))
        .collect()
}

/// The names of the accounts a case of a list has, in its order.
fn accounts_of(case: &Value) -> Vec<String> {
    member(case, "accounts")
        .as_array()
        .expect("`accounts`")
        .iter()
        .map(|account| account.as_str().expect("a name").to_string())
        .collect()
}

/// What a screen is told of an account of the file's `recovery.records`
/// as one that waits: its record, and HOW MANY sets of new keys the file
/// stores for it (read with it, so a number: 0 where none waits).
fn told_waiting(account: &str) -> Status {
    let held = stored(account);
    let sets = member(&held, "recoveryRequests")
        .as_array()
        .expect("`recoveryRequests`")
        .len();
    told_of(
        account.to_string(),
        member(&held, "record"),
        Some(u32::try_from(sets).expect("32 bits")),
    )
}

/// What the crate's own maker asks for the pages of `list` for `partner`,
/// answered `answers` in turn: the maker run beside the plugin, with the
/// plugin's size of a page.
fn asked_by_the_maker(list: List, partner: &str, answers: &[Vec<u8>]) -> Vec<Asked> {
    let mut page = auth_sig_record::first_page(list, number(partner), auth_sig_record::PAGE);
    let mut asked = Vec::new();
    for answer in answers {
        asked.push(Asked::Query {
            content_type: host::PQL.to_string(),
            body: page.request().to_vec(),
        });
        match page.answered(answer).expect("a page of the file") {
            Listing::More(next) => page = next,
            Listing::Whole(_) => break,
        }
    }
    asked
}

/// The plugin's two reads of a partner's lists: the method, its arguments
/// (it has none: the partner is who is signed in) and the list it asks.
fn lists() -> [(&'static str, Vec<u8>, List); 2] {
    [
        (
            "partner_of",
            psio::to_pssz(&method::partner_of {}),
            List::Accounts,
        ),
        ("waiting", psio::to_pssz(&method::waiting {}), List::Waiting),
    ]
}

/// THE FAULTS THIS CATCHES: a plugin that stops after the first page of a
/// list and tells what it has (the file's case of two pages is answered
/// page after page: two requests are wanted, and all of its accounts); one
/// that asks a page with anything but what the one maker makes for it, or
/// asks on after the last page, or asks one list for the other, or asks for
/// another account than who is signed in; what is told otherwise than the
/// file's plain members say (an account out of its order or missing, a key
/// under another checker's name); the number of sets of new keys that wait,
/// read with an entry, told as not read or as another number; and the list
/// of checkers asked for where there is no key to show.
#[test]
fn a_partners_lists_are_read_to_their_end_and_told_as_the_vector_has_them() {
    let mut waiting = Vec::new();
    let mut two_pages = 0;
    for (method, body, list) in lists() {
        let cases = list_cases(list.field());
        assert_eq!(cases.len(), 3, "{method}");
        for case in &cases {
            let said = text(case, "name");
            let partner = text(case, "partner");
            let answers = pages_of(case);
            let accounts = accounts_of(case);
            let turns: Vec<Service> = answers
                .iter()
                .map(|answer| Service::Answers(answer))
                // After the last page of the file nothing is to be asked:
                // a query beyond it fails the read.
                .chain([Service::Fails("host: asked on after the last page")])
                .collect();
            let (answer, asked) = call_in_turn(partner, method, body.clone(), &turns);
            let answer = answer.unwrap_or_else(|why| panic!("{said}: {why}"));

            let mut expected = asked_by_the_maker(list, partner, &answers);
            assert_eq!(expected.len(), answers.len(), "{said}");
            // A later page is asked from where the one before it ended: no
            // request of a read is asked twice.
            for (at, request) in expected.iter().enumerate() {
                assert!(!expected[..at].contains(request), "{said}: page {at}");
            }
            match list {
                List::Accounts => {
                    let names: Vec<String> = psio::from_pssz(&answer).expect("names");
                    assert_eq!(names, accounts, "{said}");
                }
                List::Waiting => {
                    let told: Vec<Status> = psio::from_pssz(&answer).expect("statuses");
                    let expected_told: Vec<Status> =
                        accounts.iter().map(|name| told_waiting(name)).collect();
                    assert_eq!(told, expected_told, "{said}");
                    // The names of the keys' checkers, once, and only
                    // where an account is told.
                    if !accounts.is_empty() {
                        expected.push(Asked::Checkers);
                    }
                    waiting.extend(told);
                }
            }
            assert_eq!(asked, expected, "{said}");
            if answers.len() == 2 {
                assert!(accounts.len() > 1, "{said}");
                two_pages += 1;
            }
        }
    }
    // What the cases are there for: of each list a read of two pages.
    assert_eq!(two_pages, 2);
    // And, of what waits, in so many words: grace is paused with a change
    // of the waits pending and no set of new keys, which was read (0);
    // frank is frozen and two sets wait. Both under the name of the
    // account that holds their keys' code now.
    let of = |account: &str| {
        waiting
            .iter()
            .find(|told| told.account == account)
            .unwrap_or_else(|| panic!("`{account}` waits"))
    };
    let grace = of("grace");
    assert_eq!(
        (
            grace.state.as_str(),
            grace.until.as_str(),
            grace.recovery_requests
        ),
        ("paused", "2100-01-01T00:00:00Z", Some(0))
    );
    let pending = grace.pending.as_ref().expect("what is pending");
    assert_eq!(
        (
            pending.kind.as_str(),
            pending.pause_seconds,
            pending.freeze_seconds
        ),
        ("delays", 172800, 1209600)
    );
    let frank = of("frank");
    assert_eq!(
        (frank.state.as_str(), frank.recovery_requests),
        ("frozen", Some(2))
    );
    assert_eq!(frank.sign_in.checker_account, "verify-r1");
    assert_eq!(frank.partner, "pat");
    // heidi waits for nobody.
    assert!(waiting.iter().all(|told| told.account != "heidi"));
}

/// THE FAULTS THIS CATCHES: the pages that were read told as the list when
/// a later page could not be read (a partner would be shown some of its
/// accounts as all of them); something that is no page told as "no
/// account"; "you may not be told", said by the service in an answer, not
/// told apart from the other refusals (it is the failure `not-signed-in`)
/// or told in the service's sentence (the words are the plugin's own:
/// [`not_signed_in_as`]); a failure of the host said in other words or
/// under another kind than its own, or read for what it means; and
/// anything asked after a refusal (the list of checkers is not).
#[test]
fn a_list_that_is_not_read_whole_is_not_told() {
    const NOT_READ: &str = "the account's record cannot be read: ";
    for (method, body, list) in lists() {
        let two_pages = list_cases(list.field())
            .into_iter()
            .find(|case| pages_of(case).len() == 2)
            .expect("a case of two pages");
        let partner = text(&two_pages, "partner");
        let answers = pages_of(&two_pages);
        let first = Service::Answers(&answers[0]);
        let refused = |turns: &[Service]| {
            let (answer, asked) = call_in_turn(partner, method, body.clone(), turns);
            let why = answer.expect_err("no list was read");
            assert!(
                asked
                    .iter()
                    .all(|asked| matches!(asked, Asked::Query { .. })),
                "{method}: {asked:?}"
            );
            (why.kind().to_string(), why.text().to_string(), asked.len())
        };
        let plain = |text: String, asked: usize| (kind::PLUGIN.to_string(), text, asked);

        // The second page: the host could not ask; the service has other
        // definitions by now; the bytes are no page.
        assert_eq!(
            refused(&[first, Service::Fails("host: the node answered 503")]),
            (
                kind::HOST.to_string(),
                "the node answered 503".to_string(),
                2
            ),
            "{method}"
        );
        assert_eq!(
            refused(&[first, Service::Answers(&[2])]),
            plain(
                format!(
                    "{NOT_READ}the account service defines a record otherwise than this was \
                     built for"
                ),
                2
            ),
            "{method}"
        );
        let (kind_said, words, asked) = refused(&[first, Service::Answers(&answers[1][..40])]);
        assert!(
            kind_said == kind::PLUGIN
                && words.starts_with(&format!(
                    "{NOT_READ}what the account service answered is no answer to the query ("
                )),
            "{method}: {kind_said}: {words}"
        );
        assert_eq!(asked, 2, "{method}");
        // The first page again where the second was asked: its accounts
        // are not after the ones listed before them.
        assert_eq!(
            refused(&[first, first]),
            plain(
                format!(
                    "{NOT_READ}what the account service answered is no answer to the query (an \
                     account it lists is not after the one listed before it)"
                ),
                2
            ),
            "{method}"
        );

        // The first page: the service refused the request, and who asks
        // may not be told; it refused for another reason.
        assert_eq!(
            refused(&[Service::Answers(
                b"\x01permission denied: only the partner is told"
            )]),
            (
                kind::NOT_SIGNED_IN.to_string(),
                not_signed_in_as(partner),
                1
            ),
            "{method}"
        );
        assert_eq!(
            refused(&[Service::Answers(b"\x01the query is too large")]),
            plain(
                format!("{NOT_READ}the account service refused: the query is too large"),
                1
            ),
            "{method}"
        );
        // A host's failure is handed on as the host said it, under the
        // host's kind, whatever its words are: nothing here reads them,
        // not even where they carry a service's `permission denied`. (So a
        // host worded a list refused by ABORTING the request, which the
        // service did once; it answers the refusal now.)
        let hosts = "the node refused the query (500): permission denied: the accounts of the \
                     recovery partner 'pat' are answered to 'pat' only, signed in to auth-sig";
        assert_eq!(
            refused(&[Service::Fails(&format!("host: {hosts}"))]),
            (kind::HOST.to_string(), hosts.to_string(), 1),
            "{method}"
        );
        assert_eq!(
            refused(&[Service::Fails(hosts)]),
            plain(hosts.to_string(), 1),
            "{method}"
        );
    }
}

/// THE FAULTS THIS CATCHES: a list the service refuses told as a list, or
/// failed under a kind a screen cannot tell from "the record cannot be
/// read"; and THE SERVICE'S SENTENCE SHOWN TO A PERSON. The service's
/// answer to anybody but the partner (`refused` of a list in the file: the
/// session of another account, and no session) names the list's field as
/// failed, in words that begin `permission denied` and name a service:
/// words for who builds a reader. They DECIDE: the plugin fails as
/// `not-signed-in`, and asks nothing more. They are not handed on: what a
/// person reads is the plugin's own [`not_signed_in_as`] with the partner
/// that was asked about, and nothing of the service's sentence. (The
/// plugin asks for who is signed in HERE; the file's answers are what a
/// node says whose session for that request is another's or nobody's.)
///
/// A case without `answer` has not been run by the service's own test yet,
/// and this fails on it in those words.
#[test]
fn a_list_the_service_refuses_is_not_signed_in_in_words_for_a_person() {
    for (method, body, list) in lists() {
        let lists = recovery();
        let refused = member(&lists, "lists")
            .as_array()
            .expect("`lists`")
            .iter()
            .find(|part| part["field"] == list.field())
            .unwrap_or_else(|| panic!("the file has no list `{}`", list.field()))["refused"]
            .as_array()
            .expect("`refused`")
            .clone();
        // By the session of another account, and with no session.
        assert_eq!(refused.len(), 2, "{method}");
        for case in &refused {
            let said = text(case, "name");
            let partner = text(case, "partner");
            let answer = case.get("answer").unwrap_or_else(|| {
                panic!(
                    "`{said}`: the case has no `answer`: the service's own test has not written \
                     it yet"
                )
            });
            let answer = unhex(answer.as_str().expect("`answer`"));
            let (told, asked) = call_in_turn(
                partner,
                method,
                body.clone(),
                &[
                    Service::Answers(&answer),
                    Service::Fails("host: asked on after a refusal"),
                ],
            );
            let why = told.expect_err("no list was read");
            assert_eq!(
                (why.kind(), why.text()),
                (kind::NOT_SIGNED_IN, not_signed_in_as(partner).as_str()),
                "{said}"
            );
            // The service's sentence is what the answer carried, and none
            // of it is in what is handed on.
            let services = text(member(case, "failed"), "message");
            assert!(
                services.starts_with("permission denied") && services.contains("auth-sig"),
                "{said}: {services}"
            );
            for shown in [services, "permission denied", "auth-sig"] {
                assert!(
                    !why.text().contains(shown),
                    "{said}: {:?} shows {shown:?}",
                    why.text()
                );
            }
            // One query: the first page's, as the maker makes it.
            let first = auth_sig_record::first_page(list, number(partner), auth_sig_record::PAGE);
            assert_eq!(
                asked,
                [Asked::Query {
                    content_type: host::PQL.to_string(),
                    body: first.request().to_vec(),
                }],
                "{said}"
            );
        }
    }
}

/// THE FAULT THIS CATCHES: a list asked for nobody. With nobody signed in
/// there is no partner to ask for: the failure is `not-signed-in` and the
/// service is asked nothing.
#[test]
fn with_nobody_signed_in_no_list_is_asked() {
    for (method, body, _) in lists() {
        let (answer, asked) = call("", method, body, Service::Answers(&[2]));
        let why = answer.expect_err("nobody is nobody's partner");
        assert_eq!(
            (why.kind(), why.text()),
            (kind::NOT_SIGNED_IN, "sign in first"),
            "{method}"
        );
        assert!(asked.is_empty(), "{method}: {asked:?}");
    }
}
