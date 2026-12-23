//! The Ethereum bridge's live queries (`live`, gofractally/psibase#2583):
//! a query a view opens is answered at once and again when its answer
//! changes, with nothing asked by the view in between and nothing read
//! because time passed.
//!
//! The broker's messages are delivered by hand (`rt::testing`); the node
//! is played by the test, which therefore sees every read the plugin
//! makes; the bridge's UI events are the values the service emits
//! (`ethbridge::ui::BridgeUi`), packed as a subscriber is sent them; and
//! the wallet's plugin, which says what the bridge holds for the account,
//! and the relay's plugin, which says the relay's state, are played by
//! the test too.

mod live_host;

use ethbridge::ui::{batch_status, status, BridgeUi, Payment};
use ethereum_client_plugin::api::EthCall;
use live_host::*;
use psibase_client_plugin::envelope::{ERROR, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::live::Live;
use serde_json::{json, Value};

const PUBLIC: &str = "{ bridge { token chainId vault paused feeBps publisherBps nextFeeBps nextPublisherBps nextFeeAt withdrawalFee batchSize treasury signers { index provider address } reserve locked batch } batches { nonce status gathered ready count sums { coin { token } count total } block } }";
const MINE: &str = "{ user mine { held { coin { token } amount } deposits { id coin { token } amount credited fee bounty publisher block } withdrawals { id coin { token } address amount fee created status batch canCancel pending } } }";
const HELD: &str = "{ user mine { held { coin { token } amount } } }";
const BATCH: &str = "query($nonce: UInt64!) { batch(nonce: $nonce) { nonce payments { coin { token label places } address amount } digest published call } }";
/// The bridge's coins as a view lists them.
const COINS: &str = "{ coins { token name label contract decimals places reserve locked said } }";
const CREDITED: &str = "query($ids: [UInt64!]!) { credited(ids: $ids) }";
const RELAY_SHOWN: &str = "{ relay { current network slot root time period kept capacity staleAt expiresAt paused reason headers { number hash } } }";

/// ETH's token here.
const TOKEN: u32 = 7;
/// ANOTHER COIN OF THE BRIDGE'S (an ERC20 coin, of 6 decimal places): its
/// token and its contract. The node of these tests always has it, with
/// counts of its own, and every batch pays some of it: what is shown of
/// ETH is ETH's alone all the same, and what is shown of the coin is the
/// coin's.
const COIN: u32 = 9;
const COIN_CONTRACT: &str = "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0";
const VAULT: &str = "00000000000000000000000000000000000000aa";
const TO: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";

/// What the node answers of what is everybody's: a bridge that is set up,
/// with these counts of ETH, its other coin, and these batches.
fn public_says(reserve: u64, locked: u64, batch: &str, batches: &[String]) -> String {
    format!(
        r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":2,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":{batch}}},"coins":[{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":{reserve},"locked":{locked}}},{{"token":{COIN},"contract":"{COIN_CONTRACT}","decimals":6,"places":6,"reserve":77000000,"locked":5000000}}],"batches":[{}]"#,
        batches.join(","),
        a = "11".repeat(20),
        b = "22".repeat(20),
        c = "33".repeat(20),
        eth = "00".repeat(20),
    )
}

/// A batch as the query service says it: 800,000 of ETH to one receiver,
/// and 3,000,000 of the other coin; `ready`: its two signatures are
/// gathered. (A block of zeros: none yet.)
fn batch_row(nonce: u64, state: u8, gathered: u8, ready: bool) -> String {
    let signatures = if ready {
        format!(r#""{}","{}""#, "51".repeat(65), "52".repeat(65))
    } else {
        String::new()
    };
    format!(
        r#"{{"nonce":{nonce},"status":{state},"gathered":{gathered},"made":1700000100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{TOKEN},"receiver":"{TO}","units":800000}},{{"token":{COIN},"receiver":"{TO}","units":3000000}}],"signatures":[{signatures}]}}"#,
        block = "00".repeat(32),
        digest = "d1".repeat(32),
    )
}

fn batch_says(nonce: u64, state: u8, gathered: u8, ready: bool) -> String {
    batch_row(nonce, state, gathered, ready)
}

fn deposit_says(id: u64) -> String {
    format!(
        r#"{{"id":{id},"token":{TOKEN},"amount":1000000,"credited":999000,"fee":1000,"bounty":500,"publisher":"publisher","block":"{}","time":1700000000}}"#,
        "e4".repeat(32)
    )
}

fn withdrawal_says(id: u64, state: u8, batch: &str) -> String {
    format!(
        r#"{{"id":{id},"token":{TOKEN},"receiver":"{TO}","amount":500000,"fee":1000,"created":1700000000,"finished":0,"status":{state},"batch":{batch}}}"#
    )
}

fn mine_says(held: u64, deposits: &[String], withdrawals: &[String]) -> String {
    format!(
        r#""mine":{{"held":{held},"deposits":[{}],"withdrawals":[{}]}}"#,
        deposits.join(","),
        withdrawals.join(",")
    )
}

/// What the node answers of what the bridge holds for an account: of ETH
/// and of the other coin, in the order of their tokens.
fn held_says(eth: u64, coin: u64) -> String {
    format!(r#""held":[{eth},{coin}]"#)
}

fn detail_says(nonce: u64, published: &str, call: &str) -> String {
    format!(
        r#""batch":{{"batch":{},"published":{published},"call":"{call}"}}"#,
        batch_row(nonce, 0, 0, !call.is_empty())
    )
}

/// A bridge that is set up with 1,000,000 units in its vault and no batch,
/// holding 999,000 for alicesmith, who has one credited deposit and no
/// withdrawal. Batch 0 is not signed. Deposit 1 is credited, no other.
fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains("bridge {") {
        public_says(1_000_000, 0, "null", &[])
    } else if query.contains(r#"mine(owner: "alicesmith")"#) {
        mine_says(999_000, &[deposit_says(1)], &[])
    } else if query.contains(r#"held(owner: "alicesmith", tokens: [7, 9])"#) {
        held_says(999_000, 0)
    } else if query.contains("batch(nonce: 0)") {
        detail_says(0, "[false,false,false]", "")
    } else if query.contains("batch(nonce:") {
        r#""batch":null"#.to_string()
    } else if query.contains("credited(") {
        let ids = query
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .map_or("", |(ids, _)| ids);
        let said: Vec<&str> = ids
            .split(',')
            .map(|id| if id.trim() == "1" { "true" } else { "false" })
            .collect();
        format!(r#""credited":[{}]"#, said.join(","))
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

/// How many of the reads asked were of what the bridge holds for an
/// account.
fn of_held(asked: &[String]) -> usize {
    asked
        .iter()
        .filter(|query| query.contains("held(owner"))
        .count()
}

/// What `mine` says is held of the coin `token`.
fn held_of(mine: &Value, token: u32) -> u64 {
    mine["held"]
        .as_array()
        .unwrap_or_else(|| panic!("no list of what is held: {mine}"))
        .iter()
        .find(|held| n(&held["coin"]["token"]) == token as u64)
        .map(|held| n(&held["amount"]))
        .unwrap_or_else(|| panic!("nothing said of the coin {token}: {mine}"))
}

/// What a batch says it pays of the coin `token`: how many payments, and
/// their sum; none: nothing of it.
fn sum_of(batch: &Value, token: u32) -> Option<(u64, u64)> {
    batch["sums"]
        .as_array()
        .unwrap_or_else(|| panic!("no sums: {batch}"))
        .iter()
        .find(|sum| n(&sum["coin"]["token"]) == token as u64)
        .map(|sum| (n(&sum["count"]), n(&sum["total"])))
}

/// The tokens of the coins of a list of rows (deposits, withdrawals,
/// payments).
fn tokens_of(rows: &Value) -> Vec<u64> {
    rows.as_array()
        .unwrap_or_else(|| panic!("no rows: {rows}"))
        .iter()
        .map(|row| n(&row["coin"]["token"]))
        .collect()
}

fn last(request: u64) -> Option<Live> {
    items(request).pop()
}

/// A 64-bit number of an answer: written as a number or as its digits.
fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// ETH's coin as it is now: what is in the vault of it, and what of that
/// is locked.
fn totals(reserve: u64, locked: u64) -> Vec<u8> {
    event(BridgeUi::Coin {
        token: TOKEN,
        contract: [0; 20],
        decimals: 18,
        places: 8,
        reserve,
        locked,
    })
}

fn terms(withdrawal_fee: u64) -> Vec<u8> {
    terms_announced(withdrawal_fee, (10, 5000, 0))
}

/// The bridge's terms with a fee announced: its two shares, and from when.
fn terms_announced(withdrawal_fee: u64, next: (u16, u16, u64)) -> Vec<u8> {
    event(BridgeUi::Terms {
        chain_id: 1337,
        vault: bytes(VAULT),
        paused: false,
        fee_bps: 10,
        publisher_bps: 5000,
        next_fee_bps: next.0,
        next_publisher_bps: next.1,
        next_fee_at: next.2,
        withdrawal_fee,
        batch_size: 2,
        treasury: account("treasury"),
        provider_0: account("sigone"),
        signer_0: [0x11; 20],
        provider_1: account("sigtwo"),
        signer_1: [0x22; 20],
        provider_2: account("sigtri"),
        signer_2: [0x33; 20],
    })
}

/// A deposit of `token` credited to `owner`.
fn credited_in(token: u32, owner: &str, id: u64) -> Vec<u8> {
    event(BridgeUi::Credited {
        owner: account(owner),
        id,
        token,
        amount: 2_000_000,
        credited: 1_998_000,
        fee: 2000,
        bounty: 1000,
        publisher: account("publisher"),
        block: [0xe5; 32],
        time: 1_700_000_600,
    })
}

fn credited_of(owner: &str, id: u64) -> Vec<u8> {
    credited_in(TOKEN, owner, id)
}

/// `owner`'s withdrawal `id` of `token`, as the service says it.
fn request_in(token: u32, owner: &str, id: u64, state: u8, batch: Option<u64>) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account(owner),
        id,
        token,
        receiver: bytes(TO),
        amount: 500_000,
        fee: if token == TOKEN { 1000 } else { 0 },
        created: 1_700_000_500,
        finished: match state {
            status::PAID | status::CANCELLED => 1_700_000_900,
            _ => 0,
        },
        status: state,
        batch,
    })
}

fn request_of(owner: &str, id: u64, state: u8, batch: Option<u64>) -> Vec<u8> {
    request_in(TOKEN, owner, id, state, batch)
}

fn request(id: u64, state: u8, batch: Option<u64>) -> Vec<u8> {
    request_of("alicesmith", id, state, batch)
}

/// A batch as the service says it: 500,000 of ETH to one receiver, and
/// 9,000,000 of the other coin; `ready`: its two signatures are gathered.
fn batch_said(nonce: u64, state: u8, gathered: u8, ready: bool, block: &str) -> Vec<u8> {
    event(BridgeUi::Batch {
        nonce,
        status: state,
        gathered,
        made: 1_700_000_700,
        settled: if state == batch_status::SETTLED {
            1_700_000_900
        } else {
            0
        },
        block: bytes(block),
        digest: [0xd1; 32],
        payments: psio::pssz::BoundedList(vec![
            Payment {
                token: TOKEN,
                receiver: bytes(TO),
                units: 500_000,
            },
            Payment {
                token: COIN,
                receiver: bytes(TO),
                units: 9_000_000,
            },
        ]),
        signatures: psio::pssz::BoundedList(if ready {
            vec![[0x51; 65], [0x52; 65]]
        } else {
            vec![]
        }),
    })
}

/// alicesmith, signed in and followed, with the bridge and her own rows shown
/// (requests 7 and 8) and the wallet saying what is held for her: the
/// subscription, and the two prepared queries.
fn shown() -> (u64, Prepared, Prepared) {
    start("alicesmith");
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    open(7, public.request("{}"));
    open(8, mine.request("{}"));
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "one read for each of the two, and one of what is held: {asked:?}"
    );
    block(subscription, 40, vec![]);
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1, "one live query of the wallet's plugin");
    wallet_says(wallet[0].0, 40, true, TOKEN, "0.00999000");
    items(7);
    items(8);
    (subscription, public, mine)
}

