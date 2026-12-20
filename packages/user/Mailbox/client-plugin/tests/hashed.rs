//! The chain's inbox and outbox for an account whose name does not fit
//! its number.
//!
//! gofractally/psibase#2718 (item 9). An account is a NUMBER. A name that
//! does not fit the number is hashed: the number's own text is `#` and 13
//! characters, and is never the name. The host signs the plugin in with
//! the NAME; the mailbox's query service writes every account (who a slot
//! is from, a page's end, whose a link is, the host it is at, who a slot
//! was sent to) as the text of its number. Whether an answer is about the
//! account asked, and whether a receiver is the sender itself, are
//! therefore said by comparing numbers, and the text of a number is an
//! account's text like a name is.
//!
//! No node and no broker: a host is played here, with a chain that
//! answers as `packages/user/Mailbox/query-service` does. Each test names
//! the fault it is there to catch.

use mailbox_client_plugin::__dispatcher as plugin;
use mailbox_client_plugin::api::{Handled, Link, Slot};
use mailbox_client_plugin::{link_query, read_link, read_links, read_sent, read_slots};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

const ROOT: &str = "017012200909090909090909090909090909090909090909090909090909090909090909";

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account as the mailbox's query service writes it: the text of its
/// number.
fn written(name: &str) -> String {
    account(name).to_string()
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
        assert_eq!(account(&written(name)), account(name));
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(account(HASHED), account(OTHER_HASHED));
}

