//! The Bitcoin app's live queries (`live`, gofractally/psibase#2583): a
//! query the app's own view opens is answered at once and again when its
//! answer changes, with nothing asked by the view in between and nothing
//! read because time passed.
//!
//! The broker's messages are delivered by hand (`rt::testing`); the node
//! is played by the test, which therefore sees every read the plugin
//! makes; the bridge's UI events are the values the service emits
//! (`btcbridge::ui::BridgeUi`), packed as a subscriber is sent them; and
//! the wallet's plugin, which says what the bridge holds for the account,
//! and the relay's plugin, which says the relay's newest block, are played
//! by the test too.

mod live_host;

use bitcoin_client_plugin::api::api::args;
use btcbridge::ui::{status, BridgeUi};
use live_host::*;
use psibase_client_plugin::envelope::ERROR;
use psibase_client_plugin::live::Live;
use serde_json::json;

const BRIDGE: &str = "{ bridge { ready network token paused reason required relayHeight relayTime relayPaused minDeposit minWithdrawal serviceFee depositFeeBps nextFeeBps nextFeeAt } }";
const MINE: &str = "{ user mine { held addresses { index address } withdrawals { id address amount maxFee serviceFee status batch signed txid due canCancel } } }";
const PAYOUT: &str = "query($batch: Int!) { payout(batch: $batch) }";
const HELD: &str = "{ user mine { held } }";
const CREDITED: &str = "query($outpoints: [String!]!) { credited(outpoints: $outpoints) }";
const RELAY_SHOWN: &str = "{ relay { current network height time required first paused reason blocks { height id time confirmations provable } } }";

const TOKEN: u32 = 7;
/// From when a queued withdrawal's batch may be made, as the bridge says it.
const DUE: u64 = 1_766_000_300;
const TO: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

fn bridge_says(ready: bool) -> String {
    format!(
        r#""bridge":{{"ready":{ready},"network":"regtest","token":{TOKEN},"paused":false,"reason":"","required":2,"relayHeight":14,"relayTime":1700000000,"relayPaused":false,"minDeposit":1000,"minWithdrawal":10000,"serviceFee":100,"depositFeeBps":10,"nextFeeBps":10,"nextFeeAt":0}}"#
    )
}

/// The id of a batch's Bitcoin transaction in these tests; none for no batch.
fn txid_of(batch: u32) -> String {
    if batch == 0 {
        String::new()
    } else {
        format!("{batch:064x}")
    }
}

fn withdrawal_says(id: u64, state: u8, batch: u32, signed: u8) -> String {
    format!(
        r#"{{"id":{id},"address":"{TO}","amount":500000,"maxFee":10000,"serviceFee":100,"status":{state},"batch":{batch},"signed":{signed},"txid":"{}","due":{}}}"#,
        txid_of(batch),
        if state == status::QUEUED { DUE } else { 0 }
    )
}

fn mine_says(held: u64, addresses: &[(u32, &str)], withdrawals: &[String]) -> String {
    let addresses: Vec<String> = addresses
        .iter()
        .map(|(index, address)| format!(r#"{{"index":{index},"address":"{address}"}}"#))
        .collect();
    format!(
        r#""mine":{{"held":{held},"addresses":[{}],"withdrawals":[{}]}}"#,
        addresses.join(","),
        withdrawals.join(",")
    )
}

/// A bridge that is set up, holding 999,000 for alice, who has one deposit
/// address and no withdrawal on its way. No output is credited.
fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains("bridge {") {
        bridge_says(true)
    } else if query.contains(r#"mine(owner: "alice")"#) {
        mine_says(999_000, &[(1, "bcrt1qold")], &[])
    } else if query.contains("credited(") {
        let asked = query.matches(':').count() - 1;
        format!(r#""credited":[{}]"#, vec!["false"; asked].join(","))
    } else {
        return Err(format!("the test's node has no answer to {query}"));
    })
}

/// How many of the reads asked were of an account's own rows.
fn of_mine(asked: &[String]) -> usize {
    asked
        .iter()
        .filter(|query| query.contains("mine(owner"))
        .count()
}

fn last(request: u64) -> Option<Live> {
    items(request).pop()
}

fn request(id: u64, state: u8, batch: u32) -> Vec<u8> {
    request_of("alice", id, state, batch)
}

/// The bridge's word that it has `signed` signatures for `batch`'s transaction.
fn signed_said(batch: u32, signed: u8) -> Vec<u8> {
    event(BridgeUi::Signed {
        batch,
        signed,
        txid: text(&txid_of(batch)),
    })
}

fn request_of(owner: &str, id: u64, state: u8, batch: u32) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account(owner),
        id,
        address: text(TO),
        amount: 500_000,
        max_fee: 10_000,
        service_fee: 100,
        status: state,
        batch,
        txid: text(""),
        due: if state == status::QUEUED { DUE } else { 0 },
    })
}

