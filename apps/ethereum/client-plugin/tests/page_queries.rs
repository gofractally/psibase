//! The queries this app's own page ships (`site/src/queries/*.graphql`,
//! prepared when the page is built) and what the plugin answers them: the
//! request's bytes and the answers of a played session are kept as files
//! beside the page's tests (`site/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against
//! what the plugin now says. Bytes stay bytes from the plugin to the view.
//!
//! The session is the one the app's walk makes on a chain
//! (`tests/walk.sh`): a deposit of 0.01 credited, 0.008 moved out through
//! batch 0, a second small move out cancelled; then another coin of the
//! bridge's: its token named by the token service, its deposit credited,
//! 200 of it moved out through a batch of two coins; then the bridge
//! stopped. What a coin's contract says of itself and what the vault keeps
//! are the account's own Ethereum wallet's to know: the third session.

mod live_host;
mod wallet_host;

use ethbridge::ui::{batch_status, status, BridgeUi, Payment};
use live_host::*;
use psibase_client_plugin::envelope::{ERROR, NEXT};
use psibase_client_plugin::live::Live;
use serde_json::{json, Value};

const PUBLIC: &str = include_str!("../../site/src/queries/public.graphql");
const MINE: &str = include_str!("../../site/src/queries/mine.graphql");
const BATCH: &str = include_str!("../../site/src/queries/batch.graphql");
const RELAY: &str = include_str!("../../site/src/queries/relay.graphql");
const WALLET: &str = include_str!("../../site/src/queries/wallet.graphql");
const SERVERS: &str = include_str!("../../site/src/queries/servers.graphql");

/// ETH's token here.
const TOKEN: u32 = 7;
/// Another coin the bridge has (an ERC20 coin of six decimals): nothing
/// of it at first, and not named until the token service names its token.
const COIN: u32 = 9;
const CONTRACT: &str = "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0";
const VAULT: &str = "00000000000000000000000000000000000000aa";
const TO: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
/// Where the coin is paid.
const TO_2: &str = "22d491bde2303f2f43325b2108d26f1eaba1e32b";
/// The call that executes batch 0, as the query service says it (hex).
const CALL: &str = "8a2e1f6d00ff10";
/// The call that executes batch 1.
const CALL_1: &str = "8a2e1f6d01ff11";

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../site/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// A 64-bit number of an answer: written as a number or as its digits.
fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// What the node answers of a bridge that is set up and has taken nothing
/// yet, for alicesmith who has nothing there; batch 0 as the query service
/// says it now (`detail`).
fn node(detail: &str) -> impl Fn(&str) -> Result<String, String> + '_ {
    move |query| {
        Ok(if query.contains("bridge {") {
            format!(
                r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":1,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":null}},"coins":[{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":0,"locked":0}},{{"token":{COIN},"contract":"{coin}","decimals":6,"places":6,"reserve":0,"locked":0}}],"batches":[]"#,
                a = "11".repeat(20),
                b = "22".repeat(20),
                c = "33".repeat(20),
                eth = "00".repeat(20),
                coin = CONTRACT,
            )
        } else if query.contains(r#"mine(owner: "alicesmith")"#) {
            r#""mine":{"held":0,"deposits":[],"withdrawals":[]}"#.to_string()
        } else if query.contains(r#"held(owner: "alicesmith", tokens: [7, 9])"#) {
            r#""held":[0,0]"#.to_string()
        } else if query.contains("batch(nonce: 0)") {
            detail.to_string()
        } else if query.contains("batch(nonce: 1)") {
            // Batch 1, signed: somebody's 0.001 of ETH, and 200 of the coin.
            format!(
                r#""batch":{{"batch":{{"nonce":1,"status":0,"gathered":3,"made":1700001100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{TOKEN},"receiver":"{TO}","units":100000}},{{"token":{COIN},"receiver":"{TO_2}","units":200000000}}],"signatures":["{a}","{b}"]}},"published":[true,true,false],"call":"{CALL_1}"}}"#,
                block = "00".repeat(32),
                digest = "d2".repeat(32),
                a = "53".repeat(65),
                b = "54".repeat(65),
            )
        } else if query.contains("batch(nonce:") {
            r#""batch":null"#.to_string()
        } else {
            return Err(format!("the test's node has no answer to {query}"));
        })
    }
}

/// Batch 0 as the query service says it: one payment of 0.008 to `TO`.
fn detail(published: &str, call: &str) -> String {
    let signatures = if call.is_empty() {
        String::new()
    } else {
        format!(r#""{}","{}""#, "51".repeat(65), "52".repeat(65))
    };
    format!(
        r#""batch":{{"batch":{{"nonce":0,"status":0,"gathered":0,"made":1700000700,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{TOKEN},"receiver":"{TO}","units":800000}}],"signatures":[{signatures}]}},"published":{published},"call":"{call}"}}"#,
        block = "00".repeat(32),
        digest = "d1".repeat(32)
    )
}

fn terms(paused: bool) -> Vec<u8> {
    terms_announced(paused, (10, 5000, 0))
}

/// The bridge's terms with a fee announced: its two shares, and from when.
fn terms_announced(paused: bool, next: (u16, u16, u64)) -> Vec<u8> {
    event(BridgeUi::Terms {
        chain_id: 1337,
        vault: bytes(VAULT),
        paused,
        fee_bps: 10,
        publisher_bps: 5000,
        next_fee_bps: next.0,
        next_publisher_bps: next.1,
        next_fee_at: next.2,
        withdrawal_fee: 1000,
        batch_size: 1,
        treasury: account("treasury"),
        provider_0: account("sigone"),
        signer_0: [0x11; 20],
        provider_1: account("sigtwo"),
        signer_1: [0x22; 20],
        provider_2: account("sigtri"),
        signer_2: [0x33; 20],
    })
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

/// The other coin as it is now.
fn coin_totals(reserve: u64, locked: u64) -> Vec<u8> {
    event(BridgeUi::Coin {
        token: COIN,
        contract: bytes(CONTRACT),
        decimals: 6,
        places: 6,
        reserve,
        locked,
    })
}

/// alicesmith's withdrawal 3, of 200 of the coin, as the service says it:
/// a coin's withdrawal has no fee.
fn coin_request(state: u8, batch: Option<u64>) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account("alicesmith"),
        id: 3,
        token: COIN,
        receiver: bytes(TO_2),
        amount: 200_000_000,
        fee: 0,
        created: 1_700_001_050,
        finished: match state {
            status::PAID => 1_700_001_300,
            _ => 0,
        },
        status: state,
        batch,
    })
}

/// Batch 1, which pays two coins, as the service says it.
fn batch_1(state: u8, block: &str) -> Vec<u8> {
    event(BridgeUi::Batch {
        nonce: 1,
        status: state,
        gathered: 0b011,
        made: 1_700_001_100,
        settled: if state == batch_status::SETTLED {
            1_700_001_300
        } else {
            0
        },
        block: bytes(block),
        digest: [0xd2; 32],
        payments: psio::pssz::BoundedList(vec![
            Payment {
                token: TOKEN,
                receiver: bytes(TO),
                units: 100_000,
            },
            Payment {
                token: COIN,
                receiver: bytes(TO_2),
                units: 200_000_000,
            },
        ]),
        signatures: psio::pssz::BoundedList(vec![[0x53; 65], [0x54; 65]]),
    })
}

