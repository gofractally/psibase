//! An account whose name does not fit its number (gofractally/psibase#2718).
//!
//! An account is a NUMBER. A name that does not fit the number is hashed:
//! the number's own text is `#` and 13 characters, and is never the name.
//! The host signs the plugin in with the NAME; the service's events carry
//! the NUMBER. Whose an event is, is therefore said by comparing numbers,
//! never the text of an event's account with the name signed in with.
//!
//! THE FAULT THIS CATCHES: the picture took an event for the person's own
//! where the TEXT of its account was the name signed in with. For a hashed
//! account that is never so: its own payment made in another window or in
//! the terminal did not show until the page was loaded again, and one made
//! here was counted twice between the block's events and the transaction's
//! answer. Each scenario is run for a name that is hashed and for one that
//! reads back, and another account's event is held to change nothing.

mod common;

use common::*;
use psi_core::ui::PsiUi;
use serde_json::json;

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

const MINE: &str = "{ me { account bids { closing term paid bonds } btcBids { day paid psi } } }";
const POOL: &str =
    "{ pools(from: 0, to: 0) { term paid bonds } me { bids { closing term paid bonds } } }";

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
#[test]
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        let text = account(name).to_string();
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            text.starts_with('#') && text != name,
            "{name} is written {text}"
        );
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(account(READABLE).to_string(), READABLE);
    assert_ne!(account(HASHED), account(OTHER_HASHED));
}

/// `name` signed in, with 100 psi of a pool of 400 and 1,000 of a day's
/// 4,000 btc, and their own payments open in psi's view.
fn with_payments(name: &str) -> (Host, Prepared, u64) {
    let mut host = Host::start_as(name);
    host.node.pools.insert((0, 12), (400 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry(name.into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    host.node.days.insert(95, (4_000, BTC_RATE));
    host.node
        .btc_bids
        .entry(name.into())
        .or_default()
        .insert(95, 1_000);
    let query = Prepared::new(MINE);
    let page = host.open(&query);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item),
        json!({ "me": {
            "account": name,
            "bids": [{ "closing": 0, "term": 12, "paid": 100 * UNIT, "bonds": FOR_SALE / 4 }],
            "btcBids": [{ "day": 95, "paid": 1_000, "psi": BTC_RATE / 4 }],
        } }),
        "as {name}"
    );
    (host, query, page)
}

/// What the view shows after the chain said `what`: the newest answer since
/// last asked. That there is none is the fault this file is about.
fn shown_after(
    host: &mut Host,
    page: u64,
    name: &str,
    what: &str,
) -> psibase_client_plugin::live::Live {
    host.items(page)
        .pop()
        .unwrap_or_else(|| panic!("as {name}: {what} was said by the chain and is not shown"))
}

/// The person's own payments made somewhere else (another window, the
/// terminal): the pool's event, then theirs, and no read.
fn own_payments_follow_their_events(name: &str) {
    let (mut host, query, page) = with_payments(name);
    let reads = host.reads.len();
    let me = account(name);

    // A payment into a pool they had nothing in.
    host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 1,
            paid: 40 * UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Bid {
            account: me,
            closing: 0,
            term: 1,
            paid: 10 * UNIT,
        },
    ]);
    let data = query.data(&shown_after(
        &mut host,
        page,
        name,
        "their own payment into another pool",
    ));
    assert_eq!(
        data["me"]["bids"],
        json!([
            { "closing": 0, "term": 1, "paid": 10 * UNIT, "bonds": FOR_SALE / 4 },
            { "closing": 0, "term": 12, "paid": 100 * UNIT, "bonds": FOR_SALE / 4 },
        ]),
        "as {name}"
    );

    // More btc into the day's pool.
    host.next_block(vec![
        PsiUi::Day {
            day: 95,
            btc: 8_000,
            psi: BTC_RATE,
        },
        PsiUi::BtcBid {
            account: me,
            day: 95,
            paid: 5_000,
        },
    ]);
    let data = query.data(&shown_after(
        &mut host,
        page,
        name,
        "their own btc into the day's pool",
    ));
    assert_eq!(
        data["me"]["btcBids"],
        json!([{ "day": 95, "paid": 5_000, "psi": (BTC_RATE as u128 * 5_000 / 8_000) as u64 }]),
        "as {name}"
    );

    // Taken: the rows are gone.
    host.next_block(vec![
        PsiUi::Bid {
            account: me,
            closing: 0,
            term: 12,
            paid: 0,
        },
        PsiUi::BtcBid {
            account: me,
            day: 95,
            paid: 0,
        },
    ]);
    let data = query.data(&shown_after(
        &mut host,
        page,
        name,
        "that their payments were taken",
    ));
    assert_eq!(
        (
            data["me"]["bids"].as_array().unwrap().len(),
            &data["me"]["btcBids"]
        ),
        (1, &json!([])),
        "as {name}"
    );

    assert_eq!(
        host.reads.len(),
        reads,
        "as {name} an event caused a read: {:?}",
        &host.reads[reads..]
    );
}