/// The faults this catches: the service's event not put into what is kept
/// (`took` left out of `listen`: a withdrawal asked for on another device
/// never shows, and one that was paid stays "waiting" on the open page);
/// an event answered by READING the account's rows again (a read for
/// every signature of every batch); a block with nothing of the account's
/// answered again; another account's event taken as this one's; the
/// signatures of a batch carried over to the next one.
#[test]
fn a_withdrawal_is_followed_from_asked_to_paid_with_no_read_and_a_block_going_by_says_nothing() {
    start("alice");
    let (bridge, mine) = (Prepared::new(BRIDGE), Prepared::new(MINE));
    let (b, m) = (open(7, bridge.request("{}")), open(8, mine.request("{}")));
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 2, "one read for each of the two: {asked:?}");
    let said = bridge.read(&last(b).expect("the bridge").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(
        said["data"]["bridge"]["network"],
        json!("regtest"),
        "{said}"
    );
    assert_eq!(said["data"]["bridge"]["relayHeight"], json!(14), "{said}");
    let said = mine.read(&last(m).expect("what is alice's").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(said["data"]["user"], json!("alice"), "{said}");
    assert_eq!(
        said["data"]["mine"]["addresses"],
        json!([{ "index": 1, "address": "bcrt1qold" }]),
        "{said}"
    );
    assert_eq!(said["data"]["mine"]["withdrawals"], json!([]), "{said}");

    // The node's first word on the subscription, then a block with nothing
    // of alice's: nothing is read, and the answers are not said again.
    block(subscription, 40, vec![]);
    assert!(last(m).expect("followed now").followed);
    items(b);
    block(subscription, 41, vec![]);
    assert!(queries().is_empty(), "a block is no reason to read");
    assert!(
        items(b).is_empty() && items(m).is_empty(),
        "an answer that did not change is not sent"
    );
    // (The wallet is kept current, and says what is held: a withdrawal
    // moving what is held is no reason to read the bridge either.)
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1, "one live query of the wallet's plugin");
    wallet_says(wallet[0].0, 41, true, TOKEN, "0.00999000");
    assert!(items(m).is_empty(), "the wallet says what the bridge read");

    let rows = |item: &Live| mine.read(&item.answer)["data"]["mine"]["withdrawals"].clone();
    // Another account's withdrawal is nobody's here.
    block(
        subscription,
        42,
        vec![request_of("bob", 8, status::QUEUED, 0)],
    );
    assert!(items(m).is_empty(), "bob's withdrawal is not alice's");

    // Alice asks for a withdrawal, anywhere: the service says its row.
    block(subscription, 43, vec![request(9, status::QUEUED, 0)]);
    let after = last(m).expect("the withdrawal, asked for");
    assert_eq!(after.block, 43);
    let said = rows(&after);
    assert_eq!(said.as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(
        (
            &said[0]["address"],
            &said[0]["status"],
            &said[0]["batch"],
            &said[0]["canCancel"]
        ),
        (&json!(TO), &json!(0), &json!(0), &json!(true)),
        "{said}"
    );
    // (From when its batch may be made: the bridge's word, kept as said.)
    assert_eq!(said[0]["due"], json!(DUE), "{said}");
    // The same event again changes nothing: it says what the row is.
    block(subscription, 43, vec![request(9, status::QUEUED, 0)]);
    assert!(items(m).is_empty(), "an event taken twice says nothing new");

    // Into a batch (the service says the row, and then the batch's
    // Bitcoin transaction, which nobody has signed yet), which is then
    // signed by one provider and by two.
    block(
        subscription,
        44,
        vec![request(9, status::IN_BATCH, 3), signed_said(3, 0)],
    );
    let said = rows(&last(m).expect("in a batch"));
    assert_eq!(
        (
            &said[0]["status"],
            &said[0]["batch"],
            &said[0]["signed"],
            &said[0]["canCancel"]
        ),
        (&json!(1), &json!(3), &json!(0), &json!(false)),
        "{said}"
    );
    assert_eq!(
        said[0]["due"],
        json!(0),
        "in a batch nothing is due: {said}"
    );
    assert_eq!(
        said[0]["txid"],
        json!(txid_of(3)),
        "the transaction that will pay it: {said}"
    );
    for signed in 1..=2u8 {
        block(
            subscription,
            44 + signed as u32,
            vec![signed_said(3, signed)],
        );
        let said = rows(&last(m).expect("signed"));
        assert_eq!(
            (&said[0]["signed"], &said[0]["txid"]),
            (&json!(signed), &json!(txid_of(3))),
            "{said}"
        );
    }
    // Another batch's signatures are not this one's.
    block(subscription, 47, vec![signed_said(4, 3)]);
    assert!(
        items(m).is_empty(),
        "the signatures of a batch alice is not in"
    );

    // Paid: settled, and no longer on its way.
    block(subscription, 48, vec![request(9, status::PAID, 3)]);
    assert_eq!(rows(&last(m).expect("paid")), json!([]));
    assert!(queries().is_empty(), "every event was taken with no read");
    assert!(items(b).is_empty(), "none of it is the bridge's own state");
}

/// The faults this catches: a new deposit address not shown until the page
/// is opened again; the newest address not first (the page pays the first);
/// the address made twice by an event that came twice.
#[test]
fn a_deposit_address_is_put_first_among_the_accounts_addresses() {
    start("alice");
    let mine = Prepared::new(MINE);
    let m = open(8, mine.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    items(m);
    let made = || {
        event(BridgeUi::Address {
            owner: account("alice"),
            index: 5,
            address: text("bcrt1qnew"),
        })
    };
    block(subscription, 41, vec![made()]);
    let said = mine.read(&last(m).expect("the new address").answer);
    assert_eq!(
        said["data"]["mine"]["addresses"],
        json!([{ "index": 5, "address": "bcrt1qnew" }, { "index": 1, "address": "bcrt1qold" }]),
        "{said}"
    );
    block(subscription, 42, vec![made()]);
    assert!(items(m).is_empty(), "an address is one row");
    assert!(queries().is_empty());
}

/// The faults this catches: what is held shown as of when the page was
/// opened (a deposit credited, or a take-out in the wallet, never shows);
/// a read of the bridge for every change the wallet says; the wallet's
/// query opened once for each open view; a figure of the wallet's kept
/// after the wallet stopped answering.
#[test]
fn what_is_held_follows_the_wallets_word_and_is_read_when_the_wallet_falls_silent() {
    start("alice");
    let held = Prepared::new(HELD);
    let (h, again) = (open(8, held.request("{}")), open(9, held.request("{}")));
    let subscription = subscription();
    // What is alice's, and the bridge (what is held is a row of the
    // bridge's token, which the wallet is asked to follow): each read
    // once, though two views show the figure.
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 2, "what is alice's, and the bridge: {asked:?}");
    assert_eq!(of_mine(&asked), 1, "{asked:?}");
    block(subscription, 40, vec![]);
    let said = |item: &Live| held.read(&item.answer)["data"]["mine"]["held"].clone();
    assert_eq!(
        said(&last(h).expect("as the bridge read it")),
        json!(999_000)
    );
    items(again);

    // One query of the wallet, however many views show the figure.
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1, "one live query of the wallet's plugin");
    let wallet = wallet[0].0;
    // The wallet says the same: nothing is said again.
    wallet_says(wallet, 40, true, TOKEN, "0.00999000");
    assert!(items(h).is_empty(), "the same figure is not a new answer");
    // A deposit was credited: the token's row moved, and the wallet says it.
    wallet_says(wallet, 44, true, TOKEN, "0.01989000");
    assert_eq!(said(&last(h).expect("after the credit")), json!(1_989_000));
    assert_eq!(
        said(&last(again).expect("the other view too")),
        json!(1_989_000)
    );
    // Alice took some out in the wallet: the bridge was never called.
    wallet_says(wallet, 45, true, TOKEN, "0.00000000");
    assert_eq!(said(&last(h).expect("after the take-out")), json!(0));
    assert!(
        queries().is_empty(),
        "the wallet's word is taken with no read"
    );
    assert!(
        wallet_queries().is_empty(),
        "the wallet's query is opened once"
    );

    // The wallet ends its query: its last word is no longer in force, and
    // the figure is the bridge's own, read once.
    items(again);
    reply(
        wallet,
        ERROR,
        psio::to_pssz(&"the wallet stopped".to_string()),
    );
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(123, &[], &[]))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "what is alice's, once: {asked:?}");
    assert_eq!(of_mine(&asked), 1, "{asked:?}");
    assert_eq!(said(&last(h).expect("as the bridge reads it")), json!(123));
    // Opened again by a view, the wallet is asked again.
    open(10, held.request("{}"));
    assert_eq!(
        wallet_queries().len(),
        1,
        "asked again when a view opens a query"
    );
}

