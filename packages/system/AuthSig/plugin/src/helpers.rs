use crate::bindings::host::client::api as Client;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types as CommonTypes;
use crate::bindings::host::types::types::Pem;
use crate::errors::ErrorType::*;
use crate::types::{AccWithKeyResponse, OptionalResponse, Status, StatusKey, StatusPending};

/// The account's sign-in key as its record holds it: the key and, WITH it,
/// the id of the code that checks its signatures. This is what a claim for
/// the account is made of (doc/consensus/claims-build.md, 3.4, the first
/// row): the id is the record's, read with the key, and is never worked out
/// from the key's type, from a checker account's name or from the code
/// that account holds now.
///
/// It goes through the one read of the record (`read_records`). Where that
/// read fails, or the account has no record, this fails and no claim is
/// made: nothing signs under a guessed id.
pub fn sign_in_key(account_name: &str) -> Result<StatusKey, CommonTypes::Error> {
    sign_in_key_of(account_name, read_records(Asked::Account(account_name))?)
}

/// The sign-in key of `records`, what the one read answered for
/// `account_name`: the ACTIVE key of its record.
fn sign_in_key_of(
    account_name: &str,
    mut records: Vec<Status>,
) -> Result<StatusKey, CommonTypes::Error> {
    records
        .pop()
        .map(|record| record.active)
        .ok_or_else(|| KeyNotFound(account_name).into())
}

/// The account's sign-in key alone, where nothing of its checker is used.
pub fn get_pubkey(account_name: &str) -> Result<Pem, CommonTypes::Error> {
    find_pubkey(account_name)?.ok_or_else(|| KeyNotFound(account_name).into())
}

pub fn find_pubkey(account_name: &str) -> Result<Option<Pem>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    // The key alone: nothing of its checker is read where none is used.
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key }} }} }}",
        name
    ))?;

    let response = serde_json::from_str::<OptionalResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(response.data.account.map(|record| record.active.key))
}

pub fn get_accounts_with_key(public_key: &str) -> Result<Vec<String>, CommonTypes::Error> {
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ accWithKey(pubkeyPem: {}, first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ account }} }} }} }}",
            serde_json::to_string(public_key).unwrap(),
            serde_json::to_string(&after).unwrap(),
        ))?;

        let response = serde_json::from_str::<AccWithKeyResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response.data.accWithKey;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node.account));

        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

