//! A union read by, and of, an account whose name does not fit its number.
//!
//! gofractally/psibase#2718 (item 9). An account is a NUMBER. A name that
//! does not fit the number is hashed: the number's own text is `#` and 13
//! characters, and is never the name. The host signs the plugin in with
//! the NAME; Union Vote's query service writes every account (a union, a
//! member, who voted) as the text of its number. Whose a vote is, whether
//! a member is the reader, and whether a union is the one asked about are
//! therefore said by comparing numbers, and the text of a number is an
//! account's text like a name is. A view (the union's page, the terminal)
//! compares no names: which member the reader is and whether the reader
//! moved a motion are the plugin's words too (`you`, `you_moved`).
//!
//! WHICH TEXT AN ANSWER WRITES IS THE ANSWERER'S. The browser's host does
//! not hand the plugin the query service's text: it asks the service in
//! its packed form and words the answer's accounts with their NAMES (seen
//! on a node, 20 Dec 2026: a member whose name is hashed came to the page
//! by its name from the plugin and as `#…` in the page's own request).
//! So the plugin also says the text of each account's number (`number`),
//! which is the same whichever way its answer was written.
//!
//! No node and no broker: a host is played here, with a chain that
//! answers as `packages/user/UnionVote/query-service` does, in the
//! service's own text or (`Chain::names`) worded as the browser's host
//! words it. Each test names the fault it is there to catch.

use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use union_vote_client_plugin::__dispatcher as plugin;
use union_vote_client_plugin::api::Union;
use union_vote_client_plugin::{read_union, union_query};

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

fn number(text: &str) -> u64 {
    let number = psibase_names::account_number_from_str(text);
    assert_ne!(number, 0, "{text} is to be an account's text");
    number
}

fn is_hashed(name: &str) -> bool {
    number(name) >> 63 == 1
}