/// The faults this catches: a deposit that was credited shown as waiting
/// for its proof until the page is opened again; every output asked about
/// again because one more was added to the list; an output the bridge was
/// never asked about answered as not credited.
#[test]
fn an_output_is_credited_when_the_service_says_so_and_only_what_is_not_known_is_read() {
    start("alice");
    let credited = Prepared::new(CREDITED);
    let (a, b) = ("aa".repeat(32), "bb".repeat(32));
    let c = open(
        8,
        credited.request(&format!(r#"{{"outpoints":["{a}:0","{b}:1"]}}"#)),
    );
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains(&format!("\"{a}:0\"")) && asked[0].contains(&format!("\"{b}:1\"")));
    let said = |item: &Live| credited.read(&item.answer)["data"]["credited"].clone();
    assert_eq!(
        said(&last(c).expect("neither is credited")),
        json!([false, false])
    );
    block(subscription, 40, vec![]);
    items(c);

    // The proof of the second is taken: the service says it to alice.
    block(
        subscription,
        41,
        vec![event(BridgeUi::Credited {
            owner: account("alice"),
            txid: text(&b),
            vout: 1,
            value: 1_000_000,
            credited: 990_000,
        })],
    );
    assert_eq!(
        said(&last(c).expect("the second is credited")),
        json!([false, true])
    );
    // (What is held moved too. The wallet says that; it has said nothing
    // yet, so the account's rows would be read by a query that shows them.)
    assert!(queries().is_empty(), "no open query selects what is held");

    // The wallet found one more payment: only that one is asked about.
    let third = "cc".repeat(32);
    let more = open(
        9,
        credited.request(&format!(r#"{{"outpoints":["{third}:0","{a}:0","{b}:1"]}}"#)),
    );
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains(&third) && !asked[0].contains(&a) && !asked[0].contains(&b),
        "{asked:?}"
    );
    assert_eq!(
        said(&last(more).expect("all three")),
        json!([false, false, true])
    );

    // What is no output's name fails the field, and nothing is asked.
    let bad = open(10, credited.request(r#"{"outpoints":["not an output"]}"#));
    let read = credited.read(&last(bad).expect("the failure").answer);
    assert!(
        read["errors"]
            .to_string()
            .contains("an output is <txid>:<index>"),
        "{read}"
    );
    assert!(queries().is_empty());
}

/// The fault this catches: an event of a block BEFORE the one the rows
/// were read at put into them, so that a withdrawal the read showed in a
/// batch, signed, goes back to "waiting for the next batch".
#[test]
fn an_event_of_a_block_the_rows_were_read_at_or_after_changes_nothing() {
    start("alice");
    let mine = Prepared::new(MINE);
    let m = open(8, mine.request("{}"));
    let subscription = subscription();
    // The subscription's first word comes before the read is answered.
    block(subscription, 49, vec![]);
    head(50);
    serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(1, &[], &[withdrawal_says(9, 1, 3, 1)]))
        } else {
            node(query)
        }
    });
    let rows = |item: &Live| mine.read(&item.answer)["data"]["mine"]["withdrawals"].clone();
    let said = rows(&last(m).expect("in a batch, signed once"));
    assert_eq!(
        (&said[0]["status"], &said[0]["signed"]),
        (&json!(1), &json!(1)),
        "{said}"
    );
    // What the node sends of blocks 49 and 50 is older than what is held.
    block(subscription, 49, vec![request(9, status::QUEUED, 0)]);
    block(subscription, 50, vec![request(9, status::IN_BATCH, 3)]);
    assert!(items(m).is_empty(), "what was read is newer");
    // Block 51 is news.
    block(subscription, 51, vec![signed_said(3, 2)]);
    assert_eq!(rows(&last(m).expect("signed twice"))[0]["signed"], json!(2));
    assert!(queries().is_empty());
}

