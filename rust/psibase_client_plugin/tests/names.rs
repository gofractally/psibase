//! What an account is called: the host calls `account_names` and
//! `account_of`, the user's own number, and the rule every host answers by
//! (`names::Directory`), held to the vectors every host reads
//! (`tests/data/host-account-names.json`: the terminal's driver and the
//! browser's host read the same file).

use pcp::envelope::{ERROR, HOST, OK};
use pcp::names::testing::Played;
use pcp::names::{self, AccountNumber};
use pcp::rt::testing as played;
use pcp::{interface, kind, rt, Error, Result};
use psibase_client_plugin as pcp;
use psio::JsonText;

#[derive(Debug, Default, JsonText)]
struct Vectors {
    names: Vec<Name>,
    cases: Vec<Case>,
}

#[derive(Debug, Default, JsonText)]
struct Name {
    spelling: String,
    number: String,
    text: String,
    hashed: bool,
}

#[derive(Debug, Default, JsonText)]
struct Case {
    name: String,
    steps: Vec<Step>,
}

#[derive(Debug, Default, JsonText)]
struct Row {
    number: String,
    said: Option<String>,
}

/// One step: `node` (what the node answers from now on), or a call of
/// `app`'s plugin: `names` (account_names) or `of` (account_of).
#[derive(Debug, Default, JsonText)]
struct Step {
    node: Option<Vec<Row>>,
    app: Option<String>,
    names: Option<Vec<String>>,
    of: Option<String>,
    asked: Option<Vec<Vec<String>>>,
    answer: Option<Vec<String>>,
    refused: Option<bool>,
    found: Option<bool>,
    number: Option<String>,
}

fn vectors() -> Vectors {
    psio::from_json(include_str!("data/host-account-names.json")).expect("the vector file")
}

fn number(digits: &str) -> u64 {
    digits.parse().expect("a number in digits")
}

#[test]
fn a_number_and_its_text_are_the_shared_coders() {
    let vectors = vectors();
    assert!(vectors.names.len() >= 9);
    for row in &vectors.names {
        let n = AccountNumber::new(number(&row.number));
        assert_eq!(
            AccountNumber::from_text(&row.spelling),
            Some(n),
            "{}",
            row.spelling
        );
        assert_eq!(n.text(), row.text, "{}", row.spelling);
        assert_eq!(n.to_string(), row.text, "{}", row.spelling);
        assert_eq!(n.is_hashed(), row.hashed, "{}", row.spelling);
        // The text of a number reads back to the number.
        assert_eq!(AccountNumber::from_text(&row.text), Some(n), "{}", row.text);
    }
    // A numbered account: its primary and which one.
    let sub = AccountNumber::from_text("alice+3").unwrap();
    assert_eq!(
        (sub.base(), sub.subaccount()),
        (AccountNumber::from_text("alice").unwrap(), 3)
    );
    assert_eq!(AccountNumber::from_text("alice").unwrap().subaccount(), 0);
    // No account's text.
    for text in ["", "Alice", "a--b", "alice+0", "alice+256", "#nothing"] {
        assert_eq!(AccountNumber::from_text(text), None, "{text:?}");
    }
    // The null account has no text.
    assert_eq!(AccountNumber::default().text(), "");
    assert_eq!(u64::from(AccountNumber::from(7u64 << 8)), 7 << 8);
}

