//! The person's history.
//!
//! WHAT ONLY THE EXCHANGE CAN SAY is read from the exchange's own lines of
//! the person (`me.history`): a trade they made as the taker, with its
//! price and its fee; a loan and what was paid back of it. An answer as of
//! the block of an action has that action's line, so a read that follows
//! the person's action is asked AS OF THE ACTION'S BLOCK and waits until
//! the node has finished it; where the node answered earlier than was
//! asked, or the index has not taken that action's record, the history
//! says it is behind. An answer that was too early is asked for once more
//! when a later block is heard of; a record that was not taken is not
//! asked after (no later block brings it): her next action reads her lines
//! again, or she asks.
//!
//! EVERYTHING ELSE IS A TRANSFER OF THEIRS WITH THE EXCHANGE, read from the
//! wallet (its plugin's live `transfersWith`: the person's own history, of
//! which the wallet keeps the exchange's): a deposit, a withdrawal, the
//! proceeds of an order paid to them, funds moved into or out of a margin
//! account, a pool entered or left. Newest first, kept on the device once
//! final, and never read again; a walk that is interrupted goes on where
//! it stood, and leaves no hole; a page that holds few of their transfers,
//! or none, is not the end of it. Every other transfer (the legs of a
//! trade, what a cancel gives back) is walked past: no line is put
//! together from legs, and no kind of line has two sources.

mod common;
use common::*;
use serde_json::{json, Value};

fn history(before: Option<u64>) -> String {
    let before = before
        .map(|seq| format!(", before: \"{seq}\""))
        .unwrap_or_default();
    format!("{{ history(last: 100{before}) {{ seq what token amount incoming final time }} }}")
}

fn deposit(host: &mut Host, amount: u64) {
    host.chain
        .transfer(
            "alice",
            BASE,
            &Address::wallet("alice"),
            &Address::spot("alice"),
            amount,
            "deposit",
        )
        .unwrap();
}

/// One payment of alice's to bob, out of her own balance: an entry of HER
/// history that the exchange has no part in. The wallet reads it and
/// leaves it out of what it answers the exchange.
fn pays_bob(host: &mut Host) {
    host.chain
        .transfer(
            "alice",
            QUOTE,
            &Address::wallet("alice"),
            &Address::wallet("bob"),
            1,
            "",
        )
        .unwrap();
}

/// `count` deposits of alice, a few a block; after each of them `between`
/// payments of hers to bob.
fn deposits_among(host: &mut Host, count: usize, between: usize) {
    for n in 0..count {
        deposit(host, 1 + n as u64);
        for _ in 0..between {
            pays_bob(host);
        }
        if n % 7 == 6 {
            host.block();
        }
    }
    host.block();
}

/// `count` deposits of alice, a few a block.
fn deposits(host: &mut Host, count: usize) {
    deposits_among(host, count, 0);
}

/// Every transfer between alice and the exchange, newest first.
fn all_of(host: &Host) -> Vec<u64> {
    let hers = |a: &Address| a.trustee == "ex" && a.beneficiary == "alice";
    host.chain
        .tokens
        .log
        .iter()
        .rev()
        .filter(|r| hers(&r.from) || hers(&r.to))
        .map(|r| r.seq)
        .collect()
}

/// Every entry of alice's own history (what the wallet reads a page of),
/// newest first.
fn entries_of(host: &Host) -> Vec<u64> {
    let hers = |a: &Address| a.trustee == "alice" || a.beneficiary == "alice";
    host.chain
        .tokens
        .log
        .iter()
        .rev()
        .filter(|r| hers(&r.from) || hers(&r.to))
        .map(|r| r.seq)
        .collect()
}

/// The pages of her transfers asked of the wallet since last asked: of
/// each, the entry it was to go on after (none: the newest page).
fn pages(host: &mut Host) -> Vec<Option<u64>> {
    std::mem::take(&mut host.wallet.with_opened)
}

fn seqs(answer: &Value) -> Vec<u64> {
    answer["history"]
        .as_array()
        .unwrap_or_else(|| panic!("the history: {answer}"))
        .iter()
        .map(|e| {
            e["seq"]
                .as_u64()
                .or_else(|| e["seq"].as_str().and_then(|s| s.parse().ok()))
                .expect("a seq")
        })
        .collect()
}

/// The whole history as a view pages through it: `last: 100`, then
/// `before` the last seq shown, until a page comes short. Its lines.
fn paged_lines(host: &mut Host) -> Vec<Value> {
    let mut all: Vec<Value> = Vec::new();
    let mut last = None;
    loop {
        let query = host.open(&history(last));
        let page = host.latest(&query);
        host.close(query);
        last = seqs(&page).last().copied().or(last);
        let lines = page["history"].as_array().unwrap().clone();
        let short = lines.len() < 100;
        all.extend(lines);
        if short {
            return all;
        }
    }
}

fn paged(host: &mut Host) -> Vec<u64> {
    seqs(&json!({ "history": paged_lines(host) }))
}

#[test]
fn a_page_of_history_is_read_once_and_never_again() {
    let mut host = Host::with_market();
    deposits(&mut host, 250);
    // (Old enough to be final by the clock: an hour and more.)
    host.block_after(2 * 3600);
    pages(&mut host);
    let whole = paged(&mut host);
    assert_eq!(whole, all_of(&host), "every record, newest first");
    let asked = pages(&mut host);
    assert_eq!(
        (asked.len(), asked[0]),
        (3, None),
        "250 records: three pages of at most 100, the first from the newest: {asked:?}"
    );
    assert_eq!(
        host.table_len("HistoryRow"),
        250,
        "final records are kept on the device"
    );

    // The view pages through it again; time passes; the chain moves on with somebody else's actions.
    host.act("bob", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block_after(600);
    assert_eq!(paged(&mut host), whole);
    assert_eq!(pages(&mut host), vec![], "what is held is not read again");

    // THE APP IS OPENED AGAIN (the module is new; the device is the same):
    // ONE page, the newest, which meets what the device holds.
    host.sign_in("alice");
    assert_eq!(paged(&mut host), whole);
    assert_eq!(
        pages(&mut host),
        vec![None],
        "the newest page alone: the 150 older records came from the device"
    );

    // The person's own action brings what is new: one page, from the newest down to what is held.
    let query = host.open(&history(None));
    host.latest(&query);
    pages(&mut host);
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 77u64, "SPOT".to_string(), None::<u32>, false)),
    );
    assert_eq!(receipt.state, api::state::APPLIED);
    // (Her lines at the exchange are read with it, as of her action's block: the view is answered when the
    // node has finished that block.)
    host.block();
    let newest = host.latest(&query);
    assert_eq!(newest["history"][0]["what"], json!("DEPOSIT"));
    assert_eq!(newest["history"][0]["amount"], json!(77));
    assert_eq!(
        newest["history"][0]["final"],
        json!(false),
        "seen once and new: not final yet"
    );
    assert_eq!(pages(&mut host), vec![None]);
}