/// The bytes of an answer (a contract, an address), as their hex digits.
fn hx(value: &Value) -> String {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is bytes"))
        .iter()
        .map(|byte| format!("{:02x}", byte.as_u64().unwrap()))
        .collect()
}

/// alicesmith's withdrawal `id` of `amount`, as the service says it.
fn request(id: u64, amount: u64, state: u8, batch: Option<u64>) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account("alicesmith"),
        id,
        token: TOKEN,
        receiver: bytes(TO),
        amount,
        fee: 1000,
        created: 1_700_000_500,
        finished: match state {
            status::PAID | status::CANCELLED => 1_700_000_900,
            _ => 0,
        },
        status: state,
        batch,
    })
}

fn batch_said(state: u8, gathered: u8, ready: bool, block: &str) -> Vec<u8> {
    event(BridgeUi::Batch {
        nonce: 0,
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
        payments: psio::pssz::BoundedList(vec![Payment {
            token: TOKEN,
            receiver: bytes(TO),
            units: 800_000,
        }]),
        signatures: psio::pssz::BoundedList(if ready {
            vec![[0x51; 65], [0x52; 65]]
        } else {
            vec![]
        }),
    })
}

#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    start("alicesmith");
    let (public, mine, batch) = (
        Prepared::new(PUBLIC),
        Prepared::new(MINE),
        Prepared::new(BATCH),
    );
    kept("public.request", &public.request("{}"));
    kept("mine.request", &mine.request("{}"));
    kept("batch.request", &batch.request(r#"{"nonce":0}"#));
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    let subscription = subscription();
    let unsigned = detail("[false,false,false]", "");
    serve_with(&node(&unsigned));
    // What a query is answered now, whole: no field of it failed.
    let said = |query: &Prepared, request: u64, name: &str| {
        let item = items(request).pop().unwrap_or_else(|| panic!("{name}"));
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], Value::Null, "{name}: {read}");
        kept(name, &item.answer);
        read["data"].clone()
    };

    // SET UP AND EMPTY: nothing in the vault, nothing held, no rows.
    let read = said(&public, p, "public.empty.answer");
    assert_eq!(
        (n(&read["coins"][0]["reserve"]), &read["batches"]),
        (0, &json!([])),
        "{read}"
    );
    // The bridge's two coins: ETH, and a coin nobody has named, which is
    // shown by its token's number beside its contract.
    let labels: Vec<_> = read["coins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|coin| {
            (
                n(&coin["token"]),
                coin["label"].as_str().unwrap(),
                &coin["name"],
                hx(&coin["contract"]),
                n(&coin["places"]),
            )
        })
        .collect();
    assert_eq!(
        labels,
        [
            (7, "eth", &Value::Null, String::new(), 8),
            (9, "eth.#9", &Value::Null, CONTRACT.to_string(), 6)
        ],
        "{read}"
    );
    let read = said(&mine, m, "mine.empty.answer");
    assert_eq!(
        (
            read["user"].as_str(),
            n(&read["mine"]["held"][0]["amount"]),
            n(&read["mine"]["held"][1]["amount"]),
            read["mine"]["held"][1]["coin"]["label"].as_str(),
            &read["mine"]["deposits"],
            &read["mine"]["withdrawals"],
            &read["mine"]["kept"]
        ),
        (
            Some("alicesmith"),
            0,
            0,
            Some("eth.#9"),
            &json!([]),
            &json!([]),
            &json!([])
        ),
        "{read}"
    );
    // (The wallet is kept current and says what is held from here on, so
    // that nothing of the account's is read again for what the service
    // says: as on a chain, where the wallet's plugin answers at once.)
    block(subscription, 40, vec![]);
    let wallet = wallet_queries()[0].0;
    wallet_says(wallet, 40, true, TOKEN, "0.00000000");
    items(m);

    // A DEPOSIT OF 0.01 IS CREDITED: 0.00999 is held (the wallet's word),
    // and the vault holds 0.01.
    block(
        subscription,
        41,
        vec![
            event(BridgeUi::Credited {
                owner: account("alicesmith"),
                id: 1,
                token: TOKEN,
                amount: 1_000_000,
                credited: 999_000,
                fee: 1000,
                bounty: 500,
                publisher: account("publisher"),
                block: [0xe4; 32],
                time: 1_700_000_600,
            }),
            totals(1_000_000, 0),
        ],
    );
    wallet_says(wallet, 41, true, TOKEN, "0.00999000");
    let read = said(&public, p, "public.answer");
    assert_eq!(
        (
            n(&read["coins"][0]["reserve"]),
            n(&read["bridge"]["withdrawalFee"]),
            read["bridge"]["signers"][2]["provider"].as_str()
        ),
        (1_000_000, 1000, Some("sigtri")),
        "{read}"
    );
    let read = said(&mine, m, "mine.credited.answer");
    assert_eq!(
        (
            n(&read["mine"]["held"][0]["amount"]),
            n(&read["mine"]["deposits"][0]["amount"]),
            n(&read["mine"]["deposits"][0]["credited"])
        ),
        (999_000, 1_000_000, 999_000),
        "{read}"
    );

    // 0.008 IS ASKED TO BE MOVED OUT HERE: the row at once, pending.
    call(
        20,
        "withdraw",
        psio::to_pssz(&(TOKEN, format!("0x{TO}"), 800_000u64)),
    );
    let read = said(&mine, m, "mine.pending.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (
            n(&row["id"]),
            n(&row["status"]),
            &row["pending"],
            &row["canCancel"]
        ),
        (0, 0, &json!(true), &json!(false)),
        "{read}"
    );
    applied_in(submitted()[0].0, &"ab".repeat(32), 45);
    // ... and the service says it: it waits for a batch, and can be
    // cancelled.
    block(
        subscription,
        45,
        vec![
            request(1, 800_000, status::QUEUED, None),
            totals(1_000_000, 801_000),
        ],
    );
    wallet_says(wallet, 45, true, TOKEN, "0.00198000");
    let read = said(&mine, m, "mine.waiting.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (
            n(&read["mine"]["held"][0]["amount"]),
            n(&row["id"]),
            n(&row["status"]),
            &row["pending"],
            &row["canCancel"]
        ),
        (198_000, 1, 0, &json!(false), &json!(true)),
        "{read}"
    );
    let read = said(&public, p, "public.waiting.answer");
    assert_eq!(n(&read["coins"][0]["locked"]), 801_000, "{read}");

    // THE BATCH IS MADE: batch 0, not signed yet.
    block(
        subscription,
        46,
        vec![
            batch_said(batch_status::OUTSTANDING, 0, false, ""),
            request(1, 800_000, status::IN_BATCH, Some(0)),
            totals(1_000_000, 801_000),
        ],
    );
    let read = said(&public, p, "public.batch.answer");
    assert_eq!(
        (
            n(&read["bridge"]["batch"]),
            n(&read["batches"][0]["gathered"])
        ),
        (0, 0),
        "{read}"
    );
    let read = said(&mine, m, "mine.in-batch.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (n(&row["status"]), n(&row["batch"]), &row["canCancel"]),
        (1, 0, &json!(false)),
        "{read}"
    );
    // Its sheet is opened: what it pays, and nobody has signed.
    let b = open(9, batch.request(r#"{"nonce":0}"#));
    serve_with(&node(&unsigned));
    let read = said(&batch, b, "batch.unsigned.answer");
    assert_eq!(
        (
            read["batch"]["payments"][0]["coin"]["label"].as_str(),
            read["batch"]["payments"][0]["address"].as_str(),
            n(&read["batch"]["payments"][0]["amount"]),
            &read["batch"]["published"],
            read["batch"]["call"].as_str()
        ),
        (
            Some("eth"),
            Some(TO),
            800_000,
            &json!([false, false, false]),
            Some("")
        ),
        "{read}"
    );

    // TWO SIGNATURES ARE GATHERED: the batch's call can be said.
    head(50);
    block(
        subscription,
        51,
        vec![batch_said(batch_status::OUTSTANDING, 0b011, true, "")],
    );
    serve_with(&node(&detail("[true,true,false]", CALL)));
    let read = said(&public, p, "public.signed.answer");
    assert_eq!(n(&read["batches"][0]["gathered"]), 3, "{read}");
    let read = said(&batch, b, "batch.signed.answer");
    assert_eq!(
        (&read["batch"]["published"], read["batch"]["call"].as_str()),
        (&json!([true, true, false]), Some(CALL)),
        "{read}"
    );

    // ITS EXECUTION IS PROVEN: settled, and the withdrawal is paid.
    head(51);
    block(
        subscription,
        52,
        vec![
            batch_said(batch_status::SETTLED, 0b011, true, &"e7".repeat(32)),
            request(1, 800_000, status::PAID, Some(0)),
            totals(200_000, 0),
        ],
    );
    serve_with(&node(&detail("[true,true,false]", CALL)));
    let read = said(&public, p, "public.paid.answer");
    assert_eq!(
        (
            n(&read["batches"][0]["status"]),
            read["batches"][0]["block"].as_str(),
            &read["bridge"]["batch"]
        ),
        (1, Some("e7".repeat(32).as_str()), &json!(null)),
        "{read}"
    );
    let read = said(&mine, m, "mine.paid.answer");
    assert_eq!(n(&read["mine"]["withdrawals"][0]["status"]), 2, "{read}");

    // A SECOND, SMALL MOVE OUT, AND ITS CANCEL: cancelled at once, pending,
    // then by the service's word, and what was locked is held again.
    call(
        21,
        "withdraw",
        psio::to_pssz(&(TOKEN, TO.to_string(), 50_000u64)),
    );
    applied_in(submitted()[0].0, &"cd".repeat(32), 53);
    block(
        subscription,
        53,
        vec![
            request(2, 50_000, status::QUEUED, None),
            totals(200_000, 51_000),
        ],
    );
    wallet_says(wallet, 53, true, TOKEN, "0.00147000");
    items(m);
    call(22, "cancel", psio::to_pssz(&(2u64,)));
    let read = said(&mine, m, "mine.cancelling.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (
            n(&row["id"]),
            n(&row["status"]),
            &row["pending"],
            &row["canCancel"]
        ),
        (2, 3, &json!(true), &json!(false)),
        "{read}"
    );
    applied_in(submitted()[0].0, &"ef".repeat(32), 54);
    block(
        subscription,
        54,
        vec![
            request(2, 50_000, status::CANCELLED, None),
            totals(200_000, 0),
        ],
    );
    wallet_says(wallet, 54, true, TOKEN, "0.00198000");
    let read = said(&mine, m, "mine.cancelled.answer");
    let rows = &read["mine"]["withdrawals"];
    assert_eq!(
        (
            n(&read["mine"]["held"][0]["amount"]),
            n(&rows[0]["status"]),
            &rows[0]["pending"],
            n(&rows[1]["status"])
        ),
        (198_000, 3, &json!(false), 2),
        "{read}"
    );

    assert!(
        queries().is_empty(),
        "nothing was read for what the service and the wallet said"
    );

    // ANOTHER COIN. THE TOKEN SERVICE NAMES ITS TOKEN `usdt` (the wallet's
    // word of it, and nobody else's): the coin is `eth.usdt` from here on.
    // Its deposit of 250 is credited: 249.75 is held, written with the
    // coin's own six places.
    let named = [(TOKEN, "eth", "eth"), (COIN, "usdt", "eth.usdt")];
    block(
        subscription,
        60,
        vec![
            event(BridgeUi::Credited {
                owner: account("alicesmith"),
                id: 2,
                token: COIN,
                amount: 250_000_000,
                credited: 249_750_000,
                fee: 250_000,
                bounty: 125_000,
                publisher: account("publisher"),
                block: [0xe5; 32],
                time: 1_700_001_000,
            }),
            coin_totals(250_000_000, 0),
        ],
    );
    wallet_says_all(
        wallet,
        60,
        true,
        &[(TOKEN, 16, 0, "0.00198000"), (COIN, 16, 0, "249.750000")],
        &named,
    );
    let read = said(&public, p, "public.coins.answer");
    let coin = &read["coins"][1];
    assert_eq!(
        (
            coin["label"].as_str(),
            coin["name"].as_str(),
            &coin["said"],
            n(&coin["reserve"]),
            read["coins"][0]["label"].as_str()
        ),
        (
            Some("eth.usdt"),
            Some("usdt"),
            &Value::Null,
            250_000_000,
            Some("eth")
        ),
        "{read}"
    );
    let read = said(&mine, m, "mine.coins.answer");
    assert_eq!(
        (
            n(&read["mine"]["held"][0]["amount"]),
            read["mine"]["held"][1]["coin"]["label"].as_str(),
            n(&read["mine"]["held"][1]["amount"]),
            read["mine"]["deposits"][0]["coin"]["label"].as_str(),
            n(&read["mine"]["deposits"][0]["credited"]),
            read["mine"]["deposits"][1]["coin"]["label"].as_str()
        ),
        (
            198_000,
            Some("eth.usdt"),
            249_750_000,
            Some("eth.usdt"),
            249_750_000,
            Some("eth")
        ),
        "{read}"
    );

    // 200 OF IT IS ASKED TO BE MOVED OUT HERE: its row at once, pending,
    // of the coin, with no fee.
    call(
        23,
        "withdraw",
        psio::to_pssz(&(COIN, format!("0x{TO_2}"), 200_000_000u64)),
    );
    let read = said(&mine, m, "mine.coin-pending.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (
            row["coin"]["label"].as_str(),
            n(&row["amount"]),
            n(&row["fee"]),
            &row["pending"]
        ),
        (Some("eth.usdt"), 200_000_000, 0, &json!(true)),
        "{read}"
    );
    applied_in(submitted()[0].0, &"12".repeat(32), 61);
    block(
        subscription,
        61,
        vec![
            coin_request(status::QUEUED, None),
            coin_totals(250_000_000, 200_000_000),
        ],
    );
    wallet_says_all(
        wallet,
        61,
        true,
        &[(TOKEN, 16, 0, "0.00198000"), (COIN, 16, 0, "49.750000")],
        &named,
    );
    let read = said(&mine, m, "mine.coin-waiting.answer");
    let row = &read["mine"]["withdrawals"][0];
    assert_eq!(
        (
            n(&read["mine"]["held"][1]["amount"]),
            n(&row["id"]),
            &row["pending"],
            &row["canCancel"]
        ),
        (49_750_000, 3, &json!(false), &json!(true)),
        "{read}"
    );

    // BATCH 1 PAYS TWO COINS: somebody's 0.001 of ETH, and her 200.
    block(
        subscription,
        62,
        vec![
            batch_1(batch_status::OUTSTANDING, ""),
            coin_request(status::IN_BATCH, Some(1)),
            totals(200_000, 101_000),
        ],
    );
    let read = said(&public, p, "public.mixed.answer");
    let sums: Vec<_> = read["batches"][0]["sums"]
        .as_array()
        .unwrap()
        .iter()
        .map(|sum| (sum["coin"]["label"].as_str().unwrap(), n(&sum["total"])))
        .collect();
    assert_eq!(
        (n(&read["batches"][0]["nonce"]), sums),
        (1, vec![("eth", 100_000), ("eth.usdt", 200_000_000)]),
        "{read}"
    );
    said(&mine, m, "mine.coin-in-batch.answer");
    let mixed = open(15, batch.request(r#"{"nonce":1}"#));
    serve_with(&node(&unsigned));
    let read = said(&batch, mixed, "batch.mixed.answer");
    let pays: Vec<_> = read["batch"]["payments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|payment| {
            (
                payment["coin"]["label"].as_str().unwrap(),
                n(&payment["coin"]["places"]),
                payment["address"].as_str().unwrap(),
                n(&payment["amount"]),
            )
        })
        .collect();
    assert_eq!(
        (pays, read["batch"]["call"].as_str()),
        (
            vec![("eth", 8, TO, 100_000), ("eth.usdt", 6, TO_2, 200_000_000)],
            Some(CALL_1)
        ),
        "{read}"
    );
    // ... AND IT IS SETTLED: her 200 is paid.
    block(
        subscription,
        63,
        vec![
            batch_1(batch_status::SETTLED, &"e8".repeat(32)),
            coin_request(status::PAID, Some(1)),
            totals(100_000, 0),
            coin_totals(50_000_000, 0),
        ],
    );
    serve_with(&node(&unsigned));
    let read = said(&mine, m, "mine.coin-paid.answer");
    assert_eq!(n(&read["mine"]["withdrawals"][0]["status"]), 2, "{read}");
    let read = said(&public, p, "public.settled.answer");
    assert_eq!(
        (
            n(&read["coins"][1]["reserve"]),
            n(&read["batches"][0]["status"])
        ),
        (50_000_000, 1),
        "{read}"
    );
    // TWO OF HER ROWS ARE OF ONE BATCH: batch 1's payment of ETH was a
    // withdrawal of hers too (asked for on another device: the service
    // says it whole). The page opens a batch under the row that was
    // pressed, once.
    block(
        subscription,
        64,
        vec![event(BridgeUi::Request {
            owner: account("alicesmith"),
            id: 4,
            token: TOKEN,
            receiver: bytes(TO),
            amount: 100_000,
            fee: 1000,
            created: 1_700_001_060,
            finished: 1_700_001_300,
            status: status::PAID,
            batch: Some(1),
        })],
    );
    let read = said(&mine, m, "mine.two-of-a-batch.answer");
    let of_batch_1: Vec<u64> = read["mine"]["withdrawals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["batch"] == json!(1))
        .map(|row| n(&row["id"]))
        .collect();
    assert_eq!(of_batch_1, vec![4, 3], "{read}");

    // ANOTHER FEE IS ANNOUNCED: 1%, none of it the publisher's, from a
    // time the terms say.
    items(p);
    block(
        subscription,
        54,
        vec![terms_announced(false, (100, 0, 1_700_090_000))],
    );
    let read = said(&public, p, "public.announced.answer");
    assert_eq!(
        (
            n(&read["bridge"]["feeBps"]),
            n(&read["bridge"]["nextFeeBps"]),
            n(&read["bridge"]["nextPublisherBps"]),
            n(&read["bridge"]["nextFeeAt"])
        ),
        (10, 100, 0, 1_700_090_000),
        "{read}"
    );

    // THE BRIDGE IS STOPPED.
    items(p);
    block(subscription, 55, vec![terms(true)]);
    let read = said(&public, p, "public.stopped.answer");
    assert_eq!(read["bridge"]["paused"], json!(true), "{read}");

    // A batch there is none of.
    let none = open(10, batch.request(r#"{"nonce":7}"#));
    serve_with(&node(&unsigned));
    let read = said(&batch, none, "batch.none.answer");
    assert_eq!(read["batch"], Value::Null, "{read}");

    // THE RELAY SCREEN: nothing until the relay's app has answered; then
    // its final block and its headers, the newest first, while the relay's
    // app is told each change; as it last read them when it is not; a
    // relay that is stopped; and one whose app stopped answering.
    let relay = Prepared::new(RELAY);
    kept("relay.request", &relay.request("{}"));
    let r = open(11, relay.request("{}"));
    let read = said(&relay, r, "relay.waiting.answer");
    assert_eq!(read["relay"], Value::Null, "{read}");
    let watch = relay_queries()[0].0;
    relay_says(watch, 56, true, 9010, 11, 13);
    let read = said(&relay, r, "relay.answer");
    assert_eq!(
        (
            &read["relay"]["current"],
            n(&read["relay"]["slot"]),
            n(&read["relay"]["kept"]),
            n(&read["relay"]["capacity"]),
            n(&read["relay"]["headers"][0]["number"]),
            &read["relay"]["paused"]
        ),
        (&json!(true), 9010, 3, 32, 13, &json!(false)),
        "{read}"
    );
    relay_says(watch, 57, false, 9010, 11, 13);
    let read = said(&relay, r, "relay.not-current.answer");
    assert_eq!(read["relay"]["current"], json!(false), "{read}");
    let stopped = Live {
        block: 58,
        pending: false,
        followed: true,
        answer: ethereum_client_plugin::live::relay_answer(true, 9010, 11, 13, true),
    };
    reply(watch, NEXT, psio::to_pssz(&stopped));
    let read = said(&relay, r, "relay.stopped.answer");
    assert_eq!(
        (&read["relay"]["paused"], read["relay"]["reason"].as_str()),
        (&json!(true), Some("stopped for a test")),
        "{read}"
    );
    reply(
        watch,
        ERROR,
        psio::to_pssz(&"the relay's plugin stopped".to_string()),
    );
    let item = items(r).pop().expect("the relay's failure");
    let read = relay.read(&item.answer);
    assert_eq!(read["data"]["relay"], Value::Null, "{read}");
    assert!(
        read["errors"].to_string().contains("stopped answering"),
        "{read}"
    );
    kept("relay.failed.answer", &item.answer);

    // A read the node refuses: the field's failure, in words.
    start("alicesmith");
    let failing = open(13, public.request("{}"));
    serve_with(&|_| Err("the node is not answering".to_string()));
    let item = items(failing).pop().expect("the failure");
    let read = public.read(&item.answer);
    assert!(
        read["errors"].to_string().contains("not answering"),
        "{read}"
    );
    kept("public.failed.answer", &item.answer);

    // A bridge that is not set up, for a visitor: nobody says a change to
    // a visitor.
    start("");
    let nobody = open(14, public.request("{}"));
    serve_with(&|_| Ok(r#""bridge":null,"coins":[],"batches":[]"#.to_string()));
    let item = items(nobody).pop().expect("not set up");
    assert!(!item.followed);
    let read = public.read(&item.answer);
    assert_eq!(
        (&read["data"]["bridge"], &read["errors"]),
        (&Value::Null, &Value::Null),
        "{read}"
    );
    kept("public.not-set-up.answer", &item.answer);
}

/// THE WALLET'S TWO QUERIES (the Wallet screen and Settings), and what the
/// plugin answers them through a played session of the account's own
/// Ethereum wallet (`wallet_host`: the vault, the client's `outside` call
/// and an Ethereum node are the test's): no vault, the first address, no
/// node, a node that is not allowed, one that does not answer, a read, the
/// coins, a send and its block, a locked vault, a second wallet, and the
/// nodes the app names for Ethereum itself with the first of them failing.
#[test]
fn the_wallets_queries_and_what_the_plugin_answers_them() {
    use ethereum_client_plugin::evm;
    use psibase_client_plugin::host::vault_state;
    use psibase_client_plugin::rt::testing as broker;
    use wallet_host::*;
    const USER: &str = "alicesmith";
    const NODE: &str = "node.example";
    const ETH: u128 = 1_000_000_000_000_000_000;
    const TEST: &str = "5fbdb2315678afecb367f032d93f642f64180aa3";
    const USDT: &str = "e7f1725e7734ce288f8367e1bb143e90bb3f0512";
    const ODD: &str = "0dd0000000000000000000000000000000000001";

    let mut host = Played::start(USER, 1337);
    let me = PUBLISHED[0].to_lowercase();
    kept("wallet.request", &Prepared::new(WALLET).request("{}"));
    kept("servers.request", &Prepared::new(SERVERS).request("{}"));
    let mut wallet = Shown::open(&mut host, 11, WALLET);
    let mut servers = Shown::open(&mut host, 12, SERVERS);
    // What a query is answered now, whole: no field of it failed.
    fn said(shown: &mut Shown, host: &mut Played, field: &str, name: &str) -> Value {
        let read = shown.now(host);
        assert_eq!(read["errors"], Value::Null, "{name}: {read}");
        assert_eq!(read["data"]["user"], json!("alicesmith"), "{name}");
        kept(name, &shown.raw);
        read["data"][field].clone()
    }

    // NOBODY HAS ASKED THE VAULT, and the app names no node for this network.
    let read = said(&mut wallet, &mut host, "wallet", "wallet.not-asked.answer");
    assert_eq!(
        (&read["vault"], &read["addresses"], n(&read["chainId"])),
        (&json!(4), &json!([]), 1337),
        "{read}"
    );
    let read = said(&mut servers, &mut host, "servers", "servers.none.answer");
    assert_eq!(read["servers"], json!([]), "{read}");

    // THE ACCOUNT HAS NO VAULT ON THIS DEVICE.
    host.vault.state = Some(vault_state::NONE);
    host.open_wallet("", 0).unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.no-vault.answer");
    assert_eq!(read["vault"], json!(0), "{read}");

    // THE VAULT IS READY: the first address. Nothing is read yet.
    host.vault.state = Some(vault_state::UNLOCKED);
    host.open_wallet("", 0).unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.ready.answer");
    assert_eq!(
        (
            &read["vault"],
            read["addresses"][0]["address"].as_str(),
            n(&read["asOf"])
        ),
        (&json!(2), Some(me.as_str()), 0),
        "{read}"
    );

    // A READ WITH NO NODE SET.
    host.read().unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.no-node.answer");
    assert_eq!(
        read["said"],
        json!("No Ethereum node is set for this network. Give your own in Settings."),
    );

    // SHE GIVES HER OWN: it is listed, and nothing is known of it.
    let mut fake = Fake::new(1337);
    fake.eth.insert(me.clone(), evm::word_of(5 * ETH));
    fake.nonces.insert(me.clone(), 3);
    let mut test = coin(18, "TEST", "Test Coin");
    test.held.insert(me.clone(), evm::word_of(1_000 * ETH));
    let mut usdt = coin(6, "USDT", "Tether USD");
    usdt.held.insert(me.clone(), evm::word_of(2_500_000_000));
    let mut odd = Coin {
        decimals: None,
        symbol: Some(abi_string("ETH")),
        name: Some(abi_string("Ether (real, trust me)")),
        held: Default::default(),
    };
    odd.held.insert(me.clone(), evm::word_of(12_345));
    fake.coins.insert(TEST.to_string(), test);
    fake.coins.insert(USDT.to_string(), usdt);
    fake.coins.insert(ODD.to_string(), odd);
    host.outside.insert(NODE.to_string(), Outside::Node(fake));
    host.own("https://node.example").unwrap();
    let read = said(&mut servers, &mut host, "servers", "servers.own.answer");
    assert_eq!(
        (
            &read["own"],
            &read["servers"][0]["allowed"],
            &read["servers"][0]["picked"]
        ),
        (&json!(NODE), &json!(null), &json!(true)),
        "{read}"
    );

    // IT IS NOT ON HER LIST OF HOSTS THIS APP MAY REACH.
    broker::advance(1_000);
    host.read().unwrap();
    let read = said(
        &mut wallet,
        &mut host,
        "wallet",
        "wallet.not-allowed.answer",
    );
    assert_eq!(
        read["said"],
        json!("node.example is not allowed: you have not allowed this app to reach it."),
    );
    let read = said(
        &mut servers,
        &mut host,
        "servers",
        "servers.not-allowed.answer",
    );
    assert_eq!(
        (
            &read["servers"][0]["allowed"],
            &read["servers"][0]["answering"]
        ),
        (&json!(false), &json!(null)),
        "{read}"
    );

    // ALLOWED, AND NOT ANSWERING.
    host.allowed.insert(NODE.to_string());
    let node = host
        .outside
        .insert(NODE.to_string(), Outside::Status(503, vec![]))
        .unwrap();
    host.read().unwrap();
    let read = said(
        &mut wallet,
        &mut host,
        "wallet",
        "wallet.not-answering.answer",
    );
    assert_eq!(
        read["said"],
        json!("node.example is not answering: it answered HTTP 503."),
    );
    let read = said(
        &mut servers,
        &mut host,
        "servers",
        "servers.not-answering.answer",
    );
    assert_eq!(
        (
            &read["servers"][0]["allowed"],
            &read["servers"][0]["answering"]
        ),
        (&json!(true), &json!(false)),
        "{read}"
    );

    // IT ANSWERS. While it is asked: reading. Then: 5 ETH, as of then.
    host.outside.insert(NODE.to_string(), node);
    broker::advance(59_000);
    host.hold = true;
    let reading = host.begin("wallet_read", psio::to_pssz(&()));
    let read = said(&mut wallet, &mut host, "wallet", "wallet.reading.answer");
    assert_eq!(read["reading"], json!(true), "{read}");
    host.release();
    host.end(reading).expect("answered").unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.read.answer");
    assert_eq!(
        (
            &read["reading"],
            n(&read["asOf"]),
            read["server"].as_str(),
            amount_of(&read["addresses"][0]["held"][0]["amount"]),
            n(&read["addresses"][0]["nonce"]),
        ),
        (
            &json!(false),
            T0 + 60_000,
            Some(NODE),
            evm::word_of(5 * ETH),
            3
        ),
        "{read}"
    );
    let read = said(
        &mut servers,
        &mut host,
        "servers",
        "servers.answering.answer",
    );
    assert_eq!(
        (
            &read["servers"][0]["answering"],
            n(&read["servers"][0]["answered"])
        ),
        (&json!(true), T0 + 60_000),
        "{read}"
    );

    // THREE COINS ADDED BY THEIR CONTRACTS: one standard, one like Tether,
    // and one that calls itself "ETH" and says no decimals.
    for contract in [TEST, USDT, ODD] {
        broker::advance(1_000);
        host.add(contract);
    }
    host.read().unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.coins.answer");
    assert_eq!(read["coins"].as_array().unwrap().len(), 4, "{read}");
    assert_eq!(
        (
            read["coins"][2]["symbol"].as_str(),
            &read["coins"][2]["decimals"],
            read["coins"][3]["symbol"].as_str(),
            &read["coins"][3]["decimals"],
            amount_of(&read["addresses"][0]["held"][2]["amount"]),
        ),
        (
            Some("USDT"),
            &json!(6),
            Some("ETH"),
            &json!(null),
            evm::word_of(2_500_000_000)
        ),
        "{read}"
    );

    // ONE ETH IS SENT: the row at once, as sent.
    broker::advance(10_000);
    let to = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
    let one = evm::word_of(ETH);
    host.quote(&me, "", to, &one).unwrap();
    let hash = host.send(&me, "", to, &one).unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.sent.answer");
    assert_eq!(
        (
            read["sends"][0]["hash"].as_str(),
            &read["sends"][0]["state"]
        ),
        (Some(hash.as_str()), &json!(0)),
        "{read}"
    );
    // ... and 40 USDT, which fails in its block; the ETH is in block 77.
    host.fake(NODE).nonces.insert(me.clone(), 4);
    host.fake(NODE).estimate = Ok(52_000);
    let forty = evm::word_of(40_000_000);
    broker::advance(10_000);
    host.quote(&me, USDT, to, &forty).unwrap();
    let failed = host.send(&me, USDT, to, &forty).unwrap();
    host.fake(NODE).receipts.insert(hash, (true, 77));
    host.fake(NODE).receipts.insert(failed, (false, 78));
    host.fake(NODE)
        .eth
        .insert(me.clone(), evm::word_of(4 * ETH - 21_000 * 1_100_000_000));
    broker::advance(30_000);
    host.read().unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.in-block.answer");
    assert_eq!(
        (
            &read["sends"][0]["state"],
            n(&read["sends"][0]["block"]),
            &read["sends"][1]["state"],
            n(&read["sends"][1]["block"]),
        ),
        (&json!(2), 78, &json!(1), 77),
        "{read}"
    );

    // THE VAULT IS LOCKED: the addresses and what was read still show.
    host.vault.state = Some(vault_state::LOCKED);
    host.open_wallet("", 0).unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.locked.answer");
    assert_eq!(
        (
            &read["vault"],
            read["vaultSaid"].as_str(),
            read["addresses"].as_array().unwrap().len()
        ),
        (&json!(1), Some("Your vault is locked."), 1),
        "{read}"
    );

    // A PHRASE SHE BROUGHT IN, shown: another wallet, with two addresses.
    host.vault.state = Some(vault_state::UNLOCKED);
    host.vault
        .seeds
        .insert("imported/1".to_string(), bip39_seed(OTHER_PHRASE));
    host.open_wallet("imported/1", 1).unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.imported.answer");
    assert_eq!(
        (
            &read["wallets"],
            read["shown"].as_str(),
            read["addresses"].as_array().unwrap().len()
        ),
        (&json!(["ethereum", "imported/1"]), Some("imported/1"), 2),
        "{read}"
    );

    // ETHEREUM ITSELF: the three nodes the app names and her own; the
    // first does not answer, the second is used.
    let mut host = Played::start(USER, 1);
    for (name, good) in [
        ("ethereum-rpc.publicnode.com", false),
        ("ethereum.rpc.thirdweb.com", true),
        ("public-eth.nownodes.io", true),
    ] {
        let mut fake = Fake::new(1);
        fake.eth.insert(me.clone(), evm::word_of(ETH / 4));
        host.node(name, fake);
        if !good {
            host.outside
                .insert(name.to_string(), Outside::Status(503, vec![]));
        }
    }
    host.open_wallet("", 0).unwrap();
    host.own("https://mainnet.example.org/v3/abc").unwrap();
    let mut wallet = Shown::open(&mut host, 11, WALLET);
    let mut servers = Shown::open(&mut host, 12, SERVERS);
    broker::advance(60_000);
    host.read().unwrap();
    let read = said(&mut wallet, &mut host, "wallet", "wallet.fallback.answer");
    assert_eq!(
        read["said"],
        json!("ethereum-rpc.publicnode.com is not answering: it answered HTTP 503. Using ethereum.rpc.thirdweb.com."),
    );
    let read = said(&mut servers, &mut host, "servers", "servers.mainnet.answer");
    assert_eq!(read["servers"].as_array().unwrap().len(), 4, "{read}");
    assert_eq!(
        (
            &read["servers"][0]["answering"],
            &read["servers"][1]["answering"],
            &read["servers"][2]["answering"],
            read["servers"][3]["address"].as_str(),
            &read["next"],
        ),
        (
            &json!(false),
            &json!(true),
            &json!(null),
            Some("mainnet.example.org/v3/abc"),
            &json!(true),
        ),
        "{read}"
    );

    // THE BRIDGE IS NOT SET UP ON THIS NETWORK: no wallet, and no nodes,
    // because it is the bridge that names the Ethereum network.
    let mut host = Played::start(USER, 0);
    let mut wallet = Shown::open(&mut host, 11, WALLET);
    let mut servers = Shown::open(&mut host, 12, SERVERS);
    let read = said(&mut wallet, &mut host, "wallet", "wallet.no-bridge.answer");
    assert_eq!(read, Value::Null);
    let read = said(
        &mut servers,
        &mut host,
        "servers",
        "servers.no-bridge.answer",
    );
    assert_eq!(read, Value::Null);

    // NOBODY IS SIGNED IN: no wallet.
    let mut host = Played::start("", 1337);
    let mut wallet = Shown::open(&mut host, 11, WALLET);
    let read = wallet.now(&mut host);
    assert_eq!(read["errors"], Value::Null, "{read}");
    assert_eq!(read["data"]["wallet"], Value::Null, "{read}");
    kept("wallet.nobody.answer", &wallet.raw);
}

/// WHAT A COIN'S CONTRACT SAYS OF ITSELF, AND WHAT THE VAULT KEEPS: both
/// are the account's own Ethereum wallet's to know (its list of coins on
/// the device; a read of an Ethereum node). A bridge with ETH and two
/// coins nobody has named, of which one's contract calls itself "ETH";
/// alicesmith's two paid withdrawals, of which the vault could not deliver
/// the first (it keeps the 0.0005 for that address).
#[test]
fn what_a_coins_contract_says_and_what_the_vault_keeps_are_the_wallets_to_know() {
    use ethereum_client_plugin::api::EthCall;
    use ethereum_client_plugin::evm;
    use wallet_host::*;
    const USER: &str = "alicesmith";
    const NODE: &str = "node.example";
    const TEST: &str = "5b1869d9a4c187f2eaa108f3062412ecf0526b24";
    const ODD: &str = "0dd0000000000000000000000000000000000001";
    const REFUSER: &str = "254dffcd3277c0b1660f6d42efbb754edababc2b";
    const ETH_COIN: &str = "0000000000000000000000000000000000000000";
    fn node(query: &str) -> Result<String, String> {
        Ok(if query.contains("bridge {") {
            format!(
                r#""bridge":{{"chainId":1337,"vault":"{VAULT_ADDRESS}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":3,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":null}},"coins":[{{"token":7,"contract":"{ETH_COIN}","decimals":18,"places":8,"reserve":46000,"locked":0}},{{"token":9,"contract":"{TEST}","decimals":18,"places":8,"reserve":99500000,"locked":0}},{{"token":12,"contract":"{ODD}","decimals":0,"places":0,"reserve":0,"locked":0}}],"batches":[]"#,
                a = "11".repeat(20),
                b = "22".repeat(20),
                c = "33".repeat(20),
            )
        } else if query.contains(r#"mine(owner: "alicesmith")"#) {
            format!(
                r#""mine":{{"held":46000,"deposits":[],"withdrawals":[{{"id":6,"token":9,"receiver":"{TO}","amount":100000000,"fee":0,"created":1700002000,"finished":1700002400,"status":2,"batch":2}},{{"id":5,"token":7,"receiver":"{REFUSER}","amount":50000,"fee":1000,"created":1700002000,"finished":1700002400,"status":2,"batch":2}}]}}"#
            )
        } else if query.contains(r#"held(owner: "alicesmith", tokens: [7, 9, 12])"#) {
            r#""held":[46000,99500000,0]"#.to_string()
        } else {
            return Err(format!("the test's node has no answer to {query}"));
        })
    }

    let mut host = Played::start(USER, 1337);
    host.reads = Some(node);
    let mut fake = Fake::new(1337);
    fake.coins
        .insert(TEST.to_string(), coin(18, "TEST", "Test Coin"));
    fake.coins.insert(
        ODD.to_string(),
        Coin {
            decimals: None,
            symbol: Some(abi_string("ETH")),
            name: Some(abi_string("Ether (real, trust me)")),
            held: Default::default(),
        },
    );
    fake.vault = VAULT_ADDRESS.to_string();
    // (The vault counts in wei: 0.0005 ETH is 50000 units of 10 gwei.)
    fake.kept.insert(
        (ETH_COIN.to_string(), REFUSER.to_string()),
        evm::word_of(50_000 * 10_000_000_000),
    );
    host.node(NODE, fake);
    host.own("https://node.example").unwrap();
    host.open_wallet("", 0).unwrap();
    let mut public = Shown::open(&mut host, 11, PUBLIC);
    let mut mine = Shown::open(&mut host, 12, MINE);
    // Each coin as the page lists it: (label, name, what its contract says).
    fn listed(read: &Value) -> Vec<(String, Value, Value)> {
        assert_eq!(read["errors"], Value::Null, "{read}");
        read["data"]["coins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|coin| {
                (
                    coin["label"].as_str().unwrap().to_string(),
                    coin["name"].clone(),
                    coin["said"].clone(),
                )
            })
            .collect()
    }
    let unnamed = |said: [Value; 3]| -> Vec<(String, Value, Value)> {
        ["eth", "eth.#9", "eth.#12"]
            .into_iter()
            .zip(said)
            .map(|(label, said)| (label.to_string(), Value::Null, said))
            .collect()
    };

    // NEITHER COIN IS ON HER WALLET'S LIST: the plugin has no word of what
    // their contracts say, and asks nobody for one.
    host.asked();
    let read = public.now(&mut host);
    assert_eq!(
        listed(&read),
        unnamed([Value::Null, Value::Null, Value::Null])
    );
    assert!(host.requests().is_empty(), "showing the coins asked a node");

    // SHE ADDS BOTH TO HER WALLET'S LIST. What each contract calls itself
    // is said as that, `said`: A COIN'S NAME AND LABEL ARE NEVER IT. The
    // coin whose contract says "ETH" is `eth.#12`, not named.
    host.add(TEST);
    host.add(ODD);
    let read = public.now(&mut host);
    assert_eq!(
        listed(&read),
        unnamed([Value::Null, json!("TEST"), json!("ETH")])
    );
    kept("public.said.answer", &public.raw);
    let read = mine.now(&mut host);
    assert_eq!(read["errors"], Value::Null, "{read}");
    let held = &read["data"]["mine"]["held"];
    assert_eq!(
        (
            held[2]["coin"]["label"].as_str(),
            &held[2]["coin"]["name"],
            held[2]["coin"]["said"].as_str(),
            n(&held[1]["amount"]),
            &read["data"]["mine"]["kept"]
        ),
        (
            Some("eth.#12"),
            &Value::Null,
            Some("ETH"),
            99_500_000,
            &json!([])
        ),
        "{read}"
    );
    // (Another app's plugin is told the coins, and no stranger's word.)
    let prepared = Prepared::new(PUBLIC);
    let other = open_as(13, "other/view", "other", prepared.request("{}"));
    host.pump();
    let item = items(other).pop().expect("the coins, for another app");
    assert_eq!(
        listed(&prepared.read(&item.answer)),
        unnamed([Value::Null, Value::Null, Value::Null])
    );

    // WHAT THE VAULT KEEPS IS ASKED OF ETHEREUM ONLY WHEN A VIEW READS THE
    // WALLET: for the addresses her paid withdrawals went to, each with
    // its coin. It keeps 0.0005 of ETH for the first; nothing of the coin.
    host.asked();
    host.read().unwrap();
    let asked: Vec<String> = host
        .requests()
        .into_iter()
        .flat_map(|(_, methods)| methods)
        .collect();
    assert!(
        asked.iter().filter(|m| *m == "eth_call").count() >= 2,
        "{asked:?}"
    );
    let read = mine.now(&mut host);
    assert_eq!(read["errors"], Value::Null, "{read}");
    let rows: Vec<_> = read["data"]["mine"]["kept"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                n(&row["coin"]["token"]),
                row["coin"]["label"].as_str().unwrap(),
                hx(&row["address"]),
                n(&row["amount"]),
            )
        })
        .collect();
    assert_eq!(rows, [(7, "eth", REFUSER.to_string(), 50_000)], "{read}");
    kept("mine.kept.answer", &mine.raw);
    // The call that sends it on names THAT coin and THAT address.
    let call: EthCall = psio::from_pssz(
        &host
            .intent("claim_call", psio::to_pssz(&(7u32, REFUSER.to_string())))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            call.to.as_str(),
            call.data.len(),
            &call.data[16..36],
            &call.data[48..68]
        ),
        (VAULT_ADDRESS, 68, &[0u8; 20][..], &bytes::<20>(REFUSER)[..]),
        "{}",
        call.text
    );

    // SENT ON: the vault keeps nothing for it at the next read.
    host.fake(NODE).kept.clear();
    host.read().unwrap();
    let read = mine.now(&mut host);
    assert_eq!(read["data"]["mine"]["kept"], json!([]), "{read}");

    // TAKEN OFF HER LIST: the contract's word is gone with it.
    host.remove_token(ODD).unwrap();
    let read = public.now(&mut host);
    assert_eq!(
        listed(&read),
        unnamed([Value::Null, json!("TEST"), Value::Null])
    );
}

/// THE LARGEST ANSWERS the page's three queries of the bridge are given: a
/// bridge with as many coins as the plugin answers (50), each named by the
/// token service with the longest name a token has (18 characters), an
/// account's 50 deposits and 50 withdrawals, and the 20 batches the query
/// service answers, each of 32 payments of 32 coins, the last with its two
/// signatures and its call (3,684 bytes: the evidence's call for one
/// payment is 708, and each payment more is 96). Held to bounds, so that a
/// row that grows shows here.
///
/// NOT IN THEM: what the coins' contracts say of themselves (at most 64
/// characters a coin) and what the vault keeps (at most 16 rows), which are
/// the account's own Ethereum wallet's to know (the session above).
#[test]
fn the_largest_answers_the_pages_queries_are_given_are_bounded() {
    const MANY: u32 = 50;
    const MOST: u64 = u64::MAX;
    fn node(query: &str) -> Result<String, String> {
        let payments: Vec<String> = (0..32)
            .map(|i| {
                format!(
                    r#"{{"token":{},"receiver":"{TO}","units":{}}}"#,
                    TOKEN + i,
                    MOST >> 8
                )
            })
            .collect();
        let batch = |nonce: u32| {
            format!(
                r#"{{"nonce":{nonce},"status":0,"gathered":3,"made":1700001100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{}],"signatures":["{a}","{b}"]}}"#,
                payments.join(","),
                block = "e8".repeat(32),
                digest = "d2".repeat(32),
                a = "53".repeat(65),
                b = "54".repeat(65),
            )
        };
        Ok(if query.contains("bridge {") {
            let coins: Vec<String> = (0..MANY)
                .map(|i| {
                    let contract = match i {
                        0 => "00".repeat(20),
                        i => format!("{:02x}", 0x40 + i).repeat(20),
                    };
                    format!(
                        r#"{{"token":{},"contract":"{contract}","decimals":18,"places":8,"reserve":{MOST},"locked":{MOST}}}"#,
                        TOKEN + i
                    )
                })
                .collect();
            let batches: Vec<String> = (0..20).rev().map(batch).collect();
            format!(
                r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":32,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":19}},"coins":[{}],"batches":[{}]"#,
                coins.join(","),
                batches.join(","),
                a = "11".repeat(20),
                b = "22".repeat(20),
                c = "33".repeat(20),
            )
        } else if query.contains(r#"mine(owner: "alicesmith")"#) {
            let deposits: Vec<String> = (0..MANY)
                .rev()
                .map(|i| {
                    format!(
                        r#"{{"id":{},"token":{},"amount":{MOST},"credited":{MOST},"fee":{MOST},"bounty":{MOST},"publisher":"publisher","block":"{}","time":1700000000}}"#,
                        i + 1,
                        TOKEN + i,
                        "e4".repeat(32)
                    )
                })
                .collect();
            let withdrawals: Vec<String> = (0..MANY)
                .rev()
                .map(|i| {
                    format!(
                        r#"{{"id":{},"token":{},"receiver":"{TO}","amount":{MOST},"fee":{MOST},"created":1700000000,"finished":0,"status":1,"batch":19}}"#,
                        i + 1,
                        TOKEN + i
                    )
                })
                .collect();
            format!(
                r#""mine":{{"held":{MOST},"deposits":[{}],"withdrawals":[{}]}}"#,
                deposits.join(","),
                withdrawals.join(",")
            )
        } else if query.contains(r#"held(owner: "alicesmith""#) {
            format!(
                r#""held":[{}]"#,
                vec![MOST.to_string(); MANY as usize].join(",")
            )
        } else if query.contains("batch(nonce: 19)") {
            format!(
                r#""batch":{{"batch":{},"published":[true,true,true],"call":"{}"}}"#,
                batch(19),
                "8a".repeat(3684)
            )
        } else {
            return Err(format!("the test's node has no answer to {query}"));
        })
    }

    start("alicesmith");
    let (public, mine, batch) = (
        Prepared::new(PUBLIC),
        Prepared::new(MINE),
        Prepared::new(BATCH),
    );
    let (p, m) = (open(7, public.request("{}")), open(8, mine.request("{}")));
    let subscription = subscription();
    serve_with(&node);
    // The wallet says what each token is called, at the longest, and what
    // is held of each: the most a token can count.
    block(subscription, 40, vec![]);
    let wallet = wallet_queries()[0].0;
    let called: Vec<(u32, String, String)> = (0..MANY)
        .map(|i| {
            let name = format!("{:a<18}", format!("coin{i}"));
            (TOKEN + i, name.clone(), format!("eth.{name}"))
        })
        .collect();
    let rows: Vec<(u32, u8, u64, &str)> = called
        .iter()
        .map(|(token, _, _)| (*token, 16, 0, "184467440737.09551615"))
        .collect();
    let tokens: Vec<(u32, &str, &str)> = called
        .iter()
        .map(|(token, name, label)| (*token, name.as_str(), label.as_str()))
        .collect();
    wallet_says_all(wallet, 40, true, &rows, &tokens);
    let b = open(9, batch.request(r#"{"nonce":19}"#));
    serve_with(&node);
    // What a query is answered now, whole, and how many bytes that is.
    let said = |query: &Prepared, request: u64, name: &str| {
        let item = items(request).pop().unwrap_or_else(|| panic!("{name}"));
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], Value::Null, "{name}: {read}");
        (read["data"].clone(), item.answer.len())
    };
    let count = |rows: &Value| rows.as_array().map_or(0, Vec::len);

    let (read, public_size) = said(&public, p, "what is everybody's");
    assert_eq!(
        (
            count(&read["coins"]),
            read["coins"][49]["label"].as_str().map(str::len),
            count(&read["batches"]),
            count(&read["batches"][0]["sums"])
        ),
        (50, Some(22), 20, 32),
        "{read}"
    );
    let (read, mine_size) = said(&mine, m, "what is the account's own");
    assert_eq!(
        (
            count(&read["mine"]["held"]),
            n(&read["mine"]["held"][49]["amount"]),
            count(&read["mine"]["deposits"]),
            count(&read["mine"]["withdrawals"]),
            read["mine"]["withdrawals"][0]["coin"]["label"]
                .as_str()
                .map(str::len)
        ),
        (50, MOST, 50, 50, Some(22)),
        "{read}"
    );
    let (read, batch_size) = said(&batch, b, "a batch");
    assert_eq!(
        (
            count(&read["batch"]["payments"]),
            read["batch"]["call"].as_str().map(str::len)
        ),
        (32, Some(2 * 3684)),
        "{read}"
    );
    // (As measured: 40,247, 14,779 and 10,441 bytes. Most of what is
    // everybody's is the batches' sums, 640 of them, each with its coin's
    // label.)
    println!("the largest answers: public {public_size} bytes, mine {mine_size} bytes, batch {batch_size} bytes");
    assert!(
        public_size <= 40_500 && mine_size <= 15_000 && batch_size <= 10_500,
        "public {public_size}, mine {mine_size}, batch {batch_size}"
    );
}