/// The faults this catches: a second read of what was read (a read for
/// every query opened, or for every block); the service's event not put
/// into what is kept (`took` left out of `listen`: a deposit credited or a
/// batch made elsewhere never shows on the open view); an event answered
/// by READING again; a member of an event put into the wrong member of
/// what is shown; another account's event taken as this one's; a block
/// with nothing of the bridge's answered again.
#[test]
fn the_bridge_is_read_once_and_then_follows_the_services_word_with_no_read() {
    start("alicesmith");
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "one read for each of the two, and one of what is held: {asked:?}"
    );
    let said = public.read(&last(p).expect("the bridge").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    let bridge = &said["data"]["bridge"];
    assert_eq!(
        (
            n(&bridge["token"]),
            n(&bridge["chainId"]),
            bridge["vault"].as_str(),
            n(&bridge["withdrawalFee"]),
            n(&bridge["reserve"]),
            n(&bridge["locked"]),
            &bridge["batch"],
            bridge["signers"][2]["provider"].as_str(),
        ),
        (
            7,
            1337,
            Some(VAULT),
            1000,
            1_000_000,
            0,
            &json!(null),
            Some("sigtri")
        ),
        "{said}"
    );
    assert_eq!(said["data"]["batches"], json!([]), "{said}");
    let said = mine.read(&last(m).expect("what is alicesmith's").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(said["data"]["user"], json!("alicesmith"), "{said}");
    assert_eq!(
        (
            held_of(&said["data"]["mine"], TOKEN),
            held_of(&said["data"]["mine"], COIN)
        ),
        (999_000, 0),
        "{said}"
    );
    assert_eq!(
        said["data"]["mine"]["deposits"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(said["data"]["mine"]["withdrawals"], json!([]), "{said}");

    // The node's first word on the subscription: the service's events
    // are followed from here on, and nothing is read for that.
    block(subscription, 40, vec![]);
    assert!(last(m).expect("followed now").followed);
    items(p);
    assert!(queries().is_empty(), "being followed is no reason to read");

    // A second view of the same: answered from what is kept, with no read.
    let again = open(9, public.request("{}"));
    assert!(queries().is_empty(), "what is kept is not read again");
    assert!(last(again).is_some());
    assert!(
        items(p).is_empty() && items(m).is_empty(),
        "and the views that were open are told nothing"
    );

    // A block with nothing of the bridge's: nothing is read, and the
    // answers are not said again.
    block(subscription, 41, vec![]);
    assert!(queries().is_empty(), "a block is no reason to read");
    assert!(
        items(p).is_empty() && items(m).is_empty(),
        "an answer that did not change is not sent"
    );
    // (The wallet is kept current, and says what is held: a deposit or a
    // withdrawal moving what is held is no reason to read the bridge.)
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1, "one live query of the wallet's plugin");
    wallet_says(wallet[0].0, 41, true, TOKEN, "0.00999000");
    assert!(items(m).is_empty(), "the wallet says what the bridge read");

    let bridge_now = |item: &Live| public.read(&item.answer)["data"]["bridge"].clone();
    let batches = |item: &Live| public.read(&item.answer)["data"]["batches"].clone();
    let rows = |item: &Live, of: &str| mine.read(&item.answer)["data"]["mine"][of].clone();

    // Totals: the three figures, and nothing else of the bridge.
    block(subscription, 42, vec![totals(3_000_000, 501_000)]);
    let after = last(p).expect("the totals");
    assert_eq!(after.block, 42);
    let said = bridge_now(&after);
    assert_eq!(
        (
            n(&said["reserve"]),
            n(&said["locked"]),
            &said["batch"],
            n(&said["withdrawalFee"])
        ),
        (3_000_000, 501_000, &json!(null), 1000),
        "{said}"
    );
    assert!(items(m).is_empty(), "the totals are not the account's rows");

    // Terms: the bridge's terms, with another fee announced (as read, none
    // was), and the totals stay as they were said.
    let fees = |said: &Value| {
        [
            "feeBps",
            "publisherBps",
            "nextFeeBps",
            "nextPublisherBps",
            "nextFeeAt",
        ]
        .map(|name| n(&said[name]))
    };
    assert_eq!(fees(&said), [10, 5000, 10, 5000, 0], "{said}");
    block(
        subscription,
        43,
        vec![terms_announced(2500, (100, 0, 1_700_090_000))],
    );
    let said = bridge_now(&last(p).expect("the terms"));
    assert_eq!(
        (
            n(&said["withdrawalFee"]),
            n(&said["reserve"]),
            n(&said["locked"])
        ),
        (2500, 3_000_000, 501_000),
        "{said}"
    );
    assert_eq!(fees(&said), [10, 5000, 100, 0, 1_700_090_000], "{said}");

    // Credited: another account's is nobody's here; alicesmith's is put first.
    block(subscription, 44, vec![credited_of("bob", 2)]);
    assert!(items(m).is_empty(), "bob's deposit is not alicesmith's");
    block(subscription, 45, vec![credited_of("alicesmith", 3)]);
    let said = rows(&last(m).expect("the deposit"), "deposits");
    assert_eq!(said.as_array().map(Vec::len), Some(2), "{said}");
    assert_eq!(
        (
            n(&said[0]["id"]),
            n(&said[0]["amount"]),
            n(&said[0]["credited"]),
            n(&said[0]["fee"]),
            n(&said[0]["bounty"]),
            said[0]["publisher"].as_str(),
            said[0]["block"].as_str(),
            n(&said[1]["id"]),
        ),
        (
            3,
            2_000_000,
            1_998_000,
            2000,
            1000,
            Some("publisher"),
            Some("e5".repeat(32).as_str()),
            1
        ),
        "{said}"
    );
    // The same event again changes nothing: it says what the row is.
    block(subscription, 45, vec![credited_of("alicesmith", 3)]);
    assert!(items(m).is_empty(), "an event taken twice says nothing new");

    // Request: asked for (anywhere), put into a batch, paid; whole each time.
    block(
        subscription,
        46,
        vec![request_of("bob", 4, status::QUEUED, None)],
    );
    assert!(items(m).is_empty(), "bob's withdrawal is not alicesmith's");
    block(subscription, 47, vec![request(5, status::QUEUED, None)]);
    let said = rows(&last(m).expect("the withdrawal, asked for"), "withdrawals");
    assert_eq!(said.as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(
        (
            n(&said[0]["id"]),
            said[0]["address"].as_str(),
            n(&said[0]["amount"]),
            n(&said[0]["fee"]),
            n(&said[0]["created"]),
            n(&said[0]["status"]),
            &said[0]["batch"],
            &said[0]["canCancel"],
            &said[0]["pending"],
        ),
        (
            5,
            Some(TO),
            500_000,
            1000,
            1_700_000_500,
            0,
            &json!(null),
            &json!(true),
            &json!(false)
        ),
        "{said}"
    );
    // makeBatch: the request, the batch, the totals; in one block.
    block(
        subscription,
        48,
        vec![
            request(5, status::IN_BATCH, Some(0)),
            batch_said(0, batch_status::OUTSTANDING, 0, false, ""),
            totals(3_000_000, 501_000),
        ],
    );
    let said = rows(&last(m).expect("in a batch"), "withdrawals");
    assert_eq!(
        (
            n(&said[0]["status"]),
            n(&said[0]["batch"]),
            &said[0]["canCancel"]
        ),
        (1, 0, &json!(false)),
        "{said}"
    );
    let after = last(p).expect("the batch");
    assert_eq!(n(&bridge_now(&after)["batch"]), 0);
    let said = batches(&after);
    assert_eq!(said.as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(
        (
            n(&said[0]["nonce"]),
            n(&said[0]["status"]),
            n(&said[0]["gathered"]),
            &said[0]["ready"],
            n(&said[0]["count"]),
            sum_of(&said[0], TOKEN),
            sum_of(&said[0], COIN),
            said[0]["block"].as_str(),
        ),
        (
            0,
            0,
            0,
            &json!(false),
            2,
            Some((1, 500_000)),
            Some((1, 9_000_000)),
            Some("")
        ),
        "each coin's payments are its own sum: {said}"
    );
    // gather, twice: the batch in place, not a second row.
    block(
        subscription,
        49,
        vec![batch_said(0, batch_status::OUTSTANDING, 0b010, false, "")],
    );
    block(
        subscription,
        50,
        vec![batch_said(0, batch_status::OUTSTANDING, 0b011, true, "")],
    );
    let said = batches(&last(p).expect("signed"));
    assert_eq!(said.as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(
        (n(&said[0]["gathered"]), &said[0]["ready"]),
        (3, &json!(true)),
        "{said}"
    );
    // complete: the request paid, the batch settled, the totals.
    block(
        subscription,
        51,
        vec![
            request(5, status::PAID, Some(0)),
            batch_said(0, batch_status::SETTLED, 0b011, true, &"c0".repeat(32)),
            totals(2_500_000, 0),
        ],
    );
    let said = rows(&last(m).expect("paid"), "withdrawals");
    assert_eq!(
        (said.as_array().map(Vec::len), n(&said[0]["status"])),
        (Some(1), 2),
        "a paid withdrawal stays among the account's: {said}"
    );
    let after = last(p).expect("settled");
    let said = batches(&after);
    assert_eq!(
        (n(&said[0]["status"]), said[0]["block"].as_str()),
        (1, Some("c0".repeat(32).as_str())),
        "{said}"
    );
    let said = bridge_now(&after);
    assert_eq!(
        (n(&said["reserve"]), n(&said["locked"]), &said["batch"]),
        (2_500_000, 0, &json!(null)),
        "{said}"
    );
    // A newer batch is put first.
    block(
        subscription,
        52,
        vec![batch_said(1, batch_status::OUTSTANDING, 0, false, "")],
    );
    let said = batches(&last(p).expect("the next batch"));
    assert_eq!(
        (n(&said[0]["nonce"]), n(&said[1]["nonce"])),
        (1, 0),
        "{said}"
    );
    assert!(
        queries().is_empty(),
        "nothing was read for anything the service said"
    );
}

/// The fault this catches: an older event undoing a newer read (what the
/// node answered as of block 50 already holds what an event of block 50
/// or before says).
#[test]
fn an_event_of_a_block_the_rows_were_read_at_or_after_changes_nothing() {
    start("alicesmith");
    head(50);
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 50, vec![]);
    items(p);
    items(m);
    block(
        subscription,
        50,
        vec![
            totals(5, 5),
            request(5, status::QUEUED, None),
            credited_of("alicesmith", 3),
            batch_said(0, batch_status::OUTSTANDING, 0, false, ""),
        ],
    );
    assert!(
        items(p).is_empty() && items(m).is_empty(),
        "what was read at block 50 has what block 50 said"
    );
    block(subscription, 51, vec![totals(6, 6)]);
    let said = public.read(&last(p).expect("a later block's").answer);
    assert_eq!(n(&said["data"]["bridge"]["reserve"]), 6, "{said}");
    assert!(queries().is_empty());
}

/// The faults this catches: what the user did not showing until the chain
/// said it; a pending entry kept after the service said the request (the
/// withdrawal shown twice), or after the transaction was refused (a
/// withdrawal shown that was never asked for); the answer not marked
/// pending; anything read while the service's events are followed.
#[test]
fn what_the_user_did_shows_at_once_as_pending_until_the_service_says_it_or_the_chain_refuses() {
    let (subscription, _public, mine) = shown();
    let m = 8;
    let rows = |item: &Live| mine.read(&item.answer)["data"]["mine"]["withdrawals"].clone();
    let withdraw = |request: u64| {
        call(
            request,
            "withdraw",
            psio::to_pssz(&(TOKEN, format!("0x{}", TO.to_uppercase()), 500_000u64)),
        )
    };

    // ASKED: shown at once, before the chain has said anything.
    withdraw(20);
    let item = last(m).expect("shown at once");
    assert!(
        item.pending,
        "the answer says it shows what is not yet said"
    );
    let said = rows(&item);
    assert_eq!(said.as_array().map(Vec::len), Some(1), "{said}");
    assert_eq!(
        (
            n(&said[0]["id"]),
            said[0]["address"].as_str(),
            n(&said[0]["amount"]),
            n(&said[0]["fee"]),
            n(&said[0]["status"]),
            &said[0]["canCancel"],
            &said[0]["pending"],
        ),
        (0, Some(TO), 500_000, 1000, 0, &json!(false), &json!(true)),
        "{said}"
    );
    let sent = submitted();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, ["withdraw"], "one action, this service's");
    assert!(answered(20).is_none(), "the transaction is on its way");

    // REFUSED: the entry is dropped, and the failure is the caller's.
    refused(sent[0].0, "chain: ETH bridge paused");
    assert!(answered(20)
        .expect("answered")
        .unwrap_err()
        .contains("ETH bridge paused"));
    let item = last(m).expect("taken back");
    assert!(!item.pending);
    assert_eq!(rows(&item), json!([]), "nothing was asked for");

    // APPLIED, then the service says it: the pending row, then the
    // request's own row in its place. Never both.
    withdraw(21);
    assert!(last(m).expect("shown").pending);
    let sent = submitted();
    applied_in(sent[0].0, &"ab".repeat(32), 45);
    assert_eq!(
        answered(21)
            .expect("answered")
            .map(|body| psio::from_pssz::<String>(&body).unwrap()),
        Ok("ab".repeat(32)),
        "the transaction's id"
    );
    assert!(
        items(m).is_empty(),
        "still pending: the service has not said it"
    );
    block(subscription, 45, vec![request(9, status::QUEUED, None)]);
    let item = last(m).expect("said");
    assert!(!item.pending);
    let said = rows(&item);
    assert_eq!(said.as_array().map(Vec::len), Some(1), "once: {said}");
    assert_eq!(
        (
            n(&said[0]["id"]),
            &said[0]["pending"],
            &said[0]["canCancel"]
        ),
        (9, &json!(false), &json!(true)),
        "{said}"
    );

    // The service's word may come BEFORE the transaction's answer: the
    // entry is dropped by the word, and the answer changes nothing.
    withdraw(22);
    items(m);
    let sent = submitted();
    block(subscription, 46, vec![request(10, status::QUEUED, None)]);
    let item = last(m).expect("said first");
    assert!(!item.pending);
    assert_eq!(rows(&item).as_array().map(Vec::len), Some(2));
    applied_in(sent[0].0, &"cd".repeat(32), 46);
    assert!(answered(22).expect("answered").is_ok());
    assert!(items(m).is_empty(), "nothing is shown twice");

    // CANCELLED here: the row shows as cancelled at once, pending.
    call(23, "cancel", psio::to_pssz(&(10u64,)));
    let item = last(m).expect("shown at once");
    assert!(item.pending);
    let said = rows(&item);
    assert_eq!(
        (
            n(&said[0]["id"]),
            n(&said[0]["status"]),
            &said[0]["pending"],
            &said[0]["canCancel"]
        ),
        (10, 3, &json!(true), &json!(false)),
        "{said}"
    );
    assert_eq!(n(&said[1]["status"]), 0, "the other is as it was: {said}");
    let sent = submitted();
    assert_eq!(sent[0].1, ["cancel"]);
    // ... refused: it goes back to waiting.
    refused(
        sent[0].0,
        "chain: Committed ETH withdrawal cannot be cancelled",
    );
    assert!(answered(23).expect("answered").is_err());
    let item = last(m).expect("taken back");
    assert!(!item.pending);
    let said = rows(&item);
    assert_eq!(
        (
            n(&said[0]["status"]),
            &said[0]["pending"],
            &said[0]["canCancel"]
        ),
        (0, &json!(false), &json!(true)),
        "{said}"
    );
    // ... and applied, then said: cancelled, no longer pending.
    call(24, "cancel", psio::to_pssz(&(10u64,)));
    assert!(last(m).expect("shown").pending);
    applied_in(submitted()[0].0, &"ef".repeat(32), 47);
    assert!(answered(24).expect("answered").is_ok());
    block(subscription, 47, vec![request(10, status::CANCELLED, None)]);
    let item = last(m).expect("said");
    assert!(!item.pending);
    let said = rows(&item);
    assert_eq!(
        (n(&said[0]["status"]), &said[0]["pending"]),
        (3, &json!(false)),
        "{said}"
    );
    assert!(
        queries().is_empty(),
        "nothing was read: the service's events say it"
    );

    // What is not a withdrawal is refused before anything is shown or sent.
    for (address, amount) in [("0x12", 500_000u64), (TO, 0)] {
        call(
            25,
            "withdraw",
            psio::to_pssz(&(TOKEN, address.to_string(), amount)),
        );
        assert!(answered(25).expect("answered").is_err());
        assert!(items(m).is_empty() && submitted().is_empty());
    }
}

/// The faults this catches: a withdrawal that needs more than is held
/// sent without the wallet's part (it fails on the chain), or the wallet
/// asked for the whole amount; the bridge's action added to a transaction
/// the user declined in the wallet.
#[test]
fn a_withdrawal_takes_what_the_bridge_holds_and_asks_the_wallet_only_for_what_is_missing() {
    let (_subscription, _public, _mine) = shown();
    // 999,000 are held; 1,500,000 and the fee of 1,000 are asked for.
    call(
        30,
        "withdraw",
        psio::to_pssz(&(TOKEN, TO.to_string(), 1_500_000u64)),
    );
    let open = take("tx_open");
    assert_eq!(open.len(), 1, "one transaction across two apps");
    reply(open[0].request, OK, psio::to_pssz(&77u64));
    // The wallet is ASKED: from alicesmith's own balance into what the bridge
    // holds for her, exactly what is missing (0.00502000 of 8 decimals).
    let wallet = take("request_payment");
    assert_eq!(wallet.len(), 1);
    assert_eq!(wallet[0].to, "tokens");
    let asked: tokens_client_api::api::args::request_payment =
        psio::from_pssz(&wallet[0].body).unwrap();
    assert_eq!(
        (asked.tx, asked.token, asked.amount.as_str()),
        (77, TOKEN, "0.00502000")
    );
    assert_eq!(asked.from, tokens_client_api::Address::own("alicesmith"));
    assert_eq!(
        (
            asked.to.trustee.as_str(),
            asked.to.beneficiary.as_str(),
            asked.to.kind
        ),
        ("eth", "alicesmith", 16)
    );
    assert!(asked.standing.is_none());
    assert!(
        items(8).is_empty(),
        "nothing is shown before the wallet has agreed"
    );
    // The wallet added its own action and says so.
    reply(wallet[0].request, OK, psio::to_pssz(&true));
    let add = take("tx_add");
    let added = psio::from_pssz::<args::tx_add>(&add[0].body).unwrap();
    assert_eq!(
        (added.handle, added.actions[0].method.as_str()),
        (77, "withdraw")
    );
    // (The service's action: ETH's token, the receiver's 20 bytes, the
    // amount.)
    assert_eq!(
        added.actions[0].data,
        psio::to_pssz(&(TOKEN, bytes::<20>(TO), 1_500_000u64))
    );
    reply(add[0].request, OK, Vec::new());
    let submit = take("tx_submit");
    assert!(last(8).expect("shown now").pending);
    // The user declines the transaction the client showed them: the
    // caller's failure, by its kind; what was shown goes back.
    refused(submit[0].request, "declined: you did not approve it");
    assert!(answered(30)
        .expect("answered")
        .unwrap_err()
        .starts_with("declined"));
    assert!(!last(8).expect("taken back").pending);

    // Declined in the wallet: nothing of the bridge's is added or sent.
    call(
        31,
        "withdraw",
        psio::to_pssz(&(TOKEN, TO.to_string(), 1_500_000u64)),
    );
    let open = take("tx_open");
    reply(open[0].request, OK, psio::to_pssz(&78u64));
    let wallet = take("request_payment");
    reply(wallet[0].request, OK, psio::to_pssz(&false));
    // (The transaction that was opened is let go of.)
    let dropped = take("tx_drop");
    assert_eq!(dropped.len(), 1, "the open transaction is dropped");
    reply(dropped[0].request, OK, Vec::new());
    assert!(take("tx_add").is_empty() && take("tx_submit").is_empty());
    assert!(answered(31)
        .expect("answered")
        .unwrap_err()
        .starts_with("declined"));
    assert!(items(8).is_empty(), "nothing was shown");
}

/// The faults this catches: a visitor subscribing (the node refuses a
/// guest), or shown what was read once for ever (nothing would ever say a
/// change: it is read for when a query opens); an account's rows asked
/// for nobody; a command taken from nobody.
#[test]
fn a_visitor_follows_nothing_and_is_read_for_when_a_query_opens() {
    start("");
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    assert!(subscriptions().is_empty(), "a visitor follows nothing");
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "what is everybody's alone: {asked:?}");
    assert!(asked[0].contains("bridge {"));
    let said = mine.read(&last(m).expect("nobody's").answer);
    assert_eq!(said["data"]["user"], json!(""), "{said}");
    assert_eq!(said["data"]["mine"]["held"], json!([]), "{said}");
    assert_eq!(
        (
            &said["data"]["mine"]["deposits"],
            &said["data"]["mine"]["withdrawals"]
        ),
        (&json!([]), &json!([])),
        "{said}"
    );
    let item = last(p).expect("the bridge is anybody's to see");
    assert!(!item.followed, "nobody says a change to a visitor");
    assert!(
        wallet_queries().is_empty(),
        "the wallet is not asked for nobody"
    );
    assert!(queries().is_empty(), "and nothing is read by itself");

    // Opened anew: read again, as of now.
    let anew = open(9, public.request("{}"));
    let asked = serve_with(&|query| {
        if query.contains("bridge {") {
            Ok(public_says(
                4_000_000,
                801_000,
                "1",
                &[batch_says(1, 0, 0b101, true), batch_says(0, 1, 0b011, true)],
            ))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "{asked:?}");
    let said = public.read(&last(anew).expect("as of now").answer);
    let bridge = &said["data"]["bridge"];
    assert_eq!(
        (
            n(&bridge["reserve"]),
            n(&bridge["locked"]),
            n(&bridge["batch"])
        ),
        (4_000_000, 801_000, 1),
        "{said}"
    );
    let batches = &said["data"]["batches"];
    assert_eq!(batches.as_array().map(Vec::len), Some(2), "{said}");
    assert_eq!(
        (
            n(&batches[0]["nonce"]),
            n(&batches[0]["status"]),
            n(&batches[0]["gathered"]),
            &batches[0]["ready"],
            n(&batches[0]["count"]),
            sum_of(&batches[0], TOKEN),
            sum_of(&batches[0], COIN),
            n(&batches[1]["nonce"]),
            n(&batches[1]["status"]),
        ),
        (
            1,
            0,
            5,
            &json!(true),
            2,
            Some((1, 800_000)),
            Some((1, 3_000_000)),
            0,
            1
        ),
        "{said}"
    );

    // A command is a signed-in account's.
    for (method, body) in [
        ("withdraw", psio::to_pssz(&(TOKEN, TO.to_string(), 5u64))),
        ("cancel", psio::to_pssz(&(1u64,))),
        ("make_batch", psio::to_pssz(&())),
        ("gather", psio::to_pssz(&(0u64, 0u8))),
        ("deposit_call", psio::to_pssz(&(TOKEN, 5u64))),
    ] {
        call(40, method, body);
        assert!(
            answered(40)
                .expect("answered")
                .unwrap_err()
                .starts_with("not-signed-in"),
            "{method}"
        );
    }
    assert!(submitted().is_empty());
}

/// The faults this catches: a subscription that ended taken for one that
/// goes on (the view shows what it held for ever: events were missed, and
/// nothing would say so); the rows read before the node answers the new
/// subscription; another account shown what the one before was read; a
/// failed read tried again on a clock, or never.
#[test]
fn everything_is_read_again_after_a_lost_subscription_and_a_sign_in_and_a_failure_when_opened_anew()
{
    start("alicesmith");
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
                &[deposit_says(1)],
                &[withdrawal_says(12, 0, "null")],
            ))
        } else {
            node(query)
        }
    });
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "each once: {asked:?}"
    );
    let item = last(m).expect("read again");
    assert!(item.followed);
    let said = mine.read(&item.answer);
    assert_eq!(
        n(&said["data"]["mine"]["withdrawals"][0]["id"]),
        12,
        "{said}"
    );

    // Bob signs in at the same client: the open query is answered for bob.
    login("bob");
    let asked = serve_with(&|query| {
        if query.contains(r#"mine(owner: "bob")"#) {
            Ok(mine_says(0, &[], &[]))
        } else if query.contains(r#"held(owner: "bob""#) {
            Ok(held_says(0, 0))
        } else if query.contains("mine(owner") || query.contains("held(owner") {
            Err(format!("asked for somebody else's: {query}"))
        } else {
            node(query)
        }
    });
    assert_eq!((of_mine(&asked), of_held(&asked)), (1, 1), "{asked:?}");
    let said = mine.read(&last(m).expect("bob's").answer);
    assert_eq!(said["data"]["user"], json!("bob"), "{said}");
    assert_eq!(said["data"]["mine"]["withdrawals"], json!([]), "{said}");

    // A READ THE NODE REFUSES fails its field, in words: the refusal is
    // passed on to the view, and the rest of the answer stands. It is
    // made again when a view opens the query anew, and not before.
    start("alicesmith");
    let m = open(8, mine.request("{}"));
    serve_with(&|query| {
        if query.contains("mine(owner") {
            Err("the node is not answering".to_string())
        } else {
            node(query)
        }
    });
    let said = mine.read(&last(m).expect("the failure").answer);
    assert_eq!(said["data"]["mine"], json!(null), "{said}");
    assert_eq!(said["data"]["user"], json!("alicesmith"), "{said}");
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
    assert_eq!(held_of(&said["data"]["mine"], TOKEN), 999_000, "{said}");
}