#[test]
fn an_interrupted_walk_goes_on_where_it_stood_and_leaves_no_hole() {
    let mut host = Host::with_market();
    deposits(&mut host, 30);
    host.block_after(2 * 3600);
    let held = paged(&mut host);
    assert_eq!(held.len(), 30);
    // While the app is closed, 350 more.
    deposits(&mut host, 350);
    host.block_after(2 * 3600);
    host.sign_in("alice");
    pages(&mut host);
    // The walk from the newest: its first page comes, its second does not (the wallet cannot reach the node).
    host.wallet.fail_with_after = Some(1);
    let query = host.open(&history(None));
    let shown = seqs(&host.latest(&query));
    assert_eq!(shown, all_of(&host)[..100], "what came is shown");
    assert_eq!(
        pages(&mut host).len(),
        2,
        "the newest page, and the one that failed"
    );
    host.close(query);
    // The wallet can read again. The view asks again: the walk goes on FROM WHERE IT STOOD.
    host.wallet.fail_with = None;
    let whole = paged(&mut host);
    assert_eq!(
        whole,
        all_of(&host),
        "no hole between what is new and what was held"
    );
    let asked = pages(&mut host);
    assert!(
        asked.iter().all(Option::is_some),
        "nothing is walked from the newest again: {asked:?}"
    );
    let mut distinct = asked.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), asked.len(), "no page is asked for twice");
    // 350 new: the first 100 came before the interruption; 250 more, down to the 30 held: three pages.
    assert_eq!(asked.len(), 3, "{asked:?}");
}

/// A PAGE'S LENGTH SAYS NOTHING. The wallet reads a hundred entries of her
/// history a page and answers the exchange's of them: here every fourth
/// (she paid bob three times after each deposit), so a page holds 25 of
/// her deposits and says that older entries were not read.
#[test]
fn a_short_page_with_more_is_walked_on_and_a_read_that_failed_says_so() {
    let mut host = Host::with_market();
    deposits_among(&mut host, 60, 3);
    host.block_after(2 * 3600);
    pages(&mut host);
    // The view asked for a hundred: the reader walks on while the wallet says so, page after page.
    let first = host.now(&history(None));
    assert_eq!(seqs(&first), all_of(&host), "all 60, in three short pages");
    assert_eq!(all_of(&host).len(), 60);
    assert_eq!(pages(&mut host).len(), 3);
    assert_eq!(
        paged(&mut host),
        all_of(&host),
        "the walk loops on `more`, never on a page's length"
    );
    // While the app is closed, 40 more: the walk down from the newest to what is held
    // is short pages too, and a short page is not the end of it.
    deposits_among(&mut host, 40, 3);
    host.block_after(2 * 3600);
    host.sign_in("alice");
    let first = host.now(&history(None));
    assert_eq!(
        seqs(&first),
        all_of(&host),
        "all 100: no hole between the new and the held"
    );
    // A read of the person's history that the node could not finish (`MockTokens::ends`: a run cut short):
    // the wallet's field fails in the node's words, and the view is told those words: no page of records.
    let refused = format!("the node refused the query (500): {ENDED}");
    let mut host = Host::with_market();
    host.chain.tokens.ends = Some(ENDED.into());
    let query = host.open(&history(None));
    let answer = host.answers(&query).pop().unwrap().2;
    assert_eq!(
        (
            &answer["data"]["history"],
            answer["errors"][0]["message"].as_str()
        ),
        (&Value::Null, Some(refused.as_str())),
        "{answer}"
    );
    // THE SAME FOR A WALK BEGUN BESIDE THE VIEW (the wallet says her balance moved): a history that is
    // shown and holds nothing does not go on saying "nothing" when the newer records could not be read.
    // It fails in the same words.
    let mut host = Host::with_market();
    // (As a page has it: her balances are shown too, so the wallet is asked and says when one moves.)
    let balances = host.open("{ balances { token { id } spot } }");
    host.latest(&balances);
    let query = host.open(&history(None));
    let shown = host.answers(&query).pop().unwrap().2;
    assert_eq!(
        shown["data"]["history"],
        json!([]),
        "she has no transfer with the exchange yet: {shown}"
    );
    host.chain.tokens.ends = Some(ENDED.into());
    pages(&mut host);
    deposit(&mut host, 5);
    host.block();
    let answer = host
        .answers(&query)
        .pop()
        .expect("the view is answered again when the walk ended");
    let answer = answer.2;
    assert_eq!(
        (
            &answer["data"]["history"],
            answer["errors"][0]["message"].as_str()
        ),
        (&Value::Null, Some(refused.as_str())),
        "{answer}"
    );
    // Asked ONCE: what could not be read is the failure, and is not asked for again to say so.
    assert_eq!(pages(&mut host).len(), 1);
}

/// AN EMPTY PAGE IS NOT THE END. Her newest entries are none of them hers
/// with the exchange (she paid bob 250 times since her last deposit): the
/// wallet answers pages that hold NO transfer and says that older entries
/// were not read. The walk goes on from the last entry the wallet READ,
/// and her deposits, which are older than all of that, are shown.
#[test]
fn an_empty_page_with_more_is_not_the_end_of_the_walk() {
    let mut host = Host::with_market();
    deposits(&mut host, 3);
    for n in 0..250 {
        pays_bob(&mut host);
        if n % 50 == 49 {
            host.block();
        }
    }
    host.block_after(2 * 3600);
    pages(&mut host);
    let shown = host.now(&history(None));
    assert_eq!(all_of(&host).len(), 3);
    assert_eq!(
        seqs(&shown),
        all_of(&host),
        "her three deposits, under 250 entries that are not the exchange's"
    );
    let entries = entries_of(&host);
    assert_eq!(
        pages(&mut host),
        vec![None, Some(entries[99]), Some(entries[199])],
        "two pages that held no transfer, each gone on from at the last entry the wallet READ"
    );

    // THE APP IS OPENED AGAIN: ONE page. It holds no transfer, and it read down to what was read before.
    host.sign_in("alice");
    assert_eq!(seqs(&host.now(&history(None))), all_of(&host));
    assert_eq!(
        pages(&mut host),
        vec![None],
        "the newest page reads down into what was read: nothing below it is asked for again"
    );

    // She deposits once more and pays bob 120 times. The walk from the newest: a page of 100 payments (no
    // transfer; newer than all that was read); a page with her deposit, which ends 79 entries into the older
    // ones, still above the entry the walk before had read down to; and a page that reads past that entry.
    // THAT PAGE ENDS THE WALK, though no transfer of hers is in it: what is below it was read.
    deposit(&mut host, 9);
    for _ in 0..120 {
        pays_bob(&mut host);
    }
    host.block_after(2 * 3600);
    host.sign_in("alice");
    let shown = host.now(&history(None));
    assert_eq!(all_of(&host).len(), 4);
    assert_eq!(
        seqs(&shown),
        all_of(&host),
        "her new deposit above the three"
    );
    let entries = entries_of(&host);
    assert_eq!(
        pages(&mut host),
        vec![None, Some(entries[99]), Some(entries[199])],
        "three pages, and none below the one that read down into what was read before"
    );
}