/// IN A RECORD an account is its number: 8 bytes, low byte first, and
/// nothing around them. In JSON it is the number's own text, and only the
/// text of an account is read back. A schema names it as the custom type
/// the chain's own crates name.
#[test]
fn an_account_number_packs_as_its_eight_bytes_and_is_its_text_in_json() {
    for row in &vectors().names {
        let n = AccountNumber::new(number(&row.number));
        let bytes = n.value.to_le_bytes();
        assert_eq!(
            (psio::to_pssz(&n), psio::from_pssz::<AccountNumber>(&bytes)),
            (bytes.to_vec(), Ok(n)),
            "{}",
            row.spelling
        );
        let text = format!("\"{}\"", row.text);
        assert_eq!(psio::to_ijson(&n), text, "{}", row.spelling);
        assert_eq!(
            psio::from_ijson::<AccountNumber>(&text).ok(),
            Some(n),
            "{text}"
        );
    }
    // The null account is the empty text, both ways.
    let nobody = AccountNumber::default();
    assert_eq!(
        (
            psio::to_ijson(&nobody),
            psio::from_ijson::<AccountNumber>("\"\"").ok()
        ),
        ("\"\"".to_string(), Some(nobody))
    );
    // No account's text is no number.
    for text in ["\"Alice\"", "\"a--b\"", "\"alice+0\"", "\"#nothing\""] {
        assert_eq!(psio::from_ijson::<AccountNumber>(text).ok(), None, "{text}");
    }
    // The schema: the custom type `AccountNumber` over its one member, a
    // record whose definition will not change.
    let (schema, _) = psio::pssz::schema_ir::schema_for::<AccountNumber>().expect("a schema");
    assert_eq!(
        psio::to_json(&schema.types),
        concat!(
            r#"[{"name":"AccountNumber","type":{"value":[11,{"type":{"value":[1,{"members":"#,
            r#"[{"name":"value","type":{"value":[13,{"type":"@1"}]},"attributes":[]}],"#,
            r#""attributes":[{"name":"definitionWillNotChange","value":""}]}]},"#,
            r#""id":"AccountNumber"}]},"attributes":[]},"#,
            r#"{"name":"@1","type":{"value":[8,{"bits":64,"isSigned":false}]},"attributes":[]}]"#
        )
    );
}

/// THE NUMBERS 1 TO 255 HAVE NO NAME: they are the numbered accounts of
/// the null account. Their text is the `#` text of 0 with `+N`, and it is
/// read back as the number.
#[test]
fn the_numbers_with_no_name_are_their_text_and_are_read_back() {
    for n in 1..=255u64 {
        let text = format!("\"#aaaaaaaaaaaaa+{n}\"");
        assert_eq!(
            (
                psio::to_ijson(&AccountNumber::new(n)),
                psio::from_ijson::<AccountNumber>(&text).ok()
            ),
            (text.clone(), Some(AccountNumber::new(n)))
        );
    }
}

/// The largest number there is: hashed, the last numbered account, and
/// eight bytes that are all ones.
#[test]
fn the_largest_number_is_its_text_and_its_eight_bytes() {
    let largest = AccountNumber::new(u64::MAX);
    assert_eq!(
        (
            psio::to_ijson(&largest),
            psio::from_ijson::<AccountNumber>("\"#p7777777777ya+255\"").ok(),
            psio::to_pssz(&largest)
        ),
        (
            "\"#p7777777777ya+255\"".to_string(),
            Some(largest),
            vec![0xff; 8]
        )
    );
}

/// In JSON a number is a text and nothing else: not a number, a list, an
/// object, a truth or nothing. (That refusal is psio's, for every type
/// with a text form.)
#[test]
fn only_a_text_is_an_account_number_in_json() {
    let read = |json: &str| psio::from_ijson::<AccountNumber>(json).ok();
    assert_eq!(
        [
            read("\"alice\""),
            read("5"),
            read("[\"alice\"]"),
            read("{}"),
            read("true"),
            read("null")
        ],
        [
            AccountNumber::from_text("alice"),
            None,
            None,
            None,
            None,
            None
        ]
    );
}

/// Packed, a number is its eight bytes: one byte short and one byte over
/// are no number. (psio's refusal, for a record whose bytes are fixed.)
#[test]
fn only_eight_bytes_are_an_account_number() {
    let read = |length: usize| psio::from_pssz::<AccountNumber>(&vec![1u8; length]).ok();
    assert_eq!(
        [read(7), read(8), read(9)],
        [None, Some(AccountNumber::new(0x0101_0101_0101_0101)), None]
    );
}