/// The faults this catches: the relay's state read by this plugin (it is
/// another app's, which says it itself), or asked for before any view
/// shows it; an answer of the relay's not passed on; the relay's plugin
/// ending its query taken for "no relay" (the field must fail, in words).
#[test]
fn the_relay_is_the_relays_own_word_and_the_field_fails_when_its_app_stops_answering() {
    start("alicesmith");
    let public = Prepared::new(PUBLIC);
    open(7, public.request("{}"));
    let subscription = subscription();
    serve_with(&node);
    block(subscription, 40, vec![]);
    assert!(
        relay_queries().is_empty(),
        "the relay is not asked before a view shows it"
    );
    let shown = Prepared::new(RELAY_SHOWN);
    let r = open(9, shown.request("{}"));
    let said = shown.read(&last(r).expect("at once").answer);
    assert_eq!(said["data"]["relay"], json!(null), "{said}");
    assert_eq!(said["errors"], json!(null), "{said}");
    let relay = relay_queries();
    assert_eq!(relay.len(), 1, "one live query of the relay's plugin");
    assert!(queries().is_empty(), "nothing of the relay's is read here");

    relay_says(relay[0].0, 41, true, 9010, 11, 13);
    let said = shown.read(&last(r).expect("the relay's word").answer);
    let relay_shown = &said["data"]["relay"];
    assert_eq!(
        (
            &relay_shown["current"],
            n(&relay_shown["slot"]),
            n(&relay_shown["kept"]),
            n(&relay_shown["capacity"]),
            n(&relay_shown["staleAt"]),
            &relay_shown["paused"],
            relay_shown["headers"].as_array().map(Vec::len),
            n(&relay_shown["headers"][0]["number"]),
            relay_shown["headers"][0]["hash"].as_str(),
        ),
        (
            &json!(true),
            9010,
            3,
            32,
            1_700_000_000 + (9010 + 257) * 12,
            &json!(false),
            Some(3),
            13,
            Some(format!("{:064x}", 13).as_str())
        ),
        "{said}"
    );
    // Finality moves on and a header is taken: the relay says so.
    relay_says(relay[0].0, 42, true, 9020, 11, 14);
    let said = shown.read(&last(r).expect("moved on").answer);
    assert_eq!(
        (
            n(&said["data"]["relay"]["slot"]),
            n(&said["data"]["relay"]["headers"][0]["number"])
        ),
        (9020, 14),
        "{said}"
    );
    // The same word again is not sent again.
    relay_says(relay[0].0, 43, true, 9020, 11, 14);
    assert!(items(r).is_empty());
    // The relay's app is no longer told each change: said as it is.
    relay_says(relay[0].0, 44, false, 9020, 11, 14);
    let said = shown.read(&last(r).expect("not current").answer);
    assert_eq!(said["data"]["relay"]["current"], json!(false), "{said}");

    // The relay's app stops answering: the field's failure, in words.
    reply(
        relay[0].0,
        ERROR,
        psio::to_pssz(&"gone: the relay's plugin stopped".to_string()),
    );
    let said = shown.read(&last(r).expect("the failure").answer);
    assert_eq!(said["data"]["relay"], json!(null), "{said}");
    assert!(
        said["errors"]
            .to_string()
            .contains("the Ethereum relay's app stopped answering"),
        "{said}"
    );
    assert!(
        relay_queries().is_empty(),
        "an end is not answered by asking again at once"
    );
    // Opened anew: the relay's plugin is asked again.
    open(10, shown.request("{}"));
    assert_eq!(relay_queries().len(), 1, "asked again when opened anew");
    assert!(
        queries().is_empty(),
        "nothing of the relay's was ever read here"
    );
}