#[test]
fn a_hashed_accounts_own_payments_follow_their_events() {
    own_payments_follow_their_events(HASHED);
}

#[test]
fn a_readable_accounts_own_payments_follow_their_events() {
    own_payments_follow_their_events(READABLE);
}

fn pool(paid: u64, mine: u64) -> serde_json::Value {
    json!({
        "pools": [{ "term": 12, "paid": paid, "bonds": FOR_SALE }],
        "me": { "bids": [{ "closing": 0, "term": 12, "paid": mine, "bonds": (FOR_SALE as u128 * mine as u128 / paid as u128) as u64 }] },
    })
}

/// A payment made HERE whose events reach the plugin before the
/// transaction's answer: the events have the payment, which is no longer
/// laid over them. Counted once.
fn a_payment_the_chain_said_first_is_counted_once(name: &str) {
    let mut host = Host::start_as(name);
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry(name.into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    let query = Prepared::new(POOL);
    let page = host.open(&query);
    host.shown(page);

    host.hold_transactions = true;
    let sent = host.intent("bid", &(12u8, 100 * UNIT));
    assert_eq!(
        query.data(&host.shown(page)),
        pool(400 * UNIT, 200 * UNIT),
        "as {name}"
    );

    let block = host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 12,
            paid: 400 * UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Bid {
            account: account(name),
            closing: 0,
            term: 12,
            paid: 200 * UNIT,
        },
    ]);
    // (Every answer since the block's events, not only the last: the pool
    // is never said with the payment in it twice.)
    let since = host.items(page);
    assert!(
        !since.is_empty(),
        "as {name}: the block's events were not answered"
    );
    for item in &since {
        assert_eq!(
            query.data(item),
            pool(400 * UNIT, 200 * UNIT),
            "as {name}, after the block's events"
        );
        // (The answer is still awaited.)
        assert!(item.pending, "as {name}");
    }
    host.applied_in(block);
    assert!(host.reply(sent).unwrap().is_ok());
    let item = host.shown(page);
    assert!(!item.pending, "as {name}");
    assert_eq!(query.data(&item), pool(400 * UNIT, 200 * UNIT), "as {name}");
}

#[test]
fn a_hashed_accounts_payment_the_chain_said_first_is_counted_once() {
    a_payment_the_chain_said_first_is_counted_once(HASHED);
}

#[test]
fn a_readable_accounts_payment_the_chain_said_first_is_counted_once() {
    a_payment_the_chain_said_first_is_counted_once(READABLE);
}

/// Another account's payment is not the person's, whichever of the two is
/// hashed: nothing of their own changes, nothing is answered again and
/// nothing is read. (The node sends such an event to its account alone;
/// this is the plugin's own hold.)
#[test]
fn anothers_payment_is_not_the_persons() {
    for (me, other) in [
        (HASHED, OTHER_HASHED),
        (HASHED, READABLE),
        (READABLE, HASHED),
    ] {
        let (mut host, _, page) = with_payments(me);
        let reads = host.reads.len();
        let other = account(other);
        host.next_block(vec![
            // Into a pool the person has a payment in, into one they have
            // none in, and out of each.
            PsiUi::Bid {
                account: other,
                closing: 0,
                term: 12,
                paid: 7 * UNIT,
            },
            PsiUi::Bid {
                account: other,
                closing: 0,
                term: 1,
                paid: 7 * UNIT,
            },
            PsiUi::BtcBid {
                account: other,
                day: 95,
                paid: 7,
            },
        ]);
        host.next_block(vec![
            PsiUi::Bid {
                account: other,
                closing: 0,
                term: 12,
                paid: 0,
            },
            PsiUi::BtcBid {
                account: other,
                day: 95,
                paid: 0,
            },
        ]);
        assert!(
            host.items(page).is_empty(),
            "as {me}: another's payment changed what is the person's own"
        );
        assert_eq!(
            host.reads.len(),
            reads,
            "as {me}: {:?}",
            &host.reads[reads..]
        );
    }
}
