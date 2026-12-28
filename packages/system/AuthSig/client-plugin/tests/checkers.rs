//! THE ONE READ OF THE NODE'S LIST OF CHECKERS (`current_checkers`),
//! against a played host: no node and no broker.
//!
//! The plugin asks the host for the body of the node's
//! `GET /common/checkers` (`host::key_checkers`) and gives the bytes to
//! their one reader, the crate `psibase_checker_list`. The host here
//! answers what the file every reader is held to says a node may answer
//! (doc/consensus/vectors/checkers.json: the file itself, no copy of its
//! cases), a failure, and "no such method".
//!
//! The read is played directly here. Through `status`, which reads the
//! account's record first and the list after it, it is played in
//! `tests/record.rs`.

use auth_sig_client_plugin::__dispatcher as plugin;
use auth_sig_client_plugin::{checker_account, current_checkers, Checker};
use psibase_client_plugin::envelope::{ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as played};
use psibase_client_plugin::{kind, AccountNumber, Error};
use psio::JsonText;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Default, JsonText)]
struct Vectors {
    cases: Vec<Case>,
}

#[derive(Debug, Default, JsonText)]
struct Case {
    name: String,
    packed: String,
    outcome: String,
    /// (An accepted case's; a refused one has none.)
    entries: Option<Vec<Listed>>,
}

#[derive(Debug, Default, JsonText)]
#[allow(non_snake_case)]
struct Listed {
    account: String,
    codeHash: String,
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "{text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn cases() -> Vec<Case> {
    let file: Vectors = psio::from_json(include_str!(
        "../../../../../doc/consensus/vectors/checkers.json"
    ))
    .expect("the vector file");
    file.cases
}

/// The bytes of the case of the file whose name is `name`.
fn packed_case(name: &str) -> Vec<u8> {
    let case = cases()
        .into_iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the vector has no case `{name}`"));
    unhex(&case.packed)
}