/// The faults this catches: `held` shown as it was read for ever (a
/// deposit credited or taken into the account's balance never shows); the
/// account's rows read again for a change the wallet says; the figure
/// kept when the wallet falls silent (nobody says it any more: it is
/// read).
#[test]
fn what_is_held_follows_the_wallets_word_and_is_read_when_the_wallet_falls_silent() {
    start("alicesmith");
    let held = Prepared::new(HELD);
    let h = open(8, held.request("{}"));
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "{asked:?}"
    );
    block(subscription, 40, vec![]);
    let figure = |item: &Live| held_of(&held.read(&item.answer)["data"]["mine"], TOKEN);
    let of_coin = |item: &Live| held_of(&held.read(&item.answer)["data"]["mine"], COIN);
    assert_eq!(figure(&last(h).expect("as read")), 999_000);
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1);
    // The wallet's request names the bridge's token.
    assert!(!wallet[0].1.is_empty());

    // The wallet says another figure: that is what is shown; no read.
    wallet_says(wallet[0].0, 41, true, TOKEN, "0.02997000");
    assert_eq!(figure(&last(h).expect("the wallet's word")), 2_997_000);
    assert!(queries().is_empty(), "the wallet says it: nothing is read");
    // THE OTHER COIN'S FIGURE FOLLOWS THE WALLET'S WORD TOO, and is its
    // own: 12.5 of a coin of six places, in the coin's units.
    wallet_says_all(
        wallet[0].0,
        41,
        true,
        &[(TOKEN, 16, 0, "0.02997000"), (COIN, 16, 0, "12.500000")],
        &[],
    );
    let item = last(h).expect("the wallet's word on the coin");
    assert_eq!((figure(&item), of_coin(&item)), (2_997_000, 12_500_000));
    // (A row of another kind or tag of the coin's token is not what the
    // bridge holds for the account.)
    wallet_says_all(
        wallet[0].0,
        41,
        true,
        &[
            (TOKEN, 16, 0, "0.02997000"),
            (COIN, 17, 0, "99.000000"),
            (COIN, 16, 5, "98.000000"),
        ],
        &[],
    );
    let item = last(h).expect("nothing held of the coin");
    assert_eq!((figure(&item), of_coin(&item)), (2_997_000, 0));
    assert!(queries().is_empty(), "the wallet says it: nothing is read");
    // A deposit credited while the wallet says what is held: no read.
    block(subscription, 42, vec![credited_of("alicesmith", 3)]);
    assert!(queries().is_empty(), "the wallet will say what is held");
    // The same word again is not sent again.
    wallet_says(wallet[0].0, 43, true, TOKEN, "0.02997000");
    assert!(items(h).is_empty());

    // The wallet's plugin is no longer kept current: its word is not in
    // force, and the figure is read.
    wallet_says(wallet[0].0, 44, false, TOKEN, "0.02997000");
    let asked = serve_with(&|query| {
        if query.contains("held(owner") {
            Ok(held_says(123, 456))
        } else {
            node(query)
        }
    });
    assert_eq!(
        (asked.len(), of_held(&asked)),
        (1, 1),
        "what is held alone, of every coin in one read: {asked:?}"
    );
    let item = last(h).expect("as read");
    assert_eq!((figure(&item), of_coin(&item)), (123, 456));
    // And now an event that moves what is held makes it be read again.
    head(60);
    block(subscription, 61, vec![request(9, status::QUEUED, None)]);
    let asked = serve_with(&|query| {
        if query.contains("held(owner") {
            Ok(held_says(77, 456))
        } else {
            node(query)
        }
    });
    assert_eq!((asked.len(), of_held(&asked)), (1, 1), "{asked:?}");
    assert_eq!(figure(&last(h).expect("read again")), 77);
    // A withdrawal of THE OTHER COIN moves what is held of it: read again
    // too (the wallet is silent), and each coin's figure is its own.
    head(70);
    block(
        subscription,
        71,
        vec![request_in(COIN, "alicesmith", 10, status::QUEUED, None)],
    );
    let asked = serve_with(&|query| {
        if query.contains("held(owner") {
            Ok(held_says(77, 400))
        } else {
            node(query)
        }
    });
    assert_eq!((asked.len(), of_held(&asked)), (1, 1), "{asked:?}");
    let item = last(h).expect("the coin's");
    assert_eq!((figure(&item), of_coin(&item)), (77, 400));
}