/// THE PERSON'S OWN LINES ARE ANSWERED TO THE PERSON'S SESSION and to nobody else (`query-service`, `me`).
/// Where the node no longer knows the session, their read comes back 200 with the service's words in the
/// body, and the history says it could not be read, in those words: never "none", and not her transfers
/// alone as if she had no line. (The words are held to the chain by the join: `tests/src/join/wire.rs`.)
#[test]
fn a_history_the_query_service_refuses_the_reader_is_not_read_and_says_the_services_words() {
    let mut host = Host::with_market();
    deposits(&mut host, 3);
    host.no_session = true;
    let query = host.open(&history(None));
    let answer = host.answers(&query).pop().unwrap().2;
    assert_eq!(answer["data"]["history"], Value::Null, "{answer}");
    let words = answer["errors"][0]["message"].as_str().unwrap_or_default();
    assert!(
        words.contains("permission denied: this is answered to 'alice' only, signed in to ex"),
        "{answer}"
    );
    // The session is known again: asked anew by the view, the records are there.
    host.no_session = false;
    host.close(query);
    assert_eq!(paged(&mut host), all_of(&host));
    assert_eq!(all_of(&host).len(), 3);
}

/// THE OTHER WAY ROUND. Her trade is the exchange's to say, and was read; her transfers are the wallet's to
/// say, and its read of them did not come, on a device that keeps none of them. The history says that it
/// could not be read, in the node's words: never her trade alone, as if she had deposited nothing.
#[test]
fn a_history_whose_transfers_were_never_read_is_not_her_trades_alone() {
    let mut host = Host::with_market();
    deposits(&mut host, 3);
    host.act("alice", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block();
    host.chain.tokens.ends = Some(ENDED.into());
    let query = host.open(&history(None));
    let answer = host.answers(&query).pop().unwrap().2;
    let refused = format!("the node refused the query (500): {ENDED}");
    assert_eq!(
        (
            &answer["data"]["history"],
            answer["errors"][0]["message"].as_str()
        ),
        (&Value::Null, Some(refused.as_str())),
        "{answer}"
    );
    // The wallet reads again: asked anew by the view, her trade above her deposits.
    host.chain.tokens.ends = None;
    host.close(query);
    let shown = host.now(&history(None));
    let whats: Vec<&str> = shown["history"]
        .as_array()
        .unwrap_or_else(|| panic!("{shown}"))
        .iter()
        .map(|line| line["what"].as_str().unwrap())
        .collect();
    assert_eq!(whats, ["FILL", "DEPOSIT", "DEPOSIT", "DEPOSIT"], "{shown}");
}

/// Met on a node (2026-12-18): the history says it could not be read; then a balance of the person's moves,
/// the walk for newer records begins beside the views, and WHILE ITS PAGE WAS OUT the history answered with
/// the rows held, of which there are none: "No history" of what was never read.
#[test]
fn while_a_walk_is_under_way_a_history_that_was_never_read_is_not_said_to_be_empty() {
    let mut host = Host::with_market();
    host.chain.tokens.ends = Some(ENDED.into());
    // (As a page has it: her balances are shown too, so the wallet is asked and says when one moves.)
    let balances = host.open("{ balances { token { id } spot } }");
    host.latest(&balances);
    let shown = host.open(&history(None));
    let unread = |answer: &Value| {
        answer["data"]["history"].is_null()
            && answer["errors"].as_array().is_some_and(|e| !e.is_empty())
    };
    assert!(
        unread(&host.latest_response(&shown)),
        "the read is refused: not read, and not none"
    );
    // The wallet's reads of her history are on their way from now on.
    host.wallet.slow_with = true;
    // A balance of alice's moves (a deposit from another device of hers): the walk begins beside the views.
    deposit(&mut host, 500);
    host.block();
    assert_eq!(host.wallet.with_lives.len(), 1, "the walk's page is out");
    let said: Vec<Value> = host
        .answers(&shown)
        .into_iter()
        .map(|(_, _, answer)| answer)
        .collect();
    assert!(
        said.iter().all(unread),
        "nothing is said of the history but that it is not read: {said:?}"
    );
    // A view opens the history meanwhile (what failed before is asked for again): it waits for that page.
    let second = host.open(&history(None));
    // (WAITS: it says nothing at all until the page came. Not "none", and not a failure of its own making.)
    let said: Vec<Value> = host
        .answers(&second)
        .into_iter()
        .map(|(_, _, answer)| answer)
        .collect();
    assert_eq!(
        said,
        Vec::<Value>::new(),
        "the view that opened meanwhile waits for the page that is out"
    );
    // The wallet's read comes back refused; both say what the first said.
    host.wallet.slow_with = false;
    host.wallet_decided();
    assert!(unread(&host.latest_response(&second)));
    assert!(host
        .answers(&shown)
        .iter()
        .all(|(_, _, answer)| unread(answer)));
}

/// The same where NOTHING MARKS THE HISTORY DUE AGAIN while the page is out (no view of the balances: the
/// wallet is not asked for them and says nothing). The walk begun beside the views took what was due with it;
/// a view asked again meanwhile, by whatever else changed, must still not say "none" of what was never read.
#[test]
fn a_history_asked_again_while_the_walk_begun_beside_it_is_out_is_not_said_to_be_empty() {
    let mut host = Host::with_market();
    host.chain.tokens.ends = Some(ENDED.into());
    let orders = host.open("{ orders { id } }");
    host.latest(&orders);
    let shown = host.open(&history(None));
    let unread = |answer: &Value| {
        answer["data"]["history"].is_null()
            && answer["errors"].as_array().is_some_and(|e| !e.is_empty())
    };
    assert!(
        unread(&host.latest_response(&shown)),
        "the read is refused: not read, and not none"
    );
    assert_eq!(host.wallet.with_opened.len(), 1);
    host.wallet.slow_with = true;
    // An order of alice's from another device of hers: her own event, and the walk for newer records begins.
    host.act("alice", limit(1, 1, 1_000, 300, 100)).unwrap();
    host.block();
    assert_eq!(
        (host.wallet.with_opened.len(), host.wallet.with_lives.len()),
        (2, 1),
        "the walk's page is out"
    );
    // The picture changes meanwhile (somebody's trade), and the history is asked again.
    host.act("bob", take(1, 0, 1_000, 1_000, 1)).unwrap();
    host.block();
    let said: Vec<Value> = host
        .answers(&shown)
        .into_iter()
        .map(|(_, _, answer)| answer)
        .collect();
    assert!(
        said.iter().all(unread),
        "asked again while the walk's page is out, the history is said to be empty: {said:?}"
    );
    // The wallet's read comes back refused: it is what it was, not read.
    host.wallet.slow_with = false;
    host.wallet_decided();
    assert!(host
        .answers(&shown)
        .iter()
        .all(|(_, _, answer)| unread(answer)));
}

// ---------------------------------------------------------------- the person's own lines

/// The history as the page asks for it, and how it stands.
const SHOWN: &str = "{ history(last: 100) { seq what market side order token amount incoming base quote fee avg { quote base } time } historyState { behind failed } }";
/// (As a page has it: the person's orders are shown above the history, so their own part of the exchange is
/// subscribed to, and the blocks are heard of.)
const ORDERS: &str = "{ orders { id market remaining claimable } }";
/// (And their balances: the wallet is asked, and says when one moves.)
const BALANCES: &str = "{ balances { token { id } spot } }";

fn current() -> Value {
    json!({ "behind": false, "failed": null })
}

fn behind() -> Value {
    json!({ "behind": true, "failed": null })
}

/// A history that a view keeps open: what it was last told.
struct View {
    query: Query,
    said: Value,
}

impl View {
    fn open(host: &mut Host) -> View {
        let query = host.open(SHOWN);
        let said = host.latest(&query);
        View { query, said }
    }

    /// Its lines, newest first, each without its place in the list (`seq`); and how the history stands.
    fn now(&mut self, host: &mut Host) -> (Vec<Value>, Value) {
        if let Some((_, _, answer)) = host.answers(&self.query).pop() {
            self.said = answer["data"].clone();
        }
        let lines = self.said["history"]
            .as_array()
            .unwrap_or_else(|| panic!("the history: {}", self.said))
            .iter()
            .map(|line| {
                let mut line = line.clone();
                line.as_object_mut().unwrap().remove("seq");
                line
            })
            .collect();
        (lines, self.said["historyState"].clone())
    }
}

/// Alice's own take in market 1, as her view sends it.
fn takes(host: &mut Host, side: &str, amount: u64) {
    let worst = match side {
        "BUY" => api::RatioInput {
            quote: 1_000,
            base: 1,
        },
        _ => api::RatioInput {
            quote: 1,
            base: 1_000,
        },
    };
    let receipt = host.intent(
        "take",
        psio::to_pssz(&(1u32, side.to_string(), amount, worst, 0u64)),
    );
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
}

/// Alice's own limit order in market 1, as her view sends it.
fn places(host: &mut Host, side: &str, amount: u64, quote: u64, base: u64) {
    let receipt = host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: side.into(),
            amount,
            limit: api::RatioInput { quote, base },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
}

/// The trades of the open block, as the exchange's own events say them: (side, base, quote, fee, time).
fn traded(host: &Host) -> Vec<(u8, u64, u64, u64, u32)> {
    host.chain
        .blocks
        .last()
        .unwrap()
        .events
        .iter()
        .filter_map(|e| match e {
            ex_model::Event::Traded {
                side,
                base,
                quote,
                fee,
                time,
                ..
            } => Some((*side, *base, *quote, *fee, *time)),
            _ => None,
        })
        .collect()
}

/// What the line of a trade must say, from the trade's own event: what the taker got, both sides of the
/// deal, its fee and its average price; `order`: the order the placing left resting.
fn fill(event: (u8, u64, u64, u64, u32), order: Option<u64>) -> Value {
    let (side, base, quote, fee, time) = event;
    let buy = side == 0;
    json!({
        "what": "FILL", "market": 1, "side": if buy { "BUY" } else { "SELL" }, "order": order,
        "token": if buy { BASE } else { QUOTE }, "amount": if buy { base } else { quote }, "incoming": true,
        "base": base, "quote": quote, "fee": fee, "avg": { "quote": quote, "base": base }, "time": time,
    })
}

/// What the line of a payout must say: the proceeds of ONE order, of the one token they are of (the other:
/// null), and the order. Nothing of a trade is in it: no side, no fee, no price.
fn payout(base: u64, quote: u64, order: u64, time: u32) -> Value {
    assert!((base == 0) != (quote == 0), "a payout is of one token");
    json!({
        "what": "PAYOUT", "market": 1, "side": null, "order": order,
        "token": if base != 0 { BASE } else { QUOTE }, "amount": if base != 0 { base } else { quote },
        "incoming": true, "base": (base != 0).then_some(base), "quote": (quote != 0).then_some(quote),
        "fee": null, "avg": null, "time": time,
    })
}

/// What the line of a pool entered or left must say: the shares she was handed (an entry) or handed back (an
/// exit: incoming, for what she was paid), and what was pooled of each token for them (none: null).
fn pool_line(what: &str, share: u32, shares: u64, base: u64, quote: u64, time: u32) -> Value {
    json!({
        "what": what, "market": 1, "side": null, "order": null,
        "token": share, "amount": shares,
        "incoming": what == "EXIT", "base": (base != 0).then_some(base), "quote": (quote != 0).then_some(quote),
        "fee": null, "avg": null, "time": time,
    })
}

/// The reads of the person's own lines since last asked.
fn line_reads(host: &mut Host) -> Vec<String> {
    host.reads_taken()
        .into_iter()
        .filter(|read| read.contains("history("))
        .collect()
}

/// THE LINE OF A TRADE MADE IN BLOCK B IS IN AN ANSWER AS OF BLOCK B. So the read that follows the person's own
/// action is asked as of the action's block: it waits until the node has finished that block, and has the
/// line. Nothing is said of the history meanwhile.
#[test]
fn a_take_is_one_line_with_the_trades_own_figures_read_as_of_its_own_block() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    assert_eq!(view.now(&mut host), (vec![], current()), "read, and none");
    host.reads_taken();

    takes(&mut host, "BUY", 5_000);
    let trades = traded(&host);
    assert_eq!(trades.len(), 1);
    let reads = line_reads(&mut host);
    assert_eq!(
        (reads.len(), host.reads_waiting()),
        (1, 1),
        "ONE read of her lines, asked as of her action's block, which the node has not finished: {reads:?}"
    );
    assert!(
        reads[0].contains("indexed(market: 1)"),
        "with it, how the index stands in the market of her action: {reads:?}"
    );
    let meanwhile = host.answers(&view.query);
    assert!(
        meanwhile
            .iter()
            .all(|(_, _, answer)| answer["data"] == view.said),
        "nothing else is said of the history until that read came: {meanwhile:?}"
    );

    host.block();
    assert_eq!(
        host.reads_waiting(),
        0,
        "the block is finished: the read came"
    );
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], None)], current())
    );
    assert_eq!(
        line_reads(&mut host),
        Vec::<String>::new(),
        "one read for one action"
    );

    // A sell: what she got is the quote.
    takes(&mut host, "SELL", 2_000);
    let sold = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(sold[0], None), fill(trades[0], None)], current()),
        "newest first"
    );
}