/// What the played host says to `key_checkers`.
enum Host<'a> {
    /// The node's answer, as the host hands it over.
    Bytes(&'a [u8]),
    /// The call fails, in these words.
    Fails(&'a str),
}

/// One read of the list by the plugin, the host answering `host`. The
/// plugin asks the host exactly once, for exactly this, with nothing.
fn read(host: Host) -> Result<Vec<Checker>, Error> {
    played::reset();
    played::login(plugin, "alice", "auth-sig", "c0ffee");
    played::sent();

    let out = Rc::new(RefCell::new(None));
    let into = out.clone();
    rt::spawn(async move {
        *into.borrow_mut() = Some(current_checkers().await);
        Ok(())
    });
    played::tick();
    let sent = played::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let call = &sent[0];
    assert_eq!(
        (call.to.as_str(), call.method.as_str()),
        (HOST, "key_checkers")
    );
    assert_eq!(call.body, psio::to_pssz(&args::key_checkers {}));
    assert!(out.borrow().is_none(), "answered before the host was");
    match host {
        Host::Bytes(bytes) => {
            played::reply(plugin, call.request, OK, psio::to_pssz(&bytes.to_vec()))
        }
        Host::Fails(words) => played::reply(
            plugin,
            call.request,
            ERROR,
            psio::to_pssz(&words.to_string()),
        ),
    }
    // Asked once: a list that could not be read is not asked for again.
    assert!(played::sent().is_empty());
    let read = out.borrow_mut().take().expect("the read ended");
    read
}

const NOT_READ: &str = "the node's list of this chain's checkers cannot be read: ";

/// THE FAULT THIS CATCHES: the plugin taking an answer of the node that
/// the file says is refused (as a shorter list, or as no list: every key
/// would be shown as if no account held its code), refusing one the file
/// says is accepted, or giving other entries or another order than the
/// file's. A refused answer fails the read in the reader's own words.
#[test]
fn what_the_host_hands_over_is_read_as_the_vector_says() {
    let (mut accepted, mut refused) = (0, 0);
    for case in cases() {
        let packed = unhex(&case.packed);
        let read = read(Host::Bytes(&packed));
        match case.outcome.as_str() {
            "accepted" => {
                let said: Vec<Checker> = case
                    .entries
                    .as_ref()
                    .expect("an accepted case says its entries")
                    .iter()
                    .map(|entry| Checker {
                        account: entry.account.parse().unwrap(),
                        code_hash: unhex(&entry.codeHash).try_into().unwrap(),
                    })
                    .collect();
                assert_eq!(read.as_ref().ok(), Some(&said), "{}", case.name);
                // And the name a key is shown under comes from that list: each hash's first holder.
                for entry in &said {
                    let first = said
                        .iter()
                        .find(|e| e.code_hash == entry.code_hash)
                        .unwrap();
                    assert_eq!(
                        checker_account(read.as_ref().unwrap(), &entry.code_hash),
                        Some(first.account),
                        "{}",
                        case.name
                    );
                }
                accepted += 1;
            }
            "refused" => {
                let why = read.err().unwrap_or_else(|| panic!("{}: taken", case.name));
                let reader = psibase_checker_list::of_bytes(&packed).unwrap_err();
                assert_eq!(
                    why.text(),
                    format!("{NOT_READ}{}", reader.words(AccountNumber::new)),
                    "{}",
                    case.name
                );
                refused += 1;
            }
            outcome => panic!("{}: outcome `{outcome}`", case.name),
        }
    }
    assert!(
        accepted >= 5 && refused >= 6,
        "{accepted} accepted, {refused} refused"
    );
}

/// THE FAULT THIS CATCHES: a refusal said in other words than the
/// reader's, or with the account written otherwise than a person reads an
/// account (its number, or the bytes). One case of the file for each of
/// the three refusals, by the case's name.
#[test]
fn a_refused_list_is_said_in_the_readers_words_with_the_accounts_name() {
    let said = |case: &str| {
        read(Host::Bytes(&packed_case(case)))
            .err()
            .map(|why| why.text().to_string())
    };
    assert_eq!(
        said("one byte short").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             its 119 bytes are no whole number of 40-byte entries"
        )
    );
    assert_eq!(
        said("a hash of 32 zero bytes").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             the hash it gives `verify-r1` is 32 zero bytes, which name no code"
        )
    );
    assert_eq!(
        said("the same account twice").as_deref(),
        Some(
            "the node's list of this chain's checkers cannot be read: \
             it lists `verify-r1` twice"
        )
    );
}

/// What a host says where the node did not answer the list: the hosts'
/// own words, the same in every host, each a failure of the kind `host`.
const NOT_SAID: [&str; 3] = [
    "host: the node did not say which code checks a key (503): service unavailable",
    "host: the node did not say which code checks a key: its answer is not bytes (text/html)",
    "host: the node did not say which code checks a key: it was not reached (connection refused)",
];

/// THE FAULT THIS CATCHES: a list the host could not read taken as the
/// empty list. The empty list is a NODE's answer (no bytes: this chain
/// has no checker of keys), and it is read as that; "could not be read"
/// is a failure, and the read fails with the host's own words and kind. A
/// host without the call is recognised as that, and is no empty list
/// either.
#[test]
fn a_host_that_fails_or_has_no_such_call_fails_the_read_in_its_own_words() {
    // (The node's own empty list, for the difference: an answer, with no entry.)
    assert_eq!(read(Host::Bytes(&[])).ok(), Some(Vec::new()));

    for failed in NOT_SAID {
        let why = read(Host::Fails(failed)).expect_err("a list nobody read");
        assert_eq!(why.to_string(), failed);
        assert_eq!((why.kind(), why.is_unknown_method()), (kind::HOST, false));
    }

    let why = read(Host::Fails("no such method: key_checkers")).expect_err("a list nobody read");
    assert_eq!(why.to_string(), "no such method: key_checkers");
    assert!(why.is_unknown_method());
}
