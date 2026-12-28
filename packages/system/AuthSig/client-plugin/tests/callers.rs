//! WHO MAY CALL the plugin's three reads (`status`, `partner_of`,
//! `waiting`): auth-sig's own view, and nobody else
//! (gofractally/psibase#3383). Against a played host: no node and no
//! broker.
//!
//! A call is delivered as the broker would stamp it (`from`, and the
//! `origin`: the app whose view began the chain of requests), and the
//! host's part is served from auth-sig's own vector, so that the view a
//! read is for IS answered. A caller a read is not for is answered with the
//! rule's sentence, and the host is asked NOTHING on its behalf: no query
//! of the service, and not the node's list of checkers.
//!
//! WHY THE PLUGIN HOLDS THIS ITSELF: the broker delivers a plugin's request
//! to another app's plugin, stamped with who sent it
//! (rust/psibase_broker/src/broker.rs, `route_request`); who is answered is
//! each plugin's own rule. The service answers a partner's two lists to the
//! partner alone, signed in to auth-sig. The plugin reads as exactly that,
//! so a plugin that answers anybody hands the lists on to any app the
//! person has open: which accounts they are the recovery partner of, and
//! which of those wait.

use auth_sig_client_plugin::__dispatcher as plugin;
use auth_sig_client_plugin::api::api::args as method;
use auth_sig_client_plugin::api::Status;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::{self, testing as played};
use psibase_client_plugin::AccountNumber;
use serde_json::Value;

const VECTOR: &str = include_str!("../../test/vectors/record-pql.json");

const APP: &str = "auth-sig";
/// One of the app's own views, as the broker names it.
const OWN_VIEW: &str = "auth-sig/view";
/// Who is signed in: the partner of the vector's three accounts.
const PARTNER: &str = "pat";

/// WHAT A CALLER THE READS ARE NOT FOR IS ANSWERED: this sentence and no
/// other. It is written out here, not taken from what is tested.
const RULE: &str = "this is for auth-sig's own view: the account's sign-in and security page";

/// Every caller that is not one of the app's own views: who sent the
/// request, and the app whose view began the chain. (A view's origin is its
/// own app: the broker writes it.)
const NOT_THE_OWN_VIEW: [(&str, &str, &str); 6] = [
    (
        "shop",
        "shop",
        "another app's plugin, asked by its own page",
    ),
    (
        "shop",
        APP,
        "another app's plugin, in a chain auth-sig's own view began",
    ),
    ("shop/view", "shop", "another app's view"),
    (APP, APP, "a plugin that is no view, of this app"),
    (APP, "shop", "this app's plugin, for another app's page"),
    (HOST, APP, "the host"),
];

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

fn recovery() -> Value {
    let file: Value = serde_json::from_str(VECTOR).expect("the vector file is JSON");
    member(&file, "recovery").clone()
}

/// The service's answer for the record of `account` with the ids of its
/// sets of new keys, as the file has it.
fn record_answer(account: &str) -> Vec<u8> {
    let cases = member(member(&recovery(), "recordWithRequests"), "cases")
        .as_array()
        .expect("`cases`")
        .clone();
    let case = cases
        .iter()
        .find(|case| case["account"] == account)
        .unwrap_or_else(|| panic!("no case for `{account}`"));
    unhex(text(case, "answer"))
}

/// The file's first case of the list `field` answers (all of the partner's
/// accounts on one page): the accounts it has, and the page's answer.
fn list_on_one_page(field: &str) -> (Vec<String>, Vec<Vec<u8>>) {
    let lists = member(&recovery(), "lists")
        .as_array()
        .expect("`lists`")
        .clone();
    let part = lists
        .iter()
        .find(|part| part["field"] == field)
        .unwrap_or_else(|| panic!("the file has no list `{field}`"));
    let case = &member(part, "cases").as_array().expect("`cases`")[0];
    assert_eq!(text(case, "partner"), PARTNER);
    let accounts = member(case, "accounts")
        .as_array()
        .expect("`accounts`")
        .iter()
        .map(|account| account.as_str().expect("a name").to_string())
        .collect();
    let pages: Vec<Vec<u8>> = member(case, "pages")
        .as_array()
        .expect("`pages`")
        .iter()
        .map(|page| unhex(text(page, "answer")))
        .collect();
    assert_eq!(pages.len(), 1, "one page");
    (accounts, pages)
}

/// The node's list of checkers, as a node answers it: 40 bytes an entry
/// (the hashes are those of doc/consensus/vectors/checkers.json).
fn checkers() -> Vec<u8> {
    [
        (
            "verify-k1",
            "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476",
        ),
        (
            "verify-r1",
            "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211",
        ),
    ]
    .iter()
    .flat_map(|(account, hash)| {
        let number = AccountNumber::from_text(account).unwrap().value;
        [number.to_le_bytes().to_vec(), unhex(hash)].concat()
    })
    .collect()
}

