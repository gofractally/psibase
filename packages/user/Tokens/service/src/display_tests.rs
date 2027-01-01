//! THE DISPLAY DATA, ON A CHAIN (gofractally/psibase#2987): what a token's
//! issuer says it is (`describe`), an account's mark (`setMark`,
//! `removeMark`), a trustee's names for its kinds of account (`nameKind`)
//! and the two tokens a token stands for (`setHalves`).
//!
//! The rules are the core's and are held there against the model
//! (`core/src/tests.rs`), with what each action reads and writes
//! (`core/src/rules.rs`: only these actions and the sweep of a record
//! touch the four tables). These hold what only a chain shows: the rows
//! as the tables keep them, the events as they are sent, the queries'
//! answers, and that a transfer stores and writes the same whether a
//! token has display data or none.

#![allow(non_snake_case)]

use crate::tables::tables::*;
use crate::tests::{a_stand_in_bills, all_accept, refused, store_file};
use crate::{Address, Wrapper};
use crate::{Kind, Proxies, Terms, TokenSettings, TransferFlags};
use psibase::services::token_types::Precision;
use psibase::*;
use tokens_core::events::{self, Audience, Event};

/// The UI events of this service since the last call.
fn told(chain: &Chain) -> Vec<(Audience, Event)> {
    chain.finish_block();
    chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == events::Kind::Ui as u32)
        .map(|e| {
            let (audience, body) = events::unpack(&e.event).expect("a packed event");
            let (_, event) = events::unpack_body(body).expect("one of this service's events");
            (audience, event)
        })
        .collect()
}

/// What the query service answers `user` for one field of its root.
fn ask(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    let login = chain.login(user, Wrapper::SERVICE).unwrap();
    chain
        .graphql_auth(Wrapper::SERVICE, &format!("query {{ {query} }}"), &login)
        .unwrap()
}

/// The refusal a query was answered with, or nothing.
fn refusal(reply: &serde_json::Value) -> String {
    reply
        .get("errors")
        .map(|errors| errors.to_string())
        .unwrap_or_default()
}

/// Every row of the four tables, as the node keeps it: packed.
fn display_rows(chain: &Chain) -> Vec<Vec<u8>> {
    let mut rows = Vec::new();
    rows.extend(
        chain
            .open::<_, WordsTable>()
            .get_index_pk()
            .iter()
            .map(|r| psio::to_pssz(&r)),
    );
    rows.extend(
        chain
            .open::<_, MarkTable>()
            .get_index_pk()
            .iter()
            .map(|r| psio::to_pssz(&r)),
    );
    rows.extend(
        chain
            .open::<_, KindNameTable>()
            .get_index_pk()
            .iter()
            .map(|r| psio::to_pssz(&r)),
    );
    rows.extend(
        chain
            .open::<_, HalvesTable>()
            .get_index_pk()
            .iter()
            .map(|r| psio::to_pssz(&r)),
    );
    rows
}

const RIM: &str = "2027 \u{b7} 12 \u{b7} 13";