/// THE EMPTY TEXT IS NO ACCOUNT'S: `AccountNumber::from_text` answers
/// none for it. Only in JSON is it a number's text, the null account's:
/// that is psio's `TextForm::from_text` on the type, a function of the
/// same name. A path to the type finds the type's own, with the trait in
/// scope too, so the two answers stay apart.
#[test]
fn the_empty_text_is_no_account_and_is_the_null_account_in_json_only() {
    use psio::json::TextForm;
    assert_eq!(
        (
            AccountNumber::from_text(""),
            psio::from_ijson::<AccountNumber>("\"\"").ok(),
            AccountNumber::from_text("alice").map(|n| n.text())
        ),
        (None, Some(AccountNumber::new(0)), Some("alice".to_string()))
    );
    assert_eq!(
        (
            <AccountNumber as TextForm>::from_text(""),
            <AccountNumber as TextForm>::from_text("alice"),
            <AccountNumber as TextForm>::from_text("Alice")
        ),
        (
            Some(AccountNumber::new(0)),
            AccountNumber::from_text("alice"),
            None
        )
    );
}

/// Every case of the vector file against the played host (the rule as it
/// is, with a node that has the rows the case gives it).
#[test]
fn the_played_host_answers_every_case_of_the_shared_vectors() {
    let vectors = vectors();
    assert!(vectors.cases.len() >= 10, "the file has its cases");
    let mut calls = 0;
    for case in &vectors.cases {
        let mut host = Played::new();
        for (at, step) in case.steps.iter().enumerate() {
            let what = format!("{}: step {at}", case.name);
            if let Some(rows) = &step.node {
                for row in rows {
                    host.node_says(number(&row.number), row.said.as_deref());
                }
                continue;
            }
            calls += 1;
            let app = step.app.as_deref().expect("a call names its app");
            let asked: Vec<(String, Vec<u64>)> = step
                .asked
                .as_ref()
                .expect("a call says what the node is asked")
                .iter()
                .map(|batch| (app.to_string(), batch.iter().map(|n| number(n)).collect()))
                .collect();
            host.requests.clear();
            if let Some(numbers) = &step.names {
                let numbers: Vec<u64> = numbers.iter().map(|n| number(n)).collect();
                let result = host
                    .host_call(app, "account_names", &psio::to_pssz(&(numbers,)))
                    .expect("account_names is the played host's to answer");
                if step.refused == Some(true) {
                    let why = Error::new(result.expect_err(&what));
                    assert_eq!(why.kind(), kind::HOST, "{what}: {why}");
                    assert!(!why.is_unknown_method(), "{what}: a plain failure");
                } else {
                    let names: Vec<String> = psio::from_pssz(&result.expect(&what)).unwrap();
                    assert_eq!(&names, step.answer.as_ref().unwrap(), "{what}");
                }
            } else {
                let spelling = step.of.clone().expect("names or of");
                let result = host
                    .host_call(app, "account_of", &psio::to_pssz(&(spelling,)))
                    .expect("account_of is the played host's to answer");
                let found: Option<u64> = psio::from_pssz(&result.expect(&what)).unwrap();
                let expected = Some(number(step.number.as_ref().unwrap()))
                    .filter(|_| step.found == Some(true));
                assert_eq!(found, expected, "{what}");
            }
            assert_eq!(host.requests, asked, "{what}: what the node was asked");
        }
    }
    // The file was read as written: a step that was not read would be a call not made.
    assert!(calls >= 55, "every call of the file was made ({calls})");
}

#[test]
fn what_is_kept_is_bounded_for_each_app_and_the_oldest_goes_first() {
    let mut directory = names::Directory::new();
    let name = |i: usize| format!("kept-account-number-{i:04}");
    let base = |i: usize| AccountNumber::from_text(&name(i)).unwrap().value;
    assert!(AccountNumber::new(base(0)).is_hashed());
    // One more than is kept, learned 64 at a time.
    let all: Vec<usize> = (0..=names::NAMES_KEPT).collect();
    for batch in all.chunks(names::MAX_ACCOUNT_NAMES) {
        let numbers: Vec<u64> = batch.iter().map(|i| base(*i)).collect();
        let asked = directory.ask("tokens", &numbers).unwrap();
        assert_eq!(asked.unknown(), numbers);
        let said: Vec<Option<String>> = batch.iter().map(|i| Some(name(*i))).collect();
        directory.answer("tokens", asked, &said).unwrap();
    }
    assert_eq!(directory.kept("tokens"), names::NAMES_KEPT);
    assert_eq!(directory.kept("favor"), 0, "another app's part is its own");
    // The first learned was dropped for the last; the second is still there.
    assert_eq!(
        directory.ask("tokens", &[base(0)]).unwrap().unknown(),
        [base(0)]
    );
    assert!(directory
        .ask("tokens", &[base(1)])
        .unwrap()
        .unknown()
        .is_empty());
    assert!(directory
        .ask("tokens", &[base(names::NAMES_KEPT)])
        .unwrap()
        .unknown()
        .is_empty());
    // A batch is answered from what it found when it was asked, whatever is dropped meanwhile:
    // number 1 is known, and learning number 0 again drops it.
    let asked = directory.ask("tokens", &[base(1), base(0)]).unwrap();
    assert_eq!(asked.unknown(), [base(0)]);
    assert_eq!(
        directory.answer("tokens", asked, &[Some(name(0))]).unwrap(),
        [name(1), name(0)]
    );
    assert_eq!(
        directory.ask("tokens", &[base(1)]).unwrap().unknown(),
        [base(1)]
    );
    // A fork: nothing is kept for anybody.
    directory.forget();
    assert_eq!(directory.kept("tokens"), 0);
}

