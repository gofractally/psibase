//! WHAT IS REGISTERED TO BE SHOWN OF A TOKEN, AS THE WALLET READS IT
//! (gofractally/psibase#2848; the token service's display data, #2987):
//! what a token's issuer said of it (a display name, a description, the
//! words on its coin's rim, the two tokens it stands for), its issuer's
//! mark (the back of its coins), and what a trustee calls a kind of
//! account it keeps. Whose is read, in how many requests, how often,
//! what is made of the text, and what keeps it current.
//!
//! NO ISSUER'S AND NO TRUSTEE'S PLUGIN IS ASKED ANYTHING: all of it is
//! read from the token service, and a picture from the Files app's
//! plugin by its content id.
//!
//! The host is played (`live_host`): what the plugin asks of the node is
//! looked at as it went out, and answered here as the service would.

mod live_host;

use live_host::*;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{ERROR, OK};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tokens_client_plugin::api::words;
use tokens_core::events::Event;

const COINS: &str = include_str!("../../ui/src/queries/coins.graphql");
const WORDS: &str = include_str!("../../ui/src/queries/tokenWords.graphql");
const LIST: &str = include_str!("../../ui/src/queries/tokenList.graphql");
const GROUPS: &str = include_str!("../../ui/src/queries/groups.graphql");

/// The text of an account's NUMBER, as the service answers an account.
fn id_text(name: &str) -> String {
    AccountNumber::from_exact(name).unwrap().to_string()
}

/// The content id the store gives a file of these bytes: as the token
/// service holds it (36 bytes), and as a query answers it (its text).
fn id_of(bytes: &[u8]) -> (Vec<u8>, String) {
    let cid = psibase::package_handle(bytes);
    (cid.to_bytes().to_vec(), cid.to_string())
}