/// A TOKEN'S WORDS ARE ITS ISSUER'S: three texts, each one line and
/// within its bound, in a row of their own; given together, replaced
/// together, an empty one none and three empty ones no row; said to
/// everybody by an event that names the token only, and only where they
/// changed; a line of the issuer's log; never of a cancelled token; and
/// gone with the token's record.
#[psibase::test_case(packages("Tokens"))]
fn a_tokens_words_are_its_issuers_three_lines_each_within_its_bound(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    for account in [alice, bob] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let two = Precision::new(2).unwrap();
    // (Created to let its issuer see all, and keeping its history: the
    // log's line is read below.)
    let token = a
        .createWith(
            two,
            1_000_000.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::NONE,
        )
        .get()?;
    a.setHistory(token, true).get()?;
    let other = a.create(two, 1_000.into()).get()?;
    let words = || -> Vec<(u32, String, String, String)> {
        chain
            .open::<_, WordsTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.token, r.display_name, r.description, r.rim))
            .collect()
    };
    let s = |text: &str| text.to_string();
    told(&chain);
    assert_eq!(RIM.len(), 16);

    // EACH TEXT TO ITS BOUND: one past it is refused. A description is
    // counted in characters: 61 of one byte are too many, and so are 61
    // of four bytes; 60 of four bytes (240 bytes) are taken, below.
    let moon = "\u{1F315}";
    refused(
        a.describe(token, "x".repeat(33), s(""), s("")),
        "display name longer than 32 bytes",
    );
    refused(
        a.describe(token, s(""), "x".repeat(61), s("")),
        "description longer than 60 characters",
    );
    refused(
        a.describe(token, s(""), moon.repeat(61), s("")),
        "description longer than 60 characters",
    );
    refused(
        a.describe(token, s(""), s(""), "x".repeat(17)),
        "rim longer than 16 bytes",
    );
    // EACH IS ONE LINE: a control character in any of the three is
    // refused (a line feed, a tab, a zero byte, U+007F, the next-line
    // mark U+0085, the last of them U+009F), and so are the two
    // separators that end a line or a paragraph (U+2028, U+2029).
    for bad in [
        "two\nlines",
        "a\ttab",
        "nul\0",
        "del\u{7f}",
        "next\u{85}line",
        "last\u{9f}",
        "line\u{2028}sep",
        "para\u{2029}sep",
    ] {
        for place in 0..3 {
            let text = |at: usize| if at == place { s(bad) } else { s("fine") };
            refused(
                a.describe(token, text(0), text(1), text(2)),
                "not one line of text",
            );
        }
    }
    // Only the issuer, and of a token that is one.
    refused(b.describe(token, s("Gold"), s(""), s("")), "owner");
    refused(a.describe(999, s("Gold"), s(""), s("")), "token not found");
    assert!(words().is_empty());
    assert!(told(&chain).is_empty());

    // AT THE BOUNDS: taken. The row is the three texts; the event names
    // the token and nothing of the words, to everybody.
    let record = |token: u32| {
        psio::to_pssz(
            &chain
                .open::<_, TokenTable>()
                .get_index_pk()
                .get(&token)
                .unwrap(),
        )
    };
    let before = record(token);
    a.describe(token, "x".repeat(32), moon.repeat(60), s(RIM))
        .get()?;
    assert_eq!(words(), [(token, "x".repeat(32), moon.repeat(60), s(RIM))]);
    assert_eq!(
        told(&chain),
        [(Audience::Public, Event::Described { token })]
    );
    // The same words again: nothing is written and nothing is said.
    a.describe(token, "x".repeat(32), moon.repeat(60), s(RIM))
        .get()?;
    assert!(told(&chain).is_empty());

    // Others in their place: the three are replaced together.
    let (name, what) = (
        "Bond due 13 December 2027",
        "Pays one psi at the full moon it is named for",
    );
    a.describe(token, s(name), s(what), s(RIM)).get()?;
    assert_eq!(words(), [(token, s(name), s(what), s(RIM))]);
    assert_eq!(
        told(&chain),
        [(Audience::Public, Event::Described { token })]
    );
    // The token's record, which every transfer reads, has no part in it.
    assert_eq!(record(token), before, "describing wrote the token's record");

    // THE QUERY: in the order asked, a token asked twice answered twice,
    // null for a token its issuer said nothing of and for no token.
    let shown = |ids: &str| {
        ask(
            &chain,
            bob,
            &format!(
                "tokensDisplay(ids: [{ids}]) {{ tokenId displayName description rim halves {{ a b }} }}"
            ),
        )
    };
    let reply = shown(&format!("{other}, {token}, 999, {token}"));
    let entry = serde_json::json!({
        "tokenId": token, "displayName": name, "description": what, "rim": RIM, "halves": null
    });
    assert_eq!(
        reply["data"]["tokensDisplay"],
        serde_json::json!([null, entry, null, entry]),
        "{reply}"
    );
    // At most 64 tokens a query: 64 are answered, 65 refused.
    let ids = |count: usize| vec![token.to_string(); count].join(", ");
    assert_eq!(
        shown(&ids(64))["data"]["tokensDisplay"]
            .as_array()
            .map(Vec::len),
        Some(64)
    );
    assert!(refusal(&shown(&ids(65))).contains("at most 64 tokens per query"));
    assert_eq!(
        shown("")["data"]["tokensDisplay"],
        serde_json::json!([]),
        "an empty list is answered with an empty list"
    );

    // THE ISSUER'S LOG has a line for each time the words changed, and
    // none for the time they did not.
    let log = ask(
        &chain,
        alice,
        &format!(
            "tokenHistory(user: \"alice\", tokenId: {token}, last: 20) {{ edges {{ node {{ change {{ whatName what value by }} }} }} }}"
        ),
    );
    assert!(log.get("errors").is_none(), "{log}");
    let lines: Vec<(String, u64)> = log["data"]["tokenHistory"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| {
            let change = &e["node"]["change"];
            Some((
                change["whatName"].as_str()?.to_string(),
                change["what"].as_u64()?,
            ))
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| **line == (s("described"), 10))
            .count(),
        2,
        "{log}"
    );

    // AN EMPTY TEXT IS NONE, and the others stay as they are given; three
    // empty texts take the row away, once.
    a.describe(token, s(""), s(what), s("")).get()?;
    assert_eq!(words(), [(token, s(""), s(what), s(""))]);
    assert_eq!(
        shown(&token.to_string())["data"]["tokensDisplay"][0]["displayName"],
        ""
    );
    told(&chain);
    a.describe(token, s(""), s(""), s("")).get()?;
    assert!(words().is_empty());
    assert_eq!(
        told(&chain),
        [(Audience::Public, Event::Described { token })]
    );
    assert_eq!(
        shown(&token.to_string())["data"]["tokensDisplay"],
        serde_json::json!([null])
    );
    a.describe(token, s(""), s(""), s("")).get()?;
    assert!(told(&chain).is_empty());

    // A CANCELLED TOKEN IS NOT DESCRIBED, its words stay while its record
    // does, and THE SWEEP OF ITS RECORD TAKES THEM.
    a.describe(token, s(name), s(what), s(RIM)).get()?;
    a.describe(other, s("Another"), s(""), s("")).get()?;
    a.cancel(token, 0).get()?;
    refused(
        a.describe(token, s("Late"), s(""), s("")),
        "this token is cancelled",
    );
    assert_eq!(words().len(), 2);
    a.sweep(token, vec![Address::own(alice)], vec![], vec![], true)
        .get()?;
    assert!(a.getToken(token).get()?.is_none());
    assert_eq!(words(), [(other, s("Another"), s(""), s(""))]);
    assert_eq!(
        shown(&format!("{token}, {other}"))["data"]["tokensDisplay"][0],
        serde_json::Value::Null
    );
    Ok(())
}