#[test]
fn what_the_node_answers_after_a_fork_to_a_question_from_before_it_is_given_and_not_kept() {
    let mut directory = names::Directory::new();
    let long = AccountNumber::from_text("a-very-long-account-name")
        .unwrap()
        .value;
    let said = [Some("a-very-long-account-name".to_string())];
    let asked = directory.ask("tokens", &[long]).unwrap();
    directory.forget();
    assert_eq!(
        directory.answer("tokens", asked, &said).unwrap(),
        ["a-very-long-account-name"]
    );
    assert_eq!(directory.kept("tokens"), 0);
    // Asked on the chain followed now, it is read again and kept.
    let asked = directory.ask("tokens", &[long]).unwrap();
    assert_eq!(asked.unknown(), [long]);
    directory.answer("tokens", asked, &said).unwrap();
    assert!(directory
        .ask("tokens", &[long])
        .unwrap()
        .unknown()
        .is_empty());
}

#[test]
fn an_answer_that_is_not_one_entry_for_each_number_asked_is_a_failure_and_keeps_nothing() {
    let mut directory = names::Directory::new();
    let long = AccountNumber::from_text("a-very-long-account-name")
        .unwrap()
        .value;
    for said in [vec![], vec![None, None]] {
        let asked = directory.ask("tokens", &[long]).unwrap();
        let why = Error::new(directory.answer("tokens", asked, &said).unwrap_err());
        assert_eq!(why.kind(), kind::HOST, "{why}");
    }
    assert_eq!(directory.kept("tokens"), 0);
    for said in [vec![], vec![None, None]] {
        let why = Error::new(names::account_of_answer("alice", 1, &said).unwrap_err());
        assert_eq!(why.kind(), kind::HOST, "{why}");
    }
    // The query names each number by its own text, in order.
    let alice = AccountNumber::from_text("alice").unwrap().value;
    assert_eq!(
        names::names_query(&[long, alice | 3]),
        r##"{ accountNames(accountNames:["#mi6grdblmssia","alice+3"]) }"##
    );
}

// ---------------------------------------------------------------------
// A plugin's own calls, with the played host answering

interface! {
    pub trait Api = "wallet" {
        /// "<name> pays <name>", worded from two numbers.
        fn sentence(from: u64, to: u64) -> String;
        /// Whether `typed` names the signed-in user.
        fn is_me(typed: String) -> bool;
    }
}

struct Wallet;

impl ApiHandler for Wallet {
    async fn sentence(&self, from: u64, to: u64) -> Result<String> {
        let names = pcp::host::account_names(vec![from.into(), AccountNumber::new(to)]).await?;
        Ok(format!("{} pays {}", names[0], names[1]))
    }
    async fn is_me(&self, typed: String) -> Result<bool> {
        Ok(pcp::host::account_of(&typed).await? == Some(rt::user_number()))
    }
}

fn dispatcher(message: pcp::Incoming) -> pcp::LocalFuture<Result<Vec<u8>>> {
    Box::pin(async move { api_dispatch(&Wallet, &message.method, &message.body).await })
}