/// An account as Union Vote's query service writes it: the text of its
/// number.
fn written(name: &str) -> String {
    psibase_names::account_number_to_string(number(name))
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(is_hashed(name), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
        assert_eq!(number(&written(name)), number(name));
    }
    assert!(!is_hashed(READABLE), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
    assert_ne!(number(HASHED), number(OTHER_HASHED));
}

/// A union on the chain: its account, its members with the votes they
/// hold, and who voted what on its one open motion (in that order).
struct Kept {
    account: &'static str,
    members: Vec<(&'static str, u32)>,
    votes: Vec<(&'static str, bool)>,
}

#[derive(Default)]
struct Chain {
    unions: Vec<Kept>,
    /// A node that answers `union` with THIS union's row, whichever was
    /// asked about.
    answers_with: Option<&'static str>,
    /// The answers are worded as the browser's host words them: every
    /// account by its NAME. (False: as the query service's own text says
    /// them, by the text of the number.)
    names: bool,
}

/// An account in an answer: its name, or the text of its number.
fn worded(name: &str, names: bool) -> String {
    match names {
        true => name.to_string(),
        false => written(name),
    }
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

impl Kept {
    /// `UnionView`: every account is the text of its number, or (`names`)
    /// its name.
    fn view(&self, names: bool) -> Value {
        let total: u64 = self.members.iter().map(|(_, votes)| *votes as u64).sum();
        json!({
            "account": worded(self.account, names), "totalVotes": total.to_string(),
            "needed": (total / 2 + 1).to_string(), "period": 259200,
            "members": self.members.iter()
                .map(|(member, votes)| json!({ "account": worded(member, names), "votes": votes }))
                .collect::<Vec<_>>()
        })
    }

    /// `MotionView` of its one motion.
    fn motions(&self, names: bool) -> Value {
        let total: u64 = self.members.iter().map(|(_, votes)| *votes as u64).sum();
        let held = |who: &str| -> u64 {
            self.members
                .iter()
                .find(|(member, _)| number(member) == number(who))
                .map_or(0, |(_, votes)| *votes as u64)
        };
        let said = |yes: bool| -> u64 {
            self.votes
                .iter()
                .filter(|(_, vote)| *vote == yes)
                .map(|(who, _)| held(who))
                .sum()
        };
        json!([{
            "id": "2", "title": "Pay 500 to printer", "proposer": worded(self.members[0].0, names),
            "state": "open", "passed": false, "yes": said(true).to_string(), "no": said(false).to_string(),
            "total": total.to_string(), "needed": (total / 2 + 1).to_string(),
            "closes": "2026-12-17T09:48:00Z", "secondsLeft": 1000,
            "votes": self.votes.iter()
                .map(|(member, yes)| json!({ "member": worded(member, names), "yes": yes }))
                .collect::<Vec<_>>()
        }])
    }
}

impl Chain {
    /// The answer to one of the plugin's queries. An account in a query is
    /// read as the service reads it: a name and the text of its number
    /// say the same account.
    fn answer(&self, query: &str) -> String {
        let data = if query.contains(" unionsOf(member:") {
            let member = number(&argument(query, "member"));
            let of: Vec<Value> = self
                .unions
                .iter()
                .filter(|union| union.members.iter().any(|(m, _)| number(m) == member))
                .map(|union| json!({ "account": worded(union.account, self.names) }))
                .collect();
            json!({ "unionsOf": of })
        } else if query.contains(" union(account:") {
            let asked = number(&argument(query, "account"));
            let of = self.answers_with.map(number).unwrap_or(asked);
            match self.unions.iter().find(|union| number(union.account) == of) {
                Some(union) => json!({
                    "union": union.view(self.names),
                    "motionsOf": union.motions(self.names)
                }),
                None => json!({ "union": null, "motionsOf": [] }),
            }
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
}

fn sign_in(user: &str) {
    broker::reset();
    ASKED.with(|a| a.borrow_mut().clear());
    broker::login(
        plugin,
        user,
        "union-vote",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
}

fn asked() -> Vec<String> {
    ASKED.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

/// A call of Union Vote's own view, with the host's part served: a query
/// is answered by `chain`. (The subscription the plugin keeps is left
/// unanswered: these tests are of its reads.)
fn call(chain: &Chain, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    let request = NEXT.with(|n| n.replace(n.get() + 1));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: "union-vote/view".to_string(),
            origin: Some("union-vote".to_string()),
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
                (HOST, "subscribe") | (HOST, "sleep") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

fn union(chain: &Chain, account: &str) -> Result<Union, String> {
    call(chain, "union", psio::to_pssz(&(account.to_string(),)))
        .map(|bytes| psio::from_pssz(&bytes).unwrap())
}

fn unions(chain: &Chain) -> Result<Vec<Union>, String> {
    call(chain, "unions", psio::to_pssz(&())).map(|bytes| psio::from_pssz(&bytes).unwrap())
}

/// tradeunion: three members, two of whom voted on its motion.
fn tradeunion() -> Kept {
    Kept {
        account: "tradeunion",
        members: vec![(READABLE, 12), (HASHED, 16), (OTHER_HASHED, 20)],
        votes: vec![(READABLE, true), (HASHED, false)],
    }
}

/// The fault this catches (gofractally/psibase#2718, `read_union`'s
/// `yours`): whether a member is the reader decided by comparing the TEXT
/// the chain writes for the member with the name signed in with. For a
/// member whose name is hashed the two are different texts of one
/// account, so it was told it holds no votes in its own union: not a
/// member.
#[test]
fn a_member_whose_name_is_hashed_is_told_the_votes_it_holds() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        unions: vec![tradeunion()],
        ..Chain::default()
    };
    sign_in(HASHED);
    let read = union(&chain, "tradeunion").unwrap();
    assert!(read.found);
    assert_eq!((read.yours, read.total, read.needed), (16, 48, 25));
    // (The members are said as the chain writes them.)
    assert_eq!(
        read.members
            .iter()
            .map(|m| (m.account.clone(), m.votes))
            .collect::<Vec<_>>(),
        vec![
            (READABLE.to_string(), 12),
            (written(HASHED), 16),
            (written(OTHER_HASHED), 20)
        ]
    );
    // The other member whose name is hashed is told its own, not this one's.
    sign_in(OTHER_HASHED);
    assert_eq!(union(&chain, "tradeunion").unwrap().yours, 20);
    // And one whose name reads back, as ever.
    sign_in(READABLE);
    assert_eq!(union(&chain, "tradeunion").unwrap().yours, 12);
}

/// The fault this catches (the same comparison, at a motion's votes:
/// `motion_of`): the vote of a member whose name is hashed taken for
/// somebody else's, so that the motion it voted on is shown to it as not
/// voted on.
#[test]
fn a_member_whose_name_is_hashed_is_told_what_it_voted() {
    the_names_are_what_the_tests_take_them_for();
    let mut kept = tradeunion();
    let chain = Chain {
        unions: vec![tradeunion()],
        ..Chain::default()
    };
    sign_in(HASHED);
    let read = union(&chain, "tradeunion").unwrap();
    assert_eq!(read.motions.len(), 1);
    assert_eq!(
        (
            read.motions[0].voted.as_str(),
            read.motions[0].yes,
            read.motions[0].no
        ),
        ("no", 12, 16)
    );
    // It voted yes: said so.
    kept.votes = vec![(READABLE, false), (HASHED, true)];
    let chain = Chain {
        unions: vec![kept],
        ..Chain::default()
    };
    assert_eq!(union(&chain, "tradeunion").unwrap().motions[0].voted, "yes");
    // The member that has not voted is told so, though another member
    // whose name is hashed has.
    sign_in(OTHER_HASHED);
    assert_eq!(union(&chain, "tradeunion").unwrap().motions[0].voted, "");
}

/// The fault this catches (the same rule, at `read_union`'s "is this the
/// union asked about"): the text the chain writes for the union compared
/// with the text it was asked for by. A union whose name is hashed, asked
/// for by its name, was answered "not the union that was asked about".
#[test]
fn a_union_whose_name_is_hashed_is_read_when_it_is_asked_for_by_its_name() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        unions: vec![
            Kept {
                account: OTHER_HASHED,
                members: vec![(READABLE, 5), (HASHED, 7)],
                votes: vec![(HASHED, true)],
            },
            tradeunion(),
        ],
        ..Chain::default()
    };
    sign_in(READABLE);
    let read = union(&chain, OTHER_HASHED).unwrap();
    // The union is said as it was asked for.
    assert_eq!((read.account.as_str(), read.found), (OTHER_HASHED, true));
    assert_eq!((read.yours, read.total, read.members.len()), (5, 12, 2));
    assert_eq!(read.motions[0].voted, "");
    // An account with no union is none, hashed or not.
    let none = union(&chain, HASHED).unwrap();
    assert_eq!((none.account.as_str(), none.found), (HASHED, false));
    // A row whose account is no account's text is nobody's union, also
    // where what was asked is none either (two texts that say no account
    // do not say the same one).
    let answer = chain.answer(&union_query("tradeunion").unwrap());
    let nobodys = answer.replace("\"account\":\"tradeunion\"", "\"account\":\"No Account\"");
    assert_ne!(nobodys, answer);
    assert!(read_union("tradeunion", "", &nobodys).is_err());
    assert!(read_union("No Account", "", &nobodys).is_err());
    assert!(read_union("tradeunion", "", &answer).unwrap().found);
}

/// The fault this catches (the same rule, where an account is NAMED): the
/// text the chain itself gave for a union refused as "not an account
/// name" when the union is then read by it, so that a member of one union
/// whose name is hashed was told nothing of any of its unions.
#[test]
fn the_unions_of_a_member_are_read_where_one_has_a_name_that_is_hashed() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        unions: vec![
            Kept {
                account: OTHER_HASHED,
                members: vec![(READABLE, 5), (HASHED, 7)],
                votes: vec![(HASHED, true)],
            },
            tradeunion(),
            Kept {
                account: "guild",
                members: vec![(READABLE, 1)],
                votes: vec![],
            },
        ],
        ..Chain::default()
    };
    sign_in(HASHED);
    let all = unions(&chain).unwrap();
    // Its two unions (not the guild's), each said by the text the chain
    // gave for it, and each as the signed-in account reads it.
    assert_eq!(
        all.iter()
            .map(|u| (
                u.account.clone(),
                u.found,
                u.yours,
                u.motions[0].voted.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (written(OTHER_HASHED), true, 7, "yes".to_string()),
            ("tradeunion".to_string(), true, 16, "no".to_string())
        ]
    );
    let queries = asked();
    assert_eq!(queries.len(), 3, "its unions, then each: {queries:?}");
    assert!(
        queries[0].contains(&format!("unionsOf(member: \"{HASHED}\")")),
        "{}",
        queries[0]
    );
    // One union, asked for by the text of its number.
    let read = union(&chain, &written(OTHER_HASHED)).unwrap();
    assert_eq!(
        (read.account, read.found, read.yours),
        (written(OTHER_HASHED), true, 7)
    );
    // (Asked for by that text, another account's union is still refused.)
    let wrong = Chain {
        unions: vec![Kept {
            account: HASHED,
            members: vec![(READABLE, 1)],
            votes: vec![],
        }],
        answers_with: Some(HASHED),
        ..Chain::default()
    };
    let refused = union(&wrong, &written(OTHER_HASHED)).expect_err("another account's union");
    assert!(
        refused.contains("not the union that was asked about"),
        "{refused}"
    );
    asked();
    // What is no account's text goes into no query.
    for bad in [
        "#",
        "#lahl5g6q6hxi",
        "#LAHL5G6Q6HXIA",
        "#lahl5g6q6hxia\"",
        "trade\" union",
        "Trade",
        "a}b",
        "",
    ] {
        assert!(union_query(bad).is_err(), "{bad:?}");
        assert!(union(&chain, bad).is_err(), "{bad:?}");
    }
    assert!(
        asked().is_empty(),
        "and the chain was asked nothing for them"
    );
}

/// The fault this catches (gofractally/psibase#2718, the union's page:
/// `site/main.js`, `site/lib.js`): a view left to find the reader's own
/// row among the members has only each member's TEXT (the text of its
/// number) and the name signed in with, and compares the two. For a member
/// whose name is hashed it finds none: no "you", no votes to vote with,
/// "you are not a member". Which member the reader is, is the plugin's to
/// say (`you`), by the accounts' numbers; a view compares no texts.
#[test]
fn a_member_is_told_which_of_the_members_it_is() {
    the_names_are_what_the_tests_take_them_for();
    let chain = Chain {
        unions: vec![tradeunion()],
        ..Chain::default()
    };
    // tradeunion's members as the chain lists them: the one whose name
    // reads back, the one whose name is hashed, the other such.
    for (reader, row) in [(HASHED, 1), (READABLE, 0), (OTHER_HASHED, 2)] {
        let mut expected = vec![false; 3];
        expected[row] = true;
        sign_in(reader);
        let read = union(&chain, "tradeunion").unwrap();
        assert_eq!(
            read.members.iter().map(|m| m.you).collect::<Vec<_>>(),
            expected,
            "{reader}"
        );
        // (It is the row the reader's votes are said from.)
        assert_eq!(read.members[row].votes, read.yours, "{reader}");
        // The same word where the reader's unions are listed.
        let listed = unions(&chain).unwrap();
        assert_eq!(
            listed[0].members.iter().map(|m| m.you).collect::<Vec<_>>(),
            expected,
            "{reader}: in the list of its unions"
        );
    }
}

/// The fault this catches (the same comparison, at a motion's mover; the
/// page: `site/main.js`, "Withdraw this motion"): the mover's TEXT
/// compared with the name signed in with, so that a member whose name is
/// hashed is not offered the withdrawing of its own motion. Whether the
/// reader moved a motion is the plugin's to say (`you_moved`), by number.
#[test]
fn the_mover_of_a_motion_is_told_it_moved_it() {
    the_names_are_what_the_tests_take_them_for();
    // (In these tests' chain a union's motion is moved by its first member.)
    for mover in [HASHED, READABLE] {
        let rest: Vec<&'static str> = [HASHED, READABLE, OTHER_HASHED]
            .into_iter()
            .filter(|member| *member != mover)
            .collect();
        let chain = Chain {
            unions: vec![Kept {
                account: "tradeunion",
                members: vec![(mover, 16), (rest[0], 12), (rest[1], 20)],
                votes: vec![],
            }],
            ..Chain::default()
        };
        sign_in(mover);
        let read = union(&chain, "tradeunion").unwrap();
        // (The mover is said as the chain writes it.)
        assert_eq!(
            (read.motions[0].proposer.clone(), read.motions[0].you_moved),
            (written(mover), true),
            "{mover}"
        );
        assert!(
            unions(&chain).unwrap()[0].motions[0].you_moved,
            "{mover}: in the list of its unions"
        );
    }
}

/// The faults this catches: the account left out of a comparison (every
/// vote, or every member, is the reader's; any union the node answers is
/// the one asked about); every account whose name is hashed taken for
/// every other; a reader who is nobody taken for a member whose text is no
/// account's.
#[test]
fn another_accounts_vote_votes_and_union_are_not_the_readers() {
    the_names_are_what_the_tests_take_them_for();
    // A union the signed-in account is NOT a member of: two members, one
    // whose name is hashed and one whose name reads back, both voted.
    let others = || Kept {
        account: "dockers",
        members: vec![(OTHER_HASHED, 20), (READABLE, 12)],
        votes: vec![(OTHER_HASHED, true), (READABLE, false)],
    };
    let chain = Chain {
        unions: vec![others()],
        ..Chain::default()
    };
    sign_in(HASHED);
    let read = union(&chain, "dockers").unwrap();
    assert_eq!((read.yours, read.motions[0].voted.as_str()), (0, ""));
    // No member is the reader, and the motion (moved by the other account
    // whose name is hashed) is not the reader's.
    let marks = |read: &Union| {
        (
            read.members.iter().map(|m| m.you).collect::<Vec<_>>(),
            read.motions[0].you_moved,
        )
    };
    assert_eq!(marks(&read), (vec![false, false], false));
    assert!(unions(&chain).unwrap().is_empty());
    // A member who did not move it: the other member's row is not its
    // own, and the motion is not.
    sign_in(READABLE);
    let read = union(&chain, "dockers").unwrap();
    assert_eq!(
        (read.members[0].you, read.motions[0].you_moved),
        (false, false)
    );
    // Nobody is signed in: nobody's votes, nobody's vote; and a member
    // whose text is no account's is not "nobody".
    let answer = chain.answer(&union_query("dockers").unwrap());
    let nobody = read_union("dockers", "", &answer).unwrap();
    assert_eq!((nobody.yours, nobody.motions[0].voted.as_str()), (0, ""));
    assert_eq!(marks(&nobody), (vec![false, false], false));
    let garbled = answer.replace(&written(OTHER_HASHED), "No Account");
    assert_ne!(garbled, answer);
    let nobody = read_union("dockers", "", &garbled).unwrap();
    assert_eq!((nobody.yours, nobody.motions[0].voted.as_str()), (0, ""));
    assert_eq!(marks(&nobody), (vec![false, false], false));
    // A union of another account than the one asked about is refused,
    // whichever of the two has a name that is hashed.
    let kept = |account: &'static str| Kept {
        account,
        members: vec![(HASHED, 1)],
        votes: vec![],
    };
    for (asked_for, answered) in [
        (HASHED, OTHER_HASHED),
        (HASHED, READABLE),
        (READABLE, HASHED),
        ("tradeunion", "dockers"),
    ] {
        let chain = Chain {
            unions: vec![kept(answered)],
            answers_with: Some(answered),
            ..Chain::default()
        };
        let refused = union(&chain, asked_for)
            .expect_err(&format!("{asked_for} answered with {answered}'s union"));
        assert!(
            refused.contains("not the union that was asked about"),
            "{asked_for} answered with {answered}'s union: {refused}"
        );
    }
}

/// The fault this catches (gofractally/psibase#2718, the union's page:
/// `site/main.js`, a member's row on a motion, whose seats are asked
/// about, which union an event is about): the page took a member from the
/// plugin, which the browser's host had worded with the member's NAME, and
/// looked for it in the motion's record, which the page had read itself
/// and which says the text of the member's NUMBER. For a member whose name
/// is hashed the two are different texts: its vote was on no row, it was
/// asked about its own seat, and a union whose name is hashed was not read
/// again when its members changed. The plugin says the text of the number
/// beside the account (`number`): the same however its answer was worded.
#[test]
fn an_account_is_said_with_the_text_of_its_number_however_the_answer_wrote_it() {
    the_names_are_what_the_tests_take_them_for();
    for names in [false, true] {
        let chain = Chain {
            unions: vec![
                tradeunion(),
                Kept {
                    account: OTHER_HASHED,
                    members: vec![(READABLE, 5), (HASHED, 7)],
                    votes: vec![],
                },
            ],
            names,
            ..Chain::default()
        };
        sign_in(HASHED);
        let read = union(&chain, "tradeunion").unwrap();
        // Each member: as the answer wrote it, and the text of its number.
        assert_eq!(
            read.members
                .iter()
                .map(|m| (m.account.clone(), m.number.clone()))
                .collect::<Vec<_>>(),
            vec![
                (READABLE.to_string(), READABLE.to_string()),
                (worded(HASHED, names), written(HASHED)),
                (worded(OTHER_HASHED, names), written(OTHER_HASHED)),
            ],
            "the answer worded with names: {names}"
        );
        assert_eq!(
            (read.account.as_str(), read.number.as_str()),
            ("tradeunion", "tradeunion")
        );
        // A union whose name is hashed: under the text it was asked for
        // by, and with the one text of its number.
        for asked_by in [OTHER_HASHED.to_string(), written(OTHER_HASHED)] {
            let read = union(&chain, &asked_by).unwrap();
            assert_eq!(
                (read.found, read.account, read.number),
                (true, asked_by, written(OTHER_HASHED)),
                "the answer worded with names: {names}"
            );
        }
        // The same where the reader's unions are listed.
        assert_eq!(
            unions(&chain)
                .unwrap()
                .iter()
                .map(|u| (u.account.clone(), u.number.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("tradeunion".to_string(), "tradeunion".to_string()),
                (worded(OTHER_HASHED, names), written(OTHER_HASHED)),
            ],
            "the answer worded with names: {names}"
        );
        // An account with no union is still an account.
        let none = union(&chain, HASHED).unwrap();
        assert_eq!((none.found, none.number), (false, written(HASHED)));
    }
    // A member whose text is no account's has no number to say.
    let chain = Chain {
        unions: vec![tradeunion()],
        ..Chain::default()
    };
    let answer = chain.answer(&union_query("tradeunion").unwrap());
    let garbled = answer.replace(&written(OTHER_HASHED), "No Account");
    assert_ne!(garbled, answer);
    let read = read_union("tradeunion", HASHED, &garbled).unwrap();
    assert_eq!(
        read.members
            .iter()
            .map(|m| (m.account.as_str(), m.number.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (READABLE, READABLE),
            (written(HASHED).as_str(), written(HASHED).as_str()),
            ("No Account", "")
        ]
    );
}

/// The fault this catches (the mirror of the first one here): the plugin
/// taking it that an answer always writes the text of a number, and
/// finding the reader by comparing that with the text of the reader's own
/// number. Through the browser's host the answer says NAMES, and a member
/// whose name is hashed would again be nobody. What the reader is told is
/// the same however the answer was worded.
#[test]
fn what_the_reader_is_told_is_the_same_however_the_answer_wrote_the_accounts() {
    the_names_are_what_the_tests_take_them_for();
    // (dockers' motion is moved by the member whose name is hashed.)
    let dockers = || Kept {
        account: "dockers",
        members: vec![(HASHED, 3), (READABLE, 4)],
        votes: vec![(HASHED, true)],
    };
    for names in [false, true] {
        let chain = Chain {
            unions: vec![tradeunion(), dockers()],
            names,
            ..Chain::default()
        };
        for (reader, row, yours, voted, moved) in [
            (HASHED, 1, 16, "no", false),
            (READABLE, 0, 12, "yes", true),
            (OTHER_HASHED, 2, 20, "", false),
        ] {
            let mut marks = vec![false; 3];
            marks[row] = true;
            let told = |read: &Union| {
                (
                    read.members.iter().map(|m| m.you).collect::<Vec<_>>(),
                    read.yours,
                    read.motions[0].voted.clone(),
                    read.motions[0].you_moved,
                )
            };
            sign_in(reader);
            assert_eq!(
                told(&union(&chain, "tradeunion").unwrap()),
                (marks.clone(), yours, voted.to_string(), moved),
                "{reader}, the answer worded with names: {names}"
            );
            assert_eq!(
                told(&unions(&chain).unwrap()[0]),
                (marks, yours, voted.to_string(), moved),
                "{reader}, in the list of its unions, the answer worded with names: {names}"
            );
        }
        sign_in(HASHED);
        let read = union(&chain, "dockers").unwrap();
        assert_eq!(
            (
                read.yours,
                read.motions[0].voted.as_str(),
                read.motions[0].you_moved
            ),
            (3, "yes", true),
            "the answer worded with names: {names}"
        );
        sign_in(READABLE);
        let read = union(&chain, "dockers").unwrap();
        assert_eq!(
            (
                read.yours,
                read.motions[0].voted.as_str(),
                read.motions[0].you_moved
            ),
            (4, "", false),
            "the answer worded with names: {names}"
        );
    }
}