/// Two takes of one block are two lines: nothing joins them, and one read brings both.
#[test]
fn two_takes_in_one_block_are_two_lines() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    host.reads_taken();
    takes(&mut host, "BUY", 5_000);
    takes(&mut host, "BUY", 5_000);
    let trades = traded(&host);
    assert_eq!(trades.len(), 2);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (
            vec![fill(trades[1], None), fill(trades[0], None)],
            current()
        )
    );
    assert_eq!(line_reads(&mut host).len(), 1, "one read brought both");
}

/// A placing that traded is a trade's line, and names the order it left resting. A claim that pays proceeds
/// is a payout's line, and names its order. A `cancelAll` that pays the proceeds of two orders is TWO lines,
/// a line an order. EACH PAYOUT IS SHOWN ONCE: it is her transfer out of the market's proceeds, and the
/// exchange's own line of the same payout is not put beside it. A placing that only rests, a maker's fill,
/// and what a cancel gives back of the order itself are no line.
#[test]
fn a_payout_is_one_line_an_order_and_is_shown_once() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    let ids = |host: &mut Host, orders: &Query| -> Vec<u64> {
        host.latest(orders)["orders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_u64().unwrap())
            .collect()
    };

    // A bid above the market that trades and rests: a trade's line, which names the order it left.
    places(&mut host, "BUY", 3_000_000, 205, 100);
    let trades = traded(&host);
    assert_eq!(trades.len(), 1, "it traded");
    host.block();
    let bid = ids(&mut host, &orders);
    assert_eq!(bid.len(), 1, "and left an order");
    let bought = fill(trades[0], Some(bid[0]));
    assert_eq!(view.now(&mut host), (vec![bought.clone()], current()));

    // Two asks above it: they rest. No line.
    places(&mut host, "SELL", 400_000, 220, 100);
    places(&mut host, "SELL", 400_000, 222, 100);
    assert_eq!(traded(&host), vec![]);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![bought.clone()], current()),
        "a placing that rests is no line"
    );
    let asks: Vec<u64> = ids(&mut host, &orders)
        .into_iter()
        .filter(|id| *id != bid[0])
        .collect();
    assert_eq!(asks.len(), 2);

    // Bob buys through both levels. Not her line: a maker's fill.
    host.act("bob", take(1, 0, 1_000_000, 1_000, 1)).unwrap();
    host.block();
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![bought.clone()], current()),
        "a maker's fill is no line"
    );
    // (What a claim or a cancel PAYS each: all its generation is due, each being alone in its own.)
    let earned: Vec<u64> = asks
        .iter()
        .map(|id| host.chain.model.order_pays(*id).unwrap())
        .collect();
    assert!(
        earned[0] > 0 && earned[1] > 0 && earned[0] != earned[1],
        "both earned: {earned:?}"
    );

    // She claims the first: a payout of its proceeds, which names it.
    let receipt = host.intent("claim", psio::to_pssz(&(asks[0],)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    let claimed_at = host.chain.time;
    host.block();
    let first = payout(0, earned[0], asks[0], claimed_at);
    assert_eq!(
        view.now(&mut host),
        (vec![first.clone(), bought.clone()], current()),
        "ONE line of the claim: her transfer, and not the exchange's line of it too"
    );
    // (The exchange does keep a line of that payout: it is what is not shown a second time.)
    let kept = &host.chain.people["alice"].lines;
    assert!(
        kept.iter()
            .any(|line| { line.kind == ex_mock_backends::ex::LINE_PAID && line.order == asks[0] }),
        "the exchange's own line of the payout: {kept:?}"
    );

    // Carol sells down into her bid. Then she cancels everything: the second ask's proceeds (quote) and the
    // bid's (base) are a line each, each of its own order; what the cancel gives back of the orders
    // themselves (the rest of the bid's quote, the rest of the asks' base) is no line.
    host.act("carol", take(1, 1, 900_000, 1, 1_000)).unwrap();
    host.block();
    let got = host.chain.model.order_pays(bid[0]).unwrap();
    assert!(got > 0, "the bid earned base");
    let (rests, _) = host.chain.model.order_figures(bid[0]).unwrap();
    assert!(rests > 0, "and has a rest that the cancel gives back");
    let receipt = host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    let cancelled_at = host.chain.time;
    host.block();
    let (lines, stands) = view.now(&mut host);
    assert_eq!(stands, current());
    assert_eq!(
        lines.len(),
        4,
        "two payouts, the claim, the trade: {lines:?}"
    );
    // (Both are of one second: which stands above is the order the exchange paid them in.)
    let by_order = |mut lines: Vec<Value>| {
        lines.sort_by_key(|line| line["order"].as_u64());
        lines
    };
    assert_eq!(
        by_order(lines[..2].to_vec()),
        by_order(vec![
            payout(got, 0, bid[0], cancelled_at),
            payout(0, earned[1], asks[1], cancelled_at)
        ]),
        "a line an order, and nothing summed"
    );
    assert_eq!(lines[2..], [first, bought]);
}

/// A POOL ENTERED OR LEFT IS ONE LINE, READ FROM THE TRANSFER OF THE SHARES: the shares she was handed (an
/// entry) or handed back (an exit), and what went into the pool for them, or came out of it, of each token,
/// as that transfer's note says both. An entry that converts is still ONE line, and nothing of the
/// conversion's trade is in it: no FILL, no fee, no price; nor is a line made of the transfer of either
/// token. (carol made the market: alice has no line of that.)
#[test]
fn a_pool_entered_or_left_is_one_line_of_the_shares_and_of_what_was_pooled() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    assert_eq!(view.now(&mut host), (vec![], current()));
    let share = host.chain.model.markets[&1].share_token;
    let held = |host: &Host, token: u32| {
        host.chain
            .model
            .ledger
            .balance(&Address::spot("alice"), token)
    };
    // (An entry: the time it was made at, and the shares she was handed for it.)
    let enters = |host: &mut Host, base: u64, quote: u64| -> (u32, u64) {
        let had = held(host, share);
        let receipt = host.intent("enter_pool", psio::to_pssz(&(1u32, base, quote, 0u64)));
        assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
        (host.chain.time, held(host, share) - had)
    };

    // In the pool's own proportion (10,000,000 : 20,000,000): nothing is converted, and the line is what
    // she gave.
    let (time, shares) = enters(&mut host, 100_000, 200_000);
    assert!(shares > 0);
    assert_eq!(traded(&host), vec![], "nothing to convert");
    host.block();
    let first = pool_line("ENTER", share, shares, 100_000, 200_000, time);
    assert_eq!(view.now(&mut host), (vec![first.clone()], current()));

    // With base alone: a part of it is sold to the pool first (a trade, on the tape). ONE line: what was
    // then paid in for the shares, of both tokens, as the exchange's own answer says it.
    let asked = Action::EnterPool {
        market: 1,
        base: 300_000,
        quote: 0,
        at_least: 0,
    };
    let answer = host
        .chain
        .model
        .clone()
        .apply(host.chain.time, "alice", &asked)
        .unwrap()
        .result;
    let ex_model::Answer::Enter(e) = answer else {
        panic!("{answer:?}")
    };
    assert!(
        e.paid_in.base > 0 && e.paid_in.base < 300_000 && e.paid_in.quote > 0,
        "the entry is to convert: {e:?}"
    );
    let (time, shares) = enters(&mut host, 300_000, 0);
    assert_eq!(traded(&host).len(), 1, "the conversion is a trade");
    host.block();
    let second = pool_line(
        "ENTER",
        share,
        shares,
        e.paid_in.base,
        e.paid_in.quote,
        time,
    );
    assert_eq!(
        view.now(&mut host),
        (vec![second.clone(), first.clone()], current()),
        "one line, and nothing of the trade in it"
    );

    // She leaves with half her shares: what the pool paid her, of each token, is what her balances rose by.
    let shares = held(&host, share) / 2;
    let had = (held(&host, BASE), held(&host, QUOTE));
    let receipt = host.intent("exit_pool", psio::to_pssz(&(1u32, shares, 0u64, 0u64)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    let time = host.chain.time;
    host.block();
    let got = (held(&host, BASE) - had.0, held(&host, QUOTE) - had.1);
    assert!(got.0 > 0 && got.1 > 0, "{got:?}");
    assert_eq!(
        view.now(&mut host),
        (
            vec![
                pool_line("EXIT", share, shares, got.0, got.1, time),
                second,
                first
            ],
            current()
        )
    );
}

/// Of her transfers with the exchange the legs of a placing and of a trade, and what a cancel gives back of
/// the order itself, are no line: they are walked past. Her deposit, the payout of her order and her
/// withdrawal are, and the list is one, by time.
#[test]
fn the_legs_of_a_trade_and_what_a_cancel_gives_back_are_no_lines_and_the_list_is_one_by_time() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    let brief = |lines: &[Value]| -> Vec<(String, u64, u64)> {
        lines
            .iter()
            .map(|l| {
                (
                    l["what"].as_str().unwrap().to_string(),
                    l["token"].as_u64().unwrap(),
                    l["amount"].as_u64().unwrap(),
                )
            })
            .collect()
    };

    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 77u64, "SPOT".to_string(), None::<u32>, false)),
    );
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    host.block();
    places(&mut host, "SELL", 400_000, 210, 100);
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    host.act("bob", take(1, 0, 400_000, 1_000, 1)).unwrap();
    host.block();
    let (rests, _) = host.chain.model.order_figures(id).unwrap();
    // What the claim pays: the order is alone in its generation, so all the generation is due.
    let earned = host.chain.model.order_pays(id).unwrap();
    assert!(rests > 0 && earned > 0, "filled in part: {rests} {earned}");
    let receipt = host.intent("claim", psio::to_pssz(&(id,)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    host.block();
    // (The cancel gives the rest of the order back, out of its price level's row, and pays no proceeds: they
    // were claimed.)
    let receipt = host.intent("cancel", psio::to_pssz(&(id,)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    let back = host.chain.tokens.log.last().unwrap().clone();
    assert_eq!(
        (back.amount, back.to.clone(), back.from.kind),
        (rests, Address::spot("alice"), ex_model::ledger::kind::LEVEL),
        "what the cancel gave back: {back:?}"
    );
    host.block();
    // (And she takes: the legs of her own trade are transfers of hers with the exchange too.)
    takes(&mut host, "BUY", 5_000);
    let bought = traded(&host);
    host.block();
    let receipt = host.intent("withdraw", psio::to_pssz(&(QUOTE, 345u64)));
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    host.block();

    let (lines, stands) = view.now(&mut host);
    assert_eq!(
        (brief(&lines), stands),
        (
            vec![
                ("WITHDRAW".to_string(), QUOTE as u64, 345),
                ("FILL".to_string(), BASE as u64, bought[0].1),
                ("PAYOUT".to_string(), QUOTE as u64, earned),
                ("DEPOSIT".to_string(), BASE as u64, 77),
            ],
            current()
        ),
        "her deposit, the payout of her order, her trade, her withdrawal: newest first"
    );
    assert!(
        all_of(&host).len() > 6,
        "her transfers with the exchange are more than these: the legs of the placing, of the cancel and of the trade"
    );

    // A page of two, and the page before its last line.
    let page = host.now("{ history(last: 2) { seq what } }");
    let whats = |page: &Value| -> Vec<String> {
        page["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["what"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(whats(&page), ["WITHDRAW", "FILL"]);
    let last = seqs(&page)[1];
    let older = host.now(&format!(
        "{{ history(last: 2, before: \"{last}\") {{ seq what }} }}"
    ));
    assert_eq!(whats(&older), ["PAYOUT", "DEPOSIT"]);
    // Only her trades and payouts.
    let own = host.now("{ history(what: [\"FILL\", \"PAYOUT\"]) { seq what } }");
    assert_eq!(whats(&own), ["FILL", "PAYOUT"]);
}

/// A RECORD THE INDEX HAS NOT TAKEN. Her lines are read as of her action's block, and the index has not taken
/// that action's record (its writer did not run): the history says so (it does not claim to be current with
/// the trade missing). NOTHING ASKS AGAIN BY ITSELF: a later block does not bring a record that was not
/// taken, so no block that is heard of reads her lines again, and no clock does. What reads them is what
/// always does: here, her next action.
#[test]
fn a_history_whose_record_the_index_has_not_taken_says_so_and_no_later_block_reads_it_again() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    // The index stands still: it takes no record.
    host.chain.index_stopped = true;
    takes(&mut host, "BUY", 5_000);
    let first = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![], behind()),
        "read as of her trade's block, and the index has not taken its record"
    );
    host.reads_taken();
    let slept = host.slept.len();

    // The index runs again, and blocks are heard of: nothing is read, and the history says what it said.
    host.chain.index_stopped = false;
    host.block();
    host.block();
    assert_eq!(
        line_reads(&mut host),
        Vec::<String>::new(),
        "no block asks again"
    );
    assert_eq!(view.now(&mut host), (vec![], behind()));
    assert_eq!(host.slept.len(), slept, "and no wake-up was asked for it");

    // Her next action: her lines are read as of its block, the index has taken every record, both are there.
    takes(&mut host, "SELL", 1_000);
    let second = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(second[0], None), fill(first[0], None)], current())
    );
    assert_eq!(
        line_reads(&mut host).len(),
        1,
        "read once, as of her action"
    );
}