/// What the mailbox on the person's node has.
#[derive(Default)]
struct Chain {
    /// Who is signed in: the asker of every query.
    user: &'static str,
    /// The slots AT the asker: (from, expires).
    slots: Vec<(&'static str, u32)>,
    /// How many slots a page of `mySlots` holds (0: all).
    page: usize,
    /// The asker's own slots at others: (to, expires).
    sent: Vec<(&'static str, u32)>,
    /// The outbox links the asker may read: (account, the host it is at or "", version).
    links: Vec<(&'static str, &'static str, u32)>,
    /// A node that answers `sentSlot` and `link` with THIS account's row,
    /// whoever was asked about.
    answers_with: Option<&'static str>,
}

/// The value of the argument `name` in a query's text.
fn argument(query: &str, name: &str) -> String {
    let from = query
        .find(&format!("{name}: \""))
        .unwrap_or_else(|| panic!("{query}: no {name}"))
        + name.len()
        + 3;
    query[from..from + query[from..].find('"').unwrap()].to_string()
}

impl Chain {
    /// `LinkNode`: the account and the host as the texts of their numbers.
    fn link(&self, of: AccountNumber) -> Value {
        match self.links.iter().find(|(who, _, _)| account(who) == of) {
            Some((who, at, version)) => json!({
                "account": written(who), "root": ROOT,
                "at": if at.is_empty() { String::new() } else { written(at) }, "version": version
            }),
            None => Value::Null,
        }
    }

    /// The answer to one of the plugin's queries. An account in a query is
    /// read as the service reads it (`AccountNumber::from_exact`): a name
    /// and the text of its number say the same account.
    fn answer(&self, query: &str) -> String {
        let data = if query.contains(" mySlots(after:") {
            // BY `from`, IN THE ORDER OF THE NUMBERS, after the page's end.
            let after = match argument(query, "after").as_str() {
                "" => 0,
                text => account(text).value + 1,
            };
            let mut slots: Vec<(AccountNumber, u32)> = self
                .slots
                .iter()
                .map(|(from, expires)| (account(from), *expires))
                .filter(|(from, _)| from.value >= after)
                .collect();
            slots.sort();
            let size = if self.page == 0 {
                slots.len()
            } else {
                self.page
            };
            let more = slots.len() > size;
            slots.truncate(size);
            json!({ "mySlots": {
                "slots": slots.iter()
                    .map(|(from, expires)| json!({ "from": from.to_string(), "expires": expires }))
                    .collect::<Vec<_>>(),
                "hasNextPage": more,
                "endCursor": slots.last().map(|(from, _)| from.to_string()).unwrap_or_default()
            } })
        } else if query.contains(" sentSlot(to:") {
            let asked = account(&argument(query, "to"));
            let to = self.answers_with.map(account).unwrap_or(asked);
            let slot = self.sent.iter().find(|(who, _)| account(who) == to);
            json!({ "sentSlot": slot.map(|(who, expires)| json!({ "to": written(who), "expires": expires })) })
        } else if query.contains(" link(account:") {
            let asked = account(&argument(query, "account"));
            json!({ "link": self.link(self.answers_with.map(account).unwrap_or(asked)) })
        } else if query.contains(" links(accounts:") {
            let list = &query[query.find('[').unwrap() + 1..query.find(']').unwrap()];
            let links: Vec<Value> = list
                .split(", ")
                .filter(|text| !text.is_empty())
                .map(|text| self.link(account(text.trim_matches('"'))))
                .filter(|link| !link.is_null())
                .collect();
            json!({ "links": links })
        } else {
            panic!("the plugin asked the chain {query}");
        };
        json!({ "data": data }).to_string()
    }
}

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(10) };
    /// The queries the plugin had the host ask, in order.
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The actions the plugin had the host submit: (method, packed arguments).
    static SUBMITTED: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

fn sign_in(user: &str) {
    broker::reset();
    ASKED.with(|a| a.borrow_mut().clear());
    SUBMITTED.with(|s| s.borrow_mut().clear());
    broker::login(
        plugin,
        user,
        "mailbox",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
}

fn asked() -> Vec<String> {
    ASKED.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

fn submitted() -> Vec<(String, Vec<u8>)> {
    SUBMITTED.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// A call of the coordinator's page (Home's), with the host's part
/// served: a query is answered by `chain`, a transaction is recorded and
/// applied.
fn call(chain: &Chain, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    let request = NEXT.with(|n| n.replace(n.get() + 1));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: "home/view".to_string(),
            origin: Some("home".to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                    let query = String::from_utf8(a.request.body).unwrap();
                    let answer = chain.answer(&query);
                    ASKED.with(|asked| asked.borrow_mut().push(query));
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&answer.into_bytes()),
                    );
                }
                (HOST, "submit") => {
                    let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                    SUBMITTED.with(|s| {
                        s.borrow_mut().extend(
                            a.actions
                                .iter()
                                .map(|action| (action.method.clone(), action.data.clone())),
                        )
                    });
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&psibase_client_plugin::host::Applied {
                            id: "tx1".into(),
                            ..Default::default()
                        }),
                    );
                }
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

/// A call's answer, read as what the call answers.
macro_rules! read {
    ($answer:expr) => {
        $answer.map(|bytes: Vec<u8>| psio::from_pssz(&bytes).unwrap())
    };
}

fn one(text: &str) -> Vec<u8> {
    psio::to_pssz(&(text.to_string(),))
}

fn notify(chain: &Chain, to: &str) -> Result<String, String> {
    read!(call(
        chain,
        "notify",
        psio::to_pssz(&(to.to_string(), 2_000_000_000u32)),
    ))
}

/// `notify`'s "a slot is at another account": a receiver that is the
/// sender itself is refused, and nothing is shown to be signed, WHICHEVER
/// TEXT OF ITS OWN ACCOUNT the sender is named by. The fault this
/// catches: the receiver's TEXT compared with the name signed in with, so
/// that an account whose name is hashed, named by the text of its own
/// number, signs a notice to itself (a transaction the service then
/// refuses: paid for, for nothing).
///
/// (Before the text of a number was taken where an action names an
/// account, this held by another refusal: such a text was "not an account
/// name" at all.)
#[test]
fn the_sender_itself_is_not_notified_whichever_text_names_it() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain::default();
    for user in [HASHED, READABLE] {
        sign_in(user);
        for own in [user.to_string(), written(user)] {
            assert!(notify(&chain, &own).is_err(), "{user} to {own}");
        }
        assert!(submitted().is_empty(), "{user}: nothing was sent");
    }
}