/// A token as the node answers it: its issuer as the text of its number,
/// its icon the content id of a file of `icon`'s bytes (none: no icon).
fn token(id: u32, issuer: &str, name: &str, icon: Option<&[u8]>) -> String {
    let icon = match icon {
        Some(bytes) => format!(r#""{}""#, id_of(bytes).1),
        None => "null".to_string(),
    };
    format!(
        r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":{icon},"name":"{name}"}}"#,
        id_text(issuer)
    )
}

/// 5.0000 of a token at one address, as the node answers a row; with the
/// token's details where the list gives them.
fn row(trustee: &str, beneficiary: &str, kind: u8, id: u32, token: Option<&str>) -> String {
    let token = token.map_or(String::new(), |t| format!(r#","token":{t}"#));
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{}","beneficiary":"{}","kind":{kind},"tag":"0","amount":"50000","terms":3,"orders":0{token}}}}}"#,
        id_text(trustee),
        id_text(beneficiary),
    )
}

/// The members of the two lists of rows, as the node answers them.
fn lists(mine: &[String], held: &[String]) -> String {
    format!(
        r#""mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}}"#,
        mine.join(","),
        held.join(","),
    )
}

/// A drawing somebody may register; `mark` tells one from another.
fn drawing_of(mark: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#{mark}"/></svg>"##
    )
}

/// An image of another kind: what a png begins with, and some bytes.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-a-mark-";

/// What an issuer said of a token, as the service answers it.
fn said(display_name: &str, description: &str, rim: &str, halves: Option<(u32, u32)>) -> String {
    json!({
        "displayName": display_name,
        "description": description,
        "rim": rim,
        "halves": halves.map(|(a, b)| json!({ "a": a, "b": b })),
    })
    .to_string()
}

/// THE NODE, as a test has it answer. What is registered is a test's to
/// say, and to change.
#[derive(Default, Clone)]
struct Node {
    /// By token: what its issuer said of it ([`said`]). None: nothing.
    said: BTreeMap<u32, String>,
    /// By issuer (its name): the bytes of the file that is its mark.
    marks: BTreeMap<&'static str, Vec<u8>>,
    /// The names of kinds of account: the trustee, the kind, the name.
    kinds: Vec<(&'static str, u8, String)>,
    /// The tokens that are in none of alice's rows, by number.
    tokens: BTreeMap<u32, String>,
    /// A token's rows, as a token's page reads them ([`lists`]).
    rows: Option<String>,
}

/// The keys a display read asks of one field (`after`: the field and its
/// argument, to the opening bracket), as they are written.
fn keys(text: &str, after: &str) -> Vec<String> {
    text.split(after)
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .map_or(Vec::new(), |list| {
            list.split(',')
                .map(|key| key.trim().trim_matches('"').to_string())
                .filter(|key| !key.is_empty())
                .collect()
        })
}

/// Whether a read of the node is of the display data.
fn of_display(text: &str) -> bool {
    ["tokensDisplay(", "marks(", "kindNames("]
        .iter()
        .any(|field| text.contains(field))
}

impl Node {
    /// What the service answers a display read: for each key asked, in
    /// the order asked, what is registered.
    fn members(&self, text: &str) -> String {
        let mut members = Vec::new();
        if text.contains("tokensDisplay(") {
            let said: Vec<String> = keys(text, "tokensDisplay(ids: [")
                .iter()
                .map(|id| {
                    self.said
                        .get(&id.parse::<u32>().unwrap())
                        .cloned()
                        .unwrap_or_else(|| "null".to_string())
                })
                .collect();
            members.push(format!(r#""tokensDisplay":[{}]"#, said.join(",")));
        }
        if text.contains("marks(") {
            let marks: Vec<String> = keys(text, "marks(issuers: [")
                .iter()
                .map(|issuer| match self.marks.get(issuer.as_str()) {
                    Some(bytes) => format!(r#""{}""#, id_of(bytes).1),
                    None => "null".to_string(),
                })
                .collect();
            members.push(format!(r#""marks":[{}]"#, marks.join(",")));
        }
        if text.contains("kindNames(") {
            let asked = keys(text, "kindNames(trustees: [");
            let kinds: Vec<String> = self
                .kinds
                .iter()
                .filter(|(trustee, ..)| asked.iter().any(|a| a == trustee))
                .map(|(trustee, kind, name)| {
                    json!({ "trustee": id_text(trustee), "kind": kind, "name": name }).to_string()
                })
                .collect();
            members.push(format!(r#""kindNames":[{}]"#, kinds.join(",")));
        }
        members.join(",")
    }

    /// The node answers what the wallet reads of it, EXCEPT the display
    /// data: a token's details (none of a token there is not), a token's
    /// rows where the test gave some; every other read is refused. The
    /// display reads nobody answered yet: each request and its text.
    fn pending(&self) -> Vec<(u64, String)> {
        let mut display = Vec::new();
        loop {
            let asked = queries();
            if asked.is_empty() {
                return display;
            }
            for (request, text) in asked {
                let detail = text
                    .split("token(tokenId: ")
                    .nth(1)
                    .and_then(|rest| rest.split(')').next())
                    .and_then(|id| id.parse::<u32>().ok());
                if of_display(&text) {
                    display.push((request, text));
                } else if let Some(id) = detail {
                    DETAILS_READ.with(|read| read.borrow_mut().push(id));
                    let details = self
                        .tokens
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| "null".to_string());
                    reply(request, OK, token_answer(&format!(r#""token":{details}"#)));
                } else if let (true, Some(rows)) = (text.contains("mine(user:"), &self.rows) {
                    ROWS_READ.with(|n| n.set(n.get() + 1));
                    reply(
                        request,
                        OK,
                        token_answer(&format!(r#"{rows},"headBlock":40"#)),
                    );
                } else {
                    reply(
                        request,
                        ERROR,
                        psio::to_pssz(&"refused: not now".to_string()),
                    );
                }
            }
        }
    }

    /// The node answers everything ([`Node::pending`]), the display data
    /// too, until nothing is asked. The texts of the display reads, in
    /// the order they were asked.
    fn answers(&self) -> Vec<String> {
        let mut texts = Vec::new();
        loop {
            let display = self.pending();
            if display.is_empty() {
                return texts;
            }
            for (request, text) in display {
                reply(request, OK, token_answer(&self.members(&text)));
                texts.push(text);
            }
        }
    }
}

thread_local! {
    /// How many times a token's rows were read of the node.
    static ROWS_READ: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn rows_read() -> u32 {
    ROWS_READ.with(std::cell::Cell::get)
}

thread_local! {
    /// The tokens whose details were read of the node, as they were.
    static DETAILS_READ: std::cell::RefCell<Vec<u32>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn details_read() -> Vec<u32> {
    DETAILS_READ.with(|read| read.borrow().clone())
}

/// ALICE'S TOKENS, of every kind the rule tells apart:
/// - 1 `psi`: her own balance, so she ACCEPTED it.
/// - 2 `carol.tin`, 4 `carol.pool`, 6 `carol.gone`: accepted.
/// - 5 `psi.b2612201550`: a bond psi keeps for her. Not accepted itself.
/// - 9 `bob.pts`: what bob keeps for her. Not accepted.
///
/// And, in none of her rows: 3 `alice.own`, which she ISSUES, and 99,
/// which there is not.
fn alices() -> Vec<String> {
    let own = |id, issuer, name, icon: Option<&[u8]>| {
        row(
            "alice",
            "alice",
            0,
            id,
            Some(&token(id, issuer, name, icon)),
        )
    };
    vec![
        own(1, "psi", "psi", Some(drawing_of("111").as_bytes())),
        row(
            "psi",
            "alice",
            16,
            5,
            Some(&token(5, "psi", "b2612201550", None)),
        ),
        own(2, "carol", "tin", Some(drawing_of("222").as_bytes())),
        own(4, "carol", "pool", None),
        own(6, "carol", "gone", None),
        row("bob", "alice", 16, 9, Some(&token(9, "bob", "pts", None))),
    ]
}

const ALL: [u32; 8] = [1, 5, 2, 4, 6, 9, 3, 99];

/// What is registered, where a test says nothing else. Of the tokens
/// alice neither accepted nor issues (5, 9) too: THAT IS NOT TO BE READ.
fn registered() -> Node {
    let mut node = Node::default();
    node.tokens.insert(3, token(3, "alice", "own", None));
    node.said
        .insert(1, said("Psi", "The network's token", "", None));
    node.said.insert(3, said("Alice's own", "", "MMXXVI", None));
    node.said.insert(
        4,
        said("Tin and psi", "A share of the pool", "", Some((1, 2))),
    );
    node.said
        .insert(5, said("A bond", "Pays on the day", "2026-12-20", None));
    node.said.insert(9, said("Points", "bob's", "bob", None));
    node.marks.insert("psi", drawing_of("ps1").into_bytes());
    node.marks.insert("carol", PNG.to_vec());
    node.marks.insert("bob", drawing_of("b0b").into_bytes());
    node
}

/// The plugin, signed in as alice, with her tokens.
fn started() -> u64 {
    started_with(&[])
}

/// The same, with these rows more.
fn started_with(more: &[String]) -> u64 {
    let subscription = start();
    let mut rows = alices();
    rows.extend_from_slice(more);
    answer_with(
        subscription,
        40,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(&rows, &[])),
    );
    subscription
}

/// A live query a page has open, as it was last answered.
struct Open {
    query: Prepared,
    request: u64,
    last: Value,
}

impl Open {
    fn new(request: u64, text: &str, values: Value) -> Open {
        let query = Prepared::new(text);
        let request = open(request, query.request(&values.to_string()));
        Open {
            query,
            request,
            last: Value::Null,
        }
    }

    /// Takes the answers that came since last asked; whether any did.
    fn again(&mut self) -> bool {
        match items(self.request).pop() {
            Some(item) => {
                self.last = self.query.read(&item.answer);
                true
            }
            None => false,
        }
    }

    /// The answer's data: it has no errors.
    fn data(&self) -> &Value {
        assert_eq!(self.last["errors"], Value::Null, "{}", self.last);
        &self.last["data"]
    }

    /// `tokenWords`: each token with its display name and description.
    fn words(&self) -> Vec<(u64, String, String)> {
        self.data()["tokenWords"]
            .as_array()
            .unwrap_or_else(|| panic!("words: {}", self.last))
            .iter()
            .map(|words| {
                (
                    words["token"].as_u64().unwrap(),
                    text(&words["displayName"]),
                    text(&words["description"]),
                )
            })
            .collect()
    }

    /// `coins`: one token's coin.
    fn coin(&self, token: u64) -> Value {
        self.data()["coins"]
            .as_array()
            .unwrap_or_else(|| panic!("coins: {}", self.last))
            .iter()
            .find(|coin| coin["token"] == token)
            .unwrap_or_else(|| panic!("a coin of token {token}: {}", self.last))
            .clone()
    }

    /// `groups`: the name of each row held for the person, by its kind.
    fn held_for_you(&self) -> Vec<(u64, String)> {
        self.data()["groups"]["heldForYou"]["rows"]
            .as_array()
            .unwrap_or_else(|| panic!("groups: {}", self.last))
            .iter()
            .map(|row| (row["address"]["kind"].as_u64().unwrap(), text(&row["name"])))
            .collect()
    }
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("a text: {value}"))
        .to_string()
}

/// Bytes as an answer says them.
fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("bytes: {value}"))
        .iter()
        .map(|byte| byte.as_u64().unwrap() as u8)
        .collect()
}

/// The words of every token of [`ALL`] where nothing is shown of any.
fn no_words() -> Vec<(u64, String, String)> {
    ALL.iter()
        .map(|token| (u64::from(*token), String::new(), String::new()))
        .collect()
}

/// THE FILES THE WALLET ASKED THE FILES APP'S PLUGIN FOR since this was
/// last asked, each by its content id; each is answered with the file of
/// `known` that has that id, or with none. The ids asked.
fn files(known: &[&[u8]]) -> Vec<Vec<u8>> {
    let mut asked = Vec::new();
    loop {
        let reads = asked_of_apps("app_read_id");
        if reads.is_empty() {
            return asked;
        }
        for e in reads {
            assert_eq!(e.to, "ipfs", "the Files app's plugin and no other: {e:?}");
            let (id, _most): ([u8; 36], u32) =
                psio::from_pssz(&e.body).expect("a content id and the most bytes");
            let file = known
                .iter()
                .find(|bytes| id_of(bytes).0 == id)
                .map(|bytes| bytes.to_vec());
            reply(e.request, OK, psio::to_pssz(&file));
            asked.push(id.to_vec());
        }
    }
}

/// Something of the chain changed: every open query is evaluated again.
fn a_change(node: &Node) -> Vec<String> {
    tokens_client_plugin::live::announce(true);
    settle();
    node.answers()
}

/// No plugin but the Files app's was asked anything since the test began
/// (and of it, only files): nobody's code is run to show a token.
fn nobody_else_was_asked() {
    for method in ["coin", "account_kinds", "card", "live"] {
        assert_eq!(
            asked_of_apps(method).len(),
            0,
            "{method} was asked of an app's plugin"
        );
    }
}

/// The accounts' names in the order of their NUMBERS, as a display read
/// lists them.
fn by_number(names: &[&str]) -> String {
    let mut names = names.to_vec();
    names.sort_by_key(|name| account(name));
    names
        .iter()
        .map(|name| format!(r#""{name}""#))
        .collect::<Vec<_>>()
        .join(",")
}

/// WHOSE WORDS ARE READ, IN HOW MANY REQUESTS, AND HOW OFTEN. The faults
/// this catches: what an issuer said read of a token the person neither
/// accepted nor issues (a bond psi keeps for her, what bob keeps for
/// her: somebody who puts a row in a person's list would have words of
/// their choosing shown in it), or of a number that is no token's; one
/// request for each token; a list that waits for the words; the words
/// read again with every change of the chain, or by a second page; an
/// issuer's plugin asked for anything.
#[test]
fn what_an_issuer_said_is_read_once_together_and_only_of_a_token_the_person_accepted_or_issues() {
    started();
    let node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": ALL }));
    // (3 is in none of her rows: its details are read first.)
    let asked = node.pending();
    // At once, with no word: nothing waited for what an issuer said.
    assert!(words.again(), "the words are answered at once");
    assert_eq!(words.words(), no_words());
    // ONE request for all of them, and of no other token.
    assert_eq!(
        asked.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(),
        ["query { tokensDisplay(ids: [1,2,3,4,6]) { displayName description rim halves { a b } } }"],
        "not the bond psi keeps for her (5), not what bob keeps for her (9), not a number that is no token's (99)"
    );
    reply(asked[0].0, OK, token_answer(&node.members(&asked[0].1)));
    assert!(words.again(), "the open query is answered by itself");
    assert_eq!(
        words.words(),
        [
            (1, "Psi".to_string(), "The network's token".to_string()),
            (5, String::new(), String::new()),
            (2, String::new(), String::new()),
            (
                4,
                "Tin and psi".to_string(),
                "A share of the pool".to_string()
            ),
            (6, String::new(), String::new()),
            (9, String::new(), String::new()),
            (3, "Alice's own".to_string(), String::new()),
            (99, String::new(), String::new()),
        ]
    );
    assert!(!words.again(), "and once");

    // NOT AGAIN: not with a change of the chain, not for a second page,
    // not for the token of which nothing is said (2).
    assert_eq!(a_change(&node), Vec::<String>::new());
    let mut second = Open::new(8, WORDS, json!({ "tokens": [2, 1] }));
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(second.again());
    assert_eq!(
        second.words(),
        [
            (2, String::new(), String::new()),
            (1, "Psi".to_string(), "The network's token".to_string()),
        ]
    );
    nobody_else_was_asked();
    assert_eq!(asked_of_apps("app_read_id").len(), 0, "words are no file");
}

/// The marks that turn the direction of writing (the conductor's list
/// for the wallet's reading of the display data): written out here, not
/// taken from the code under test.
const TURNS: [char; 12] = [
    '\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Characters that draw nothing: Unicode's default-ignorable code points
/// that are not among [`TURNS`], and the blank Braille pattern. Written
/// out here, each range by its two ends.
const UNDRAWN: [(u32, u32); 19] = [
    (0x00AD, 0x00AD),
    (0x034F, 0x034F),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x200B, 0x200D),
    (0x2060, 0x2065),
    (0x206A, 0x206F),
    (0x2800, 0x2800),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0),
    (0xFFF0, 0xFFF8),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0000, 0xE0FFF),
    // (Two of the commonest, once more by themselves: the zero-width
    // space and the zero-width joiner.)
    (0x200B, 0x200B),
    (0x200D, 0x200D),
];

/// Every character of [`UNDRAWN`].
fn undrawn() -> Vec<char> {
    UNDRAWN
        .iter()
        .flat_map(|(first, last)| *first..=*last)
        .map(|code| char::from_u32(code).expect("a character"))
        .collect()
}

/// The ends of each range of [`UNDRAWN`], and one inside the longest.
fn some_undrawn() -> Vec<char> {
    let mut some: Vec<char> = UNDRAWN
        .iter()
        .flat_map(|(first, last)| [*first, *last])
        .chain([0x200C, 0xE0041])
        .map(|code| char::from_u32(code).unwrap())
        .collect();
    some.dedup();
    some
}

/// THE RULE ITSELF, for every character of both classes and each of the
/// four kinds of text: the character is not in what is shown, wherever
/// it stood, and what is left is shown. The faults this catches: a
/// character of either class left out of the rule; one of the four
/// texts not held to it; a text dropped whole for a character that is
/// only to be taken out.
#[test]
fn every_character_that_turns_the_writing_or_draws_nothing_is_taken_out_of_each_text() {
    let rules: [(&str, fn(&str) -> String); 4] = [
        ("display name", words::display_name),
        ("description", words::description),
        ("rim", words::rim),
        ("kind name", words::kind_name),
    ];
    for c in TURNS.into_iter().chain(undrawn()) {
        assert!(
            words::turns(c) != words::undrawn(c),
            "U+{:04X} is of one class",
            c as u32
        );
        for (which, shown) in rules {
            for written in [
                format!("{c}ab"),
                format!("a{c}b"),
                format!("ab{c}"),
                format!("{c}a{c}b{c}"),
            ] {
                assert_eq!(shown(&written), "ab", "U+{:04X} in a {which}", c as u32);
            }
            // (Nothing but such characters: nothing is shown.)
            assert_eq!(shown(&format!("{c}{c}")), "", "U+{:04X} alone", c as u32);
        }
    }
    // A space that what was taken out leaves at either end goes too (a
    // name stands close in its quotes), and nothing but spaces and such
    // characters is nothing.
    for (which, shown) in rules {
        assert_eq!(shown("\u{202E} a b \u{200B}"), "a b", "{which}");
        assert_eq!(shown(" \u{2066} "), "", "{which}");
    }
    // What is none of them stays: letters of any script, a space inside.
    for kept in ["psi", "Ψ coin", "пси", "プサイ", "a b"] {
        assert_eq!(words::display_name(kept), kept);
    }
    for c in "abc Ψ中".chars() {
        assert!(!words::turns(c) && !words::undrawn(c));
    }
}

/// A TEXT OVER ITS BOUND, OR OF MORE THAN A LINE, IS NOT WHAT THE
/// SERVICE KEEPS: nothing of it is shown, whatever the node answered.
/// The faults this catches: a node (or an older service) that answers a
/// longer text has it shown; a text cut to its bound, which would show
/// the beginning of something else as if it were the whole; a name of
/// two lines pushing the wallet's own text down.
#[test]
fn a_text_over_its_bound_or_of_more_than_a_line_is_not_shown_at_all() {
    // (Each at its bound: shown whole.)
    assert_eq!(words::display_name(&"n".repeat(32)), "n".repeat(32));
    assert_eq!(words::rim(&"r".repeat(16)), "r".repeat(16));
    assert_eq!(words::kind_name(&"k".repeat(24)), "k".repeat(24));
    assert_eq!(words::description(&"d".repeat(60)), "d".repeat(60));
    // (60 characters of four bytes each: within both bounds.)
    assert_eq!(words::description(&"𝒜".repeat(60)), "𝒜".repeat(60));
    // One over: nothing.
    assert_eq!(words::display_name(&"n".repeat(33)), "");
    assert_eq!(words::rim(&"r".repeat(17)), "");
    assert_eq!(words::kind_name(&"k".repeat(25)), "");
    assert_eq!(words::description(&"d".repeat(61)), "");
    // (Bytes, not characters, for the three: eleven of three bytes.)
    assert_eq!(words::display_name(&"中".repeat(11)), "");
    // More than a line: nothing.
    for broken in [
        "a\nb",
        "a\rb",
        "a\tb",
        "a\u{0}b",
        "a\u{85}b",
        "a\u{2028}b",
        "a\u{2029}b",
        "a\u{7f}b",
    ] {
        for shown in [
            words::display_name,
            words::description,
            words::rim,
            words::kind_name,
        ] {
            assert_eq!(shown(broken), "", "{broken:?}");
        }
    }
}

/// THE WALLET'S BOUNDS ARE THE SERVICE'S, and so is its one line. The
/// fault this catches: one of the two changed without the other (the
/// plugin's interface crate does not link the service's core, so the
/// figures are written twice).
#[test]
fn the_wallets_bounds_of_a_registered_text_are_the_services() {
    assert_eq!(words::MAX_DISPLAY_NAME, tokens_core::MAX_DISPLAY_NAME);
    assert_eq!(
        words::MAX_DESCRIPTION_CHARS,
        tokens_core::MAX_DESCRIPTION_CHARS
    );
    assert_eq!(words::MAX_DESCRIPTION, tokens_core::MAX_DESCRIPTION);
    assert_eq!(words::MAX_RIM, tokens_core::MAX_RIM);
    assert_eq!(words::MAX_KIND_NAME, tokens_core::MAX_KIND_NAME);
    for text in [
        "one line",
        "a\nb",
        "a\u{2028}b",
        "a\u{9f}b",
        "a\u{200b}b",
        "tab\there",
    ] {
        assert_eq!(
            words::one_line(text),
            tokens_core::one_line(text),
            "{text:?}"
        );
    }
}

/// A scenario for the two classes of character: one token of carol's
/// for each character (100, 101, ...), each ACCEPTED, and the exchange
/// keeping psi for alice in one kind of account for each (16, 17, ...).
struct Classes {
    node: Node,
    tokens: Vec<u32>,
    subscription: u64,
}

fn classes(characters: &[char]) -> Classes {
    assert!(characters.len() <= 60, "one query's worth of tokens");
    let subscription = start();
    let mut rows = vec![row(
        "alice",
        "alice",
        0,
        1,
        Some(&token(1, "psi", "psi", None)),
    )];
    let mut node = Node::default();
    let mut held = vec![row("alice", "alice", 0, 1, None)];
    let mut tokens = Vec::new();
    for (i, c) in characters.iter().enumerate() {
        let id = 100 + i as u32;
        let kind = 16 + i as u8;
        tokens.push(id);
        rows.push(row(
            "alice",
            "alice",
            0,
            id,
            Some(&token(id, "carol", &format!("t{i}"), None)),
        ));
        // (The character at the front, inside and at the end.)
        node.said.insert(
            id,
            said(
                &format!("{c}Ps{c}i{c}"),
                &format!("{c}Of {c}carol{c}"),
                &format!("{c}MM{c}XX{c}"),
                None,
            ),
        );
        node.kinds
            .push(("exchange", kind, format!("{c}Trad{c}ing{c}")));
        held.push(row("exchange", "alice", kind, 1, None));
    }
    node.rows = Some(lists(&held, &[]));
    answer_with(
        subscription,
        40,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(&rows, &[])),
    );
    Classes {
        node,
        tokens,
        subscription,
    }
}

/// What reaches a view of the texts of [`classes`], and after a trustee
/// named its kinds again by an EVENT with the same characters in it:
/// every display name, description, rim and name of a kind, with the
/// character gone from each.
fn shown_without(characters: &[char]) {
    let Classes {
        node,
        tokens,
        subscription,
    } = classes(characters);
    let mut words = Open::new(7, WORDS, json!({ "tokens": tokens }));
    let mut coins = Open::new(8, COINS, json!({ "tokens": tokens }));
    let mut groups = Open::new(9, GROUPS, json!({ "token": 1, "rows": 0 }));
    node.answers();
    assert!(words.again() && coins.again() && groups.again());
    for (i, token) in tokens.iter().enumerate() {
        let c = characters[i] as u32;
        assert_eq!(
            words.words()[i],
            (u64::from(*token), "Psi".to_string(), "Of carol".to_string()),
            "U+{c:04X} in a display name and a description"
        );
        assert_eq!(
            coins.coin(u64::from(*token))["rim"],
            "MMXX",
            "U+{c:04X} on a rim"
        );
    }
    let kinds: Vec<(u64, String)> = (0..characters.len() as u64)
        .map(|i| (16 + i, "Trading".to_string()))
        .collect();
    assert_eq!(
        groups.held_for_you(),
        kinds,
        "the names of the kinds, as the node answered them"
    );

    // The same characters, in names an EVENT carries: the event is not
    // believed more than the node.
    block(
        subscription,
        41,
        characters
            .iter()
            .enumerate()
            .map(|(i, c)| Event::KindNamed {
                trustee: account("exchange"),
                kind: 16 + i as u8,
                name: format!("{c}Sw{c}ap{c}"),
            })
            .collect(),
    );
    node.answers();
    assert!(groups.again(), "the names an event carried are shown");
    let kinds: Vec<(u64, String)> = (0..characters.len() as u64)
        .map(|i| (16 + i, "Swap".to_string()))
        .collect();
    assert_eq!(
        groups.held_for_you(),
        kinds,
        "the names of the kinds, as an event said them"
    );
}

/// CLASS ONE, THE MARKS THAT TURN THE DIRECTION OF WRITING, in what
/// reaches a view: each of them (U+061C, U+200E, U+200F, U+202A to
/// U+202E, U+2066 to U+2069) in a display name, a description, the words
/// on a rim and a trustee's name of a kind, as the node answers them and
/// as an event carries them. The fault this catches: one of them shown
/// beside a token's unique name or a trustee's account, where it would
/// re-order the wallet's own text (the unique name included); the rule
/// held where the node is read and not where an event is folded, or the
/// other way round.
#[test]
fn a_mark_that_turns_the_direction_of_writing_never_reaches_a_view() {
    shown_without(&TURNS);
}

/// CLASS TWO, CHARACTERS THAT DRAW NOTHING (the zero-width ones, U+FEFF,
/// the fillers, the variation selectors, the tags), the same way: the
/// ends of every range, in each of the four texts, from the node and
/// from an event. The fault this catches: a name that looks like
/// another's while being other bytes, or that looks empty, shown beside
/// a unique name.
#[test]
fn a_character_that_draws_nothing_never_reaches_a_view() {
    shown_without(&some_undrawn());
}

/// A TEXT THE SERVICE WOULD NOT KEEP, in what reaches a view: a display
/// name over its bound and a description of two lines are not shown,
/// and the token's other words are (each text is judged by itself). A
/// name of a kind over its bound, from the node and from an event: the
/// holding is as one of a kind nobody named.
#[test]
fn a_registered_text_the_service_would_not_keep_does_not_reach_a_view() {
    let Classes {
        mut node,
        tokens,
        subscription,
    } = classes(&['x', 'y']);
    node.said
        .insert(100, said(&"n".repeat(33), "What it is", "MMXXVI", None));
    node.said
        .insert(101, said("Tin", "two\nlines", &"r".repeat(17), None));
    node.kinds = vec![
        ("exchange", 16, "k".repeat(25)),
        ("exchange", 17, "Trading".to_string()),
    ];
    let mut words = Open::new(7, WORDS, json!({ "tokens": tokens }));
    let mut coins = Open::new(8, COINS, json!({ "tokens": tokens }));
    let mut groups = Open::new(9, GROUPS, json!({ "token": 1, "rows": 0 }));
    node.answers();
    assert!(words.again() && coins.again() && groups.again());
    assert_eq!(
        words.words(),
        [
            (100, String::new(), "What it is".to_string()),
            (101, "Tin".to_string(), String::new()),
        ]
    );
    assert_eq!(coins.coin(100)["rim"], "MMXXVI");
    assert_eq!(coins.coin(101)["rim"], "");
    assert_eq!(
        groups.held_for_you(),
        [(16, String::new()), (17, "Trading".to_string())]
    );
    block(
        subscription,
        41,
        vec![Event::KindNamed {
            trustee: account("exchange"),
            kind: 17,
            name: "a\u{2028}b".to_string(),
        }],
    );
    node.answers();
    assert!(groups.again());
    assert_eq!(
        groups.held_for_you(),
        [(16, String::new()), (17, String::new())],
        "a name an event carried that is not one line names nothing"
    );
}

/// A COIN'S BACK IS ITS ISSUER'S REGISTERED MARK AND ITS RIM THE WORDS
/// ITS ISSUER REGISTERED: both data of the token service, the mark's
/// file read as a token's picture is (from the Files app's plugin, by
/// its content id, once for all of an issuer's tokens, held to its id
/// and to the allow list). The faults this catches: the mark or the
/// rim read of a token the person neither accepted nor issues (the bond
/// psi keeps for her has psi's mark registered and a rim; bob's points
/// have bob's); a mark asked for once for each token of an issuer; one
/// request of the node for the words and another for the marks; a mark
/// that is no drawing not offered to a view as an image of the store.
#[test]
fn a_coins_back_is_its_issuers_mark_and_its_rim_its_issuers_words() {
    started();
    let node = registered();
    let mut coins = Open::new(7, COINS, json!({ "tokens": ALL }));
    let asked = node.pending();
    assert!(coins.again(), "the coins are answered at once");
    for token in ALL {
        let coin = coins.coin(u64::from(token));
        assert_eq!(
            (
                text(&coin["rim"]),
                text(&coin["backSvg"]),
                bytes(&coin["backImage"])
            ),
            (String::new(), String::new(), Vec::new()),
            "nothing waited for what is registered"
        );
        assert_eq!(coin["halves"], json!([]));
    }
    // ONE request: the words of the tokens and the marks of their
    // issuers together; of the tokens she accepted or issues and their
    // issuers (psi, carol, herself), and of nobody else (not bob).
    assert_eq!(
        asked.iter().map(|(_, text)| text.clone()).collect::<Vec<_>>(),
        [format!(
            "query {{ tokensDisplay(ids: [1,2,3,4,6]) {{ displayName description rim halves {{ a b }} }} marks(issuers: [{}]) }}",
            by_number(&["psi", "carol", "alice"])
        )]
    );
    reply(asked[0].0, OK, token_answer(&node.members(&asked[0].1)));
    // (What a half's token is called is read where the wallet has not
    // its details; both of 4's are in her rows.)
    assert_eq!(node.answers(), Vec::<String>::new());
    let psi_mark = drawing_of("ps1");
    let fronts = [drawing_of("111"), drawing_of("222")];
    let mut read = files(&[
        psi_mark.as_bytes(),
        PNG,
        fronts[0].as_bytes(),
        fronts[1].as_bytes(),
    ]);
    read.sort();
    let mut expected = vec![
        id_of(psi_mark.as_bytes()).0,
        id_of(PNG).0,
        id_of(fronts[0].as_bytes()).0,
        id_of(fronts[1].as_bytes()).0,
    ];
    expected.sort();
    assert_eq!(
        read, expected,
        "each file once: psi's mark, carol's (once for her three tokens), and the two pictures; not bob's mark"
    );
    assert!(coins.again());
    // psi's coin: its picture, and psi's mark on the back.
    let psi = coins.coin(1);
    assert_eq!(text(&psi["svg"]), drawing_of("111"));
    assert_eq!(text(&psi["backSvg"]), psi_mark);
    assert_eq!(bytes(&psi["backImage"]), Vec::<u8>::new());
    // carol's: her mark is a png, which a view shows from the store by
    // the id it is told here.
    for token in [2, 4, 6] {
        let coin = coins.coin(token);
        assert_eq!(text(&coin["backSvg"]), "");
        assert_eq!(bytes(&coin["backImage"]), id_of(PNG).0, "token {token}");
    }
    // What she issues: the words she registered for the rim; no mark.
    let own = coins.coin(3);
    assert_eq!(text(&own["rim"]), "MMXXVI");
    assert_eq!(
        (text(&own["backSvg"]), bytes(&own["backImage"])),
        (String::new(), Vec::new())
    );
    // NOTHING of the bond psi keeps for her, though psi's mark is held
    // and a rim is registered for it; nothing of bob's points.
    for token in [5, 9, 99] {
        let coin = coins.coin(token);
        assert_eq!(
            (
                text(&coin["rim"]),
                text(&coin["backSvg"]),
                bytes(&coin["backImage"])
            ),
            (String::new(), String::new(), Vec::new()),
            "token {token}"
        );
    }
    // Not again with a change of the chain: not of the node, not a file.
    assert_eq!(a_change(&node), Vec::<String>::new());
    assert_eq!(files(&[]), Vec::<Vec<u8>>::new());
    nobody_else_was_asked();
}

/// THE TWO TOKENS A TOKEN STANDS FOR are on its coin by their own
/// registered pictures and their unique names; AND A TOKEN ONE OF WHOSE
/// HALVES WAS SWEPT (its record removed after the halves were said) IS
/// SHOWN WITHOUT HALVES, AND NOTHING FAILS. The faults this catches: the
/// coins of a whole list failing, or never answered, for one token whose
/// half is no token any more; a half shown by its issuer's display name
/// (it is the unique name that says which token it is); halves that
/// name the token itself, or no token, drawn.
#[test]
fn a_token_whose_half_was_swept_is_shown_without_its_halves_and_nothing_fails() {
    started();
    let mut node = registered();
    // 6 `carol.gone` stands for psi and for 77, which there is not (any
    // more). 2 `carol.tin` is said to stand for itself and psi: no
    // halves. 3 for 1 and 0: none.
    node.said.insert(6, said("", "", "", Some((1, 77))));
    node.said.insert(2, said("", "", "", Some((2, 1))));
    node.said.insert(3, said("", "", "", Some((1, 0))));
    let mut coins = Open::new(7, COINS, json!({ "tokens": ALL }));
    node.answers();
    let fronts = [drawing_of("111"), drawing_of("222")];
    files(&[fronts[0].as_bytes(), fronts[1].as_bytes()]);
    node.answers();
    assert!(coins.again());
    // The pool's share: psi and tin, in its issuer's order, each by its
    // unique name and its own picture.
    let halves = coins.coin(4)["halves"].clone();
    assert_eq!(
        halves
            .as_array()
            .unwrap()
            .iter()
            .map(|half| (
                half["token"].as_u64().unwrap(),
                text(&half["name"]),
                text(&half["svg"])
            ))
            .collect::<Vec<_>>(),
        [
            (1, "psi".to_string(), drawing_of("111")),
            (2, "carol.tin".to_string(), drawing_of("222")),
        ]
    );
    // THE SWEPT HALF: no halves, and every coin of the list is there,
    // with no error anywhere in the answer (`data` holds it to that).
    assert_eq!(coins.coin(6)["halves"], json!([]));
    assert_eq!(coins.coin(2)["halves"], json!([]), "itself is no half");
    assert_eq!(coins.coin(3)["halves"], json!([]), "0 is no token");
    let read = details_read();
    assert!(
        read.contains(&77) && !read.contains(&0),
        "what may be a token is asked for, and 0 is not: {read:?}"
    );
    assert_eq!(coins.data()["coins"].as_array().unwrap().len(), ALL.len());
    assert_eq!(text(&coins.coin(1)["svg"]), drawing_of("111"));
}

/// THE SERVICE'S EVENTS KEEP IT CURRENT, AND NOTHING IS READ AGAIN, with
/// the one exception the service made: `Described` names the token and
/// none of the words, so that token's words are asked once more, and
/// only that token's. The faults this catches: the node asked again for
/// what an event carried (a mark set or removed, halves said or taken
/// back, a removed record); an event about a token or an issuer nothing
/// is held of causing a read; `Described` reading every token again, or
/// none; an open list not answered again by itself.
#[test]
fn the_services_events_keep_it_current_and_only_described_is_read_again() {
    let subscription = started();
    let mut node = registered();
    let mut coins = Open::new(7, COINS, json!({ "tokens": ALL }));
    let mut words = Open::new(8, WORDS, json!({ "tokens": ALL }));
    assert_eq!(node.answers().len(), 1, "one request for both pages");
    let psi_mark = drawing_of("ps1");
    let new_mark = drawing_of("ca2");
    let fronts = [drawing_of("111"), drawing_of("222")];
    let known: [&[u8]; 5] = [
        psi_mark.as_bytes(),
        PNG,
        fronts[0].as_bytes(),
        fronts[1].as_bytes(),
        new_mark.as_bytes(),
    ];
    files(&known);
    assert!(coins.again() && words.again());
    assert_eq!(bytes(&coins.coin(2)["backImage"]), id_of(PNG).0);

    // carol sets another mark: the event carries its id. The file is
    // read (it was never read), the node is not asked.
    let handle: [u8; 36] = id_of(new_mark.as_bytes()).0.try_into().unwrap();
    block(
        subscription,
        41,
        vec![Event::MarkSet {
            issuer: account("carol"),
            handle,
        }],
    );
    assert_eq!(node.answers(), Vec::<String>::new(), "the event said it");
    assert_eq!(files(&known), [id_of(new_mark.as_bytes()).0]);
    assert!(coins.again(), "the open coins are answered by themselves");
    for token in [2, 4, 6] {
        assert_eq!(text(&coins.coin(token)["backSvg"]), new_mark);
        assert_eq!(bytes(&coins.coin(token)["backImage"]), Vec::<u8>::new());
    }
    // psi removes its mark.
    block(
        subscription,
        42,
        vec![Event::MarkRemoved {
            issuer: account("psi"),
        }],
    );
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(coins.again());
    assert_eq!(text(&coins.coin(1)["backSvg"]), "");
    // The pool's share stands for nothing any more; tin now stands for
    // psi and the pool's share.
    block(
        subscription,
        43,
        vec![
            Event::HalvesSet {
                token: 4,
                a: 0,
                b: 0,
            },
            Event::HalvesSet {
                token: 2,
                a: 1,
                b: 4,
            },
        ],
    );
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(coins.again());
    assert_eq!(coins.coin(4)["halves"], json!([]));
    assert!(
        !details_read().contains(&0),
        "0 and 0 say that there are no halves: no token 0 is asked for"
    );
    assert_eq!(
        coins.coin(2)["halves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|half| half["token"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 4]
    );
    // Events about what nothing is held of (the bond, bob's points and
    // bob, a token never seen): no read, nothing answered again.
    block(
        subscription,
        44,
        vec![
            Event::Described { token: 5 },
            Event::Described { token: 9 },
            Event::Described { token: 500 },
            Event::HalvesSet {
                token: 9,
                a: 1,
                b: 2,
            },
            Event::MarkRemoved {
                issuer: account("bob"),
            },
        ],
    );
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(!coins.again() && !words.again());

    // `Described`: the issuer of psi describes it anew. That token's
    // words are asked again, once, and no other's.
    node.said
        .insert(1, said("Psi coin", "Of the network", "", None));
    block(subscription, 45, vec![Event::Described { token: 1 }]);
    assert_eq!(
        node.answers(),
        ["query { tokensDisplay(ids: [1]) { displayName description rim halves { a b } } }"]
    );
    assert!(words.again());
    assert_eq!(
        words.words()[0],
        (1, "Psi coin".to_string(), "Of the network".to_string())
    );
    // The record of what she issues is removed: its words go with it.
    assert_eq!(words.words()[6].1, "Alice's own");
    block(subscription, 46, vec![Event::TokenRemoved { token: 3 }]);
    node.tokens.remove(&3);
    node.answers();
    assert!(words.again());
    assert_eq!(words.words()[6], (3, String::new(), String::new()));
    nobody_else_was_asked();
}

/// WHICH BLOCK AN ANSWER IS OF: the node's answer says its block, and an
/// event of that block or an earlier one is of what the answer already
/// saw. The faults this catches: a mark the node answered at block 50
/// taken away by the removal of an OLDER mark in block 45, which the
/// subscription brings afterwards (the coin's back would be gone until
/// the plugin starts again); `Described` of a block the answer already
/// saw read once more.
#[test]
fn an_event_of_a_block_the_answer_already_saw_changes_nothing() {
    host_stamps();
    let subscription = started();
    let node = registered();
    let psi_mark = drawing_of("ps1");
    let front = drawing_of("111");
    let mut coins = Open::new(7, COINS, json!({ "tokens": [1] }));
    let asked = reads();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].2, None, "a read that names no block");
    // The node is AHEAD of what the subscription brought (40): its
    // answer is of block 50.
    reply(asked[0].0, OK, stamped(&node.members(&asked[0].1), 50));
    files(&[psi_mark.as_bytes(), front.as_bytes()]);
    assert!(coins.again());
    assert_eq!(text(&coins.coin(1)["backSvg"]), psi_mark);

    // The blocks up to 50 arrive: what they say, the answer saw.
    for at in [45, 50] {
        block(
            subscription,
            at,
            vec![
                Event::MarkRemoved {
                    issuer: account("psi"),
                },
                Event::Described { token: 1 },
            ],
        );
        assert_eq!(reads(), vec![], "nothing is read again for block {at}");
        coins.again();
        assert_eq!(
            text(&coins.coin(1)["backSvg"]),
            psi_mark,
            "the mark of block 50 stands after block {at}"
        );
    }
    // A later block is news.
    block(
        subscription,
        51,
        vec![
            Event::MarkRemoved {
                issuer: account("psi"),
            },
            Event::Described { token: 1 },
        ],
    );
    let asked = reads();
    assert_eq!(
        asked
            .iter()
            .map(|(_, text, _)| text.as_str())
            .collect::<Vec<_>>(),
        ["query { tokensDisplay(ids: [1]) { displayName description rim halves { a b } } }"]
    );
    reply(asked[0].0, OK, stamped(&node.members(&asked[0].1), 51));
    assert!(coins.again());
    assert_eq!(text(&coins.coin(1)["backSvg"]), "");
}

/// A HOLDING IS CALLED WHAT ITS TRUSTEE REGISTERED FOR ITS KIND, and the
/// type's number is in no name. The names are asked of the node once,
/// together, before the rows are worded; an event renames an open page's
/// rows with no question of the names. The faults this catches: a
/// holding called "Holding · type 16"; the names asked for with every
/// read of the rows; the rows read of the node twice to be worded once;
/// a name the exchange registered shown on another trustee's account of
/// the same kind; a kind named by an event not shown until the page is
/// opened again.
#[test]
fn a_holding_is_called_what_its_trustee_registered_and_an_event_renames_it() {
    let subscription = start();
    answer_with(
        subscription,
        40,
        &format!(
            r#"{{"data":{{{},"tokens":[]}}}}"#,
            lists(
                &[row(
                    "alice",
                    "alice",
                    0,
                    1,
                    Some(&token(1, "psi", "psi", None))
                )],
                &[]
            )
        ),
    );
    let mut node = Node::default();
    node.rows = Some(lists(
        &[
            row("alice", "alice", 0, 1, None),
            row("exchange", "alice", 16, 1, None),
            row("exchange", "alice", 17, 1, None),
            row("bob", "alice", 16, 1, None),
            // (A sub-account of her own, which she named: nobody's name
            // of a kind of account is asked for it.)
            row("alice", "alice", 16, 1, None).replace(r#""tag":"0""#, r#""tag":"7""#),
        ],
        &[],
    ));
    node.kinds = vec![("exchange", 16, "Trading balance".to_string())];
    let mut groups = Open::new(7, GROUPS, json!({ "token": 1, "rows": 0 }));
    let names = node.answers();
    assert_eq!(
        names,
        [format!(
            "query {{ kindNames(trustees: [{}]) {{ trustee kind name }} }}",
            by_number(&["exchange", "bob"])
        )],
        "one request, for the trustees of the rows"
    );
    assert_eq!(rows_read(), 1, "the rows are read once to be worded once");
    assert!(groups.again());
    let held = |groups: &Open| -> Vec<(String, u64, String)> {
        groups.data()["groups"]["heldForYou"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    text(&row["party"]),
                    row["address"]["kind"].as_u64().unwrap(),
                    text(&row["name"]),
                )
            })
            .collect()
    };
    assert_eq!(
        held(&groups),
        [
            // (bob's kind 16 is not the exchange's, and the exchange
            // named nothing for its kind 17: the party alone says it.)
            ("bob".to_string(), 16, String::new()),
            ("exchange".to_string(), 16, "Trading balance".to_string()),
            ("exchange".to_string(), 17, String::new()),
        ]
    );
    assert!(
        !groups.last.to_string().contains("type 1"),
        "no type's number in any word: {}",
        groups.last
    );

    // The rows change (a block with an event of hers): they are read
    // again, as before; THE NAMES ARE NOT ASKED AGAIN.
    assert_eq!(a_change(&node), Vec::<String>::new());
    assert_eq!(rows_read(), 2);

    // The exchange names its kind 17, and bob his kind 16: the open page
    // is answered again with both, and nobody is asked for a name.
    block(
        subscription,
        41,
        vec![
            Event::KindNamed {
                trustee: account("exchange"),
                kind: 17,
                name: "Margin".to_string(),
            },
            Event::KindNamed {
                trustee: account("bob"),
                kind: 16,
                name: "bob's jar".to_string(),
            },
            // (Somebody whose names nothing is held of: passed over.)
            Event::KindNamed {
                trustee: account("carol"),
                kind: 16,
                name: "carol's".to_string(),
            },
        ],
    );
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(groups.again(), "the open page is answered by itself");
    assert_eq!(
        held(&groups)
            .into_iter()
            .map(|(_, _, name)| name)
            .collect::<Vec<_>>(),
        ["bob's jar", "Trading balance", "Margin"]
    );
    // An empty name takes a name back.
    block(
        subscription,
        42,
        vec![Event::KindNamed {
            trustee: account("exchange"),
            kind: 16,
            name: String::new(),
        }],
    );
    assert_eq!(node.answers(), Vec::<String>::new());
    assert!(groups.again());
    assert_eq!(
        held(&groups)
            .into_iter()
            .map(|(_, _, name)| name)
            .collect::<Vec<_>>(),
        ["bob's jar", "", "Margin"]
    );
    nobody_else_was_asked();
}

/// A KIND NAMED WHILE ITS TRUSTEE'S NAMES ARE BEING READ: the rows are
/// worded with the answer that was on its way, the names are read once
/// more, and the open page is answered again with what they are now.
/// The fault this catches: a name registered in that moment not shown
/// until the page is opened again (the answer on its way was of before,
/// the event went by, and the rows are worded only when they are read).
#[test]
fn a_kind_named_while_its_names_are_being_read_is_shown_when_they_are_read_again() {
    let subscription = started();
    let mut node = Node::default();
    node.rows = Some(lists(
        &[
            row("alice", "alice", 0, 1, None),
            row("exchange", "alice", 16, 1, None),
        ],
        &[],
    ));
    let mut groups = Open::new(7, GROUPS, json!({ "token": 1, "rows": 0 }));
    let asked = node.pending();
    assert_eq!(asked.len(), 1, "{asked:?}");
    // The node's answer is made (no name); the exchange names its kind,
    // and the block that says so is here before that answer.
    let old = token_answer(&node.members(&asked[0].1));
    node.kinds = vec![("exchange", 16, "Trading balance".to_string())];
    block(
        subscription,
        41,
        vec![Event::KindNamed {
            trustee: account("exchange"),
            kind: 16,
            name: "Trading balance".to_string(),
        }],
    );
    reply(asked[0].0, OK, old);
    assert_eq!(
        node.answers(),
        [format!(
            "query {{ kindNames(trustees: [{}]) {{ trustee kind name }} }}",
            by_number(&["exchange"])
        )],
        "once more"
    );
    assert!(groups.again());
    assert_eq!(groups.held_for_you(), [(16, "Trading balance".to_string())]);
    assert_eq!(a_change(&node), Vec::<String>::new(), "and not again");
}

/// A READ THAT FAILS IS NOT TRIED BECAUSE TIME PASSED, and not in a
/// loop: what it asked for is asked again when a view next selects it.
/// The faults this catches: a node that refuses asked again and again
/// with nothing changed; a failed read never asked again, so that the
/// words are not shown until the plugin starts again; a failure of the
/// display data failing the list it would have decorated.
#[test]
fn a_display_read_that_fails_is_asked_again_only_when_it_is_next_shown() {
    let subscription = started();
    let mut node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": [1, 4] }));
    let asked = node.pending();
    assert_eq!(asked.len(), 1);
    reply(
        asked[0].0,
        ERROR,
        psio::to_pssz(&"refused: not now".to_string()),
    );
    assert_eq!(node.pending(), vec![], "it is not tried again by itself");
    assert!(words.again());
    assert_eq!(
        words.words(),
        [
            (1, String::new(), String::new()),
            (4, String::new(), String::new())
        ],
        "the list is there, without the words"
    );
    assert!(!words.again(), "and is not answered again for a failure");
    // The next change of the chain shows the list again: asked once.
    tokens_client_plugin::live::announce(true);
    settle();
    let asked = node.pending();
    assert_eq!(
        asked
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        ["query { tokensDisplay(ids: [1,4]) { displayName description rim halves { a b } } }"]
    );
    reply(asked[0].0, OK, token_answer(&node.members(&asked[0].1)));
    assert!(words.again());
    assert_eq!(words.words()[0].1, "Psi");
    assert_eq!(a_change(&node), Vec::<String>::new());

    // WHAT IS HELD AND IS READ AGAIN (psi is described anew), where that
    // read fails: the words held stay, nothing is tried by itself, and
    // it is asked again when it is next shown.
    node.said.insert(1, said("Psi coin", "", "", None));
    block(subscription, 41, vec![Event::Described { token: 1 }]);
    let asked = node.pending();
    assert_eq!(asked.len(), 1);
    reply(
        asked[0].0,
        ERROR,
        psio::to_pssz(&"refused: not now".to_string()),
    );
    assert_eq!(node.pending(), vec![], "it is not tried again by itself");
    assert!(!words.again());
    assert_eq!(words.words()[0].1, "Psi", "what was held is still shown");
    assert_eq!(
        a_change(&node),
        ["query { tokensDisplay(ids: [1]) { displayName description rim halves { a b } } }"],
        "asked again when it is next shown: that token, once"
    );
    assert!(words.again());
    assert_eq!(words.words()[0].1, "Psi coin");
    assert_eq!(a_change(&node), Vec::<String>::new());
}

/// THE NODE IS HELD TO WHAT WAS ASKED: an answer that is not of the
/// shape asked for is a failed read, and nothing of it is shown. The
/// faults this catches: a list one entry short shown against the wrong
/// tokens (each token under its neighbour's words); a mark that is no
/// content id asked of the Files plugin; a name for a kind of an
/// account that was not asked about, or of a kind no trustee names,
/// taken in.
#[test]
fn an_answer_that_is_not_what_was_asked_of_the_display_data_shows_nothing() {
    started();
    let node = registered();
    let mut coins = Open::new(7, COINS, json!({ "tokens": [1, 4] }));
    let mut bad = vec![
        // One entry for two tokens.
        r#""tokensDisplay":[{"displayName":"Tin and psi","description":"","rim":"POOL","halves":null}],"marks":[null,null]"#.to_string(),
        // Three for two.
        r#""tokensDisplay":[null,null,null],"marks":[null,null]"#.to_string(),
        // One mark for two issuers.
        r#""tokensDisplay":[null,null],"marks":[null]"#.to_string(),
        // A mark that is no content id.
        r#""tokensDisplay":[null,null],"marks":["not-a-content-id",null]"#.to_string(),
        // A name of a kind, where none was asked about.
        r#""tokensDisplay":[null,null],"marks":[null,null],"kindNames":[{"trustee":"exchange","kind":16,"name":"Trading"}]"#.to_string(),
    ];
    while let Some(members) = bad.pop() {
        let asked = node.pending();
        assert_eq!(asked.len(), 1, "{members}");
        reply(asked[0].0, OK, token_answer(&members));
        assert_eq!(node.pending(), vec![], "{members}");
        coins.again();
        for token in [1, 4] {
            let coin = coins.coin(token);
            assert_eq!(
                (
                    text(&coin["rim"]),
                    text(&coin["backSvg"]),
                    bytes(&coin["backImage"])
                ),
                (String::new(), String::new(), Vec::new()),
                "{members}"
            );
        }
        // (Shown again: asked again.)
        tokens_client_plugin::live::announce(true);
        settle();
    }
    // The names of kinds, held the same way.
    let mut node = Node::default();
    node.rows = Some(lists(
        &[
            row("alice", "alice", 0, 1, None),
            row("exchange", "alice", 16, 1, None),
        ],
        &[],
    ));
    let mut groups = Open::new(8, GROUPS, json!({ "token": 1, "rows": 0 }));
    let mut bad = vec![
        // Of a trustee that was not asked about.
        r#""kindNames":[{"trustee":"bob","kind":16,"name":"Trading"}]"#,
        // Of a kind below the first a trustee names.
        r#""kindNames":[{"trustee":"exchange","kind":15,"name":"Trading"},{"trustee":"exchange","kind":16,"name":"Trading"}]"#,
    ];
    while let Some(members) = bad.pop() {
        let asked: Vec<(u64, String)> = node
            .pending()
            .into_iter()
            .filter(|(_, text)| text.contains("kindNames("))
            .collect();
        assert_eq!(asked.len(), 1, "{members}");
        reply(asked[0].0, OK, token_answer(members));
        node.answers();
        // (Answered the first time; the same answer is not told twice.)
        groups.again();
        assert_eq!(
            groups.held_for_you(),
            [(16, String::new())],
            "the rows are there, and the holding has no name: {members}"
        );
        tokens_client_plugin::live::announce(true);
        settle();
    }
}

/// A SUBSCRIPTION THAT BEGAN AGAIN MAY HAVE MISSED EVENTS: everything
/// that was read of the display data is let go, and asked again as it
/// is shown. The fault this catches: a mark removed, or words changed,
/// while the subscription was down shown for as long as the plugin runs
/// (no event will ever say it).
#[test]
fn a_subscription_that_began_again_has_the_display_data_asked_again() {
    let subscription = started();
    let mut node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": [1, 4] }));
    assert_eq!(node.answers().len(), 1);
    assert!(words.again());
    assert_eq!(words.words()[0].1, "Psi");

    // While nothing was heard: psi is described anew.
    node.said.insert(1, said("Psi coin", "", "", None));
    reply(
        subscription,
        ERROR,
        psio::to_pssz(&"refused: the connection was lost".to_string()),
    );
    let again = resubscribed();
    answer_with(
        again,
        60,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(&alices(), &[])),
    );
    assert_eq!(
        node.answers(),
        ["query { tokensDisplay(ids: [1,4]) { displayName description rim halves { a b } } }"]
    );
    assert!(words.again());
    assert_eq!(
        words.words(),
        [
            (1, "Psi coin".to_string(), String::new()),
            (
                4,
                "Tin and psi".to_string(),
                "A share of the pool".to_string()
            ),
        ]
    );
}

/// A MARK ASKED FOR BY ITSELF (its token's words were held already: a
/// list was shown before a coin was) is shown when the node has answered.
/// The fault this catches: the back of a coin left as the wallet's own
/// disc until something else changes, where the answer that brought the
/// mark brought no words with it. (6 `carol.gone` has no picture of its
/// own and stands for nothing: no file is read that would have the coins
/// answered again anyway.)
#[test]
fn a_mark_asked_for_by_itself_is_shown_when_the_node_has_answered() {
    started();
    let node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": [6] }));
    assert_eq!(node.answers().len(), 1);
    assert!(words.again());

    let mut coins = Open::new(8, COINS, json!({ "tokens": [6] }));
    assert_eq!(files(&[PNG]), Vec::<Vec<u8>>::new(), "no picture yet");
    let asked = node.answers();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(keys(&asked[0], "marks(issuers: ["), ["carol"]);
    assert!(
        !asked[0].contains("tokensDisplay("),
        "the words are held: {}",
        asked[0]
    );
    assert_eq!(files(&[PNG]), [id_of(PNG).0], "the mark's file is read");
    assert!(coins.again());
    assert_eq!(bytes(&coins.coin(6)["backImage"]), id_of(PNG).0);
}

/// AN EVENT ABOUT WHAT IS BEING READ: the answer on its way may be of
/// before the event, so the read is made once more WHEN THAT ANSWER IS
/// IN, and not beside it. The faults this catches: an issuer's new words
/// never shown where they were written while the read of the old ones
/// was on its way (the event went by, and nothing says it again); the
/// same words asked for by two reads at a time, the older of which may
/// be answered last; a token's rows waiting for words another view
/// asked for.
#[test]
fn an_event_about_what_is_being_read_has_it_read_once_more() {
    let subscription = started();
    let mut node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": [1] }));
    let asked = node.pending();
    assert_eq!(asked.len(), 1);
    // The node's answer is made (the old words). Before it is here, psi
    // is described anew, and the block that says so is here first.
    let old = token_answer(&node.members(&asked[0].1));
    node.said
        .insert(1, said("Psi coin", "Of the network", "", None));
    block(subscription, 41, vec![Event::Described { token: 1 }]);
    assert_eq!(node.pending(), vec![], "not asked twice at a time");
    // ANOTHER READ BEGINS MEANWHILE (the names for a token's rows): it
    // asks for what it wants, at once, and not for the words the first
    // read is on its way for (its answer could come in after this one's
    // and put the old words over the new).
    node.rows = Some(lists(
        &[
            row("alice", "alice", 0, 1, None),
            row("exchange", "alice", 16, 1, None),
        ],
        &[],
    ));
    let mut groups = Open::new(8, GROUPS, json!({ "token": 1, "rows": 0 }));
    let beside = node.pending();
    assert_eq!(
        beside
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        [format!(
            "query {{ kindNames(trustees: [{}]) {{ trustee kind name }} }}",
            by_number(&["exchange"])
        )]
    );
    reply(beside[0].0, OK, token_answer(&node.members(&beside[0].1)));
    assert!(
        groups.again(),
        "the rows do not wait for the words somebody else asked for"
    );
    reply(asked[0].0, OK, old);
    assert_eq!(
        node.answers(),
        ["query { tokensDisplay(ids: [1]) { displayName description rim halves { a b } } }"],
        "once more"
    );
    assert!(words.again());
    assert_eq!(
        words.words(),
        [(1, "Psi coin".to_string(), "Of the network".to_string())]
    );
    assert_eq!(a_change(&node), Vec::<String>::new(), "and not again");
}

/// AT MOST 64 KEYS IN ONE REQUEST (the service's bound of each field):
/// what a view shows of more is asked in requests one after another. The
/// fault this catches: a person with more than 64 tokens shown the words
/// of none (the service refuses the one request that names them all).
#[test]
fn more_keys_than_a_request_may_name_are_asked_in_requests_one_after_another() {
    let more: Vec<String> = (100..170)
        .map(|id| {
            row(
                "alice",
                "alice",
                0,
                id,
                Some(&token(id, "dave", &format!("d{id}"), None)),
            )
        })
        .collect();
    started_with(&more);
    let mut node = registered();
    node.said.insert(169, said("The last", "", "", None));
    let tokens: Vec<u32> = (100..170).collect();
    let mut words = Open::new(7, WORDS, json!({ "tokens": tokens }));
    let asked = node.answers();
    assert_eq!(
        asked
            .iter()
            .map(|text| keys(text, "tokensDisplay(ids: [").len())
            .collect::<Vec<_>>(),
        [64, 6]
    );
    assert!(words.again());
    assert_eq!(
        words.words()[69],
        (169, "The last".to_string(), String::new())
    );
}

/// AN ANSWER ASKED FOR BEFORE THE SUBSCRIPTION BEGAN AGAIN IS NOT TAKEN:
/// it may be of before whatever was missed. The fault this catches: the
/// words as they were before the break shown for as long as the plugin
/// runs, where the older read is answered after the newer one.
#[test]
fn an_answer_asked_for_before_the_subscription_began_again_is_not_taken() {
    let subscription = started();
    let mut node = registered();
    let mut words = Open::new(7, WORDS, json!({ "tokens": [1] }));
    let before = node.pending();
    assert_eq!(before.len(), 1);
    let old = token_answer(&node.members(&before[0].1));
    // The connection is lost with that read on its way, and psi is
    // described anew while nothing is heard.
    node.said.insert(1, said("Psi coin", "", "", None));
    reply(
        subscription,
        ERROR,
        psio::to_pssz(&"refused: the connection was lost".to_string()),
    );
    let again = resubscribed();
    answer_with(
        again,
        60,
        &format!(r#"{{"data":{{{},"tokens":[]}}}}"#, lists(&alices(), &[])),
    );
    // It is asked again, as it is shown again; that answer comes first.
    let after = node.pending();
    assert_eq!(after.len(), 1, "{after:?}");
    reply(after[0].0, OK, token_answer(&node.members(&after[0].1)));
    assert!(words.again());
    assert_eq!(words.words()[0].1, "Psi coin");
    // Then the answer of before the break.
    reply(before[0].0, OK, old);
    assert_eq!(node.pending(), vec![], "nothing more is asked");
    words.again();
    assert_eq!(
        words.words()[0].1,
        "Psi coin",
        "the older answer is not taken"
    );
    // (And what is shown from then on is asked as ever.)
    let mut more = Open::new(8, WORDS, json!({ "tokens": [4] }));
    assert_eq!(node.answers().len(), 1);
    assert!(more.again());
    assert_eq!(more.words()[0].1, "Tin and psi");
}

/// A COIN WHOSE TOKEN IS IN NONE OF THE PERSON'S ROWS AND STANDS FOR TWO
/// THAT ARE IN NONE EITHER is answered by one evaluation of its query,
/// which reads one after the other: her balances, then the token (she
/// issues it), then the two it stands for, then the pictures. The fault
/// this catches: such a coin's query failing ("what the query selects
/// could not be read") where its issuer's words were held before it was
/// opened, as they are when a list was shown first.
#[test]
fn a_coin_in_none_of_the_persons_rows_that_stands_for_two_such_is_answered() {
    started();
    let mut node = registered();
    let front = drawing_of("777");
    node.tokens
        .insert(7, token(7, "dave", "a", Some(front.as_bytes())));
    node.tokens.insert(8, token(8, "dave", "b", None));
    node.said
        .insert(3, said("Alice's own", "", "", Some((7, 8))));
    let mut words = Open::new(7, WORDS, json!({ "tokens": [3] }));
    assert_eq!(node.answers().len(), 1);
    assert!(words.again());
    assert_eq!(words.words()[0].1, "Alice's own");

    let mut coins = Open::new(8, COINS, json!({ "tokens": [3] }));
    node.answers();
    files(&[front.as_bytes()]);
    node.answers();
    assert!(coins.again(), "the coin is answered");
    assert_eq!(
        coins.coin(3)["halves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|half| (
                half["token"].as_u64().unwrap(),
                text(&half["name"]),
                text(&half["svg"])
            ))
            .collect::<Vec<_>>(),
        [
            (7, "dave.a".to_string(), front.clone()),
            (8, "dave.b".to_string(), String::new()),
        ]
    );
}

/// THE PERSON'S LIST SAYS WHAT THE ISSUER SAYS OF EACH TOKEN, beside its
/// unique name, and a search finds a token by it: of the tokens the
/// person accepted (or issues) only. The faults this catches: the
/// unique name replaced by the display name; the words of a token that
/// was only put in the person's list (the bond psi keeps for her)
/// shown, or found by a search; the list waiting for the words.
#[test]
fn the_persons_list_says_what_an_issuer_says_and_a_search_finds_a_token_by_it() {
    // (A list is searched from nine tokens on: four more, of which
    // nothing is said.)
    let mut more: Vec<String> = (20..24)
        .map(|id| {
            row(
                "alice",
                "alice",
                0,
                id,
                Some(&token(id, "dave", &format!("d{id}"), None)),
            )
        })
        .collect();
    // And 3 `alice.own`, which she ISSUES, as bob keeps some for her: a
    // token she did not accept (she has no balance of it of her own).
    more.push(row(
        "bob",
        "alice",
        16,
        3,
        Some(&token(3, "alice", "own", None)),
    ));
    started_with(&more);
    let node = registered();
    let mut list = Open::new(7, LIST, json!({ "search": "" }));
    let asked = node.pending();
    assert!(list.again(), "the list is answered at once");
    assert_eq!(
        asked.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(),
        ["query { tokensDisplay(ids: [1,2,3,4,6,20,21,22,23]) { displayName description rim halves { a b } } }"],
        "of the tokens she accepted or issues: not the bond (5), not bob's points (9)"
    );
    reply(asked[0].0, OK, token_answer(&node.members(&asked[0].1)));
    assert!(list.again(), "the open list is answered by itself");
    let listed = |list: &Open| -> Vec<(u64, String, String, String)> {
        list.data()["tokenList"]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|group| group["tokens"].as_array().unwrap().clone())
            .map(|token| {
                (
                    token["token"]["id"].as_u64().unwrap(),
                    text(&token["tokenName"]),
                    text(&token["displayName"]),
                    text(&token["description"]),
                )
            })
            .collect()
    };
    let mut all = listed(&list);
    all.sort();
    assert_eq!(
        all,
        [
            (
                1,
                "psi".to_string(),
                "Psi".to_string(),
                "The network's token".to_string()
            ),
            (2, "carol.tin".to_string(), String::new(), String::new()),
            // (Her own words of what she issues.)
            (
                3,
                "alice.own".to_string(),
                "Alice's own".to_string(),
                String::new()
            ),
            (
                4,
                "carol.pool".to_string(),
                "Tin and psi".to_string(),
                "A share of the pool".to_string()
            ),
            // (A bond: "A bond", "Pays on the day" are registered and
            // are not shown.)
            (
                5,
                "psi.b2612201550".to_string(),
                String::new(),
                String::new()
            ),
            (6, "carol.gone".to_string(), String::new(), String::new()),
            (9, "bob.pts".to_string(), String::new(), String::new()),
            (20, "dave.d20".to_string(), String::new(), String::new()),
            (21, "dave.d21".to_string(), String::new(), String::new()),
            (22, "dave.d22".to_string(), String::new(), String::new()),
            (23, "dave.d23".to_string(), String::new(), String::new()),
        ]
    );
    // A search finds the pool's share by a word of its description, and
    // psi by its display name; not the bond by the words that are
    // registered for it and not shown.
    for (search, found) in [
        ("share of", vec![4]),
        ("network's", vec![1]),
        ("Alice's", vec![3]),
        ("Pays on", vec![]),
    ] {
        let mut searched = Open::new(8, LIST, json!({ "search": search }));
        assert_eq!(node.answers(), Vec::<String>::new());
        assert!(searched.again());
        assert_eq!(
            listed(&searched)
                .into_iter()
                .map(|t| t.0)
                .collect::<Vec<_>>(),
            found,
            "{search}"
        );
        withdraw(searched.request);
    }
}

/// Keeps `bytes` as a file the page's tests read, or holds them to it.
fn kept_as(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)"))
            == bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// THE COINS AND THE WORDS AS THE PAGE READS THEM
/// (`ui/src/queries/coins.graphql`, `tokenWords.graphql`, and the rows of
/// `tokenList.graphql`): each request and its answer are kept beside the
/// page's tests (`ui/src/fixtures/coins.*.bin`, `tokenWords.*.bin`,
/// `tokenList.said.answer.bin`), which make the same requests and read
/// the same answers. Four tokens: psi (a drawing,
/// psi's mark a drawing on its back); the pool's share (no picture of
/// its own, its two halves by theirs, carol's mark a png); what she
/// issues (words on the rim, no mark); and what bob keeps for her, which
/// she did not accept (nothing of it).
#[test]
fn the_pages_coins_and_words_queries_and_their_answers() {
    started();
    let node = registered();
    let tokens = r#"{"tokens":[1,4,3,9]}"#;
    let query = Prepared::new(COINS);
    let request = query.request(tokens);
    kept_as("coins.request", &request);
    let opened = open(7, request);
    node.answers();
    let psi_mark = drawing_of("ps1");
    let fronts = [drawing_of("111"), drawing_of("222")];
    files(&[
        psi_mark.as_bytes(),
        PNG,
        fronts[0].as_bytes(),
        fronts[1].as_bytes(),
    ]);
    node.answers();
    let answer = last(opened).answer;
    let none: Vec<u8> = Vec::new();
    assert_eq!(
        query.read(&answer)["data"]["coins"],
        json!([
            {
                "token": 1, "svg": fronts[0], "image": false, "rim": "",
                "backSvg": psi_mark, "backImage": none, "halves": [],
            },
            {
                "token": 4, "svg": "", "image": false, "rim": "",
                "backSvg": "", "backImage": id_of(PNG).0,
                "halves": [
                    { "token": 1, "name": "psi", "svg": fronts[0], "image": none },
                    { "token": 2, "name": "carol.tin", "svg": fronts[1], "image": none },
                ],
            },
            {
                "token": 3, "svg": "", "image": false, "rim": "MMXXVI",
                "backSvg": "", "backImage": none, "halves": [],
            },
            {
                "token": 9, "svg": "", "image": false, "rim": "",
                "backSvg": "", "backImage": none, "halves": [],
            },
        ])
    );
    kept_as("coins.answer", &answer);

    let query = Prepared::new(WORDS);
    let request = query.request(tokens);
    kept_as("tokenWords.request", &request);
    let opened = open(8, request);
    assert_eq!(node.answers(), Vec::<String>::new());
    let answer = last(opened).answer;
    assert_eq!(
        query.read(&answer)["data"]["tokenWords"],
        json!([
            { "token": 1, "displayName": "Psi", "description": "The network's token" },
            { "token": 4, "displayName": "Tin and psi", "description": "A share of the pool" },
            { "token": 3, "displayName": "Alice's own", "description": "" },
            { "token": 9, "displayName": "", "description": "" },
        ])
    );
    kept_as("tokenWords.answer", &answer);

    // The person's list, with what is said of each token in its row
    // (the request is `tokenList.request`'s, kept by page_queries.rs).
    let query = Prepared::new(LIST);
    let opened = open(9, query.request(r#"{"search":""}"#));
    node.answers();
    let answer = last(opened).answer;
    let said = query.read(&answer);
    assert_eq!(said["errors"], Value::Null, "{said}");
    let rows: Vec<(u64, String, String, String)> = said["data"]["tokenList"]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["tokens"].as_array().unwrap().clone())
        .map(|token| {
            (
                token["token"]["id"].as_u64().unwrap(),
                text(&token["tokenName"]),
                text(&token["displayName"]),
                text(&token["description"]),
            )
        })
        .collect();
    let row = |id, name: &str, display: &str, description: &str| {
        (
            id,
            name.to_string(),
            display.to_string(),
            description.to_string(),
        )
    };
    assert_eq!(
        rows,
        [
            row(1, "psi", "Psi", "The network's token"),
            row(2, "carol.tin", "", ""),
            row(4, "carol.pool", "Tin and psi", "A share of the pool"),
            row(5, "psi.b2612201550", "", ""),
            row(6, "carol.gone", "", ""),
            row(9, "bob.pts", "", ""),
        ]
    );
    kept_as("tokenList.said.answer", &answer);
}