/// A trade she made on another device: this one hears of it from the wallet (her balance moved), and reads
/// her lines as of the block the wallet speaks of.
#[test]
fn a_trade_made_on_another_device_is_read_when_the_wallet_says_her_balance_moved() {
    let mut host = Host::with_market();
    let balances = host.open(BALANCES);
    host.latest(&balances);
    let mut view = View::open(&mut host);
    host.act("alice", take(1, 0, 5_000, 1_000, 1)).unwrap();
    let trades = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], None)], current())
    );
}

/// A placing she made on another device that traded: this one hears of it by the event of her order (no view
/// shows her balances here, so the wallet says nothing), and reads her lines as of that event's block.
#[test]
fn a_placing_made_on_another_device_is_read_when_her_orders_event_is_heard() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    host.act("alice", limit(1, 0, 3_000_000, 215, 100)).unwrap();
    let trades = traded(&host);
    assert_eq!(trades.len(), 1, "it traded");
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], Some(id))], current())
    );
}

/// THE NODE ANSWERS AT AN EARLIER BLOCK THAN WAS ASKED FOR (it did not have the block yet, and the client gave
/// what it had): the trade is not in what came, the history says it is behind, and it is read again, as of
/// the block that was asked for, when a later block is heard of.
#[test]
fn a_node_that_answers_at_an_earlier_block_than_was_asked_for_leaves_the_history_behind() {
    let mut host = Host::with_market();
    let balances = host.open(BALANCES);
    host.latest(&balances);
    let mut view = View::open(&mut host);
    host.early_reads = true;
    // (On another device: this one knows no action of its own to ask the index of.)
    host.act("alice", take(1, 0, 5_000, 1_000, 1)).unwrap();
    let trades = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![], behind()),
        "answered as of the block before the trade's: its line is not in it"
    );
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], None)], current())
    );
}

