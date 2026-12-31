//! `new_account` and `name_rule` with a played host: what is sent, for
//! whom, by whose asking; and the facts of the rule against the check.

use auth_delg_client_plugin::__dispatcher as plugin;
use auth_delg_client_plugin::api::{Created, NameRule};
use auth_delg_client_plugin::{may_create, name_rule, refusal, REQUIRE_NEW};
use psibase::services::accounts::NewAccountMode;
use psibase::services::auth_delegate::action_structs::newAccount;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{method, MethodNumber};

const CHAIN: &str = "0707070707070707070707070707070707070707070707070707070707070707";

/// One transaction the plugin handed the host: the host's request number
/// and the actions (method, packed arguments).
struct Sent {
    request: u64,
    actions: Vec<(MethodNumber, Vec<u8>)>,
}

fn start(user: &str) {
    broker::reset();
    broker::login(plugin, user, "auth-delg", CHAIN);
    broker::sent();
}

/// Delivers a call; nothing of the host's part is served.
fn ask(from: &str, origin: &str, request: u64, method: &str, body: Vec<u8>) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
}

/// What the plugin sent since the last look: transactions handed to the
/// host are recorded (NOT answered), and the answer to `request` is
/// returned if it is among it. Anything else asked of anybody is a fault.
fn look(request: u64, sent: &mut Vec<Sent>) -> Option<Result<Vec<u8>, String>> {
    let mut answer = None;
    for envelope in broker::sent() {
        if envelope.in_reply_to == Some(request) {
            answer = Some(if envelope.method == OK {
                Ok(envelope.body)
            } else {
                Err(String::from_utf8_lossy(&envelope.body).to_string())
            });
            continue;
        }
        if envelope.in_reply_to.is_some() || envelope.request == 0 {
            continue;
        }
        match (envelope.to.as_str(), envelope.method.as_str()) {
            (HOST, "submit") => {
                let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                sent.push(Sent {
                    request: envelope.request,
                    actions: a
                        .actions
                        .iter()
                        .map(|action| (action.method, action.data.clone()))
                        .collect(),
                });
            }
            (to, method) => panic!("the plugin asked {to} for {method}"),
        }
    }
    answer
}

fn applied(host_request: u64) {
    broker::reply(
        plugin,
        host_request,
        OK,
        psio::to_pssz(&Applied {
            id: Some([1; 32]),
            ..Default::default()
        }),
    );
}