/// The fault this catches (gofractally/psibase#2718, `read_slots`): who a
/// slot is from, and where a page ends, held to the rule for a NAME,
/// which the text of a hashed number is not. One slot from an account
/// whose name is hashed, and the receiver was told of NONE of its slots
/// ("from is not an account's name"): no mail from anybody.
#[test]
fn the_slots_of_a_receiver_are_read_where_a_sender_has_a_name_that_is_hashed() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        user: HASHED,
        slots: vec![(READABLE, 2_000_000_100), (OTHER_HASHED, 2_000_000_200)],
        ..Chain::default()
    };
    sign_in(HASHED);
    let slots: Vec<Slot> = read!(call(&chain, "my_slots", psio::to_pssz(&()))).unwrap();
    // (By `from`, in the order of the numbers: a hashed number is above
    // every number that reads back.)
    assert_eq!(
        slots,
        vec![
            Slot {
                from: READABLE.into(),
                expires: 2_000_000_100
            },
            Slot {
                from: written(OTHER_HASHED),
                expires: 2_000_000_200
            },
        ]
    );

    // A PAGE THAT ENDS at such a sender: the next is asked for after the
    // text of its number, and every slot is given once.
    let senders = [READABLE, OTHER_HASHED, "alice", "bob", HASHED];
    let chain = Chain {
        user: "carol",
        slots: senders.iter().map(|from| (*from, 2_000_000_300)).collect(),
        page: 2,
        ..Chain::default()
    };
    sign_in("carol");
    let slots: Vec<Slot> = read!(call(&chain, "my_slots", psio::to_pssz(&()))).unwrap();
    let mut by_number: Vec<AccountNumber> = senders.iter().map(|from| account(from)).collect();
    by_number.sort();
    assert_eq!(
        slots
            .iter()
            .map(|slot| slot.from.clone())
            .collect::<Vec<_>>(),
        by_number
            .iter()
            .map(|from| from.to_string())
            .collect::<Vec<_>>()
    );
    let queries = asked();
    assert_eq!(queries.len(), 3, "three pages of two: {queries:?}");
    assert!(
        queries[2].contains(&format!("mySlots(after: \"{}\")", by_number[3])),
        "{}",
        queries[2]
    );
    assert!(
        by_number[3].is_hashed(),
        "(the last page is asked for after a hashed sender)"
    );
    // What is no account's text is still an error, not passed on.
    for bad in ["#", "#lahl5g6q6hxi", "Not A Name", ""] {
        let page = json!({ "data": { "mySlots": {
            "slots": [{ "from": bad, "expires": 1 }], "hasNextPage": false, "endCursor": ""
        } } })
        .to_string();
        assert!(read_slots(&page).is_err(), "{bad:?}");
    }
}

/// The fault this catches (the same rule, at `read_link`): the text the
/// chain writes for a link's account held to the rule for a name, and
/// compared with the text asked. An account whose name is hashed could
/// not read its own outbox link, nor could one it wrote to; and no link
/// could be read that is kept at a host whose name is hashed.
#[test]
fn the_link_of_an_account_whose_name_is_hashed_is_read() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        user: HASHED,
        links: vec![(HASHED, "", 41), (READABLE, OTHER_HASHED, 7)],
        ..Chain::default()
    };
    sign_in(HASHED);
    // Its own, asked for with nothing named: by the name it signed in with.
    let own: Option<Link> = read!(call(&chain, "link", one(""))).unwrap();
    let own = own.expect("it has a link");
    assert_eq!(
        (
            own.account.as_str(),
            own.root.len(),
            own.at.as_str(),
            own.version
        ),
        (HASHED, 36, "", 41)
    );
    assert!(
        asked()[0].contains(&format!("link(account: \"{HASHED}\")")),
        "asked as the signed-in account"
    );
    // A link kept at a host whose name is hashed: the host is said as the
    // chain wrote it.
    let kept: Option<Link> = read!(call(&chain, "link", one(READABLE))).unwrap();
    assert_eq!(
        kept.map(|link| (link.account, link.at, link.version)),
        Some((READABLE.to_string(), written(OTHER_HASHED), 7))
    );
    // Somebody else reads it: asked for by its name, and by the text of
    // its number; each is answered under the text it was asked with.
    sign_in(READABLE);
    for text in [HASHED.to_string(), written(HASHED)] {
        let link: Option<Link> = read!(call(&chain, "link", one(&text))).unwrap();
        assert_eq!(
            link.map(|link| (link.account, link.version)),
            Some((text.clone(), 41)),
            "{text}"
        );
    }
    // What is no account's text goes into no query.
    for bad in ["#", "#lahl5g6q6hxi", "a\"b", "Bob"] {
        assert!(link_query(bad).is_err(), "{bad:?}");
    }
}

