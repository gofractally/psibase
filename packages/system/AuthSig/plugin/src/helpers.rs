use crate::bindings::host::client::api as Client;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types as CommonTypes;
use crate::bindings::host::types::types::Pem;
use crate::errors::ErrorType::*;
use crate::types::{
    AccWithKeyResponse, OptionalResponse, Status, StatusKey, StatusPending, StatusRecovery,
};

/// The account's sign-in key as its record holds it: the key and, WITH it,
/// the hash of the code that checks its signatures. This is what a claim for
/// the account is made of (doc/consensus/claims-build.md, 3.4, the first
/// row): the hash is the record's, read with the key, and is never worked out
/// from the key's type, from a checker account's name or from the code
/// that account holds now.
///
/// It goes through the one read of the record (`read_records`). Where that
/// read fails, or the account has no record, this fails and no claim is
/// made: nothing signs under a guessed hash.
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

impl Asked<'_> {
    /// The method of `queries` that asks this, as the interface file names
    /// it.
    pub fn method(&self) -> &'static str {
        match self {
            Asked::Account(_) => "get-status",
            Asked::PartnerOf(_) => "get-partner-accounts",
            Asked::WaitingOn(_) => "get-partner-requests",
        }
    }
}

/// The app that calls, as the host names it (`host:client/api`,
/// `get-sender`: "the account name of the caller app"), where it is
/// auth-sig's own page.
const OWN_PAGE: &str = "auth-sig";

/// THE THREE READS OF AUTH-SIG'S OWN PAGE (`queries.get-status`,
/// `get-partner-accounts`, `get-partner-requests`): answered to that page,
/// and to no other app (gofractally/psibase#3383).
///
/// WHO ASKS is the host's word for the app that calls. Any other app is
/// refused in words (`NotOwnPage`, with the method it asked) BEFORE
/// anything of what it asked is looked at, before the service is asked,
/// and with no question put to the person. No trust level opens these: a
/// read must not be a way to put the prompt for one in front of a person,
/// and an app that was given trust for something else is not thereby told
/// which accounts the person is the recovery partner of. The service
/// answers the two lists to the partner alone, signed in to auth-sig; this
/// plugin reads as exactly that, so it answers auth-sig's page alone.
///
/// The records themselves are `read_records`'s: see there for what is
/// asked and how a refusal of the service is said.
pub fn read_for_page(asked: Asked<'_>) -> Result<Vec<Status>, CommonTypes::Error> {
    for_page_through(&Client::get_sender(), asked, post_pql)
}

/// `read_for_page` for the app `sender`, asking the service through `post`:
/// the plugin's own call, or a played host in the tests below.
fn for_page_through(
    sender: &str,
    asked: Asked<'_>,
    post: impl FnMut(&[u8]) -> Result<Vec<u8>, CommonTypes::Error>,
) -> Result<Vec<Status>, CommonTypes::Error> {
    if sender != OWN_PAGE {
        return Err(NotOwnPage(asked.method()).into());
    }
    records_through(asked, post)
}

