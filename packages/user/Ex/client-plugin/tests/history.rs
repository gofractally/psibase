//! The person's history: read from the node newest first, kept on the
//! device once final, and never read again. A walk that is interrupted
//! goes on where it stood, and leaves no hole.

mod common;
use common::*;
use serde_json::{json, Value};

fn history(before: Option<u64>) -> String {
    let before = before.map(|seq| format!(", before: \"{seq}\"")).unwrap_or_default();
    format!("{{ history(last: 100{before}) {{ seq what token amount incoming final time }} }}")
}

/// `count` deposits of alice, a few a block.
fn deposits(host: &mut Host, count: usize) {
    for n in 0..count {
        host.chain.transfer("alice", BASE, &Address::wallet("alice"), &Address::spot("alice"), 1 + n as u64, "deposit").unwrap();
        if n % 7 == 6 {
            host.block();
        }
    }
    host.block();
}

/// Every transfer between alice and the exchange, newest first.
fn all_of(host: &Host) -> Vec<u64> {
    let party = |a: &Address| a.beneficiary == "alice" && a.trustee == "ex" || a.trustee == "alice";
    host.chain.tokens.log.iter().rev().filter(|r| party(&r.from) || party(&r.to)).map(|r| r.seq).collect()
}

fn seqs(answer: &Value) -> Vec<u64> {
    answer["history"].as_array().expect("the history").iter().map(|e| e["seq"].as_u64().or_else(|| e["seq"].as_str().and_then(|s| s.parse().ok())).expect("a seq")).collect()
}

/// The whole history as a view pages through it: `last: 100`, then
/// `before` the last seq shown, until a page comes short.
fn paged(host: &mut Host) -> Vec<u64> {
    let mut all: Vec<u64> = Vec::new();
    loop {
        let query = host.open(&history(all.last().copied()));
        let page = seqs(&host.latest(&query));
        host.close(query);
        let short = page.len() < 100;
        all.extend(page);
        if short {
            return all;
        }
    }
}

#[test]
fn a_page_of_history_is_read_once_and_never_again() {
    let mut host = Host::with_market();
    deposits(&mut host, 250);
    // (Old enough to be final by the clock: an hour and more.)
    host.block_after(2 * 3600);
    host.reads_taken();
    let whole = paged(&mut host);
    assert_eq!(whole, all_of(&host), "every record, newest first");
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert_eq!(transfers.len(), 3, "250 records: three pages of at most 100: {transfers:?}");
    assert_eq!(host.chain.tokens.calls, 3);
    assert_eq!(host.table_len("HistoryRow"), 250, "final records are kept on the device");

    // The view pages through it again; time passes; the chain moves on with somebody else's actions.
    host.act("bob", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block_after(600);
    assert_eq!(paged(&mut host), whole);
    assert_eq!(host.reads_taken().iter().filter(|r| r.contains("transfers(")).count(), 0, "what is held is not read again");

    // THE APP IS OPENED AGAIN (the module is new; the device is the same):
    // ONE read, of the newest page, which meets what the device holds.
    host.sign_in("alice");
    host.reads_taken();
    assert_eq!(paged(&mut host), whole);
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert_eq!(transfers.len(), 1, "{transfers:?}");
    assert!(!transfers[0].contains("before"), "the newest page");
    assert_eq!(host.chain.tokens.calls, 4, "the 150 older records came from the device");

    // The person's own action brings what is new: one page, from the newest down to what is held.
    let query = host.open(&history(None));
    host.latest(&query);
    host.reads_taken();
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 77u64, "SPOT".to_string(), None::<u32>, false)));
    assert_eq!(receipt.state, api::state::APPLIED);
    let newest = host.latest(&query);
    assert_eq!(newest["history"][0]["what"], json!("DEPOSIT"));
    assert_eq!(newest["history"][0]["amount"], json!(77));
    assert_eq!(newest["history"][0]["final"], json!(false), "seen once and new: not final yet");
    assert_eq!(host.reads_taken().iter().filter(|r| r.contains("transfers(")).count(), 1);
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
    host.reads_taken();
    // The walk from the newest: its first page comes, its second does not.
    host.fail_after = Some(1);
    let query = host.open(&history(None));
    let shown = seqs(&host.latest(&query));
    assert_eq!(shown, all_of(&host)[..100], "what came is shown");
    let reads = host.reads_taken();
    assert_eq!(reads.iter().filter(|r| r.contains("transfers(")).count(), 2, "the newest page, and the one that failed");
    host.close(query);
    // The connection is back. The view asks again: the walk goes on FROM WHERE IT STOOD.
    host.fail_reads = false;
    let whole = paged(&mut host);
    assert_eq!(whole, all_of(&host), "no hole between what is new and what was held");
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert!(transfers.iter().all(|r| r.contains("before")), "nothing is walked from the newest again: {transfers:?}");
    let mut distinct = transfers.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), transfers.len(), "no page is asked for twice");
    // 350 new: the first 100 came before the interruption; 250 more, down to the 30 held: three pages.
    assert_eq!(transfers.len(), 3, "{transfers:?}");
}

#[test]
fn a_short_page_with_more_is_walked_on_and_an_unopted_exchange_says_so() {
    let mut host = Host::with_market();
    deposits(&mut host, 60);
    host.block_after(2 * 3600);
    // Tokens walks at most 25 records a call: pages come short with `more`.
    host.chain.tokens.walk_cap = 25;
    // The view asked for a hundred: the reader walks on while `more` says so, page after page.
    let first = host.now(&history(None));
    assert_eq!(seqs(&first), all_of(&host), "all 60, in three short pages");
    assert_eq!(host.chain.tokens.calls, 3);
    assert_eq!(paged(&mut host), all_of(&host), "the walk loops on `more`, never on a page's length");
    // While the app is closed, 40 more: the walk down from the newest to what is held
    // is three short pages too, and a short page is not the end of it.
    host.chain.tokens.walk_cap = 512;
    deposits(&mut host, 40);
    host.block_after(2 * 3600);
    host.sign_in("alice");
    host.chain.tokens.walk_cap = 25;
    let first = host.now(&history(None));
    assert_eq!(seqs(&first), all_of(&host), "all 100: no hole between the new and the held");
    // An exchange that did not turn its counterparty index on: Tokens refuses, and the view is told.
    let mut host = Host::with_market();
    host.chain.tokens.counterparty_index.clear();
    let query = host.open(&history(None));
    let answer = host.answers(&query).pop().unwrap().2;
    assert!(answer["errors"].to_string().contains("has not turned on its counterparty index"), "{answer}");
}