/// THE PERSON ASKS (Refresh): her lines are read again, though no block was heard of.
#[test]
fn a_history_that_is_behind_is_read_again_when_the_person_asks() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    host.chain.index_stopped = true;
    takes(&mut host, "BUY", 5_000);
    let trades = traded(&host);
    host.block();
    assert_eq!(view.now(&mut host), (vec![], behind()));
    // The index catches up in a block this device hears nothing of.
    host.chain.index_stopped = false;
    host.chain.next_block(host.chain.time + 1);
    assert_eq!(view.now(&mut host), (vec![], behind()), "nothing asked");
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], None)], current())
    );
}

/// The history is read only while a view shows it. An action made while none does is read when a view next
/// opens it, and then too as of the action's block.
#[test]
fn the_history_is_read_only_while_a_view_shows_it() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    // (It was shown once, and is not now.)
    let view = View::open(&mut host);
    host.close(view.query);
    host.reads_taken();

    takes(&mut host, "BUY", 5_000);
    let trades = traded(&host);
    let reads = host.reads_taken();
    assert!(
        reads
            .iter()
            .all(|r| !r.contains("history(") && !r.contains("transfers(")),
        "no view shows the history: it is not read: {reads:?}"
    );
    // A view opens it while the node has not finished the action's block: its read waits for that block.
    let query = host.open(SHOWN);
    assert!(host.quiet(&query), "not answered without her trade");
    assert_eq!(host.reads_waiting(), 1);
    host.block();
    let said = host.latest(&query);
    assert_eq!(said["history"].as_array().unwrap().len(), 1, "{said}");
    assert_eq!(said["history"][0]["amount"], json!(trades[0].1));
    assert_eq!(said["historyState"], current());
}