/// A call as the dock makes it (the app's own view) that the host applies: its answer and what was sent.
fn create(request: u64, name: &str, sent: &mut Vec<Sent>) -> Result<Vec<u8>, String> {
    ask(
        "auth-delg/view",
        "auth-delg",
        request,
        "new_account",
        psio::to_pssz(&(name.to_string(),)),
    );
    let before = sent.len();
    if let Some(answer) = look(request, sent) {
        return answer;
    }
    assert_eq!(sent.len(), before + 1, "one transaction for one call");
    applied(sent[before].request);
    look(request, sent).expect("an answer after the transaction was applied")
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// FAULT: the owner is not the person in use (the new account itself, a
/// fixed account, or an account a caller named); more or fewer than one
/// action; a mode that takes a name that exists; arguments the service
/// does not unpack.
#[test]
fn a_good_name_is_one_action_owned_by_the_person_in_use() {
    start("alice");
    let mut sent = Vec::new();
    let made: Created = psio::from_pssz(&create(5, "shop-2026", &mut sent).unwrap()).unwrap();
    assert_eq!(made.account, "shop-2026");
    assert_eq!(sent.len(), 1, "one transaction");
    assert_eq!(sent[0].actions.len(), 1, "of one action");
    let (method, data) = &sent[0].actions[0];
    assert_eq!(*method, method!("newAccount"));
    let action: newAccount = psio::from_pssz(data).unwrap();
    assert_eq!(action.name, account("shop-2026"));
    assert_eq!(
        action.owner,
        account("alice"),
        "the owner is the person in use"
    );
    assert!(matches!(action.mode, NewAccountMode::RequireNew));
    assert_eq!(REQUIRE_NEW, NewAccountMode::RequireNew as u8);
    assert_eq!(
        *data,
        psio::to_pssz(&newAccount {
            name: account("shop-2026"),
            owner: account("alice"),
            mode: NewAccountMode::RequireNew,
        })
    );

    // Signed in as somebody else: theirs.
    start("bob");
    let mut sent = Vec::new();
    create(6, "1st-street", &mut sent).unwrap();
    let action: newAccount = psio::from_pssz(&sent[0].actions[0].1).unwrap();
    assert_eq!(
        (action.name, action.owner),
        (account("1st-street"), account("bob"))
    );
}

/// FAULT: an owner a page names is used. (A page's spare `owner` member
/// is dropped by the host before the plugin is asked; arguments packed
/// with a second member are what a caller that packs its own would send.)
#[test]
fn an_owner_named_by_the_caller_is_never_used() {
    start("alice");
    let mut sent = Vec::new();
    ask(
        "auth-delg/view",
        "auth-delg",
        5,
        "new_account",
        psio::to_pssz(&("shop-2026".to_string(), "mallory".to_string())),
    );
    let answer = look(5, &mut sent);
    for transaction in &sent {
        for (_, data) in &transaction.actions {
            let action: newAccount = psio::from_pssz(data).unwrap();
            assert_eq!(action.owner, account("alice"));
        }
    }
    // Refused outright, or sent as the person's own: never silence.
    assert!(answer.is_some() || sent.len() == 1);
}

/// FAULT: a name the services refuse is sent (the person pays for a
/// transaction that cannot apply), or is refused without saying what is
/// wrong with it.
#[test]
fn each_bad_name_is_refused_in_its_words_and_nothing_is_sent() {
    start("alice");
    let mut sent = Vec::new();
    for (request, (name, words)) in [
        ("shop", "must have at least 8 characters. \"shop\" has 4."),
        ("", "must have at least 8 characters. \"\" has 0."),
        (
            "shop-2026-abcdefghijklmno",
            "must have at most 24 characters. \"shop-2026-abcdefghijklmno\" has 25.",
        ),
        ("Shop-2026", "may not have the character \"S\""),
        ("shop 2026", "may not have the character \" \""),
        ("shop+2026", "may not have the character \"+\""),
        ("shop-2026-", "may not end with a hyphen."),
        ("x-shop2026", "may not start with \"x-\"."),
        ("-shop2026", "may not start with \"-\"."),
        ("shop--2026", "may not have two hyphens in a row."),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = create(10 + request as u64, name, &mut sent).unwrap_err();
        assert!(refused.contains(words), "{name:?}: {refused}");
        assert!(refused.contains("An account name"), "{name:?}: {refused}");
    }
    assert!(sent.is_empty(), "nothing was sent for a bad name");
}

/// FAULT: the rule is wider than this app's own view: Home's plugin,
/// another app's view or plugin, or this app's view under ANOTHER app's
/// origin, has an account made in the person's name. Or the own view (the
/// dock's ask) is refused, so nobody can make one.
#[test]
fn only_the_apps_own_view_may_create() {
    // As the dock asks (the broker's `request`): admitted, and it is sent.
    assert!(may_create("auth-delg", "auth-delg/view", "auth-delg"));
    start("alice");
    let mut sent = Vec::new();
    create(19, "shop-2025", &mut sent).unwrap();
    assert_eq!(sent.len(), 1);

    start("alice");
    let mut sent = Vec::new();
    for (request, (from, origin)) in [
        ("home", "home"),
        ("home/view", "home"),
        ("tokens/view", "tokens"),
        ("tokens", "tokens"),
        ("auth-delg/view", "tokens"),
        ("auth-delg/view", "home"),
        ("tokens/view", "auth-delg"),
        ("auth-delg", "auth-delg"),
        ("auth-delgx/view", "auth-delg"),
        ("", ""),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            !may_create(origin, from, "auth-delg"),
            "{from} from {origin}"
        );
        ask(
            from,
            origin,
            20 + request as u64,
            "new_account",
            psio::to_pssz(&("shop-2026".to_string(),)),
        );
        let refused = look(20 + request as u64, &mut sent)
            .expect("an answer at once")
            .unwrap_err();
        assert!(
            refused.contains("Another app may not create an account for you."),
            "{from} from {origin}: {refused}"
        );
    }
    assert!(sent.is_empty(), "nothing was sent for anybody else");
}