/// The faults this catches: the bridge stopping not shown on an open page
/// (a person pays a deposit to a bridge that will not credit it); the
/// relay's figures lost when the terms change; a bridge that was set up
/// while the page was open staying "not set up".
#[test]
fn the_bridges_terms_follow_the_service_and_keep_the_relays_figures() {
    start("alice");
    let bridge = Prepared::new(BRIDGE);
    let b = open(7, bridge.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    items(b);
    let terms = |paused: bool, reason: &str| {
        event(BridgeUi::Terms {
            token: TOKEN,
            network: text("regtest"),
            paused,
            reason: text(reason),
            min_deposit: 5_000,
            min_withdrawal: 10_000,
            service_fee: 100,
            deposit_fee_bps: 10,
            next_fee_bps: 25,
            next_fee_at: 1_700_086_400,
        })
    };
    block(subscription, 41, vec![terms(false, "")]);
    let said = bridge.read(&last(b).expect("the new terms").answer);
    let now = &said["data"]["bridge"];
    assert_eq!(
        (
            &now["minDeposit"],
            &now["depositFeeBps"],
            &now["nextFeeBps"],
            &now["paused"]
        ),
        (&json!(5_000), &json!(10), &json!(25), &json!(false)),
        "{said}"
    );
    assert_eq!(
        (&now["required"], &now["relayHeight"]),
        (&json!(2), &json!(14)),
        "{said}"
    );
    block(
        subscription,
        42,
        vec![terms(true, "Unexpected Bitcoin spend abcd")],
    );
    let said = bridge.read(&last(b).expect("stopped").answer);
    assert_eq!(
        (
            &said["data"]["bridge"]["paused"],
            &said["data"]["bridge"]["reason"]
        ),
        (&json!(true), &json!("Unexpected Bitcoin spend abcd")),
        "{said}"
    );
    assert!(queries().is_empty(), "the terms are taken with no read");

    // A bridge that was not set up when it was read: its terms being said
    // is its being set up, and it is read (the relay's figures are needed).
    start("alice");
    let b = open(7, bridge.request("{}"));
    let anew = live_host::subscription();
    serve_with(&|_| Ok(bridge_says(false)));
    block(anew, 40, vec![]);
    let said = bridge.read(&last(b).expect("not set up").answer);
    assert_eq!(said["data"]["bridge"]["ready"], json!(false), "{said}");
    block(anew, 41, vec![terms(false, "")]);
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let said = bridge.read(&last(b).expect("set up").answer);
    assert_eq!(said["data"]["bridge"]["ready"], json!(true), "{said}");
}

/// The faults this catches: the relay's newest block standing still on an
/// open page while Bitcoin goes on (or read again for every block); the
/// bridge following the relay's events itself; a relay whose plugin fell
/// silent still believed; no relay watched where there is no bridge.
#[test]
fn the_relays_figures_follow_the_relays_own_word_and_are_read_when_it_falls_silent() {
    start("alice");
    let bridge = Prepared::new(BRIDGE);
    let b = open(7, bridge.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    let relay_of = |request: u64| {
        let said = bridge.read(&last(request).expect("an answer").answer);
        let now = &said["data"]["bridge"];
        (
            now["required"].as_u64().unwrap(),
            now["relayHeight"].as_u64().unwrap(),
            now["relayTime"].as_u64().unwrap(),
        )
    };
    // As the bridge was read, until the relay says anything.
    assert_eq!(relay_of(b), (2, 14, 1_700_000_000));
    // ONE query of the relay's plugin, in its own prepared words; no subscription but the bridge's own.
    let watches = relay_queries();
    assert_eq!(watches.len(), 1, "one watch of the relay");
    assert!(
        subscriptions().is_empty(),
        "the plugin follows its own service only"
    );
    let relay = watches[0].0;
    // The relay's plugin answers: first as it read, not kept current yet (the bridge's read stands) ...
    relay_says(relay, 40, false, 15, 1_700_000_600, 2);
    assert!(
        items(b).is_empty(),
        "a relay that is not kept current is not believed over the bridge's read"
    );
    // ... then kept current: its word is the relay line, block after block, with no read.
    relay_says(relay, 41, true, 15, 1_700_000_600, 2);
    assert_eq!(relay_of(b), (2, 15, 1_700_000_600));
    relay_says(relay, 42, true, 16, 1_700_001_200, 3);
    assert_eq!(relay_of(b), (3, 16, 1_700_001_200));
    assert!(
        queries().is_empty(),
        "nothing is read for the relay's blocks"
    );
    // A second view of the bridge shares the one watch.
    let c = open(8, bridge.request("{}"));
    assert_eq!(relay_of(c), (3, 16, 1_700_001_200));
    assert!(relay_queries().is_empty() && queries().is_empty());

    // The relay's plugin ends the query: its word is no longer in force, and the bridge is read.
    reply(
        relay,
        ERROR,
        psio::to_pssz(&"the relay's plugin stopped".to_string()),
    );
    let asked = serve_with(&node);
    assert_eq!(
        asked.iter().filter(|q| q.contains("bridge {")).count(),
        1,
        "{asked:?}"
    );
    assert_eq!(relay_of(b), (2, 14, 1_700_000_000));
    assert!(relay_queries().is_empty(), "nothing retries on a clock");
    // It is opened again with the next query a view opens.
    let d = open(9, bridge.request("{}"));
    serve_with(&node);
    assert_eq!(
        relay_queries().len(),
        1,
        "watched again when a view opens a query"
    );
    items(d);

    // A network with no bridge: nothing of the relay is asked.
    start("alice");
    open(7, bridge.request("{}"));
    serve_with(&|_| Ok(bridge_says(false)));
    assert!(relay_queries().is_empty());
}

/// The faults this catches: the relay's blocks read again (by the page or
/// by this plugin) for every Bitcoin block; a relay that is not kept
/// current shown as if it were; a block shown as one a proof may name
/// before it is deep enough; a relay whose app stopped answering shown as
/// a relay with no blocks.
#[test]
fn the_relays_blocks_are_the_relays_own_word_with_no_read() {
    start("alice");
    let shown = Prepared::new(RELAY_SHOWN);
    let r = open(7, shown.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    // Nothing to show until the relay's app has answered: null, no failure.
    let said = shown.read(&last(r).expect("an answer").answer);
    assert_eq!(
        (&said["data"]["relay"], &said["errors"]),
        (&json!(null), &json!(null)),
        "{said}"
    );
    let watches = relay_queries();
    assert_eq!(watches.len(), 1, "one watch of the relay");
    let relay = watches[0].0;
    let blocks_of = |request: u64| {
        let said = shown.read(&last(request).expect("an answer").answer);
        assert_eq!(said["errors"], json!(null), "{said}");
        let now = said["data"]["relay"].clone();
        let blocks: Vec<(u64, u64, bool)> = now["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["height"].as_u64().unwrap(),
                    b["confirmations"].as_u64().unwrap(),
                    b["provable"].as_bool().unwrap(),
                )
            })
            .collect();
        (now, blocks)
    };
    // As the relay's app read it: shown, and said not to be current.
    relay_says(relay, 40, false, 13, 1_700_000_600, 2);
    let (now, blocks) = blocks_of(r);
    assert_eq!(
        (
            &now["current"],
            &now["network"],
            &now["height"],
            &now["required"],
            &now["first"]
        ),
        (
            &json!(false),
            &json!("regtest"),
            &json!(13),
            &json!(2),
            &json!(11)
        ),
        "{now}"
    );
    assert_eq!(blocks, [(13, 1, false), (12, 2, true), (11, 3, true)]);
    assert_eq!(
        now["blocks"][0]["id"],
        json!(format!("{:064x}", 13)),
        "{now}"
    );
    // Kept current, and the next block: the newest is not deep enough
    // yet, and the one before it now is.
    relay_says(relay, 41, true, 14, 1_700_001_200, 2);
    let (now, blocks) = blocks_of(r);
    assert_eq!(
        (&now["current"], &now["time"]),
        (&json!(true), &json!(1_700_001_200)),
        "{now}"
    );
    assert_eq!(
        blocks,
        [(14, 1, false), (13, 2, true), (12, 3, true), (11, 4, true)]
    );
    assert!(
        queries().is_empty(),
        "nothing is read for the relay's blocks"
    );
    assert!(
        relay_queries().is_empty(),
        "the one watch is the bridge line's too"
    );

    // The relay's app ends the query: the field's failure, in words, and
    // not a relay with no blocks.
    reply(
        relay,
        ERROR,
        psio::to_pssz(&"the relay's plugin stopped".to_string()),
    );
    serve_with(&node);
    let said = shown.read(&last(r).expect("the failure").answer);
    assert_eq!(said["data"]["relay"], json!(null), "{said}");
    assert!(
        said["errors"].to_string().contains("stopped answering"),
        "{said}"
    );
    // Opened anew (the view's "Try again"): asked again.
    let again = open(8, shown.request("{}"));
    serve_with(&node);
    let watches = relay_queries();
    assert_eq!(
        watches.len(),
        1,
        "watched again when a view opens the query"
    );
    relay_says(watches[0].0, 42, true, 14, 1_700_001_200, 2);
    assert_eq!(blocks_of(again).1.len(), 4);
}

/// The faults this catches: a proof that needs two transactions (the
/// headers land and the proof does not, and the person is left to notice);
/// the proof signed before the headers it stands on; another app's plugin
/// proving in the signed-in account's name; a visitor asked to sign.
#[test]
fn a_persons_own_proof_is_one_transaction_with_the_headers_the_relay_lacks_first() {
    start("alice");
    let header = "0a".repeat(80);
    let proof = |headers: Vec<String>| {
        psio::to_pssz(&args::prove_deposit {
            headers,
            raw: "02000000".to_string() + &"ab".repeat(60),
            block: "cd".repeat(32),
            siblings: vec!["ef".repeat(32)],
            position: 1,
            vout: 0,
        })
    };
    // Another app's plugin is refused, and nothing is signed.
    call_as(30, "other", "other", "prove_deposit", proof(vec![]));
    assert!(answered(30).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty());

    call(
        31,
        "prove_deposit",
        proof(vec![header.clone(), header.clone()]),
    );
    let sent = submitted();
    assert_eq!(sent.len(), 1, "one transaction");
    assert_eq!(sent[0].1, ["relayheaders", "deposit"]);
    applied(sent[0].0);
    let did: String = psio::from_pssz(&answered(31).expect("an answer").expect("applied")).unwrap();
    assert_eq!(
        did,
        "Brought 2 Bitcoin block headers to the relay and proved the deposit"
    );

    // The relay has the blocks: the proof alone.
    call(32, "prove_deposit", proof(vec![]));
    let sent = submitted();
    assert_eq!(sent[0].1, ["deposit"]);
    applied(sent[0].0);
    answered(32).expect("an answer").expect("applied");

    // Headers alone, for whoever wants the relay current.
    call(
        33,
        "bring_headers",
        psio::to_pssz(&args::bring_headers {
            headers: vec![header],
        }),
    );
    let sent = submitted();
    assert_eq!(sent[0].1, ["relayheaders"]);
    applied(sent[0].0);
    let did: String = psio::from_pssz(&answered(33).expect("an answer").expect("applied")).unwrap();
    assert_eq!(did, "Brought 1 Bitcoin block header to the relay");
    // What is not a header is not signed.
    call(
        34,
        "bring_headers",
        psio::to_pssz(&args::bring_headers {
            headers: vec!["0a".to_string()],
        }),
    );
    assert!(answered(34).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty());

    // A visitor signs nothing.
    start("");
    call(35, "prove_deposit", proof(vec![]));
    assert!(answered(35).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty());
}

/// The faults this catches: a person whose payment is signed waiting for
/// somebody else to send it to Bitcoin (the page never has the whole
/// transaction); the transaction read at every word of the bridge, or
/// never again once it was read as not whole; a payment's proof that
/// needs two transactions.
#[test]
fn a_batchs_whole_transaction_is_read_when_two_have_signed_and_its_proof_is_one_transaction() {
    start("alice");
    let payout = Prepared::new(PAYOUT);
    let p = open(9, payout.request(r#"{"batch":3}"#));
    let subscription = subscription();
    let whole = std::cell::Cell::new(false);
    let raw = "02000000".to_string() + &"ab".repeat(60);
    let node_now = |query: &str| {
        if query.contains("payout(batch: 3)") {
            Ok(if whole.get() {
                format!(r#""payout":"{raw}""#)
            } else {
                r#""payout":null"#.to_string()
            })
        } else {
            node(query)
        }
    };
    let reads = |asked: Vec<String>| asked.iter().filter(|q| q.contains("payout(")).count();
    let said = |item: &Live| payout.read(&item.answer);
    assert_eq!(
        reads(serve_with(&node_now)),
        1,
        "read once, when the view selected it"
    );
    block(subscription, 40, vec![]);
    let first = said(&last(p).expect("an answer"));
    assert_eq!(
        (&first["data"]["payout"], &first["errors"]),
        (&json!(null), &json!(null)),
        "{first}"
    );

    // One signature: not whole, and nothing is read for it.
    block(subscription, 41, vec![signed_said(3, 1)]);
    assert_eq!(
        reads(serve_with(&node_now)),
        0,
        "one signature does not make it whole"
    );
    // Another batch's is not this one's.
    whole.set(true);
    block(subscription, 42, vec![signed_said(4, 2)]);
    assert_eq!(reads(serve_with(&node_now)), 0, "another batch was signed");
    assert!(items(p).is_empty());

    // Two: it is whole, and read ONCE.
    block(subscription, 43, vec![signed_said(3, 2)]);
    assert_eq!(
        reads(serve_with(&node_now)),
        1,
        "read again at the bridge's word that two have signed"
    );
    let now = said(&last(p).expect("whole"));
    assert_eq!(now["data"]["payout"], json!(raw), "{now}");
    // The third signature changes nothing of it.
    block(subscription, 44, vec![signed_said(3, 3)]);
    assert_eq!(reads(serve_with(&node_now)), 0);
    assert!(items(p).is_empty());
    // A raised fee is another transaction, which nobody has signed.
    whole.set(false);
    block(subscription, 45, vec![signed_said(3, 0)]);
    assert_eq!(reads(serve_with(&node_now)), 1);
    assert_eq!(
        said(&last(p).expect("another transaction"))["data"]["payout"],
        json!(null)
    );

    // Mined: its proof, with the headers the relay lacks, is ONE transaction.
    let header = "0a".repeat(80);
    let proof = |headers: Vec<String>| {
        psio::to_pssz(&args::prove_payout {
            headers,
            raw: raw.clone(),
            block: "cd".repeat(32),
            siblings: vec!["ef".repeat(32)],
            position: 1,
        })
    };
    call_as(30, "other", "other", "prove_payout", proof(vec![]));
    assert!(answered(30).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty());
    call(31, "prove_payout", proof(vec![header]));
    let sent = submitted();
    assert_eq!(sent.len(), 1, "one transaction");
    assert_eq!(sent[0].1, ["relayheaders", "complete"]);
    applied(sent[0].0);
    let did: String = psio::from_pssz(&answered(31).expect("an answer").expect("applied")).unwrap();
    assert_eq!(
        did,
        "Brought 1 Bitcoin block header to the relay and proved the payment"
    );
    call(32, "prove_payout", proof(vec![]));
    assert_eq!(submitted()[0].1, ["complete"]);
}

/// The faults this catches: another app's plugin, or its page, reading
/// what the bridge holds for the signed-in account; a visitor's page
/// asking the node for an account's rows; a subscription kept for nobody.
#[test]
fn only_the_apps_own_view_is_answered_and_a_visitor_has_nothing_of_an_accounts() {
    start("alice");
    let mine = Prepared::new(MINE);
    for (from, origin) in [
        ("other", "other"),
        ("other/view", "other"),
        ("btc/view", "other"),
    ] {
        let request = open_as(20, from, origin, mine.request("{}"));
        assert!(
            ended(request).is_some_and(|why| why.contains("the Bitcoin app's own view")),
            "{from} of {origin} was answered"
        );
        assert!(items(request).is_empty());
    }
    assert!(queries().is_empty(), "nothing was read for them");

    start("");
    let (bridge, mine) = (Prepared::new(BRIDGE), Prepared::new(MINE));
    let (b, m) = (open(7, bridge.request("{}")), open(8, mine.request("{}")));
    assert!(subscriptions().is_empty(), "a visitor follows nothing");
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "the bridge alone: {asked:?}");
    assert!(asked[0].contains("bridge {"));
    let said = mine.read(&last(m).expect("nobody's").answer);
    assert_eq!(
        said["data"],
        json!({ "user": "", "mine": { "held": 0, "addresses": [], "withdrawals": [] } }),
        "{said}"
    );
    let item = last(b).expect("the bridge is anybody's to see");
    assert!(!item.followed);
    assert!(
        wallet_queries().is_empty(),
        "the wallet is not asked for nobody"
    );
}

/// The faults this catches: a command's result never shown where the node
/// sends this plugin no events (nothing would ever say it); the rows read
/// again after every command where the event says it already; a deposit
/// address made again for an account that has one; a command of another
/// app's taken.
#[test]
fn a_command_is_one_transaction_and_what_it_changed_is_read_only_where_no_event_will_say_it() {
    start("alice");
    let mine = Prepared::new(MINE);
    let m = open(8, mine.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    items(m);
    let withdraw = || {
        psio::to_pssz(&args::withdraw {
            address: TO.to_string(),
            amount: 500_000,
            max_fee: 10_000,
        })
    };

    // Another app's plugin is refused, and nothing is signed.
    call_as(30, "other", "other", "withdraw", withdraw());
    assert!(answered(30).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty());

    // NOT FOLLOWED (the node has not said a word on the subscription):
    // after the transaction is applied the account's rows are read again.
    call(31, "withdraw", withdraw());
    let sent = submitted();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, ["withdraw"]);
    assert!(
        answered(31).is_none(),
        "it answers when the transaction is applied"
    );
    applied(sent[0].0);
    let did: String = psio::from_pssz(&answered(31).expect("an answer").expect("applied")).unwrap();
    assert!(
        did.starts_with("Asked the bridge to pay 0.005 bitcoin"),
        "{did}"
    );
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(
                488_900,
                &[(1, "bcrt1qold")],
                &[withdrawal_says(9, 0, 0, 0)],
            ))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "the account's rows, once: {asked:?}");
    let said = mine.read(&last(m).expect("the withdrawal").answer);
    assert_eq!(
        said["data"]["mine"]["withdrawals"][0]["id"],
        json!(9),
        "{said}"
    );

    // FOLLOWED (and the wallet says what is held): the service's event
    // says it, and nothing is read.
    block(subscription, 40, vec![]);
    wallet_says(wallet_queries()[0].0, 40, true, TOKEN, "0.00488900");
    items(m);
    call(32, "cancel", psio::to_pssz(&args::cancel { request: 9 }));
    let sent = submitted();
    assert_eq!(sent[0].1, ["cancel"]);
    applied(sent[0].0);
    assert!(answered(32).is_some_and(|said| said.is_ok()));
    assert!(queries().is_empty(), "the event will say it");
    block(subscription, 41, vec![request(9, status::CANCELLED, 0)]);
    let said = mine.read(&last(m).expect("cancelled").answer);
    assert_eq!(said["data"]["mine"]["withdrawals"], json!([]), "{said}");

    // The account's deposit address: the one it has, with no transaction
    // and no read.
    call(
        33,
        "deposit_address",
        psio::to_pssz(&args::deposit_address {}),
    );
    let have: String =
        psio::from_pssz(&answered(33).expect("an answer").expect("an address")).unwrap();
    assert_eq!(have, "bcrt1qold");
    assert!(submitted().is_empty() && queries().is_empty());

    // An amount of nothing, and a fee allowance beyond the service's own
    // bound, are refused before anything is signed.
    for (amount, max_fee) in [(0u64, 10_000u64), (500_000, 0), (500_000, 10_000_001)] {
        call(
            34,
            "withdraw",
            psio::to_pssz(&args::withdraw {
                address: TO.to_string(),
                amount,
                max_fee,
            }),
        );
        assert!(
            answered(34).is_some_and(|said| said.is_err()),
            "{amount} {max_fee}"
        );
        assert!(submitted().is_empty());
    }
}

/// The fault this catches: an account with no deposit address given none
/// (the page could not go on to the payment), or given one without the
/// one transaction that makes it.
#[test]
fn an_account_without_a_deposit_address_is_made_one_by_one_transaction() {
    start("alice");
    call(
        33,
        "deposit_address",
        psio::to_pssz(&args::deposit_address {}),
    );
    // (Nothing is kept: what the account has is read.)
    let none = |query: &str| {
        if query.contains("mine(owner") {
            Ok(mine_says(0, &[], &[]))
        } else {
            node(query)
        }
    };
    assert_eq!(serve_with(&none).len(), 1);
    let sent = submitted();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, ["newaddress"]);
    applied(sent[0].0);
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(0, &[(4, "bcrt1qmade")], &[]))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "{asked:?}");
    let made: String =
        psio::from_pssz(&answered(33).expect("an answer").expect("the address")).unwrap();
    assert_eq!(made, "bcrt1qmade");

    // Nobody signed in: refused, and nothing is asked or signed.
    start("");
    call(
        35,
        "deposit_address",
        psio::to_pssz(&args::deposit_address {}),
    );
    assert!(answered(35).is_some_and(|said| said.is_err()));
    assert!(submitted().is_empty() && queries().is_empty());
}