/// One call of `method` by `from`, in a chain the view of `origin` began,
/// `PARTNER` signed in. The host answers the plugin's queries in turn as
/// `answers` say (one beyond them fails) and the list of checkers as it is
/// above. The answer, and what the host was asked, in order.
fn call(
    from: &str,
    origin: &str,
    method: &str,
    body: Vec<u8>,
    answers: &[Vec<u8>],
) -> (Result<Vec<u8>, String>, Vec<&'static str>) {
    played::reset();
    played::login(plugin, PARTNER, APP, "c0ffee");
    played::sent();
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: 7,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    let mut asked = Vec::new();
    let mut queries = 0;
    for _ in 0..20 {
        for envelope in played::sent() {
            if envelope.in_reply_to == Some(7) {
                let answer = match envelope.method.as_str() {
                    OK => Ok(envelope.body),
                    ERROR => {
                        Err(psio::from_pssz::<String>(&envelope.body).expect("a failure's message"))
                    }
                    other => panic!("answered with `{other}`"),
                };
                return (answer, asked);
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    asked.push("query");
                    match answers.get(queries) {
                        Some(answer) => {
                            played::reply(plugin, envelope.request, OK, psio::to_pssz(answer))
                        }
                        None => played::reply(
                            plugin,
                            envelope.request,
                            ERROR,
                            psio::to_pssz(&"host: asked on after the last answer".to_string()),
                        ),
                    }
                    queries += 1;
                }
                (HOST, "key_checkers") => {
                    asked.push("key_checkers");
                    played::reply(plugin, envelope.request, OK, psio::to_pssz(&checkers()));
                }
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer to {method} from {from}");
}

/// Asks `method` as every caller it is not for. What was wrong, all of it
/// and not the first: a caller that was answered, one refused in other
/// words than the rule's, one for whom the host was asked anything.
fn asked_by_the_others(method: &str, body: &[u8], answers: &[Vec<u8>]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (from, origin, who) in NOT_THE_OWN_VIEW {
        let (answer, asked) = call(from, origin, method, body.to_vec(), answers);
        match answer {
            Ok(_) => wrong.push(format!("{method} was ANSWERED to {who}")),
            Err(said) if said != RULE => {
                wrong.push(format!("{method}, to {who}, was refused as: {said}"))
            }
            Err(_) => {}
        }
        if !asked.is_empty() {
            wrong.push(format!("{method}, for {who}, asked the host: {asked:?}"));
        }
    }
    wrong
}

/// THE FAULT THIS CATCHES: `status` answered to another app's plugin (or to
/// anybody but auth-sig's own view): an account's record read out, as the
/// signed-in person reads it, by an app that person only has open. And the
/// other way: a rule that refuses the view the read is for.
#[test]
fn status_is_answered_to_auth_sigs_own_view_and_to_nobody_else() {
    let body = psio::to_pssz(&method::status {
        account: "heidi".to_string(),
    });
    let answers = [record_answer("heidi")];

    let wrong = asked_by_the_others("status", &body, &answers);
    assert!(wrong.is_empty(), "{wrong:#?}");

    let (answer, asked) = call(OWN_VIEW, APP, "status", body, &answers);
    let told: Status =
        psio::from_pssz(&answer.expect("the own view is answered")).expect("a status");
    assert_eq!((told.found, told.account.as_str()), (true, "heidi"));
    assert_eq!(asked, ["query", "key_checkers"]);
}

/// THE FAULT THIS CATCHES: `partner_of` answered to another app's plugin:
/// the accounts the signed-in person is the recovery partner of, which the
/// service answers to that person alone, handed to any app they have open.
#[test]
fn partner_of_is_answered_to_auth_sigs_own_view_and_to_nobody_else() {
    let body = psio::to_pssz(&method::partner_of {});
    let (accounts, pages) = list_on_one_page("accountsByPartner");
    assert_eq!(accounts, ["heidi", "grace", "frank"]);

    let wrong = asked_by_the_others("partner_of", &body, &pages);
    assert!(wrong.is_empty(), "{wrong:#?}");

    let (answer, asked) = call(OWN_VIEW, APP, "partner_of", body, &pages);
    let told: Vec<String> =
        psio::from_pssz(&answer.expect("the own view is answered")).expect("the accounts");
    assert_eq!(told, accounts);
    assert_eq!(asked, ["query"]);
}

/// THE FAULT THIS CATCHES: `waiting` answered to another app's plugin:
/// which of the accounts the signed-in person stands for are paused or
/// frozen now, with their records, handed to any app they have open.
#[test]
fn waiting_is_answered_to_auth_sigs_own_view_and_to_nobody_else() {
    let body = psio::to_pssz(&method::waiting {});
    let (accounts, pages) = list_on_one_page("requestsForPartner");
    assert_eq!(accounts, ["grace", "frank"]);

    let wrong = asked_by_the_others("waiting", &body, &pages);
    assert!(wrong.is_empty(), "{wrong:#?}");

    let (answer, asked) = call(OWN_VIEW, APP, "waiting", body, &pages);
    let told: Vec<Status> =
        psio::from_pssz(&answer.expect("the own view is answered")).expect("the statuses");
    let named: Vec<&str> = told.iter().map(|status| status.account.as_str()).collect();
    assert_eq!(named, accounts);
    assert_eq!(asked, ["query", "key_checkers"]);
}