/// THE ONE READ OF ACCOUNTS' RECORDS, as plain members: each key with its
/// checker as the 32 bytes of its code's hash.
///
/// Every one of the three is asked of the key service's query side
/// (`auth-sig+1`) as a compiled query, through the host (`post_pql`: this
/// plugin's own service, `/pql`). Each request is made and each answer is
/// read by the crate `auth-sig-record` (`../../record`), the one maker and
/// the one reader of those bytes, which auth-sig's client plugin links
/// too, held to the service's own vector
/// (`../../test/vectors/record-pql.json`); nothing here reads them. The
/// checker is not asked by the text door, and `verifier` (a member the
/// service no longer has) is not asked.
///
/// ONE ACCOUNT'S RECORD (`Asked::Account`) is one request. The sets of new
/// keys that wait for its partner are not in it: the record is handed on
/// with them not read.
///
/// A PARTNER'S TWO LISTS (`Asked::PartnerOf`, `Asked::WaitingOn`) are read
/// WHOLE, page after page, `auth_sig_record::PAGE` accounts to a page: the
/// crate says which page to ask next and when the list is whole, and a
/// list is handed on whole or not at all. Each account of a list comes
/// with its sets of new keys as they were read: a list, empty where no set
/// waits.
///
/// THE SERVICE ANSWERS A LIST TO THE PARTNER'S OWN SESSION ALONE, and it
/// refuses anybody else IN ITS ANSWER: the list's field is null there and
/// is named as the field that failed, in the service's words, which begin
/// `permission denied`. The crate reads that as what it is
/// (`NotRecord::Failed`), and here it is `NotSignedIn`, in words for a
/// person and not the service's (`not_read`). The request is not aborted,
/// so no host's sentence about a failed request has to be read for what
/// it means.
///
/// What is no record fails the read, in words (`not_read`): a key whose
/// stored hash is 32 zero bytes (they name no code), a request the service
/// refused, a field it could not answer, an answer that is not one, the
/// record of another account, a page a list cannot be read on from. "No
/// record" and "no account" are said only where the service says so. A
/// call the host could not make, or that the node did not answer, fails
/// the read as the host said it, and nothing here reads those words.
///
/// WHO IS ANSWERED IS NOT DECIDED HERE, and this is not reachable from
/// outside this file: the reads of auth-sig's page go through
/// `read_for_page`, which answers that page alone; the signer's own read of
/// a sign-in key (`sign_in_key`) is the other caller.
fn read_records(asked: Asked<'_>) -> Result<Vec<Status>, CommonTypes::Error> {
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
    mut post: impl FnMut(&[u8]) -> Result<Vec<u8>, CommonTypes::Error>,
) -> Result<Vec<Status>, CommonTypes::Error> {
    use auth_sig_record::{List, Listing};
    let (Asked::Account(name) | Asked::PartnerOf(name) | Asked::WaitingOn(name)) = asked;
    let account = psibase::AccountNumber::from_exact(name)
        .map_err(|_| InvalidAccountName(name))?
        .value;
    let list = match asked {
        Asked::Account(_) => {
            let answer = post(&auth_sig_record::request(account))?;
            let record =
                auth_sig_record::read(account, &answer).map_err(|why| not_read(why, account))?;
            return Ok(record
                .map(|record| plain(record, None))
                .into_iter()
                .collect());
        }
        Asked::PartnerOf(_) => List::Accounts,
        Asked::WaitingOn(_) => List::Waiting,
    };
    let mut page = auth_sig_record::first_page(list, account, auth_sig_record::PAGE);
    loop {
        let answer = post(page.request())?;
        match page
            .answered(&answer)
            .map_err(|why| not_read(why, account))?
        {
            Listing::More(next) => page = next,
            Listing::Whole(listed) => {
                return Ok(listed
                    .into_iter()
                    .map(|entry| plain(entry.record, Some(entry.recovery_requests)))
                    .collect())
            }
        }
    }
}

/// Why a record was not read, as this plugin fails. `asked`: the account
/// that was asked about (the account whose record it is, or the partner
/// whose list it is).
///
/// "You may not be told" (the service's reason begins `permission denied`)
/// is `NotSignedIn`, whose words are FOR A PERSON: the crate's one
/// sentence with `asked` (errors.rs), and nothing else. The service's
/// reason decides this and is not handed on: it is a sentence for who
/// builds a reader, with a service's name in it. Every other refusal is
/// `RecordNotRead`, in the reader's words. An account is written as a
/// person reads one.
///
/// WHAT IS LOOKED AT IS THE SERVICE'S REASON INSIDE ITS ANSWER, as the
/// crate read it: the reason of a request it refused, or of a field that
/// failed (how a list is refused to who is not its partner). This is never
/// handed a host's sentence: a call the host could not make does not come
/// here (`records_through` hands its failure on as it is).
fn not_read(why: auth_sig_record::NotRecord, asked: u64) -> CommonTypes::Error {
    if why.permission_denied() {
        return NotSignedIn(psibase::AccountNumber::new(asked).to_string()).into();
    }
    RecordNotRead(why.words(psibase::AccountNumber::new)).into()
}