/// Which records are asked for: the three questions of auth-sig's own page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked<'a> {
    /// The record of one account (`account`); none: it is not a
    /// key-controlled account.
    Account(&'a str),
    /// Every account whose recovery partner this is (`accountsByPartner`).
    PartnerOf(&'a str),
    /// Those of them that wait for the partner (`requestsForPartner`).
    WaitingOn(&'a str),
}

/// THE ONE READ OF ACCOUNTS' RECORDS, as plain members: each key with its
/// checker as the 8 bytes of its code's id.
///
/// ONE ACCOUNT'S RECORD (`Asked::Account`) is asked of the key service's
/// query side (`auth-sig+1`) as a compiled query, through the host
/// (`post_pql`: this plugin's own service, `/pql`). The request is made and
/// the answer is read by the crate `auth-sig-record` (`../../record`), the
/// one maker and the one reader of those bytes, which auth-sig's client
/// plugin links too, held to the service's own vector
/// (`../../test/vectors/record-pql.json`); nothing here reads them. The
/// checker is not asked by the text door, and `verifier` (a member the
/// service no longer has) is not asked.
///
/// What is no record fails the read, in words (`not_read`): a key whose
/// stored id is 8 zero bytes (they name no code), a request the service
/// refused, a field it could not answer, an answer that is not one, the
/// record of another account. "No record" is said only where the service
/// says so.
///
/// A PARTNER'S TWO LISTS (`Asked::PartnerOf`, `Asked::WaitingOn`) ARE NOT
/// READ YET, and are refused in words. Their cases are in the vector (its
/// part `recovery`: the queries, the records they answer, each read page
/// after page), but the bytes of those cases are written by the service's
/// own test and are not in the file yet: until they are there are no bytes
/// of the service to hold a reader to, and nothing is read here against
/// bytes of a reader's own making. (When they are read: the service
/// answers them to the partner's own session alone, and they are read
/// whole.)
pub fn read_records(asked: Asked<'_>) -> Result<Vec<Status>, CommonTypes::Error> {
    records_through(asked, post_pql)
}

/// THE ONE CALL OF THE SERVICE'S COMPILED-QUERY DOOR: the host posts
/// `request` to this plugin's own service at `/pql` and hands back the
/// bytes of the answer.
fn post_pql(request: &[u8]) -> Result<Vec<u8>, CommonTypes::Error> {
    Server::post_pql(request)
}

/// `read_records`, asking the service through `post`: the plugin's own
/// call, or a played host in the tests below.
fn records_through(
    asked: Asked<'_>,
    post: impl FnOnce(&[u8]) -> Result<Vec<u8>, CommonTypes::Error>,
) -> Result<Vec<Status>, CommonTypes::Error> {
    let (Asked::Account(name) | Asked::PartnerOf(name) | Asked::WaitingOn(name)) = asked;
    let account = psibase::AccountNumber::from_exact(name)
        .map_err(|_| InvalidAccountName(name))?
        .value;
    match asked {
        Asked::Account(_) => {
            let answer = post(&auth_sig_record::request(account))?;
            let record = auth_sig_record::read(account, &answer).map_err(not_read)?;
            Ok(record.map(plain).into_iter().collect())
        }
        Asked::PartnerOf(_) | Asked::WaitingOn(_) => Err(RecordNotRead(
            "a recovery partner's lists cannot be read by this build yet".to_string(),
        )
        .into()),
    }
}

/// Why a record was not read, as this plugin fails: "you may not be told"
/// (the service's reason begins `permission denied`) is `NotSignedIn`, with
/// the service's own words; every other refusal is `RecordNotRead`, in the
/// reader's words, an account written as a person reads one.
fn not_read(why: auth_sig_record::NotRecord) -> CommonTypes::Error {
    match why.reason() {
        Some(reason) if why.permission_denied() => NotSignedIn(reason.to_string()).into(),
        _ => RecordNotRead(why.words(psibase::AccountNumber::new)).into(),
    }
}

/// A record as its one reader gave it, in this plugin's plain members: an
/// account as the text of its number, a key as its text, a time as the
/// chain writes it, a state and a kind in the service's own letters.
fn plain(record: auth_sig_record::Record) -> Status {
    let name = |account: u64| psibase::AccountNumber::new(account).to_string();
    let key = |key: &auth_sig_record::Key| StatusKey {
        key: key.pem(),
        checker: key.checker,
        seq: key.seq,
    };
    Status {
        account: name(record.account),
        owner: key(&record.owner),
        active: key(&record.active),
        partner: record.partner.map(name),
        pauseSeconds: record.pause_seconds,
        freezeSeconds: record.freeze_seconds,
        state: record.state.name().to_string(),
        stateSince: record.state_since.map(|at| at.text()),
        stateUntil: record.state_until.map(|at| at.text()),
        pending: record.pending.map(|pending| StatusPending {
            kind: pending.kind.name().to_string(),
            owner: pending.owner.as_ref().map(key),
            partner: pending.partner.map(name),
            pauseSeconds: pending.pause_seconds,
            freezeSeconds: pending.freeze_seconds,
            requested: pending.requested.text(),
        }),
        // Not asked with one account's record: see `Status`.
        recoveryRequests: None,
    }
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`):
/// which checker account holds which code now. The answer's bytes have one
/// reader, the library's (`psibase::Checkers::of_bytes`): it is called
/// here, and nothing else in this plugin reads them. An answer it refuses
/// is no list: no name is then shown for any key.
pub fn current_checkers() -> Result<psibase::Checkers, CommonTypes::Error> {
    let answer = Server::get_bytes("/common/checkers")?;
    psibase::Checkers::of_bytes(&answer).map_err(|why| CheckersNotRead(why.to_string()).into())
}

pub fn from_transact() -> bool {
    Client::get_sender() == psibase::services::transact::SERVICE.to_string()
}

/// THE ONE READ OF AN ACCOUNT'S RECORD, with a played host: the service's
/// door is a closure here, which answers what auth-sig's own vector has
/// (`../../test/vectors/record-pql.json`, written by the query service's
/// own test from the running service: the file itself, no copy of its
/// cases) and checks that what it was asked is, byte for byte, the file's
/// request: the one of the pair `prepared` of a case, where the account is
/// the query's parameter.
///
/// The bytes have one maker and one reader, the crate `auth-sig-record`,
/// held to the same file by its own tests. What is held here is this
/// plugin's part: that it asks that request and nothing else, and what it
/// makes of the record and of each refusal.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::StatusKey;
    use serde_json::Value;
    use std::cell::RefCell;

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

    /// The request this plugin may post for `case`, and nothing else: the
    /// one of its pair `prepared`.
    fn request_of(case: &Value) -> Vec<u8> {
        unhex(text(member(case, "prepared"), "request"))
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

    /// None: the member is null.
    fn optional<'a>(of: &'a Value, name: &str) -> Option<&'a Value> {
        Some(member(of, name)).filter(|value| !value.is_null())
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0 && text.is_ascii(), "not hex: {text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    }

    /// A key of the file as this plugin hands one on: its text is written
    /// here by the library's own writer of a public key's text, not by the
    /// reader's.
    fn key_of(key: &Value) -> StatusKey {
        let der = unhex(text(key, "key"));
        StatusKey {
            key: psibase::services::auth_sig::SubjectPublicKeyInfo(der).to_string(),
            checker: unhex(text(key, "checker"))
                .try_into()
                .expect("a checker is 8 bytes"),
            seq: member(key, "seq").as_u64().expect("`seq`"),
        }
    }

    fn words(of: &Value, name: &str) -> Option<String> {
        optional(of, name).map(|value| value.as_str().expect("text").to_string())
    }

    fn seconds(value: &Value) -> u32 {
        u32::try_from(value.as_u64().expect("a number")).expect("32 bits")
    }

    /// The record of a case as this plugin hands it on, from the file's
    /// plain members; None: the account has no record.
    fn record_of(case: &Value) -> Option<Status> {
        let record = optional(case, "record")?;
        Some(Status {
            account: text(record, "account").to_string(),
            owner: key_of(member(record, "owner")),
            active: key_of(member(record, "active")),
            partner: words(record, "partner"),
            pauseSeconds: seconds(member(record, "pauseSeconds")),
            freezeSeconds: seconds(member(record, "freezeSeconds")),
            state: text(record, "state").to_string(),
            stateSince: words(record, "stateSince"),
            stateUntil: words(record, "stateUntil"),
            pending: optional(record, "pending").map(|pending| StatusPending {
                kind: text(pending, "kind").to_string(),
                owner: optional(pending, "owner").map(key_of),
                partner: words(pending, "partner"),
                pauseSeconds: optional(pending, "pauseSeconds").map(seconds),
                freezeSeconds: optional(pending, "freezeSeconds").map(seconds),
                requested: text(pending, "requested").to_string(),
            }),
            // The file's query does not ask for them: not read.
            recoveryRequests: None,
        })
    }

    /// What the played host says to the plugin's one call.
    enum Service<'a> {
        /// The service's answer, as the host hands it over.
        Answers(&'a [u8]),
        /// The call fails, with this message.
        Fails(&'a str),
    }

    /// The read of `asked`, the host answering as `service` says. With it,
    /// every request the host was given.
    fn read(
        asked: Asked<'_>,
        service: Service,
    ) -> (Result<Vec<Status>, CommonTypes::Error>, Vec<Vec<u8>>) {
        let posted = RefCell::new(Vec::new());
        let records = records_through(asked, |request| {
            posted.borrow_mut().push(request.to_vec());
            match service {
                Service::Answers(bytes) => Ok(bytes.to_vec()),
                Service::Fails(message) => Err(CommonTypes::Error {
                    code: 0,
                    producer: CommonTypes::PluginId {
                        service: "host".to_string(),
                        plugin: "http".to_string(),
                    },
                    message: message.to_string(),
                }),
            }
        });
        (records, posted.into_inner())
    }

    /// THE FAULTS THIS CATCHES: the plugin asking the service anything but
    /// the request of the file, or handing on something else than the
    /// file's plain members say of the answer (the owner key as the
    /// sign-in key, a checker that is not the 8 bytes stored with its key,
    /// a record where there is none).
    #[test]
    fn an_accounts_record_is_asked_and_handed_on_as_the_vector_has_it() {
        let cases = cases();
        assert_eq!(cases.len(), 5);
        let mut found = 0;
        for case in &cases {
            let said = text(case, "name");
            let answer = unhex(text(case, "answer"));
            let (records, posted) = read(
                Asked::Account(text(case, "account")),
                Service::Answers(&answer),
            );
            assert_eq!(posted, [request_of(case)], "{said}");
            let records = records.unwrap_or_else(|e| panic!("{said}: {}", e.message));
            let expected: Vec<Status> = record_of(case).into_iter().collect();
            assert_eq!(records, expected, "{said}");
            found += records.len();
        }
        assert_eq!(found, 4);
    }

    /// THE FAULT THIS CATCHES: a claim made of another key of the record
    /// than the one the account signs in with, or under another id than the
    /// one stored with that key. erin's two keys are stored with different
    /// ids: the sign-in key is the ACTIVE one, with ITS id. An account with
    /// no record has no sign-in key, and that is said.
    #[test]
    fn the_sign_in_key_is_the_active_key_with_the_id_stored_with_it() {
        let erin = case("erin");
        let answer = unhex(text(&erin, "answer"));
        let (records, _) = read(Asked::Account("erin"), Service::Answers(&answer));
        let key = sign_in_key_of("erin", records.unwrap()).unwrap();
        assert_eq!(key, key_of(member(member(&erin, "record"), "active")));
        assert_eq!(key.checker.to_vec(), unhex("98a79e4eef215b72"));
        assert_ne!(key.checker.to_vec(), unhex("1234567890123456"));
        assert_eq!(key.seq, 2);
        assert!(key.key.starts_with("-----BEGIN PUBLIC KEY-----\n"));

        let answer = unhex(text(&case("nobody"), "answer"));
        let (records, _) = read(Asked::Account("nobody"), Service::Answers(&answer));
        let why = sign_in_key_of("nobody", records.unwrap()).unwrap_err();
        assert_eq!(why.message, "Key not found: nobody");
    }

    /// `answer` with the first place where the 8 bytes `id` stand made 8
    /// zero bytes.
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

    /// THE FAULTS THIS CATCHES: something that is no record handed on as
    /// "this account has no record" (then nothing would sign, in the words
    /// "key not found") or as a record; "you may not be told" not told
    /// apart from the other refusals; a key whose stored id is 8 zero bytes
    /// handed on as a key (a claim would name no code); and a failure of
    /// the host said in other words than its own. The service is asked
    /// once, whatever it answers.
    #[test]
    fn what_is_no_record_fails_the_read_in_words() {
        let erin = case("erin");
        let answer = unhex(text(&erin, "answer"));
        let refused = |service: Service| {
            let (records, posted) = read(Asked::Account("erin"), service);
            assert_eq!(posted, [request_of(&erin)]);
            records.expect_err("no record was read").message
        };
        const NOT_READ: &str = "The account's record cannot be read: ";

        // The sign-in key's id is 8 zero bytes.
        assert_eq!(
            refused(Service::Answers(&without_id(&answer, "98a79e4eef215b72"))),
            format!(
                "{NOT_READ}the id stored with the key `active` is 8 zero bytes, which name no code"
            )
        );
        // The service refused the request: who asks may not be told.
        assert_eq!(
            refused(Service::Answers(
                b"\x01permission denied: only the partner is told"
            )),
            "Not signed in: permission denied: only the partner is told"
        );
        // It refused for another reason; and it has other definitions.
        assert_eq!(
            refused(Service::Answers(b"\x01the query is too large")),
            format!("{NOT_READ}the account service refused: the query is too large")
        );
        assert_eq!(
            refused(Service::Answers(&[2])),
            format!(
                "{NOT_READ}the account service defines a record otherwise than this was built for"
            )
        );
        // Bytes that are no answer: none at all, and the answer cut short.
        for bytes in [&[][..], &answer[..answer.len() - 1]] {
            let said = refused(Service::Answers(bytes));
            assert!(
                said.starts_with(&format!(
                    "{NOT_READ}what the account service answered is no answer to the query ("
                )),
                "{said}"
            );
        }
        // Another account's record: alice's, where erin's was asked.
        assert_eq!(
            refused(Service::Answers(&unhex(text(&case("alice"), "answer")))),
            format!("{NOT_READ}the account service answered the record of `alice`, not of `erin`")
        );
        // The host could not ask: its own words.
        assert_eq!(
            refused(Service::Fails("the node answered 503: unavailable")),
            "the node answered 503: unavailable"
        );
    }

    /// THE FAULTS THIS CATCHES: a partner's lists answered from bytes
    /// nobody holds a reader to (the vector has their cases and not yet
    /// the bytes of them), and text that is no account's name asked about.
    /// Each is refused in words and the service is asked nothing.
    #[test]
    fn what_is_not_read_yet_and_what_is_no_account_ask_the_service_nothing() {
        for asked in [Asked::PartnerOf("bob"), Asked::WaitingOn("bob")] {
            let (records, posted) = read(asked, Service::Answers(&[2]));
            assert_eq!(
                records.unwrap_err().message,
                "The account's record cannot be read: a recovery partner's lists cannot be read \
                 by this build yet",
                "{asked:?}"
            );
            assert!(posted.is_empty(), "{asked:?}");
        }
        for asked in [
            Asked::Account("No Such"),
            Asked::PartnerOf("UPPER"),
            Asked::WaitingOn("a\") { x }"),
        ] {
            let (records, posted) = read(asked, Service::Answers(&[2]));
            let said = records.unwrap_err().message;
            assert!(said.starts_with("Invalid account name: "), "{said}");
            assert!(posted.is_empty(), "{asked:?}");
        }
    }
}