/// AN ACCOUNT'S MARK IS ITS OWN, a content id the store has and small,
/// as an icon; A TRUSTEE NAMES ITS OWN KINDS OF ACCOUNT, from 16 up, in
/// one line of at most 24 bytes; each is said to everybody where it
/// changed; and the two queries answer in the order asked, at most 64.
#[psibase::test_case(packages("Tokens"))]
fn an_accounts_mark_and_a_trustees_kind_names_are_their_own(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::files_format::Cid;
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let marks = || -> Vec<(AccountNumber, PackageHandle)> {
        chain
            .open::<_, MarkTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.issuer, r.handle))
            .collect()
    };
    let kinds = || -> Vec<(AccountNumber, u8, String)> {
        chain
            .open::<_, KindNameTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.trustee, r.kind, r.name))
            .collect()
    };
    let s = |text: &str| text.to_string();
    told(&chain);

    // ---- the mark ----
    // Refused: bytes that are no content id; a handle the store has no
    // file under; a file of one byte more than a mark may be; taking
    // away what is not there. (Alice issues no token: a mark is an
    // account's, and nothing shows hers until she does.)
    let svg = store_file(&chain, bob, b"<svg xmlns='http://www.w3.org/2000/svg'/>");
    let mut wrong = svg.to_bytes();
    wrong[0] = 0;
    refused(a.setMark(wrong), "not a content id");
    refused(a.setMark([0; 36]), "not a content id");
    refused(
        a.setMark(Cid::of_chunk(b"stored by nobody").to_bytes()),
        "the mark's file is not in the file store: store it first",
    );
    let most = tokens_core::MAX_ICON_BYTES as usize;
    let over = store_file(&chain, alice, &vec![7u8; most + 1]);
    refused(
        a.setMark(over.to_bytes()),
        "a mark's file is at most 32,768 bytes",
    );
    refused(a.removeMark(), "the account has no mark");
    assert!(marks().is_empty());
    assert!(told(&chain).is_empty());

    // Set: the row is the account and the handle; the event says both,
    // to everybody. The row's value is its fixed part's size (44: both
    // members are of fixed size), the account's 8 bytes and the 36.
    a.setMark(svg.to_bytes()).get()?;
    assert_eq!(marks(), [(alice, svg.to_bytes())]);
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::MarkSet {
                issuer: alice.value,
                handle: svg.to_bytes()
            }
        )]
    );
    let row = chain
        .open::<_, MarkTable>()
        .get_index_pk()
        .get(&alice)
        .unwrap();
    let mut stored = vec![44u8];
    stored.extend_from_slice(&alice.value.to_le_bytes());
    stored.extend_from_slice(&svg.to_bytes());
    assert_eq!(psio::to_pssz(&row), stored);
    // The same handle again: nothing is written and nothing is said.
    a.setMark(svg.to_bytes()).get()?;
    assert!(told(&chain).is_empty());
    // Another in its place: the largest file a mark may be. And bob's
    // is bob's: alice's is as it was.
    let large = store_file(&chain, carol, &vec![9u8; most]);
    b.setMark(large.to_bytes()).get()?;
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::MarkSet {
                issuer: bob.value,
                handle: large.to_bytes()
            }
        )]
    );
    let mut both = vec![(alice, svg.to_bytes()), (bob, large.to_bytes())];
    both.sort();
    assert_eq!(marks(), both);

    // THE QUERY: one entry for each account asked, in the order asked,
    // null for one that has no mark; the handle as a content id's text.
    let shown = |issuers: &str| ask(&chain, carol, &format!("marks(issuers: [{issuers}])"));
    let reply = shown("\"carol\", \"bob\", \"alice\", \"bob\"");
    assert_eq!(
        reply["data"]["marks"],
        serde_json::json!([null, large.to_string(), svg.to_string(), large.to_string()]),
        "{reply}"
    );
    let asked = |count: usize| vec!["\"alice\""; count].join(", ");
    assert_eq!(
        shown(&asked(64))["data"]["marks"].as_array().map(Vec::len),
        Some(64)
    );
    assert!(refusal(&shown(&asked(65))).contains("at most 64 issuers per query"));

    // Taken away: no row, the event, null; and not twice.
    a.removeMark().get()?;
    assert_eq!(marks(), [(bob, large.to_bytes())]);
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::MarkRemoved {
                issuer: alice.value
            }
        )]
    );
    assert_eq!(
        shown("\"alice\"")["data"]["marks"],
        serde_json::json!([null])
    );
    refused(a.removeMark(), "the account has no mark");

    // ---- a trustee's names for its kinds of account ----
    // Refused: a kind below 16 (the token rule's own); a name of 25
    // bytes; a name that is not one line.
    for kind in [0u8, 1, 2, 3, 15] {
        refused(
            a.nameKind(kind, s("Mine")),
            "a trustee names its kinds of account from 16 up",
        );
    }
    refused(
        a.nameKind(16, "x".repeat(25)),
        "kind name longer than 24 bytes",
    );
    for bad in ["two\nlines", "next\u{85}line", "line\u{2028}sep"] {
        refused(a.nameKind(16, s(bad)), "not one line of text");
    }
    assert!(kinds().is_empty());
    assert!(told(&chain).is_empty());

    // Named: the row is (trustee, kind) and the name; the event says the
    // three, to everybody. At the bound (24 bytes) and at both ends of
    // the kinds a trustee names (16 and 255).
    a.nameKind(16, s("Trading balance")).get()?;
    a.nameKind(255, "y".repeat(24)).get()?;
    assert_eq!(
        told(&chain),
        [
            (
                Audience::Public,
                Event::KindNamed {
                    trustee: alice.value,
                    kind: 16,
                    name: s("Trading balance")
                }
            ),
            (
                Audience::Public,
                Event::KindNamed {
                    trustee: alice.value,
                    kind: 255,
                    name: "y".repeat(24)
                }
            ),
        ]
    );
    // The same name again: nothing is written and nothing is said.
    a.nameKind(16, s("Trading balance")).get()?;
    assert!(told(&chain).is_empty());
    // ONE TRUSTEE'S NAME IS NOT ANOTHER'S: bob names his own kind 16,
    // and alice's is as it was.
    b.nameKind(16, s("Savings")).get()?;
    b.nameKind(17, s("Auction account")).get()?;
    told(&chain);
    let mut all = vec![
        (alice, 16, s("Trading balance")),
        (alice, 255, "y".repeat(24)),
        (bob, 16, s("Savings")),
        (bob, 17, s("Auction account")),
    ];
    all.sort();
    assert_eq!(kinds(), all);

    // THE QUERY: the names of the first trustee asked, by kind, then the
    // next one's; a trustee that named none has no entry.
    let named = |trustees: &str| {
        ask(
            &chain,
            carol,
            &format!("kindNames(trustees: [{trustees}]) {{ trustee kind name }}"),
        )
    };
    let reply = named("\"bob\", \"carol\", \"alice\"");
    assert_eq!(
        reply["data"]["kindNames"],
        serde_json::json!([
            { "trustee": "bob", "kind": 16, "name": "Savings" },
            { "trustee": "bob", "kind": 17, "name": "Auction account" },
            { "trustee": "alice", "kind": 16, "name": "Trading balance" },
            { "trustee": "alice", "kind": 255, "name": "y".repeat(24) },
        ]),
        "{reply}"
    );
    let asked = |count: usize| vec!["\"carol\""; count].join(", ");
    assert_eq!(
        named(&asked(64))["data"]["kindNames"],
        serde_json::json!([])
    );
    assert!(refusal(&named(&asked(65))).contains("at most 64 trustees per query"));

    // AN EMPTY NAME TAKES THE NAME AWAY, said with the empty name; of a
    // kind that has none it is nothing.
    a.nameKind(16, s("")).get()?;
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::KindNamed {
                trustee: alice.value,
                kind: 16,
                name: s("")
            }
        )]
    );
    a.nameKind(16, s("")).get()?;
    a.nameKind(40, s("")).get()?;
    assert!(told(&chain).is_empty());
    all.retain(|row| *row != (alice, 16, s("Trading balance")));
    assert_eq!(kinds(), all);
    Ok(())
}