/// A record as its one reader gave it, in this plugin's plain members: an
/// account as the text of its number, a key as its text, a time as the
/// chain writes it, a state and a kind in the service's own letters.
/// `sets`: the sets of new keys read with it; none: they were not read
/// (one account's record does not ask for them: see `Status`).
fn plain(
    record: auth_sig_record::Record,
    sets: Option<Vec<auth_sig_record::RecoveryRequest>>,
) -> Status {
    let name = |account: u64| psibase::AccountNumber::new(account).to_string();
    let key = |key: &auth_sig_record::Key| StatusKey {
        key: key.pem(),
        checker: key.checker.into(),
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
        recoveryRequests: sets.map(|sets| {
            sets.iter()
                .map(|set| StatusRecovery {
                    id: set.id,
                    owner: key(&set.owner),
                    active: key(&set.active),
                    time: set.time.text(),
                })
                .collect()
        }),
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
/// A PARTNER'S TWO LISTS, with the same played host: it answers the pages
/// the file has for a case (`recovery.lists`), in their order, and what it
/// was asked is held to the crate's own maker run beside it, page after
/// page. (This plugin asks `auth_sig_record::PAGE` accounts to a page and
/// the file's cases were asked 10, 2 and 1, so its requests are not bytes
/// of the file: the size is one parameter of the prepared query, and the
/// maker is held to the file by the crate's own test.)
///
/// The bytes have one maker and one reader, the crate `auth-sig-record`,
/// held to the same file by its own tests. What is held here is this
/// plugin's part: that it asks those requests and nothing else, that it
/// reads a list to its end, and what it makes of the records and of each
/// refusal.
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

    /// WHAT A PERSON READS where the service said that whoever asks may not
    /// be told: these words and no others, with the account that was asked
    /// about. They are written out here, not taken from what is tested.
    fn not_signed_in_as(account: &str) -> String {
        format!("You are not signed in as {account}.")
    }

    /// The kind "not signed in" as a failure of this plugin carries its
    /// kind: the number of `NotSignedIn` among this plugin's errors.
    fn not_signed_in() -> u32 {
        CommonTypes::Error::from(NotSignedIn(String::new())).code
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
                .expect("a checker is 32 bytes"),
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

    /// What the played host says to a call of the plugin.
    #[derive(Clone, Copy)]
    enum Service<'a> {
        /// The service's answer, as the host hands it over.
        Answers(&'a [u8]),
        /// The call fails, with this message.
        Fails(&'a str),
    }

    /// The read of `asked`, the host answering every call as `service`
    /// says. With it, every request the host was given.
    fn read(
        asked: Asked<'_>,
        service: Service,
    ) -> (Result<Vec<Status>, CommonTypes::Error>, Vec<Vec<u8>>) {
        read_in_turn(asked, &[service])
    }

    /// The read of `asked`, the host answering its calls in turn as `turns`
    /// say, the last of them for every call after it too. With it, every
    /// request the host was given.
    fn read_in_turn(
        asked: Asked<'_>,
        turns: &[Service],
    ) -> (Result<Vec<Status>, CommonTypes::Error>, Vec<Vec<u8>>) {
        let posted = RefCell::new(Vec::new());
        let records = records_through(asked, |request| {
            let turn = posted.borrow().len();
            posted.borrow_mut().push(request.to_vec());
            assert!(turn < 100, "the plugin asks without end");
            match turns[turn.min(turns.len() - 1)] {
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
    /// sign-in key, a checker that is not the 32 bytes stored with its key,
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
    /// than the one the account signs in with, or under another hash than
    /// the one stored with that key. erin's two keys are stored with
    /// different hashes: the sign-in key is the ACTIVE one, with ITS hash,
    /// all 32 bytes of it. An account with no record has no sign-in key,
    /// and that is said.
    #[test]
    fn the_sign_in_key_is_the_active_key_with_the_hash_stored_with_it() {
        let erin = case("erin");
        let answer = unhex(text(&erin, "answer"));
        let (records, _) = read(Asked::Account("erin"), Service::Answers(&answer));
        let key = sign_in_key_of("erin", records.unwrap()).unwrap();
        assert_eq!(key, key_of(member(member(&erin, "record"), "active")));
        assert_eq!(key.checker.to_vec(), unhex(R1));
        assert_ne!(key.checker.to_vec(), unhex(MADE_UP));
        assert_eq!(key.seq, 2);
        assert!(key.key.starts_with("-----BEGIN PUBLIC KEY-----\n"));

        let answer = unhex(text(&case("nobody"), "answer"));
        let (records, _) = read(Asked::Account("nobody"), Service::Answers(&answer));
        let why = sign_in_key_of("nobody", records.unwrap()).unwrap_err();
        assert_eq!(why.message, "Key not found: nobody");
    }

    /// The hashes erin's two keys are stored with in the file: the active
    /// key's, which is of the code `verify-r1` holds there, and the owner
    /// key's, which is made up.
    const R1: &str = "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211";
    const MADE_UP: &str = "1234567890123456123456789012345612345678901234561234567890123456";

    /// `answer` with the first place where the 32 bytes `hash` stand made
    /// 32 zero bytes.
    fn without_hash(answer: &[u8], hash: &str) -> Vec<u8> {
        let hash = unhex(hash);
        assert_eq!(hash.len(), 32);
        let at = answer
            .windows(32)
            .position(|window| window == hash.as_slice())
            .expect("the hash is in the answer");
        let mut out = answer.to_vec();
        out[at..at + 32].fill(0);
        out
    }

    /// THE FAULTS THIS CATCHES: something that is no record handed on as
    /// "this account has no record" (then nothing would sign, in the words
    /// "key not found") or as a record; "you may not be told" not told
    /// apart from the other refusals, or told in the service's sentence,
    /// which is no sentence for a person (the words are this plugin's own:
    /// `not_signed_in_as`); a key whose stored hash is 32 zero bytes handed on
    /// as a key (a claim would name no code); and a failure of the host
    /// said in other words than its own. The service is asked once,
    /// whatever it answers.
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

        // The sign-in key's hash is 32 zero bytes.
        assert_eq!(
            refused(Service::Answers(&without_hash(&answer, R1))),
            format!(
                "{NOT_READ}the hash stored with the key `active` is 32 zero bytes, which name no code"
            )
        );
        // The service refused the request: who asks may not be told. The
        // words are for a person: the account that was asked about, and
        // nothing of the service's sentence.
        assert_eq!(
            refused(Service::Answers(
                b"\x01permission denied: only the partner is told"
            )),
            not_signed_in_as("erin")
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

    // ------------------------------------------------ a partner's lists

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

    /// An account of the file's `recovery.records` as this plugin hands on
    /// an entry of a list: its record, and its sets of new keys as READ
    /// (an empty list where none waits), from the file's plain members.
    fn entry_of(account: &str) -> Status {
        let recovery = recovery();
        let held = member(&recovery, "records")
            .as_array()
            .expect("`records`")
            .iter()
            .find(|held| held["record"]["account"] == account)
            .unwrap_or_else(|| panic!("the file stores no `{account}`"));
        let sets = member(held, "recoveryRequests")
            .as_array()
            .expect("`recoveryRequests`")
            .iter()
            .map(|set| StatusRecovery {
                id: seconds(member(set, "id")),
                owner: key_of(member(set, "owner")),
                active: key_of(member(set, "active")),
                time: text(set, "time").to_string(),
            })
            .collect();
        Status {
            recoveryRequests: Some(sets),
            ..record_of(held).expect("a record")
        }
    }

    /// What the crate's own maker asks for the pages of `list` for
    /// `partner`, answered `answers` in turn: the maker run beside the
    /// plugin, with this plugin's size of a page.
    fn asked_by_the_maker(
        list: auth_sig_record::List,
        partner: &str,
        answers: &[Vec<u8>],
    ) -> Vec<Vec<u8>> {
        let partner = psibase::AccountNumber::from_exact(partner).unwrap().value;
        let mut page = auth_sig_record::first_page(list, partner, auth_sig_record::PAGE);
        let mut asked = Vec::new();
        for answer in answers {
            asked.push(page.request().to_vec());
            match page.answered(answer).expect("a page of the file") {
                auth_sig_record::Listing::More(next) => page = next,
                auth_sig_record::Listing::Whole(_) => break,
            }
        }
        asked
    }

    const LISTS: [(fn(&str) -> Asked<'_>, auth_sig_record::List); 2] = [
        (
            |partner| Asked::PartnerOf(partner),
            auth_sig_record::List::Accounts,
        ),
        (
            |partner| Asked::WaitingOn(partner),
            auth_sig_record::List::Waiting,
        ),
    ];

    /// THE FAULTS THIS CATCHES: a plugin that stops after the first page
    /// of a list and hands on what it has (the file's case of two pages is
    /// answered page after page: two requests are wanted, and all of its
    /// accounts); one that asks a page with anything but what the one
    /// maker makes for it, or asks on after the last page, or asks one
    /// list for the other; an entry handed on otherwise than the file's
    /// plain members say (an account out of its order, a key or a set of
    /// new keys lost, swapped or under another checker); and an entry
    /// whose sets of new keys, read with it, are handed on as not read.
    #[test]
    fn a_partners_lists_are_read_to_their_end_and_handed_on_as_the_vector_has_them() {
        let mut pages_read = Vec::new();
        for (asked, list) in LISTS {
            let cases = list_cases(list.field());
            assert_eq!(cases.len(), 3, "{}", list.field());
            for case in &cases {
                let said = text(case, "name");
                let partner = text(case, "partner");
                let answers = pages_of(case);
                let turns: Vec<Service> = answers
                    .iter()
                    .map(|answer| Service::Answers(answer))
                    // After the last page of the file nothing is to be
                    // asked: a call beyond it fails the read.
                    .chain([Service::Fails("asked on after the last page")])
                    .collect();
                let (records, posted) = read_in_turn(asked(partner), &turns);
                let records = records.unwrap_or_else(|e| panic!("{said}: {}", e.message));
                assert_eq!(
                    posted,
                    asked_by_the_maker(list, partner, &answers),
                    "{said}"
                );
                assert_eq!(posted.len(), answers.len(), "{said}");
                // A later page is asked from where the one before it ended:
                // no request of a read is asked twice.
                for (at, request) in posted.iter().enumerate() {
                    assert!(!posted[..at].contains(request), "{said}: page {at}");
                }
                let expected: Vec<Status> = member(case, "accounts")
                    .as_array()
                    .expect("`accounts`")
                    .iter()
                    .map(|account| entry_of(account.as_str().expect("a name")))
                    .collect();
                assert_eq!(records, expected, "{said}");
                assert!(
                    records.iter().all(|entry| entry.recoveryRequests.is_some()),
                    "{said}"
                );
                pages_read.push((list, posted.len(), records));
            }
        }
        // What the cases are there for is in what was handed on: of each
        // list a read of two pages with all of their accounts; a list of
        // no account; and the frozen account's two sets of new keys, with
        // their ids 1 and 3, the second under another checker.
        for (_, list) in LISTS {
            let of_list = || pages_read.iter().filter(move |(of, ..)| *of == list);
            assert!(of_list().any(|(_, pages, records)| *pages == 2 && records.len() > 1));
            assert!(of_list().any(|(.., records)| records.is_empty()));
            let frank = of_list()
                .flat_map(|(.., records)| records)
                .find(|entry| entry.account == "frank")
                .expect("frank is in both lists");
            assert_eq!(frank.state, "frozen");
            let sets = frank.recoveryRequests.as_ref().unwrap();
            assert_eq!(sets.iter().map(|set| set.id).collect::<Vec<_>>(), [1, 3]);
            assert_ne!(sets[0].owner.checker, sets[1].owner.checker);
            assert_eq!(sets[1].time, "2099-12-30T03:00:00Z");
        }
        // heidi waits for nobody: of the partner's accounts, not of those
        // that wait; and no set of new keys waits for her, which was read
        // and is handed on as an empty list.
        let heidi = |list: auth_sig_record::List| -> Vec<&Status> {
            pages_read
                .iter()
                .filter(|(of, ..)| *of == list)
                .flat_map(|(.., records)| records)
                .filter(|entry| entry.account == "heidi")
                .collect()
        };
        assert!(heidi(auth_sig_record::List::Waiting).is_empty());
        let listed = heidi(auth_sig_record::List::Accounts);
        assert_eq!(listed.len(), 2);
        for entry in listed {
            assert_eq!(entry.recoveryRequests, Some(Vec::new()));
        }
    }

    /// THE FAULTS THIS CATCHES: the pages that were read handed on as the
    /// list when a later page could not be read (a partner would be shown
    /// some of its accounts as all of them); something that is no page
    /// handed on as "no account"; "you may not be told", said by the
    /// service in an answer, not told apart from the other refusals (its
    /// kind is `NotSignedIn`) or told in the service's sentence (the words
    /// are this plugin's own: `not_signed_in_as`); and a failure of the
    /// host said in other words than its own, or read for what it means.
    #[test]
    fn a_list_that_is_not_read_whole_is_not_handed_on() {
        const NOT_READ: &str = "The account's record cannot be read: ";
        for (asked, list) in LISTS {
            let two_pages = list_cases(list.field())
                .into_iter()
                .find(|case| pages_of(case).len() == 2)
                .expect("a case of two pages");
            let partner = text(&two_pages, "partner");
            let answers = pages_of(&two_pages);
            let first = Service::Answers(&answers[0]);
            let said = |turns: &[Service]| {
                let (records, posted) = read_in_turn(asked(partner), turns);
                (records.expect_err("no list was read").message, posted.len())
            };

            // The second page: the host could not ask; the service has
            // other definitions by now; the bytes are no page.
            assert_eq!(
                said(&[first, Service::Fails("the node answered 503: unavailable")]),
                ("the node answered 503: unavailable".to_string(), 2)
            );
            assert_eq!(
                said(&[first, Service::Answers(&[2])]),
                (
                    format!(
                        "{NOT_READ}the account service defines a record otherwise than this was \
                         built for"
                    ),
                    2
                )
            );
            let (words, posted) = said(&[first, Service::Answers(&answers[1][..40])]);
            assert!(
                words.starts_with(&format!(
                    "{NOT_READ}what the account service answered is no answer to the query ("
                )),
                "{words}"
            );
            assert_eq!(posted, 2);
            // The first page again where the second was asked: its
            // accounts are not after the ones listed before them.
            assert_eq!(
                said(&[first, first]),
                (
                    format!(
                        "{NOT_READ}what the account service answered is no answer to the query \
                         (an account it lists is not after the one listed before it)"
                    ),
                    2
                )
            );

            // The first page: the service refused the request, and who
            // asks may not be told (the kind says so, and the words are
            // for a person); it refused for another reason.
            let may_not_be_told = [Service::Answers(
                b"\x01permission denied: only the partner is told",
            )];
            assert_eq!(said(&may_not_be_told), (not_signed_in_as(partner), 1));
            let (records, _) = read_in_turn(asked(partner), &may_not_be_told);
            assert_eq!(records.expect_err("no list was read").code, not_signed_in());
            assert_eq!(
                said(&[Service::Answers(b"\x01the query is too large")]),
                (
                    format!("{NOT_READ}the account service refused: the query is too large"),
                    1
                )
            );
            // The host's failure is handed on as the host said it,
            // whatever its words are: nothing here reads them, not even
            // where they carry a service's `permission denied`. (So a host
            // worded a list refused by ABORTING the request, which the
            // service did once; it answers the refusal now.)
            let hosts = "Http request error: permission denied: the accounts of the recovery \
                         partner 'pat' are answered to 'pat' only, signed in to auth-sig";
            assert_eq!(said(&[Service::Fails(hosts)]), (hosts.to_string(), 1));
        }
    }

    /// THE FAULTS THIS CATCHES: a list the service refuses to who is not
    /// its partner handed on as a list, or failed under a kind a page
    /// cannot tell from "the record cannot be read"; and THE SERVICE'S
    /// SENTENCE SHOWN TO A PERSON. The service's answer to anybody but the
    /// partner (`refused` of a list in the file: the session of another
    /// account, and no session) names the list's field as failed, in words
    /// that begin `permission denied` and name a service: words for who
    /// builds a reader. They DECIDE: the failure's kind is `NotSignedIn`,
    /// and nothing more is asked. They are not handed on: what a person
    /// reads is this plugin's own `not_signed_in_as` with the partner that
    /// was asked about, and nothing of the service's sentence.
    ///
    /// A case without `answer` has not been run by the service's own test
    /// yet, and this fails on it in those words.
    #[test]
    fn a_list_the_service_refuses_is_not_signed_in_in_words_for_a_person() {
        for (asked, list) in LISTS {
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
            assert_eq!(refused.len(), 2, "{}", list.field());
            for case in &refused {
                let said = text(case, "name");
                let partner = text(case, "partner");
                let answer = case.get("answer").unwrap_or_else(|| {
                    panic!(
                        "`{said}`: the case has no `answer`: the service's own test has not \
                         written it yet"
                    )
                });
                let answer = unhex(answer.as_str().expect("`answer`"));
                let (records, posted) = read_in_turn(
                    asked(partner),
                    &[
                        Service::Answers(&answer),
                        Service::Fails("asked on after a refusal"),
                    ],
                );
                let why = records.expect_err("no list was read");
                assert_eq!(
                    (why.code, why.message.as_str()),
                    (not_signed_in(), not_signed_in_as(partner).as_str()),
                    "{said}"
                );
                // The service's sentence is what the answer carried, and
                // none of it is in what is handed on.
                let services = text(member(case, "failed"), "message");
                assert!(
                    services.starts_with("permission denied") && services.contains("auth-sig"),
                    "{said}: {services}"
                );
                for shown in [services, "permission denied", "auth-sig"] {
                    assert!(
                        !why.message.contains(shown),
                        "{said}: {:?} shows {shown:?}",
                        why.message
                    );
                }
                // One request: the first page's, as the maker makes it.
                let number = psibase::AccountNumber::from_exact(partner).unwrap().value;
                let first = auth_sig_record::first_page(list, number, auth_sig_record::PAGE);
                assert_eq!(posted, [first.request().to_vec()], "{said}");
            }
        }
    }

    /// THE FAULT THIS CATCHES: text that is no account's name asked about.
    /// It is refused in words and the service is asked nothing.
    #[test]
    fn what_is_no_account_asks_the_service_nothing() {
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

    // ------------------------------------------- who is answered a read

    /// WHAT ANOTHER APP IS ANSWERED where it asks one of the three reads of
    /// auth-sig's own page: these words and no others, with the method it
    /// asked. They are written out here, not taken from what is tested.
    fn not_the_own_page(method: &str) -> String {
        format!(
            "{method} is for auth-sig's own page (the account's sign-in and security): no other \
             app is answered"
        )
    }

    /// The kind of that refusal: the number of `NotOwnPage` among this
    /// plugin's errors.
    fn not_own_page() -> u32 {
        CommonTypes::Error::from(NotOwnPage("")).code
    }

    /// The app that calls, as the host names it, where it is auth-sig's
    /// own page.
    const THE_OWN_PAGE: &str = "auth-sig";

    /// Callers that are not auth-sig's own page, as the host names the app
    /// that calls: another app, a sibling, the dock's page, the callers
    /// this plugin lets in elsewhere (the sign-in page, the host's own
    /// plugins, transact), nobody, and a name that begins as auth-sig's.
    const OTHER_APPS: [&str; 8] = [
        "shop",
        "auth-multi",
        "home",
        "supervisor",
        "host",
        "transact",
        "",
        "auth-sig2",
    ];

    /// A read of auth-sig's page asked by the app `sender`, the host
    /// answering the service's part in turn as `turns` say. With it, every
    /// request the host was given.
    fn page_read(
        sender: &str,
        asked: Asked<'_>,
        turns: &[Service],
    ) -> (Result<Vec<Status>, CommonTypes::Error>, Vec<Vec<u8>>) {
        let posted = RefCell::new(Vec::new());
        let records = for_page_through(sender, asked, |request| {
            let turn = posted.borrow().len();
            posted.borrow_mut().push(request.to_vec());
            assert!(turn < 100, "the plugin asks without end");
            match turns[turn.min(turns.len() - 1)] {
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

    /// Asks `asked` as every app the read is not for. What was wrong, all
    /// of it and not the first: an app that was answered, one refused under
    /// another kind or in other words than the rule's, one for whom the
    /// service was asked anything.
    fn asked_by_other_apps(asked: Asked<'_>, method: &str, turns: &[Service]) -> Vec<String> {
        let mut wrong = Vec::new();
        for app in OTHER_APPS {
            let (records, posted) = page_read(app, asked, turns);
            match records {
                Ok(_) => wrong.push(format!("{method} was ANSWERED to {app:?}")),
                Err(why) => {
                    if (why.code, why.message.as_str())
                        != (not_own_page(), not_the_own_page(method).as_str())
                    {
                        wrong.push(format!(
                            "{method}, to {app:?}, was refused as {}: {}",
                            why.code, why.message
                        ));
                    }
                }
            }
            if !posted.is_empty() {
                wrong.push(format!(
                    "{method}, for {app:?}, asked the service {} time(s)",
                    posted.len()
                ));
            }
        }
        wrong
    }

    /// THE FAULT THIS CATCHES: `get-status` answered to another app (it was:
    /// its trust level was "none", which every caller has): an account's
    /// record read out, as the signed-in person reads it, to an app that
    /// person only has open. And the other way: a rule that refuses
    /// auth-sig's own page, the one app the read is for.
    #[test]
    fn get_status_is_answered_to_auth_sigs_own_page_and_to_no_other_app() {
        let case = case("alice");
        let answer = unhex(text(&case, "answer"));
        let turns = [Service::Answers(&answer)];
        let asked = Asked::Account("alice");

        let wrong = asked_by_other_apps(asked, "get-status", &turns);
        assert!(wrong.is_empty(), "{wrong:#?}");

        let (records, posted) = page_read(THE_OWN_PAGE, asked, &turns);
        let records = records.unwrap_or_else(|e| panic!("the own page: {}", e.message));
        assert_eq!(records, [record_of(&case).expect("alice has a record")]);
        assert_eq!(posted, [request_of(&case)]);
    }

    /// THE FAULT THIS CATCHES: a partner's list answered to another app:
    /// which accounts the signed-in person is the recovery partner of
    /// (`get-partner-accounts`), and which of them wait
    /// (`get-partner-requests`), which the service answers to that person
    /// alone. Also where the person gave that app trust for something
    /// else: no trust given to an app opens these. One test a method.
    fn a_list_is_answered_to_the_own_page_and_to_no_other_app(
        asked: fn(&str) -> Asked<'_>,
        list: auth_sig_record::List,
        method: &str,
    ) {
        // The file's first case of the list: all of the partner's accounts
        // on one page.
        let case = &list_cases(list.field())[0];
        let partner = text(case, "partner");
        let answers = pages_of(case);
        assert_eq!(answers.len(), 1);
        let turns = [
            Service::Answers(&answers[0]),
            Service::Fails("asked on after the last page"),
        ];

        let wrong = asked_by_other_apps(asked(partner), method, &turns);
        assert!(wrong.is_empty(), "{wrong:#?}");

        let (records, posted) = page_read(THE_OWN_PAGE, asked(partner), &turns);
        let records = records.unwrap_or_else(|e| panic!("the own page: {}", e.message));
        let expected: Vec<Status> = member(case, "accounts")
            .as_array()
            .expect("`accounts`")
            .iter()
            .map(|account| entry_of(account.as_str().expect("a name")))
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(records, expected);
        assert_eq!(posted, asked_by_the_maker(list, partner, &answers));
    }

    #[test]
    fn get_partner_accounts_is_answered_to_auth_sigs_own_page_and_to_no_other_app() {
        let (asked, list) = LISTS[0];
        assert_eq!(list, auth_sig_record::List::Accounts);
        a_list_is_answered_to_the_own_page_and_to_no_other_app(asked, list, "get-partner-accounts");
    }

    #[test]
    fn get_partner_requests_is_answered_to_auth_sigs_own_page_and_to_no_other_app() {
        let (asked, list) = LISTS[1];
        assert_eq!(list, auth_sig_record::List::Waiting);
        a_list_is_answered_to_the_own_page_and_to_no_other_app(asked, list, "get-partner-requests");
    }

    /// THE FAULT THIS CATCHES: the rule looked at after something else:
    /// another app told whether text is an account's name (or anything
    /// else of the read) before it is told that the read is not for it.
    #[test]
    fn another_app_is_refused_before_anything_of_what_it_asked_is_looked_at() {
        for (asked, method) in [
            (Asked::Account("No Such"), "get-status"),
            (Asked::PartnerOf("UPPER"), "get-partner-accounts"),
            (Asked::WaitingOn("a\") { x }"), "get-partner-requests"),
        ] {
            let (records, posted) = page_read("shop", asked, &[Service::Answers(&[2])]);
            let why = records.expect_err("another app is not answered");
            assert_eq!(why.message, not_the_own_page(method));
            assert!(posted.is_empty(), "{asked:?}");
            // The own page is told what is wrong with what it asked.
            let (records, posted) = page_read(THE_OWN_PAGE, asked, &[Service::Answers(&[2])]);
            let said = records.unwrap_err().message;
            assert!(said.starts_with("Invalid account name: "), "{said}");
            assert!(posted.is_empty(), "{asked:?}");
        }
    }
}