/// An action of hers that has an event too (an order that trades and rests) and moves her balance is heard
/// of three times: her own applied action, her order's event, the wallet's word. Her lines are read once.
#[test]
fn an_action_heard_of_three_times_is_read_once() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let balances = host.open(BALANCES);
    host.latest(&balances);
    let mut view = View::open(&mut host);
    host.reads_taken();
    places(&mut host, "BUY", 3_000_000, 215, 100);
    let trades = traded(&host);
    assert_eq!(trades.len(), 1);
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], Some(id))], current())
    );
    host.block();
    assert_eq!(line_reads(&mut host).len(), 1);
}

/// THE SAME WHERE THE BLOCK IS HEARD OF BEFORE HER TRANSACTION'S ANSWER COMES (the chain has applied it; the
/// host's answer is on its way): her order's event and the wallet's word bring her line, read as of their
/// block; the answer that comes after is of that same block, and her lines are not read a second time.
#[test]
fn an_action_whose_answer_comes_after_its_block_was_heard_of_is_read_once() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let balances = host.open(BALANCES);
    host.latest(&balances);
    let mut view = View::open(&mut host);
    host.reads_taken();
    host.hold_reply = true;
    let sent = host.send(
        "ex",
        VIEW,
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: "BUY".into(),
            amount: 3_000_000,
            limit: api::RatioInput {
                quote: 215,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
    let trades = traded(&host);
    assert_eq!(trades.len(), 1, "the chain has applied it");
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], Some(id))], current()),
        "her line, by her order's event"
    );
    assert_eq!(line_reads(&mut host).len(), 1);
    // The host's answer comes.
    host.answer_held();
    assert!(host.replies.contains_key(&sent), "her receipt came");
    host.block();
    assert_eq!(
        line_reads(&mut host),
        Vec::<String>::new(),
        "the answer is of the block her lines were read as of: not read again"
    );
    assert_eq!(
        view.now(&mut host),
        (vec![fill(trades[0], Some(id))], current())
    );
}

/// MORE LINES THAN ONE READ GIVES: they are read down, a read after the other, to the oldest the exchange
/// keeps, and a view pages through all of them. The exchange keeps the newest 148 of a person.
#[test]
fn more_lines_than_one_read_gives_are_read_down_to_the_oldest_kept() {
    let mut host = Host::with_market();
    let mut trades = Vec::new();
    for n in 0..160u64 {
        let action = match n % 2 {
            0 => take(1, 0, 5_000 + n, 1_000, 1),
            _ => take(1, 1, 2_000 + n, 1, 1_000),
        };
        host.act("alice", action).unwrap();
        trades.push(*traded(&host).last().unwrap());
        if n % 5 == 4 {
            host.block();
        }
    }
    host.block();
    host.sign_in("alice");
    host.reads_taken();
    let query = host.open(SHOWN);
    let first = host.latest(&query);
    let reads = line_reads(&mut host);
    assert_eq!(
        reads.len(),
        2,
        "the newest hundred, then the rest: {reads:?}"
    );
    assert!(!reads[0].contains("before") && reads[1].contains("before: 60"));
    // The view pages through them.
    let figures = |page: &Value| -> Vec<(u64, u64)> {
        page["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["base"].as_u64().unwrap(), l["quote"].as_u64().unwrap()))
            .collect()
    };
    let mut all = figures(&first);
    assert_eq!(all.len(), 100);
    let last = seqs(&first)[99];
    let older = host.now(&format!(
        "{{ history(last: 100, before: \"{last}\") {{ seq base quote }} }}"
    ));
    all.extend(figures(&older));
    let kept: Vec<(u64, u64)> = trades.iter().rev().take(148).map(|t| (t.1, t.2)).collect();
    assert_eq!(all, kept, "her newest 148 trades, newest first");
    assert_eq!(
        line_reads(&mut host),
        Vec::<String>::new(),
        "what is held is not read again"
    );
}

/// THE EXCHANGE KEEPS HER NEWEST 148 LINES; THE WALLET KEEPS HER TRANSFERS (548 days). Deposits that are
/// older than the oldest line the exchange still has are shown all the same, under her lines: of that time
/// the exchange's own lines are gone (her twelve oldest trades), and what her transfers say of it is not cut
/// off with them.
#[test]
fn a_deposit_older_than_the_oldest_line_the_exchange_keeps_is_still_shown() {
    let mut host = Host::with_market();
    deposits(&mut host, 2);
    host.block_after(100);
    for n in 0..160u64 {
        let action = match n % 2 {
            0 => take(1, 0, 5_000 + n, 1_000, 1),
            _ => take(1, 1, 2_000 + n, 1, 1_000),
        };
        host.act("alice", action).unwrap();
        if n % 5 == 4 {
            host.block();
        }
    }
    host.block();
    host.sign_in("alice");
    let lines = paged_lines(&mut host);
    let whats: Vec<&str> = lines
        .iter()
        .map(|line| line["what"].as_str().unwrap())
        .collect();
    let mut expected = vec!["FILL"; 148];
    expected.extend(["DEPOSIT"; 2]);
    assert_eq!(
        whats, expected,
        "the 148 trades the exchange keeps, and under them her two deposits"
    );
    let oldest_trade = lines[147]["time"].as_u64().unwrap();
    assert!(
        lines[148..]
            .iter()
            .all(|line| line["time"].as_u64().unwrap() < oldest_trade),
        "the deposits are older than the oldest line the exchange keeps"
    );
}

/// A FORK: of her lines nothing of the other fork stands. They are read again, and a trade the new fork does
/// not have is gone from the list.
#[test]
fn after_a_fork_her_lines_are_read_again_and_a_trade_the_new_fork_has_not_is_gone() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    let mut view = View::open(&mut host);
    takes(&mut host, "BUY", 5_000);
    let first = traded(&host);
    host.block();
    takes(&mut host, "BUY", 7_000);
    let second = traded(&host);
    host.block();
    assert_eq!(
        view.now(&mut host),
        (vec![fill(second[0], None), fill(first[0], None)], current())
    );
    // The chain switches to a fork that does not have her second trade.
    let person = host.chain.people.get_mut("alice").unwrap();
    person.lines.pop_back();
    person.written -= 1;
    host.reads_taken();
    host.end_subscriptions("reset");
    assert_eq!(line_reads(&mut host).len(), 1, "read again");
    assert_eq!(view.now(&mut host).0, vec![fill(first[0], None)]);
}