/// The faults this catches: after a subscription was lost and made again
/// the page showing what it held (events were missed, and nothing would
/// ever say them); another account's rows shown to the one who signs in;
/// a failed read never tried again; a page that is not followed showing
/// for good what it read when it was first opened.
#[test]
fn everything_is_read_again_after_a_lost_subscription_a_sign_in_and_where_nothing_is_followed() {
    start("alice");
    let mine = Prepared::new(MINE);
    let m = open(8, mine.request("{}"));
    let first = subscription();
    serve_with(&node);
    block(first, 40, vec![]);
    items(m);

    // The stream ends; the plugin subscribes again at once, and when the
    // node answers, what is shown is read again.
    reply(
        first,
        ERROR,
        psio::to_pssz(&"lost: the connection dropped".to_string()),
    );
    assert!(!last(m).expect("no longer followed").followed);
    let second = subscription();
    assert!(
        queries().is_empty(),
        "nothing is read until the node answers"
    );
    block(second, 60, vec![]);
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(
                5,
                &[(1, "bcrt1qold")],
                &[withdrawal_says(12, 0, 0, 0)],
            ))
        } else {
            node(query)
        }
    });
    assert_eq!(
        (asked.len(), of_mine(&asked)),
        (2, 1),
        "each once: {asked:?}"
    );
    let item = last(m).expect("read again");
    assert!(item.followed);
    let said = mine.read(&item.answer);
    assert_eq!(
        said["data"]["mine"]["withdrawals"][0]["id"],
        json!(12),
        "{said}"
    );

    // Bob signs in at the same client: the open query is answered for bob.
    login("bob");
    let asked = serve_with(&|query| {
        if query.contains(r#"mine(owner: "bob")"#) {
            Ok(mine_says(0, &[], &[]))
        } else if query.contains("mine(owner") {
            Err(format!("asked for somebody else's: {query}"))
        } else {
            node(query)
        }
    });
    assert_eq!(of_mine(&asked), 1, "{asked:?}");
    let said = mine.read(&last(m).expect("bob's").answer);
    assert_eq!(said["data"]["user"], json!("bob"), "{said}");
    assert_eq!(said["data"]["mine"]["withdrawals"], json!([]), "{said}");

    // A read the node refuses fails its field, in words; it is made again
    // when a view opens the query anew.
    start("alice");
    let m = open(8, mine.request("{}"));
    serve_with(&|_| Err("the node is not answering".to_string()));
    let said = mine.read(&last(m).expect("the failure").answer);
    assert_eq!(said["data"]["mine"], json!(null), "{said}");
    assert!(
        said["errors"]
            .to_string()
            .contains("the node is not answering"),
        "{said}"
    );
    assert!(
        queries().is_empty(),
        "a failure is not tried again by itself"
    );
    let again = open(9, mine.request("{}"));
    assert_eq!(
        of_mine(&serve_with(&node)),
        1,
        "tried again when opened anew"
    );
    let said = mine.read(&last(again).expect("read").answer);
    assert_eq!(said["data"]["mine"]["held"], json!(999_000), "{said}");

    // NOT FOLLOWED (the node never answered the subscription): opening a
    // query anew is when it is read again.
    let anew = open(10, mine.request("{}"));
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(77, &[], &[]))
        } else {
            node(query)
        }
    });
    assert_eq!(of_mine(&asked), 1, "{asked:?}");
    let said = mine.read(&last(anew).expect("as of now").answer);
    assert_eq!(said["data"]["mine"]["held"], json!(77), "{said}");
}