/// The fault this catches (the same rule, at `read_links`): a link taken
/// for "of an account that was not asked about" because the chain writes
/// the account by the text of its number and it was asked for by its
/// name. Each link is answered under the text its account was asked
/// with: what the asker matches its answers by.
#[test]
fn the_links_of_several_accounts_are_each_said_as_they_were_asked_for() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        user: READABLE,
        links: vec![
            (HASHED, "", 41),
            (OTHER_HASHED, HASHED, 42),
            ("alice", "hostb", 43),
        ],
        ..Chain::default()
    };
    sign_in(READABLE);
    // Asked for by their names: the one whose name is hashed is among them.
    let by_name = vec![HASHED.to_string(), "bob".to_string(), "alice".to_string()];
    let links: Vec<Link> = read!(call(&chain, "links", psio::to_pssz(&(by_name,)))).unwrap();
    assert_eq!(
        links
            .iter()
            .map(|link| (link.account.as_str(), link.version))
            .collect::<Vec<_>>(),
        vec![(HASHED, 41), ("alice", 43)]
    );
    // One of them asked for by the text of its number.
    let asked_for = vec![
        HASHED.to_string(),
        "bob".to_string(),
        written(OTHER_HASHED),
        "alice".to_string(),
    ];
    let links: Vec<Link> =
        read!(call(&chain, "links", psio::to_pssz(&(asked_for.clone(),)))).unwrap();
    assert_eq!(
        links
            .iter()
            .map(|link| (link.account.clone(), link.at.clone(), link.version))
            .collect::<Vec<_>>(),
        vec![
            (HASHED.to_string(), String::new(), 41),
            (written(OTHER_HASHED), written(HASHED), 42),
            ("alice".to_string(), "hostb".to_string(), 43),
        ]
    );
}

/// The fault this catches (the same rule, at `read_sent`): the sender's
/// own slot at a receiver whose name is hashed, asked for by that name,
/// answered "not the account that was asked about": the sender cannot
/// learn that its notice still stands, and notifies again for nothing.
#[test]
fn the_slot_sent_to_an_account_whose_name_is_hashed_is_read() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        user: HASHED,
        sent: vec![(OTHER_HASHED, 2_000_000_400), (READABLE, 2_000_000_500)],
        ..Chain::default()
    };
    sign_in(HASHED);
    for (to, expires) in [
        (OTHER_HASHED.to_string(), Some(2_000_000_400)),
        (written(OTHER_HASHED), Some(2_000_000_400)),
        (READABLE.to_string(), Some(2_000_000_500)),
        ("alice".to_string(), None),
    ] {
        let read: Option<u32> = read!(call(&chain, "sent_slot", one(&to))).unwrap();
        assert_eq!(read, expires, "{to}");
    }
    // A row whose account is no account's text is nobody's slot, also
    // where what was asked is none either (two texts that say no account
    // do not say the same one).
    let nobodys = json!({ "data": { "sentSlot": { "to": "Not A Name", "expires": 9 } } });
    for asked_for in [READABLE, "Not A Name"] {
        assert!(
            read_sent(asked_for, &nobodys.to_string()).is_err(),
            "{asked_for}"
        );
    }
}