/// A VIEW LETS GO OF ITS QUERY WHILE THE READ OF HER LINES IS OUT (a tab is left): the read is due as it was,
/// and the next view that opens the history asks for it itself. It does not wait for ever for a read nobody
/// is making.
#[test]
fn a_view_that_lets_go_while_her_lines_are_out_does_not_leave_the_next_one_waiting() {
    let mut host = Host::with_market();
    let orders = host.open(ORDERS);
    host.latest(&orders);
    takes(&mut host, "BUY", 5_000);
    let trades = traded(&host);
    host.block();
    // The node's answers to reads as of a block (her lines) are on their way from now on.
    host.hold = vec!["read_at"];
    let first = host.open(SHOWN);
    assert!(host.quiet(&first), "it waits for her lines");
    assert_eq!(host.held_out(), 1, "the read of her lines is out");
    host.close(first);
    let second = host.open(SHOWN);
    assert_eq!(
        host.held_out(),
        2,
        "the next view asks for her lines itself"
    );
    host.answer_held();
    let said = host.latest(&second);
    assert_eq!(said["history"].as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(said["history"][0]["amount"], json!(trades[0].1));
    assert_eq!(said["historyState"], current());
}

/// NO LINE OF HERS IS SHOWN ABOVE A DEPOSIT THAT WAS NOT READ YET. Her transfers come a short page at a time
/// (the wallet reads a hundred entries of her history a page, and most are not the exchange's), and her
/// trades are older than her newest deposits: a
/// view that asks for 27 lines is given her 27 newest deposits, read page after page, and not the first short
/// page of them with her old trades put under it.
#[test]
fn an_older_line_of_hers_is_not_shown_above_deposits_that_were_not_read_yet() {
    let mut host = Host::with_market();
    for n in 0..3u64 {
        host.act("alice", take(1, 0, 5_000 + n, 1_000, 1)).unwrap();
        host.block();
    }
    host.block_after(100);
    // (Three payments to bob after each deposit: a page of a hundred entries of her history holds 25 of her
    // deposits.)
    deposits_among(&mut host, 60, 3);
    host.sign_in("alice");
    let brief = |page: &Value| -> Vec<(String, u64)> {
        page["history"]
            .as_array()
            .unwrap_or_else(|| panic!("the history: {page}"))
            .iter()
            .map(|l| {
                (
                    l["what"].as_str().unwrap().to_string(),
                    l["amount"].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let page = host.now("{ history(last: 27) { seq what amount } }");
    let newest: Vec<(String, u64)> = (0..27).map(|n| ("DEPOSIT".to_string(), 60 - n)).collect();
    assert_eq!(brief(&page), newest, "her 27 newest deposits");
    // All of it: her 60 deposits, and under them her three trades.
    let all = brief(&host.now("{ history(last: 100) { seq what amount } }"));
    let whats: Vec<&str> = all.iter().map(|(what, _)| what.as_str()).collect();
    let mut expected = vec!["DEPOSIT"; 60];
    expected.extend(["FILL"; 3]);
    assert_eq!(whats, expected);
}

/// HER TRANSFERS WERE READ, AND NONE OF THEM IS A LINE (her funds were at the exchange already; the legs of her
/// trade are walked past). That is known of them, as much as a page with lines in it: when she asks again and
/// the node cannot be asked, her trade stays on the screen and the history says that the read failed. (It
/// is the wallet's page that came which says so, not a line held.)
#[test]
fn transfers_that_were_read_and_hold_no_line_are_known_and_her_trade_stays_when_a_later_read_fails()
{
    let mut host = Host::with_market();
    host.act("alice", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block();
    host.sign_in("alice");
    let mut view = View::open(&mut host);
    let kinds = |lines: &[Value]| -> Vec<String> {
        lines
            .iter()
            .map(|line| line["what"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    let (lines, stands) = view.now(&mut host);
    assert_eq!(
        (kinds(&lines), stands),
        (vec!["FILL".to_string()], current())
    );
    assert_eq!(
        pages(&mut host),
        vec![None],
        "her transfers were asked of the wallet, and the page came"
    );
    host.fail_reads = true;
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    let (lines, stands) = view.now(&mut host);
    assert_eq!(
        (kinds(&lines), stands["failed"].is_string()),
        (vec!["FILL".to_string()], true),
        "her trade stays, and the history says the read failed: {}",
        view.said
    );
}

/// THE READ OF HER LINES FAILS PART WAY (the newest hundred came, the rest did not). What came is shown, the
/// history says the read failed, and NOTHING IS SHOWN BELOW THE LAST LINE READ: her old deposits, which the
/// device holds, do not come next as if no line of hers lay between. When the node can be asked again the
/// read goes on where it stood, and the list is whole.
#[test]
fn a_read_of_her_lines_that_fails_part_way_shows_nothing_below_it_and_goes_on_where_it_stood() {
    // (Twice the same: the first says which read is the second of her lines, the second fails that one.)
    let scene = || -> Host {
        let mut host = Host::with_market();
        deposits(&mut host, 3);
        host.block_after(2 * 3600);
        assert_eq!(
            paged(&mut host).len(),
            3,
            "her deposits, final and kept on the device"
        );
        for n in 0..120u64 {
            let action = match n % 2 {
                0 => take(1, 0, 5_000 + n, 1_000, 1),
                _ => take(1, 1, 2_000 + n, 1, 1_000),
            };
            host.act("alice", action).unwrap();
            if n % 5 == 4 {
                host.block();
            }
        }
        host.block();
        host.sign_in("alice");
        host.reads_taken();
        host
    };
    let mut host = scene();
    let whole = host.open(SHOWN);
    host.latest(&whole);
    let second = host
        .reads_taken()
        .iter()
        .position(|read| read.contains("history(") && read.contains("before:"))
        .expect("a second read of her lines");

    let mut host = scene();
    host.fail_after = Some(second);
    let mut view = View::open(&mut host);
    let (lines, stands) = view.now(&mut host);
    assert_eq!(lines.len(), 100, "the hundred that came");
    assert!(lines.iter().all(|line| line["what"] == json!("FILL")));
    assert_eq!(
        (stands["behind"].clone(), stands["failed"].is_string()),
        (json!(false), true),
        "the read failed, and the history says so: {stands}"
    );
    let last = seqs(&view.said)[99];
    let under = format!("{{ history(last: 100, before: \"{last}\") {{ seq what }} }}");
    assert_eq!(
        host.now(&under)["history"],
        json!([]),
        "nothing below the last line read while older lines of hers are unread"
    );

    // The node can be asked again, and she asks.
    host.fail_reads = false;
    assert!(host.view("refresh", psio::to_pssz(&())).is_ok());
    let rest = host.now(&under);
    let whats: Vec<&str> = rest["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["what"].as_str().unwrap())
        .collect();
    let mut expected = vec!["FILL"; 20];
    expected.extend(["DEPOSIT"; 3]);
    assert_eq!(whats, expected, "the rest of her trades, then her deposits");
    assert_eq!(view.now(&mut host).1, current());
}