/// A TOKEN'S HALVES ARE TWO OTHER TOKENS THAT EXIST, named by its issuer;
/// and NO TRANSFER TOUCHES THE DISPLAY DATA: a transfer of a token that
/// has all four kinds of it stores what the same transfer stored before
/// there was any, and leaves every row of the four tables as it was.
#[psibase::test_case(packages("Tokens"))]
fn a_tokens_halves_are_two_other_tokens_and_no_transfer_touches_the_display_data(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, keeper) = (account!("alice"), account!("bob"), account!("keeper"));
    for account in [alice, bob, keeper] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let k = Wrapper::push_from(&chain, keeper);
    let zero = Precision::new(0).unwrap();
    let share = a.create(zero, 1_000.into()).get()?;
    let (one, two) = (
        a.create(zero, 1_000.into()).get()?,
        b.create(zero, 1_000.into()).get()?,
    );
    all_accept(&chain, share);
    a.mint(share, 500.into(), "".into()).get()?;
    k.setOffer(
        share,
        Kind(tokens_core::kind::FIRST_FREE),
        Some(Terms(tokens_core::model::fuzz::FUEL_TERMS)),
    )
    .get()?;
    let held = Address {
        trustee: keeper,
        beneficiary: alice,
        kind: Kind(tokens_core::kind::FIRST_FREE),
        tag: crate::Tag::NONE,
    };
    // Only a service that bills is told what a transaction stored.
    a_stand_in_bills(&chain);
    // THE TRANSFERS MEASURED: a payment between two own balances that
    // both exist, a deposit with a keeper and a withdrawal from it. What
    // each stored, net, in billed bytes, and the rows of the token's
    // addresses after it.
    let stored = |result: ChainResult<crate::Seq>| -> i64 {
        result.get().unwrap();
        let used = result.trace.storage_settled().expect("settled").user;
        used.objectiveAdded as i64 - used.objectiveRemoved as i64
    };
    let pay = |from: Address, to: Address, by: AccountNumber, amount: u64| {
        Wrapper::push_from(&chain, by).transfer(
            share,
            from,
            to,
            amount.into(),
            "rent".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    // (The first of each makes its rows; the rounds measured are the
    // ones after, which change rows that exist.)
    let round = || -> Vec<i64> {
        vec![
            stored(pay(Address::own(alice), Address::own(bob), alice, 3)),
            stored(pay(Address::own(alice), held, alice, 5)),
            stored(pay(held, Address::own(alice), keeper, 2)),
        ]
    };
    round();
    let before = round();
    assert!(display_rows(&chain).is_empty());
    told(&chain);

    // ---- the halves ----
    let halves = || -> Vec<(u32, u32, u32)> {
        chain
            .open::<_, HalvesTable>()
            .get_index_pk()
            .iter()
            .map(|r| (r.token, r.a, r.b))
            .collect()
    };
    // Refused: anybody but the issuer; a half that is no token; a half
    // that is the token itself; two halves that are one token; one half
    // alone (0 is no token).
    refused(b.setHalves(share, one, two), "owner");
    refused(a.setHalves(999, one, two), "token not found");
    for (x, y) in [
        (one, 999),
        (999, two),
        (share, two),
        (one, share),
        (one, one),
        (one, 0),
        (0, two),
    ] {
        refused(
            a.setHalves(share, x, y),
            "the halves are two other tokens that exist",
        );
    }
    assert!(halves().is_empty());
    assert!(told(&chain).is_empty());

    // Said: the row is the three numbers (4 bytes each, after the size
    // of the fixed part); the event says them, to everybody. (One half
    // is another issuer's token: it is the issuer's word.)
    a.setHalves(share, one, two).get()?;
    assert_eq!(halves(), [(share, one, two)]);
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::HalvesSet {
                token: share,
                a: one,
                b: two
            }
        )]
    );
    let row = chain
        .open::<_, HalvesTable>()
        .get_index_pk()
        .get(&share)
        .unwrap();
    let mut packed = vec![12u8];
    for number in [share, one, two] {
        packed.extend_from_slice(&number.to_le_bytes());
    }
    assert_eq!(psio::to_pssz(&row), packed);
    // The same again: nothing is written and nothing is said. The other
    // way round is another word.
    a.setHalves(share, one, two).get()?;
    assert!(told(&chain).is_empty());
    a.setHalves(share, two, one).get()?;
    assert_eq!(halves(), [(share, two, one)]);
    assert_eq!(told(&chain).len(), 1);
    let shown = |ids: &str| {
        ask(
            &chain,
            bob,
            &format!("tokensDisplay(ids: [{ids}]) {{ tokenId displayName halves {{ a b }} }}"),
        )
    };
    // A token with halves and no words is answered, its texts empty.
    assert_eq!(
        shown(&format!("{share}, {one}"))["data"]["tokensDisplay"],
        serde_json::json!([
            { "tokenId": share, "displayName": "", "halves": { "a": two, "b": one } },
            null
        ])
    );

    // ---- no transfer touches the display data ----
    // The token now has all of it: its words, its halves, its issuer's
    // mark and its keeper's name for the kind its escrow is of.
    a.describe(
        share,
        "Pool share".into(),
        "One part of the pool of the two tokens it stands for".into(),
        RIM.into(),
    )
    .get()?;
    a.setMark(store_file(&chain, alice, b"a mark, say").to_bytes())
        .get()?;
    k.nameKind(tokens_core::kind::FIRST_FREE, "Fuel account".into())
        .get()?;
    told(&chain);
    let rows = display_rows(&chain);
    assert_eq!(rows.len(), 4);
    let after = round();
    assert_eq!(
        after, before,
        "a transfer stores the same with display data as without"
    );
    assert_eq!(
        display_rows(&chain),
        rows,
        "a transfer wrote a row of the display data"
    );
    // And says nothing of it: the events of the three transfers are
    // transfers' events.
    assert!(told(&chain).iter().all(|(_, event)| !matches!(
        event,
        Event::Described { .. }
            | Event::MarkSet { .. }
            | Event::MarkRemoved { .. }
            | Event::KindNamed { .. }
            | Event::HalvesSet { .. }
    )));

    // Both 0: the token stands for none; once.
    a.setHalves(share, 0, 0).get()?;
    assert!(halves().is_empty());
    assert_eq!(
        told(&chain),
        [(
            Audience::Public,
            Event::HalvesSet {
                token: share,
                a: 0,
                b: 0
            }
        )]
    );
    a.setHalves(share, 0, 0).get()?;
    assert!(told(&chain).is_empty());

    // A HALF THAT IS SWEPT LATER LEAVES THE ROW AS IT IS, and the sweep
    // of the token's own record takes its row.
    a.setHalves(share, one, two).get()?;
    b.setHalves(two, one, share).get()?;
    a.cancel(one, 0).get()?;
    // (A cancelled token is still a token: it may be named as a half.)
    a.setHalves(share, two, one).get()?;
    a.sweep(one, vec![Address::own(alice)], vec![], vec![], true)
        .get()?;
    assert!(a.getToken(one).get()?.is_none());
    assert_eq!(halves(), [(share, two, one), (two, one, share)]);
    // (And a token that is gone is no half any more.)
    // (A token that is gone is no half any more: the word bob's token
    // has is refused when it is said again.)
    refused(
        b.setHalves(two, one, share),
        "the halves are two other tokens that exist",
    );
    b.cancel(two, 0).get()?;
    b.sweep(two, vec![Address::own(bob)], vec![], vec![], true)
        .get()?;
    assert_eq!(halves(), [(share, two, one)]);
    Ok(())
}