/// The fault this catches (the same rule, where an action names an
/// account: `number_of`): the text the plugin itself gave for a sender
/// (`my_slots`) or a host refused as "not an account name" when it is
/// handed back, so that a slot from an account whose name is hashed could
/// never be cleared, no link could name such a host, and no account could
/// be notified by the text the chain gave for it.
#[test]
fn the_text_the_chain_gave_for_an_account_is_taken_where_an_action_names_one() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain::default();
    sign_in(HASHED);
    // Another account is notified, by its name or by the text of its
    // number, hashed or not: the action carries its number. (That its
    // name is hashed as the sender's is, does not make it the sender.)
    for (to, who) in [
        (OTHER_HASHED.to_string(), OTHER_HASHED),
        (written(OTHER_HASHED), OTHER_HASHED),
        (READABLE.to_string(), READABLE),
    ] {
        assert_eq!(notify(&chain, &to).unwrap(), "tx1", "{to}");
        let sent = submitted();
        assert_eq!(sent.len(), 1, "{to}");
        let said: mailbox::action_structs::notify = psio::from_pssz(&sent[0].1).unwrap();
        assert_eq!(
            (sent[0].0.as_str(), said.to, said.expires),
            ("notify", account(who), 2_000_000_000),
            "{to}"
        );
    }
    let entries = vec![
        Handled {
            from: written(OTHER_HASHED),
            version: 5,
        },
        Handled {
            from: READABLE.into(),
            version: 9,
        },
    ];
    let id: String = read!(call(&chain, "clear", psio::to_pssz(&(entries,)))).unwrap();
    assert_eq!(id, "tx1");
    let sent = submitted();
    let clear: mailbox::action_structs::clear = psio::from_pssz(&sent[0].1).unwrap();
    assert_eq!(
        (sent[0].0.as_str(), clear.entries),
        (
            "clear",
            vec![
                mailbox::Handled {
                    from: account(OTHER_HASHED),
                    version: 5
                },
                mailbox::Handled {
                    from: account(READABLE),
                    version: 9
                }
            ]
        )
    );
    // The account's link, kept at a host whose name is hashed.
    let root = vec![9u8; 36];
    let _: String = read!(call(
        &chain,
        "set_link",
        psio::to_pssz(&(root.clone(), written(OTHER_HASHED))),
    ))
    .unwrap();
    let sent = submitted();
    let link: mailbox::action_structs::link = psio::from_pssz(&sent[0].1).unwrap();
    assert_eq!(
        (sent[0].0.as_str(), link.root.to_vec(), link.at),
        ("link", root, account(OTHER_HASHED))
    );
}

/// The faults this catches: the account left out of a comparison (any
/// row the node answers is the one asked about); every account whose name
/// is hashed taken for every other.
#[test]
fn an_answer_about_another_account_than_the_one_asked_about_is_still_refused() {
    the_names_are_what_the_tests_take_them_for();
    let sent = |to: &str| json!({ "data": { "sentSlot": { "to": to, "expires": 9 } } }).to_string();
    let link = |of: &str| {
        json!({ "data": { "link": { "account": of, "root": ROOT, "at": "", "version": 3 } } })
            .to_string()
    };
    let links = |of: &str| {
        json!({ "data": { "links": [{ "account": of, "root": ROOT, "at": "", "version": 3 }] } })
            .to_string()
    };
    for (asked_for, answered) in [
        (HASHED.to_string(), written(OTHER_HASHED)),
        (written(HASHED), written(OTHER_HASHED)),
        (HASHED.to_string(), READABLE.to_string()),
        (READABLE.to_string(), written(HASHED)),
        ("alice".to_string(), "bob".to_string()),
    ] {
        let what = format!("{asked_for} answered with {answered}'s");
        assert!(read_sent(&asked_for, &sent(&answered)).is_err(), "{what}");
        assert!(read_link(&asked_for, &link(&answered)).is_err(), "{what}");
        assert!(
            read_links(&[asked_for.clone()], &links(&answered)).is_err(),
            "{what}"
        );
    }
    // (And the same three answers about the account asked: read.)
    assert_eq!(read_sent(READABLE, &sent(READABLE)).unwrap(), Some(9));
    assert!(read_link(READABLE, &link(READABLE)).unwrap().is_some());
    assert_eq!(
        read_links(&[READABLE.to_string()], &links(READABLE))
            .unwrap()
            .len(),
        1
    );
}