/// The faults this catches: a batch's detail read for every block, or
/// never again (two signatures gathered and the call still empty on the
/// open view); the call said from something read for it instead of from
/// what the plugin holds; a deposit asked about again though the service
/// said it was credited; a query of more than is held answered without
/// the rest, or by asking again for what is held too.
#[test]
fn a_batchs_detail_is_read_when_shown_and_again_when_the_service_says_the_batch_and_its_call_is_said_from_what_is_held(
) {
    let (subscription, _public, _mine) = shown();
    // Nothing is held of batch 0 yet: its call is refused, and not read for.
    call(50, "batch_call", psio::to_pssz(&(0u64,)));
    assert!(answered(50)
        .expect("answered")
        .unwrap_err()
        .contains("nothing is known of batch 0 yet"));
    assert!(queries().is_empty(), "a call is said from what is held");

    let batch = Prepared::new(BATCH);
    let b = open(9, batch.request(r#"{"nonce": 0}"#));
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains("batch(nonce: 0)"), "{asked:?}");
    let said = batch.read(&last(b).expect("the batch").answer);
    let detail = &said["data"]["batch"];
    assert_eq!(
        (
            n(&detail["nonce"]),
            detail["payments"][0]["address"].as_str(),
            n(&detail["payments"][0]["amount"]),
            tokens_of(&detail["payments"]),
            n(&detail["payments"][1]["amount"]),
            detail["digest"].as_str(),
            &detail["published"],
            detail["call"].as_str(),
        ),
        (
            0,
            Some(TO),
            800_000,
            vec![TOKEN as u64, COIN as u64],
            3_000_000,
            Some("d1".repeat(32).as_str()),
            &json!([false, false, false]),
            Some("")
        ),
        "{said}"
    );
    // A block that says nothing of the batch: not read again.
    block(subscription, 41, vec![totals(1_000_000, 0)]);
    assert!(queries().is_empty());
    // The batch is made known (its row), then two signatures gathered:
    // the detail is read again at the service's word, once each.
    block(
        subscription,
        42,
        vec![batch_said(0, batch_status::OUTSTANDING, 0, false, "")],
    );
    serve_with(&node);
    items(b);
    head(50);
    block(
        subscription,
        51,
        vec![batch_said(0, batch_status::OUTSTANDING, 0b011, true, "")],
    );
    let asked = serve_with(&|query| {
        if query.contains("batch(nonce: 0)") {
            Ok(detail_says(0, "[true,true,false]", "00ff10"))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "read again, once: {asked:?}");
    let said = batch.read(&last(b).expect("signed").answer);
    assert_eq!(
        (
            &said["data"]["batch"]["published"],
            said["data"]["batch"]["call"].as_str()
        ),
        (&json!([true, true, false]), Some("00ff10")),
        "{said}"
    );
    // ANOTHER VIEW OPENS the same batch: that a provider published its
    // signature nobody says, so the detail is read for each query that
    // is opened, once, and the view that was open is told what it says.
    let second = open(13, batch.request(r#"{"nonce": 0}"#));
    let asked = serve_with(&|query| {
        if query.contains("batch(nonce: 0)") {
            Ok(detail_says(0, "[true,true,true]", "00ff10"))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "read for the query opened, once: {asked:?}");
    for request in [second, b] {
        let said = batch.read(&last(request).expect("as read now").answer);
        assert_eq!(
            said["data"]["batch"]["published"],
            json!([true, true, true]),
            "{said}"
        );
    }
    // (Opening something else reads no batch again.)
    open(14, Prepared::new(PUBLIC).request("{}"));
    assert!(queries().is_empty(), "another query opened reads no batch");
    // Now the call is said, from what is held: bytes, and nothing read.
    call(51, "batch_call", psio::to_pssz(&(0u64,)));
    let said: EthCall = psio::from_pssz(&answered(51).expect("answered").unwrap()).unwrap();
    assert_eq!(
        (
            said.chain_id,
            said.to.as_str(),
            said.value_wei.as_str(),
            said.data
        ),
        (1337, VAULT, "0", vec![0u8, 0xff, 0x10])
    );
    assert!(queries().is_empty(), "nothing is read for a call");
    // The deposit's call names the signed-in account; collecting names
    // the recipient.
    call(52, "deposit_call", psio::to_pssz(&(TOKEN, 10_000_000u64)));
    let said: EthCall = psio::from_pssz(&answered(52).expect("answered").unwrap()).unwrap();
    assert_eq!(said.value_wei, "100000000000000000");
    assert_eq!(said.data[28..], account("alicesmith").value.to_be_bytes());
    call(53, "claim_call", psio::to_pssz(&(TOKEN, TO.to_string())));
    let said: EthCall = psio::from_pssz(&answered(53).expect("answered").unwrap()).unwrap();
    assert_eq!(
        said.data.len(),
        68,
        "the coin (ETH: zeros) and the recipient"
    );
    assert_eq!(said.data[4..48], [0; 44]);
    assert_eq!(said.data[48..], bytes::<20>(TO));
    // THE OTHER COIN'S CALLS, each by the coin's token, from what is held
    // of the bridge's coins: the coin's own contract is in each, and the
    // approve's spender is the vault.
    call(54, "approve_call", psio::to_pssz(&(COIN, 2_500_000u64)));
    let said: EthCall = psio::from_pssz(&answered(54).expect("answered").unwrap()).unwrap();
    assert_eq!(said.to, COIN_CONTRACT, "a call to the coin");
    assert_eq!(said.data[16..36], bytes::<20>(VAULT), "the vault may take");
    assert_eq!(said.data[60..], 2_500_000u64.to_be_bytes());
    assert!(said.text.contains("2.500000 eth.#9"), "{}", said.text);
    call(55, "deposit_call", psio::to_pssz(&(COIN, 2_500_000u64)));
    let said: EthCall = psio::from_pssz(&answered(55).expect("answered").unwrap()).unwrap();
    assert_eq!((said.to.as_str(), said.value_wei.as_str()), (VAULT, "0"));
    assert_eq!(said.data[16..36], bytes::<20>(COIN_CONTRACT));
    assert_eq!(said.data[92..], account("alicesmith").value.to_be_bytes());
    call(56, "claim_call", psio::to_pssz(&(COIN, TO.to_string())));
    let said: EthCall = psio::from_pssz(&answered(56).expect("answered").unwrap()).unwrap();
    assert_eq!(
        said.data[16..36],
        bytes::<20>(COIN_CONTRACT),
        "the coin kept"
    );
    assert_eq!(said.data[48..], bytes::<20>(TO));
    // Bringing a coin over: the vault's register for the contract given;
    // a coin the bridge has is not registered again.
    call(
        57,
        "register_call",
        psio::to_pssz(&(format!("0x{}", "d1".repeat(20)),)),
    );
    let said: EthCall = psio::from_pssz(&answered(57).expect("answered").unwrap()).unwrap();
    assert_eq!(said.to, VAULT);
    assert_eq!(said.data[16..], [0xd1; 20]);
    call(
        58,
        "register_call",
        psio::to_pssz(&(COIN_CONTRACT.to_string(),)),
    );
    assert!(answered(58)
        .expect("answered")
        .unwrap_err()
        .contains("has that coin already: eth.#9"));
    // A token that is no coin of the bridge's: refused, whatever is asked.
    for (request, method, body) in [
        (59, "approve_call", psio::to_pssz(&(12u32, 5u64))),
        (59, "deposit_call", psio::to_pssz(&(12u32, 5u64))),
        (59, "claim_call", psio::to_pssz(&(12u32, TO.to_string()))),
        (
            59,
            "withdraw",
            psio::to_pssz(&(12u32, TO.to_string(), 5u64)),
        ),
    ] {
        call(request, method, body);
        assert!(
            answered(request)
                .expect("answered")
                .unwrap_err()
                .contains("no coin with the token 12"),
            "{method}"
        );
    }
    assert!(submitted().is_empty() && queries().is_empty());
    // No batch: null, and its call is refused.
    let none = open(10, batch.request(r#"{"nonce": 7}"#));
    serve_with(&node);
    let said = batch.read(&last(none).expect("no batch").answer);
    assert_eq!(said["data"]["batch"], json!(null), "{said}");
    assert_eq!(said["errors"], json!(null), "{said}");

    // Whether a deposit is credited: read once; alicesmith's own is said.
    let credited = Prepared::new(CREDITED);
    let c = open(11, credited.request(r#"{"ids": [1, 3]}"#));
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let said = credited.read(&last(c).expect("as read").answer);
    assert_eq!(said["data"]["credited"], json!([true, false]), "{said}");
    head(60);
    block(subscription, 61, vec![credited_of("alicesmith", 3)]);
    let said = credited.read(&last(c).expect("said").answer);
    assert_eq!(said["data"]["credited"], json!([true, true]), "{said}");
    assert!(queries().is_empty(), "the service said it: nothing is read");
    // WHAT IS NOT HELD IS ASKED OF THE QUERY SERVICE, and that alone: of
    // three deposits two are held (one read, one the service said), so
    // the one read is about the third, and the answer joins the three.
    let more = open(15, credited.request(r#"{"ids": [1, 3, 4]}"#));
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "one read, of what is not held: {asked:?}");
    assert!(asked[0].contains("credited(ids: [4])"), "{asked:?}");
    let said = credited.read(&last(more).expect("with the one read").answer);
    assert_eq!(
        said["data"]["credited"],
        json!([true, true, false]),
        "{said}"
    );
    let many: Vec<u64> = (1..=33).collect();
    let too_many = open(12, credited.request(&json!({ "ids": many }).to_string()));
    let said = credited.read(&last(too_many).expect("refused").answer);
    assert!(
        said["errors"].to_string().contains("at most 32 deposits"),
        "{said}"
    );
}

/// The faults this catches: what is one account's own answered to another
/// app (which then learns who is signed in, and their deposits and
/// withdrawals), or a command taken from one (another app withdrawing
/// for the user); what is public refused to everybody else.
#[test]
fn another_apps_view_is_answered_what_is_public_and_refused_what_is_one_accounts() {
    start("alicesmith");
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    for (request, from, origin) in [
        (20, "other", "other"),
        (21, "other/view", "other"),
        (22, "eth/view", "other"),
    ] {
        let opened = open_as(request, from, origin, mine.request("{}"));
        serve_with(&node);
        let said = mine.read(&last(opened).expect("answered").answer);
        assert_eq!(
            (&said["data"]["user"], &said["data"]["mine"]),
            (&json!(null), &json!(null)),
            "{from} of {origin}: {said}"
        );
        let errors = said["errors"].to_string();
        assert!(
            errors.contains("for the Ethereum bridge's own view") && !errors.contains("alicesmith"),
            "{said}"
        );
    }
    assert_eq!(
        of_mine(&serve_with(&node)),
        0,
        "nothing of alicesmith's was read for them"
    );
    // What is everybody's is theirs to see too.
    let opened = open_as(23, "other/view", "other", public.request("{}"));
    serve_with(&node);
    let said = public.read(&last(opened).expect("answered").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    assert_eq!(n(&said["data"]["bridge"]["reserve"]), 1_000_000, "{said}");
    // A command, and an Ethereum call that names the account, are this
    // app's own view's.
    for (method, body) in [
        ("withdraw", psio::to_pssz(&(TOKEN, TO.to_string(), 5u64))),
        ("cancel", psio::to_pssz(&(1u64,))),
        ("make_batch", psio::to_pssz(&())),
        ("gather", psio::to_pssz(&(0u64, 0u8))),
        ("prove", psio::to_pssz(&("{}".to_string(),))),
        ("deposit_call", psio::to_pssz(&(TOKEN, 5u64))),
        ("approve_call", psio::to_pssz(&(COIN, 5u64))),
        ("register_call", psio::to_pssz(&("d1".repeat(20),))),
        ("claim_call", psio::to_pssz(&(TOKEN, TO.to_string()))),
    ] {
        call_as(30, "other/view", "other", method, body);
        assert!(
            answered(30)
                .expect("answered")
                .unwrap_err()
                .contains("for the Ethereum bridge's own view"),
            "{method}"
        );
    }
    assert!(submitted().is_empty());
}

/// The faults this catches: a command's result never shown where the node
/// sends this plugin no events (nothing would ever say it); everything
/// read again after every command where the events say it already; a
/// command that is more than one action of this service.
#[test]
fn a_command_is_one_transaction_and_what_it_changed_is_read_only_where_no_event_will_say_it() {
    // Followed: nothing is read after a command.
    let (_subscription, _public, _mine) = shown();
    for (request, method, body, action) in [
        (60, "make_batch", psio::to_pssz(&()), "makebatch"),
        (61, "gather", psio::to_pssz(&(0u64, 1u8)), "gather"),
    ] {
        call(request, method, body);
        let sent = submitted();
        assert_eq!(sent.len(), 1, "{method}");
        assert_eq!(sent[0].1, [action], "one action, this service's");
        applied_in(sent[0].0, &"ab".repeat(32), 45);
        assert_eq!(
            answered(request)
                .expect("answered")
                .map(|body| psio::from_pssz::<String>(&body).unwrap()),
            Ok("ab".repeat(32)),
            "{method}: the transaction's id"
        );
        assert!(queries().is_empty(), "{method}: the events will say it");
    }
    // A signer that is none is refused before anything is sent.
    call(62, "gather", psio::to_pssz(&(0u64, 3u8)));
    assert!(answered(62).expect("answered").is_err());
    assert!(submitted().is_empty());

    // NOT FOLLOWED (the node never answered the subscription): what a
    // command changed is read, once, and the pending entry does not wait
    // for a word that will not come.
    start("alicesmith");
    let (public, mine) = (Prepared::new(PUBLIC), Prepared::new(MINE));
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    serve_with(&node);
    items(p);
    items(m);
    call(
        63,
        "withdraw",
        psio::to_pssz(&(TOKEN, TO.to_string(), 500_000u64)),
    );
    assert!(last(m).expect("shown at once").pending);
    applied(submitted()[0].0);
    let asked = serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(
                498_000,
                &[deposit_says(1)],
                &[withdrawal_says(9, 0, "null")],
            ))
        } else if query.contains("bridge {") {
            Ok(public_says(1_000_000, 501_000, "null", &[]))
        } else {
            node(query)
        }
    });
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "each once: {asked:?}"
    );
    let item = last(m).expect("as read");
    assert!(!item.pending, "the read has it: nothing is pending");
    let said = mine.read(&item.answer);
    let rows = &said["data"]["mine"]["withdrawals"];
    assert_eq!(
        (
            rows.as_array().map(Vec::len),
            n(&rows[0]["id"]),
            &rows[0]["pending"]
        ),
        (Some(1), 9, &json!(false)),
        "{said}"
    );
    let said = public.read(&last(p).expect("as read").answer);
    assert_eq!(n(&said["data"]["bridge"]["locked"]), 501_000, "{said}");
}

/// The faults this catches: the landing page's card read for on a clock,
/// or answered to any app that asks.
#[test]
fn the_card_says_the_bridge_from_what_is_kept_or_one_read() {
    start("alicesmith");
    subscriptions();
    call_as(70, "www", "www", "card", psio::to_pssz(&()));
    let asked = serve_with(&|query| {
        if query.contains("bridge {") {
            Ok(public_says(150_000_000, 0, "4", &[]))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "{asked:?}");
    let card: psibase_client_plugin::card::Card =
        psio::from_pssz(&answered(70).expect("answered").unwrap()).unwrap();
    assert_eq!(card.title, "ETH Bridge");
    assert_eq!(
        card.lines,
        [
            "1.50000000 ETH in the vault  ·  Ethereum chain 1337",
            "Batch 4 is outstanding"
        ]
    );
    call_as(71, "other", "other", "card", psio::to_pssz(&()));
    assert!(answered(71).expect("answered").is_err());
}

/// EVERY COIN IS SHOWN AS ITSELF. The bridge has any ERC20 coin the vault
/// registered. Here the node answers a coin whose token is LOWER than
/// ETH's, first among the coins, with counts, a deposit, a withdrawal and
/// payments of its own, and the service says its events.
///
/// The faults this catches: the first coin answered (or the last one
/// said) taken for ETH, so that its counts show as the bridge's; a
/// deposit, a withdrawal or a payment of the coin listed under ETH (or
/// ETH's under the coin): each row's coin is the row's own token's; a
/// batch's sums taking one coin's units into another's; a coin's row
/// left out; the coin's request standing for the ETH withdrawal that was
/// asked for here and is still on its way; a withdrawal of the coin sent
/// with ETH's token, charged ETH's fee, or left showing after the chain
/// refused it; anything read because a coin moved.
#[test]
fn every_coin_is_shown_as_itself_and_a_coins_rows_are_never_another_coins() {
    const OTHER: u32 = 3;
    let batch_4 = format!(
        r#"{{"nonce":4,"status":0,"gathered":3,"made":1700000100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{OTHER},"receiver":"{TO}","units":5000000}},{{"token":{TOKEN},"receiver":"{TO}","units":800000}},{{"token":{OTHER},"receiver":"{TO}","units":1}}],"signatures":["{a}","{b}"]}}"#,
        block = "00".repeat(32),
        digest = "d1".repeat(32),
        a = "51".repeat(65),
        b = "52".repeat(65),
    );
    let node = |query: &str| -> Result<String, String> {
        Ok(if query.contains("bridge {") {
            format!(
                r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":2,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":4}},"coins":[{{"token":{OTHER},"contract":"{other}","decimals":6,"places":6,"reserve":9000000000,"locked":4000000000}},{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":1000000,"locked":801000}}],"batches":[{batch_4}]"#,
                a = "11".repeat(20),
                b = "22".repeat(20),
                c = "33".repeat(20),
                other = "c1".repeat(20),
                eth = "00".repeat(20),
            )
        } else if query.contains(r#"mine(owner: "alicesmith")"#) {
            let deposit = format!(
                r#"{{"id":6,"token":{OTHER},"amount":250000000,"credited":249750000,"fee":250000,"bounty":125000,"publisher":"publisher","block":"{}","time":1700000300}}"#,
                "e6".repeat(32)
            );
            let withdrawal = format!(
                r#"{{"id":12,"token":{OTHER},"receiver":"{TO}","amount":200000000,"fee":0,"created":1700000400,"finished":0,"status":0,"batch":null}}"#
            );
            mine_says(
                999_000,
                &[deposit, deposit_says(1)],
                &[withdrawal, withdrawal_says(11, 1, "4")],
            )
        } else if query.contains(r#"held(owner: "alicesmith", tokens: [3, 7])"#) {
            // (In the order asked: the coin's, then ETH's.)
            r#""held":[49750000,999000]"#.to_string()
        } else if query.contains("batch(nonce: 4)") {
            format!(
                r#""batch":{{"batch":{batch_4},"published":[true,true,false],"call":"00ff10"}}"#
            )
        } else {
            return Err(format!("the test's node has no answer to {query}"));
        })
    };
    start("alicesmith");
    let (public, mine, batch, coins) = (
        Prepared::new(PUBLIC),
        Prepared::new(MINE),
        Prepared::new(BATCH),
        Prepared::new(COINS),
    );
    let (p, m, c) = (
        open(7, public.request("{}")),
        open(8, mine.request("{}")),
        open(6, coins.request("{}")),
    );
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(
        (asked.len(), of_mine(&asked), of_held(&asked)),
        (3, 1, 1),
        "{asked:?}"
    );

    // THE COINS, by their tokens: the coin first, each with its own
    // contract, places and counts. Nothing says what a token is called
    // yet: the coin by its token's number, and ETH by the name the bridge
    // gave its own token.
    let listed = |item: &Live| {
        let said = coins.read(&item.answer);
        assert_eq!(said["errors"], json!(null), "{said}");
        said["data"]["coins"].clone()
    };
    let said = listed(&items(c).pop().expect("the coins"));
    assert_eq!(
        said,
        json!([
            {
                "token": OTHER, "name": null, "label": "eth.#3",
                "contract": vec![0xc1; 20], "decimals": 6, "places": 6,
                "reserve": said[0]["reserve"], "locked": said[0]["locked"], "said": null
            },
            {
                "token": TOKEN, "name": null, "label": "eth",
                "contract": [], "decimals": 18, "places": 8,
                "reserve": said[1]["reserve"], "locked": said[1]["locked"], "said": null
            }
        ]),
        "{said}"
    );
    assert_eq!(
        (
            n(&said[0]["reserve"]),
            n(&said[0]["locked"]),
            n(&said[1]["reserve"]),
            n(&said[1]["locked"])
        ),
        (9_000_000_000, 4_000_000_000, 1_000_000, 801_000)
    );
    // WHAT IS HELD, as the bridge was read: each coin's own figure.
    let said = mine.read(&items(m).pop().expect("her rows").answer);
    assert_eq!(
        (
            held_of(&said["data"]["mine"], OTHER),
            held_of(&said["data"]["mine"], TOKEN)
        ),
        (49_750_000, 999_000),
        "{said}"
    );
    block(subscription, 40, vec![]);
    let wallet = wallet_queries();
    assert_eq!(
        wallet.len(),
        1,
        "ONE live query of the wallet's plugin, of every coin"
    );
    wallet_says_all(
        wallet[0].0,
        40,
        true,
        &[(TOKEN, 16, 0, "0.00999000"), (OTHER, 16, 0, "249.750000")],
        &[(OTHER, "", "eth.#3"), (TOKEN, "eth", "eth")],
    );
    // (The wallet's word on what is held is in force now, and on what
    // each token is called.)
    let said = mine.read(&items(m).pop().expect("the wallet's word").answer);
    assert_eq!(
        (
            held_of(&said["data"]["mine"], OTHER),
            held_of(&said["data"]["mine"], TOKEN)
        ),
        (249_750_000, 999_000),
        "{said}"
    );
    let said = listed(&items(c).pop().expect("the names"));
    assert_eq!(
        (
            &said[0]["name"],
            &said[0]["label"],
            &said[1]["name"],
            &said[1]["label"]
        ),
        (&json!(null), &json!("eth.#3"), &json!("eth"), &json!("eth")),
        "{said}"
    );

    // THE BRIDGE: ETH's token and ETH's counts, though the coin is first.
    let said = public.read(&items(p).pop().expect("the bridge").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    let bridge = &said["data"]["bridge"];
    assert_eq!(
        (
            n(&bridge["token"]),
            n(&bridge["reserve"]),
            n(&bridge["locked"]),
            n(&bridge["batch"])
        ),
        (7, 1_000_000, 801_000, 4),
        "{said}"
    );
    // A BATCH: every payment counted, and each coin's summed by itself,
    // the coins in the order of their tokens.
    let batches = &said["data"]["batches"];
    assert_eq!(
        (
            batches.as_array().map(Vec::len),
            n(&batches[0]["nonce"]),
            n(&batches[0]["count"]),
            tokens_of(&batches[0]["sums"]),
            sum_of(&batches[0], OTHER),
            sum_of(&batches[0], TOKEN),
            &batches[0]["ready"]
        ),
        (
            Some(1),
            4,
            3,
            vec![OTHER as u64, TOKEN as u64],
            Some((2, 5_000_001)),
            Some((1, 800_000)),
            &json!(true)
        ),
        "{said}"
    );
    // HER ROWS: every one, each under its own coin.
    let rows = |item: &Live| {
        let said = mine.read(&item.answer);
        assert_eq!(said["errors"], json!(null), "{said}");
        let of = |of: &str| -> Vec<(u64, u64)> {
            said["data"]["mine"][of]
                .as_array()
                .expect("rows")
                .iter()
                .map(|row| (n(&row["id"]), n(&row["coin"]["token"])))
                .collect()
        };
        (of("deposits"), of("withdrawals"))
    };
    let (other, eth) = (OTHER as u64, TOKEN as u64);
    let item = last(8).or_else(|| {
        // (Nothing new since the wallet said: as it was answered then.)
        open(18, mine.request("{}"));
        last(18)
    });
    assert_eq!(
        rows(&item.expect("her rows")),
        (vec![(6, other), (1, eth)], vec![(12, other), (11, eth)])
    );
    // THE BATCH'S DETAIL: what it pays, each payment with its coin and
    // the coin's own places.
    let b = open(9, batch.request(r#"{"nonce": 4}"#));
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let said = batch.read(&last(b).expect("the batch").answer);
    assert_eq!(said["errors"], json!(null), "{said}");
    let payments = &said["data"]["batch"]["payments"];
    assert_eq!(
        payments
            .as_array()
            .expect("payments")
            .iter()
            .map(|p| (
                n(&p["coin"]["token"]),
                p["coin"]["label"].as_str().unwrap().to_string(),
                n(&p["coin"]["places"]),
                n(&p["amount"])
            ))
            .collect::<Vec<_>>(),
        vec![
            (other, "eth.#3".to_string(), 6, 5_000_000),
            (eth, "eth".to_string(), 8, 800_000),
            (other, "eth.#3".to_string(), 6, 1)
        ],
        "{said}"
    );
    // ITS CALL is the bridge's own, whole (the vault pays every coin in
    // it); the words say each coin's sum with the coin's own places.
    call(50, "batch_call", psio::to_pssz(&(4u64,)));
    let said: EthCall = psio::from_pssz(&answered(50).expect("answered").unwrap()).unwrap();
    assert_eq!(said.data, vec![0u8, 0xff, 0x10]);
    assert_eq!(
        said.text,
        "Execute batch 4: 5.000001 eth.#3 to 2 recipients, 0.00800000 eth to 1 recipient"
    );

    // THE SERVICE SAYS THE COIN: its counts, a deposit and a withdrawal of
    // it for her. Each shows under the coin, and nothing is read. Bob's
    // are nobody's here.
    items(p);
    items(m);
    items(c);
    block(
        subscription,
        41,
        vec![
            event(BridgeUi::Coin {
                token: OTHER,
                contract: [0xc1; 20],
                decimals: 6,
                places: 6,
                reserve: 9_500_000_000,
                locked: 4_500_000_000,
            }),
            credited_in(OTHER, "alicesmith", 9),
            request_in(OTHER, "alicesmith", 13, status::QUEUED, None),
            credited_in(OTHER, "bob", 10),
            request_in(OTHER, "bob", 14, status::QUEUED, None),
        ],
    );
    assert!(items(p).is_empty(), "the coin's counts are not ETH's");
    let said = listed(&last(c).expect("the coin's counts"));
    assert_eq!(
        (
            n(&said[0]["reserve"]),
            n(&said[0]["locked"]),
            n(&said[1]["reserve"])
        ),
        (9_500_000_000, 4_500_000_000, 1_000_000),
        "{said}"
    );
    assert_eq!(
        rows(&last(m).expect("the coin's rows")),
        (
            vec![(9, other), (6, other), (1, eth)],
            vec![(13, other), (12, other), (11, eth)]
        ),
        "hers, each under its coin, and none of bob's"
    );
    assert!(queries().is_empty(), "the coin moving is no reason to read");
    // (ETH's counts are still ETH's: a view opened now is answered them.)
    let again = open(10, public.request("{}"));
    let said = public.read(&last(again).expect("from what is kept").answer);
    assert_eq!(
        (
            n(&said["data"]["bridge"]["token"]),
            n(&said["data"]["bridge"]["reserve"]),
            n(&said["data"]["bridge"]["locked"])
        ),
        (7, 1_000_000, 801_000),
        "{said}"
    );
    assert!(queries().is_empty());

    // A WITHDRAWAL OF ETH ASKED FOR HERE is on its way; the coin's request
    // of the same amount to the same address is not it.
    call(
        20,
        "withdraw",
        psio::to_pssz(&(TOKEN, format!("0x{TO}"), 500_000u64)),
    );
    let item = last(m).expect("shown at once");
    assert!(item.pending);
    assert_eq!(rows(&item).1[..2], [(0, eth), (13, other)]);
    applied_in(submitted()[0].0, &"ab".repeat(32), 45);
    block(
        subscription,
        45,
        vec![request_in(OTHER, "alicesmith", 15, status::QUEUED, None)],
    );
    let item = last(m).expect("the coin's request");
    assert!(
        item.pending,
        "the coin's request does not stand for the one that was asked for"
    );
    assert_eq!(rows(&item).1[..3], [(0, eth), (15, other), (13, other)]);
    // ... and ETH's own request is.
    block(subscription, 46, vec![request(16, status::QUEUED, None)]);
    let item = last(m).expect("said");
    assert!(!item.pending);
    assert_eq!(rows(&item).1[..3], [(16, eth), (15, other), (13, other)]);

    // A WITHDRAWAL OF THE COIN ASKED FOR HERE: the coin's token in the
    // action, no fee (the bridge's fee is ETH's), taken from what is held
    // OF THE COIN (249.75 of it, by the wallet's word: enough), and shown
    // at once under the coin.
    call(
        21,
        "withdraw",
        psio::to_pssz(&(OTHER, TO.to_string(), 200_000_000u64)),
    );
    assert!(
        take("tx_open").is_empty() && take("request_payment").is_empty(),
        "what is held of the coin is enough: the wallet is asked nothing"
    );
    let item = last(m).expect("shown at once");
    assert!(item.pending);
    let said = mine.read(&item.answer);
    let row = &said["data"]["mine"]["withdrawals"][0];
    assert_eq!(
        (
            n(&row["id"]),
            n(&row["coin"]["token"]),
            row["address"].as_str(),
            n(&row["amount"]),
            n(&row["fee"]),
            &row["pending"]
        ),
        (0, other, Some(TO), 200_000_000, 0, &json!(true)),
        "{said}"
    );
    let sent = take("submit");
    assert_eq!(sent.len(), 1);
    let actions = psio::from_pssz::<args::submit>(&sent[0].body)
        .unwrap()
        .actions;
    assert_eq!(actions.len(), 1, "one action, this service's");
    assert_eq!(
        (actions[0].method.as_str(), &actions[0].data),
        (
            "withdraw",
            &psio::to_pssz(&(OTHER, bytes::<20>(TO), 200_000_000u64))
        ),
        "the coin's token, the receiver's 20 bytes, the amount"
    );
    // THE CHAIN REFUSES IT: the row is taken back, and nothing of it stays.
    refused(sent[0].request, "chain: ETH bridge paused");
    assert!(answered(21).expect("answered").is_err());
    let item = last(m).expect("taken back");
    assert!(!item.pending);
    assert_eq!(
        rows(&item).1[..3],
        [(16, eth), (15, other), (13, other)],
        "nothing was asked for"
    );
    // MORE OF THE COIN THAN IS HELD: the wallet is asked for what is
    // missing of THE COIN'S token, written with the coin's six places.
    call(
        22,
        "withdraw",
        psio::to_pssz(&(OTHER, TO.to_string(), 250_000_000u64)),
    );
    let open_tx = take("tx_open");
    reply(open_tx[0].request, OK, psio::to_pssz(&79u64));
    let wallet_asked = take("request_payment");
    let asked: tokens_client_api::api::args::request_payment =
        psio::from_pssz(&wallet_asked[0].body).unwrap();
    assert_eq!(
        (asked.tx, asked.token, asked.amount.as_str()),
        (79, OTHER, "0.250000"),
        "250 less the 249.75 held, of the coin"
    );
    assert_eq!(
        (
            asked.to.trustee.as_str(),
            asked.to.beneficiary.as_str(),
            asked.to.kind
        ),
        ("eth", "alicesmith", 16)
    );
    reply(wallet_asked[0].request, OK, psio::to_pssz(&false));
    reply(take("tx_drop")[0].request, OK, Vec::new());
    assert!(answered(22).expect("answered").is_err());

    // ETH's coin, said: the bridge's counts.
    block(subscription, 47, vec![totals(1_000_000, 1_302_000)]);
    let said = public.read(&last(p).expect("ETH's counts").answer);
    assert_eq!(n(&said["data"]["bridge"]["locked"]), 1_302_000, "{said}");
    assert!(queries().is_empty(), "nothing was read for what was said");
}

/// WHAT A COIN IS CALLED IS THE TOKEN SERVICE'S WORD, which the wallet's
/// app says: one query of it, of every coin's token. Until the bridge's
/// account names a coin's token the coin is `eth.#<token>` and has no
/// name; then it is what the wallet's app calls the token.
///
/// The faults this catches: a coin named by anything but the wallet's
/// word; one query of the wallet's app for each coin (or none for the
/// coins that are not ETH); a name not shown until the page is loaded
/// again; the names lost, or the node read, when the bridge has another
/// coin; a visitor's view failing because the wallet's app answers
/// nobody.
#[test]
fn a_coin_is_called_what_the_token_service_calls_its_token() {
    start("alicesmith");
    let coins = Prepared::new(COINS);
    let c = open(6, coins.request("{}"));
    let subscription = subscription();
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "what is everybody's alone: {asked:?}");
    let called = |item: &Live| -> Vec<(u64, Value, String)> {
        let said = coins.read(&item.answer);
        assert_eq!(said["errors"], json!(null), "{said}");
        said["data"]["coins"]
            .as_array()
            .expect("the coins")
            .iter()
            .map(|coin| {
                (
                    n(&coin["token"]),
                    coin["name"].clone(),
                    coin["label"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let (eth, coin) = (TOKEN as u64, COIN as u64);
    // Before the wallet's app has said anything: by the token's number,
    // and ETH by the bridge's own name for its token.
    assert_eq!(
        called(&last(c).expect("the coins")),
        vec![
            (eth, json!(null), "eth".to_string()),
            (coin, json!(null), "eth.#9".to_string())
        ]
    );
    block(subscription, 40, vec![]);
    let wallet = wallet_queries();
    assert_eq!(
        wallet.len(),
        1,
        "one query of the wallet's app, of every coin"
    );
    // The wallet's app: ETH's token is named, the coin's is not.
    wallet_says_all(
        wallet[0].0,
        40,
        true,
        &[],
        &[(TOKEN, "eth", "eth"), (COIN, "", "eth.#9")],
    );
    assert_eq!(
        called(&last(c).expect("as the wallet's app says")),
        vec![
            (eth, json!("eth"), "eth".to_string()),
            (coin, json!(null), "eth.#9".to_string())
        ]
    );
    // THE BRIDGE'S ACCOUNT NAMES THE COIN'S TOKEN: the wallet's app says
    // so, and the open view shows it with nothing asked and nothing read.
    wallet_says_all(
        wallet[0].0,
        41,
        true,
        &[],
        &[(TOKEN, "eth", "eth"), (COIN, "usdt", "eth.usdt")],
    );
    assert_eq!(
        called(&last(c).expect("named")),
        vec![
            (eth, json!("eth"), "eth".to_string()),
            (coin, json!("usdt"), "eth.usdt".to_string())
        ]
    );
    assert!(queries().is_empty(), "a name is the wallet's word: no read");
    // ANOTHER COIN IS REGISTERED: the wallet's app is asked again, once,
    // of the three; what it said of the two is kept meanwhile.
    block(
        subscription,
        42,
        vec![event(BridgeUi::Coin {
            token: 12,
            contract: [0xd2; 20],
            decimals: 18,
            places: 8,
            reserve: 0,
            locked: 0,
        })],
    );
    assert_eq!(
        called(&last(c).expect("the new coin")),
        vec![
            (eth, json!("eth"), "eth".to_string()),
            (coin, json!("usdt"), "eth.usdt".to_string()),
            (12, json!(null), "eth.#12".to_string())
        ]
    );
    let wallet = wallet_queries();
    assert_eq!(wallet.len(), 1, "asked again, once, of every coin");
    assert!(queries().is_empty(), "and the node is read nothing for it");
    wallet_says_all(
        wallet[0].0,
        43,
        true,
        &[],
        &[
            (TOKEN, "eth", "eth"),
            (COIN, "usdt", "eth.usdt"),
            (12, "", "eth.#12"),
        ],
    );
    assert!(items(c).is_empty(), "the same names are not said again");

    // A VISITOR: the wallet's app answers nobody, and is not asked. The
    // coins show all the same, by their tokens' numbers.
    start("");
    let c = open(6, coins.request("{}"));
    serve_with(&node);
    assert_eq!(
        called(&last(c).expect("anybody's to see")),
        vec![
            (eth, json!(null), "eth".to_string()),
            (coin, json!(null), "eth.#9".to_string())
        ]
    );
    assert!(
        wallet_queries().is_empty(),
        "the wallet is not asked for nobody"
    );
    assert_eq!(table_reads(), 0, "and nothing on the device is read");
}