/// FAULT: with nobody signed in something is sent, or the owner is empty.
#[test]
fn nobody_signed_in_makes_nothing() {
    start("");
    let mut sent = Vec::new();
    let refused = create(5, "shop-2026", &mut sent).unwrap_err();
    assert!(
        refused.contains("Sign in to create an account."),
        "{refused}"
    );
    assert!(sent.is_empty());
}

/// FAULT: the chain's refusal is swallowed (a made-up success), or a name
/// that exists is not said to be taken.
#[test]
fn the_chains_refusal_is_said_in_words() {
    start("alice");
    let mut sent = Vec::new();
    for (request, (chain, words)) in [
        (
            "chain: account already exists",
            "The name shop-2026 is already taken. Choose another.",
        ),
        (
            "chain: owner account does not exist",
            "owner account does not exist",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let request = 30 + request as u64;
        ask(
            "auth-delg/view",
            "auth-delg",
            request,
            "new_account",
            psio::to_pssz(&("shop-2026".to_string(),)),
        );
        assert!(
            look(request, &mut sent).is_none(),
            "not answered before the chain"
        );
        broker::reply(
            plugin,
            sent.last().unwrap().request,
            ERROR,
            chain.as_bytes().to_vec(),
        );
        let refused = look(request, &mut sent).unwrap().unwrap_err();
        assert!(refused.contains(words), "{refused}");
        assert!(
            refused.starts_with("chain: "),
            "the kind is kept: {refused}"
        );
    }
    assert_eq!(sent.len(), 2);
}

/// FAULT: a second press for the same name sends a second transaction
/// while the first is on its way; or the pending state outlives its
/// transaction (applied or refused), so the name can never be asked again.
#[test]
fn a_name_on_its_way_is_not_sent_twice() {
    start("alice");
    let mut sent = Vec::new();
    let body = || psio::to_pssz(&("shop-2026".to_string(),));
    ask("auth-delg/view", "auth-delg", 40, "new_account", body());
    assert!(look(40, &mut sent).is_none());
    assert_eq!(sent.len(), 1);
    ask("auth-delg/view", "auth-delg", 41, "new_account", body());
    let refused = look(41, &mut sent).unwrap().unwrap_err();
    assert!(
        refused.contains("The account shop-2026 is being created."),
        "{refused}"
    );
    assert_eq!(sent.len(), 1, "no second transaction");
    // Another name meanwhile is its own.
    ask(
        "auth-delg/view",
        "auth-delg",
        42,
        "new_account",
        psio::to_pssz(&("shop-2027".to_string(),)),
    );
    assert!(look(42, &mut sent).is_none());
    assert_eq!(sent.len(), 2);
    // The first is refused by the chain: it is no longer on its way.
    broker::reply(plugin, sent[0].request, ERROR, b"chain: no".to_vec());
    assert!(look(40, &mut sent).unwrap().is_err());
    ask("auth-delg/view", "auth-delg", 43, "new_account", body());
    assert!(look(43, &mut sent).is_none());
    assert_eq!(sent.len(), 3, "asked again after the refusal");
    // Applied: no longer on its way either.
    applied(sent[2].request);
    assert!(look(43, &mut sent).unwrap().is_ok());
    ask("auth-delg/view", "auth-delg", 44, "new_account", body());
    assert!(look(44, &mut sent).is_none());
    assert_eq!(sent.len(), 4);
}

/// The facts, read as Home's page reads them (new-account-core.ts
/// `converted` and `stateOf`), with the one fact the page does not have.
fn facts_allow(rule: &NameRule, name: &str) -> bool {
    let length = name.chars().count();
    length >= rule.min as usize
        && length <= rule.max as usize
        && name.chars().all(|c| rule.allowed.contains(c))
        && !(rule.firstLetter && !name.starts_with(|c: char| c.is_ascii_lowercase()))
        && !rule.reserved.iter().any(|p| name.starts_with(p.as_str()))
        && !(!rule.lastHyphen && name.ends_with('-'))
        && !(rule.digit && !name.contains(|c: char| c.is_ascii_digit()))
        && !(!rule.doubleHyphen && name.contains("--"))
}

/// Every text of these characters, of every length up to `longest`.
fn every_name(alphabet: &[char], longest: usize, each: &mut dyn FnMut(&str)) {
    let mut digits = vec![0usize; 0];
    loop {
        let name: String = digits.iter().map(|d| alphabet[*d]).collect();
        each(&name);
        let mut at = 0;
        loop {
            if at == digits.len() {
                digits.push(0);
                break;
            }
            digits[at] += 1;
            if digits[at] < alphabet.len() {
                break;
            }
            digits[at] = 0;
            at += 1;
        }
        if digits.len() > longest {
            return;
        }
    }
}

/// FAULT: the facts `name_rule` answers and what `new_account` refuses
/// differ (a name the page lets through is refused, or a name the facts
/// rule out is sent); or the facts allow a name the chain cannot hold (a
/// name with no number: a leading hyphen, two hyphens in a row); or
/// `new_account_action` sends a number that is not the name's.
#[test]
fn the_facts_and_the_check_are_one_rule() {
    let rule = name_rule();
    let (mut allowed, mut refused, mut hashed) = (0u32, 0u32, 0u32);
    // A letter, the reserved prefix's letter, a digit, the hyphen, and two characters no name has.
    every_name(&['a', 'x', '7', '-'], 11, &mut |name| {
        let by_facts = facts_allow(&rule, name);
        assert_eq!(by_facts, refusal(&rule, name).is_none(), "{name:?}");
        if by_facts {
            allowed += 1;
            // The chain's own coder gives it a number, a primary account's.
            let number = AccountNumber::from_exact(name).unwrap_or_else(|_| panic!("{name:?}"));
            assert!(number.value != 0, "{name:?} has no number");
            assert_eq!(number.value & 0xff, 0, "{name:?} is no primary account");
            if number.is_hashed() {
                // A NAME WHOSE CODE DOES NOT FIT 55 BITS IS HASHED: its
                // spelling is in the account's row, not in its number, so
                // the number's text is `#` and 13 base32 characters, which
                // reads back as the same number.
                hashed += 1;
                let text = number.to_string();
                assert!(
                    text.starts_with('#') && text.len() == 14,
                    "{name:?}: {text}"
                );
                assert_eq!(
                    AccountNumber::from_exact(&text).unwrap(),
                    number,
                    "{name:?}"
                );
            } else {
                // Any other name is read back from its number.
                assert_eq!(number.to_string(), name);
            }
        } else {
            refused += 1;
        }
    });
    assert!(allowed > 0 && refused > 0);
    assert!(hashed > 0 && hashed < allowed, "{hashed} of {allowed}");
    // THE NUMBERS SENT, of names the rule allows, written out: from
    // programs/psinode/tests/name.py (`account_to_number`,
    // `number_to_account`), another implementation of the coding, which
    // agrees with every row of doc/consensus/vectors/account-names.json.
    // The last two are hashed.
    let alice = 655149500968468480u64;
    for (name, number, text) in [
        ("shop-2026", 3028531160402624512u64, "shop-2026"),
        ("abcdefgh", 870117075032604672, "abcdefgh"),
        ("7aaaaaaa", 11191440972329486080, "#jwt74iuahhbya"),
        ("a-b-c-d-e1", 14771154542063809280, "#mz7nozofby4ya"),
    ] {
        assert!(facts_allow(&rule, name), "{name:?}");
        assert_eq!(
            auth_delg_client_plugin::new_account_action(name, "alice").unwrap(),
            psio::to_pssz(&(number, alice, REQUIRE_NEW)),
            "{name:?}"
        );
        assert_eq!(AccountNumber::new(number).to_string(), text, "{name:?}");
    }
    every_name(&['a', 'A', '+', '-', '1'], 9, &mut |name| {
        assert_eq!(
            facts_allow(&rule, name),
            refusal(&rule, name).is_none(),
            "{name:?}"
        );
    });

    // One example of each refusal, by the facts and by the check alike; and of what is allowed.
    for name in [
        "shop",
        "shop-2026-abcdefghijklmno",
        "Shop-2026",
        "shop-2026-",
        "x-shop2026",
        "-shop2026",
        "shop--2026",
    ] {
        assert!(
            !facts_allow(&rule, name) && refusal(&rule, name).is_some(),
            "{name:?}"
        );
    }
    // (A digit may be first, and no digit is needed: the services take both.)
    for name in [
        "shop-2026",
        "1st-street",
        "abcdefgh",
        "a-b-c-d-e1",
        "xshop-2026",
    ] {
        assert!(
            facts_allow(&rule, name) && refusal(&rule, name).is_none(),
            "{name:?}"
        );
    }
}

/// FAULT: the check reads something other than the facts it is given (a
/// second copy of the rule), so that a change of the facts changes the
/// page and not the refusal.
#[test]
fn the_check_is_made_from_the_facts_it_is_given() {
    let mut rule = name_rule();
    rule.min = 3;
    rule.max = 12;
    rule.digit = true;
    rule.firstLetter = true;
    rule.lastHyphen = true;
    rule.doubleHyphen = true;
    rule.reserved = vec!["shop".to_string()];
    rule.allowed.push('_');
    every_name(&['a', '7', '-', '_', 's'], 5, &mut |name| {
        assert_eq!(
            facts_allow(&rule, name),
            refusal(&rule, name).is_none(),
            "{name:?}"
        );
    });
    for (name, allowed) in [
        ("ab1", true),
        ("a--1-", true),
        ("x-1", true),
        ("a_1", true),
        ("abc", false),
        ("1ab", false),
        ("shop1", false),
        ("abcdefghijk1", true),
        ("abcdefghijkl1", false),
    ] {
        assert_eq!(refusal(&rule, name).is_none(), allowed, "{name:?}");
    }
}

/// FAULT: the answer's members are not the ones Home's page reads
/// (`firstLetter`, `lastHyphen`...), or are not the facts the check uses.
#[test]
fn the_rule_is_answered_as_the_page_reads_it() {
    start("");
    let mut sent = Vec::new();
    // Anybody may ask the rule, signed in or not.
    ask("chat/view", "chat", 5, "name_rule", psio::to_pssz(&()));
    let answered: NameRule = psio::from_pssz(&look(5, &mut sent).unwrap().unwrap()).unwrap();
    assert_eq!(answered, name_rule());
    assert!(sent.is_empty());
    assert_eq!(
        psio::json::encode::<psio::json::Json, _>(&answered),
        r#"{"min":8,"max":24,"allowed":"abcdefghijklmnopqrstuvwxyz0123456789-","firstLetter":false,"lastHyphen":false,"digit":false,"reserved":["x-","-"],"doubleHyphen":false}"#
    );
}