/// Answers what the plugin asked the host until it asks nothing more; the
/// replies it sent to anybody else.
fn serve(host: &mut Played) -> Vec<(String, Vec<u8>)> {
    let mut replies = Vec::new();
    loop {
        let sent = played::sent();
        if sent.is_empty() {
            return replies;
        }
        for envelope in sent {
            if envelope.in_reply_to.is_some() {
                replies.push((envelope.method, envelope.body));
            } else if envelope.to == HOST && envelope.request != 0 {
                match host
                    .host_call("wallet", &envelope.method, &envelope.body)
                    .expect("the plugin asks the host only for names")
                {
                    Ok(body) => played::reply(dispatcher, envelope.request, OK, body),
                    Err(why) => {
                        played::reply(dispatcher, envelope.request, ERROR, psio::to_pssz(&why))
                    }
                }
            }
        }
    }
}

#[test]
fn a_plugin_words_a_sentence_from_numbers_and_finds_the_user_by_a_typed_name() {
    played::reset();
    let mut host = Played::new();
    let long = host.register("a-very-long-account-name");
    let alice = host.register("alice");
    assert!(long.is_hashed() && !alice.is_hashed());
    played::login(dispatcher, "a-very-long-account-name", "wallet", "c0ffee");
    played::sent();

    // Two numbers, one hashed: one request to the node, and the names in the order asked.
    played::request(
        dispatcher,
        "wallet/view",
        1,
        "sentence",
        psio::to_pssz(&(long.value | 2, alice.value)),
    );
    assert_eq!(
        serve(&mut host),
        [(
            OK.to_string(),
            psio::to_pssz(&"a-very-long-account-name+2 pays alice".to_string())
        )]
    );
    assert_eq!(host.requests, [("wallet".to_string(), vec![long.value])]);

    // The typed name is the user's: by number, though the texts of the two differ for a hashed account.
    assert_ne!(rt::user_number().text(), rt::user());
    for (typed, me) in [
        ("a-very-long-account-name", true),
        ("alice", false),
        ("nobody-registered-this", false),
        ("A-Very-Long-Account-Name", false),
    ] {
        played::request(
            dispatcher,
            "wallet/view",
            2,
            "is_me",
            psio::to_pssz(&(typed.to_string(),)),
        );
        assert_eq!(
            serve(&mut host),
            [(OK.to_string(), psio::to_pssz(&me))],
            "{typed}"
        );
    }

    // More than the host names at once: the host's refusal is the call's failure.
    host.requests.clear();
    let crowd: Vec<AccountNumber> = (0..65u64)
        .map(|i| AccountNumber::new((i + 1) << 8))
        .collect();
    pcp::spawn(async move {
        let why = pcp::host::account_names(crowd).await.unwrap_err();
        assert_eq!(why.kind(), kind::HOST, "{why}");
        rt::log("refused");
        Ok(())
    });
    played::tick();
    serve(&mut host);
    assert!(played::logged().contains(&"refused".to_string()));
    assert!(host.requests.is_empty(), "nothing was asked of the node");
}

#[test]
fn the_users_number_is_computed_from_the_name_signed_in_with() {
    let vectors = vectors();
    let of = |spelling: &str| {
        let row = vectors
            .names
            .iter()
            .find(|row| row.spelling == spelling)
            .expect("in the vector file");
        (AccountNumber::new(number(&row.number)), row.hashed)
    };
    // Nobody: the null account, as `user` is empty.
    played::reset();
    assert_eq!(
        (rt::user(), rt::user_number()),
        (String::new(), AccountNumber::default())
    );
    assert_eq!(rt::user_number().value, 0);
    // A readable name.
    played::login(dispatcher, "alice", "wallet", "c0ffee");
    assert_eq!((rt::user_number(), false), of("alice"));
    // A hashed name: the number the chain has for it, not readable back.
    played::reset();
    played::login(dispatcher, "tkcghsrbh", "wallet", "c0ffee");
    assert_eq!((rt::user_number(), true), of("tkcghsrbh"));
    assert_eq!(rt::user_number().text(), "#jjd2ptpohohaa");
    // Signed in with nobody's name (a host for a guest).
    played::reset();
    played::login(dispatcher, "", "wallet", "c0ffee");
    assert_eq!(rt::user_number(), AccountNumber::default());
    // Nothing was asked of any host for any of it.
    assert!(played::sent().iter().all(|envelope| envelope.to != HOST));
}
