//! THE PAGE'S OWN QUERIES (ui/src/queries/*.graphql, prepared when the page
//! is built) against the plugin: every one of them fits the published
//! schema with the variables the page's hooks give it, and is answered from
//! the picture without an error. The answers are kept as a file
//! (ui/src/queries/answers.fixture.json) that the page's test reads with
//! the page's own prepared queries: the bytes the page reads are the bytes
//! the plugin writes.

mod common;
use common::*;
use serde_json::{json, Value};

const QUERIES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/queries");

/// Every query file, with variables as hooks-live.ts gives them.
fn cases() -> Vec<(&'static str, Value)> {
    vec![
        ("markets", json!({ "first": 100, "after": null })),
        ("market", json!({ "id": 1 })),
        (
            "side-pools-of",
            json!({ "market": 1, "first": 100, "after": null }),
        ),
        ("book", json!({ "market": 1 })),
        ("trades", json!({ "market": 1, "last": 10, "before": null })),
        (
            "candles",
            json!({ "market": 1, "interval": 60, "last": 10, "before": null }),
        ),
        (
            "pool-history",
            json!({ "market": 1, "interval": 60, "last": 10, "before": null }),
        ),
        ("stamp", json!({})),
        ("orders", json!({ "market": null })),
        ("stops", json!({ "market": 1 })),
        ("auto-permission", json!({})),
        ("balances", json!({ "tokens": null })),
        ("wallet-tokens", json!({})),
        (
            "history",
            json!({ "market": null, "what": null, "order": null, "last": 20, "before": null }),
        ),
        ("history-state", json!({})),
        ("has-permission", json!({ "token": 1 })),
        (
            "quote",
            json!({ "market": 1, "mode": "SPOT", "side": "BUY", "amount": "15000", "limitQuote": "19", "limitBase": "10", "kind": "STANDARD", "atLeast": null }),
        ),
        (
            "pool-entry",
            json!({ "market": 1, "base": "100000", "quote": "0" }),
        ),
        (
            "parse-price",
            json!({ "market": 1, "side": "SELL", "text": "205.5" }),
        ),
    ]
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_query_of_the_page_is_answered_and_the_answers_are_the_pages_fixture() {
    let files: Vec<String> = std::fs::read_dir(QUERIES)
        .unwrap()
        .filter_map(|f| {
            f.unwrap()
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".graphql").map(String::from))
        })
        .collect();
    let mut named: Vec<&str> = cases().iter().map(|c| c.0).collect();
    let mut found: Vec<&str> = files.iter().map(String::as_str).collect();
    named.sort();
    found.sort();
    assert_eq!(
        named, found,
        "a query file the page has and this test does not answer (or the other way round)"
    );

    // A market with a deposit of alice's, a resting order of hers partly bought, a trade of her own, a
    // payout of the order's proceeds, and the order bought from again (it has proceeds to collect).
    let mut host = Host::with_market();
    host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 12_3456u64, "SPOT".to_string(), None::<u32>, false)),
    );
    host.block();
    host.act("alice", limit(1, 1, 400_000, 205, 100)).unwrap();
    host.block();
    host.act("bob", take(1, 0, 300_000, 1_000, 1)).unwrap();
    host.block();
    host.act("alice", take(1, 1, 5_000, 1, 1_000)).unwrap();
    let resting = *host
        .chain
        .model
        .orders
        .iter()
        .find(|(_, o)| o.owner == "alice")
        .unwrap()
        .0;
    let claimed = host.intent("claim", psio::to_pssz(&(resting,)));
    assert_eq!(claimed.state, api::state::APPLIED, "{claimed:?}");
    host.block();
    host.act("bob", take(1, 0, 50_000, 1_000, 1)).unwrap();
    host.block_after(2 * 3600);
    host.block();

    let mut fixture = serde_json::Map::new();
    for (name, variables) in cases() {
        let text = std::fs::read_to_string(format!("{QUERIES}/{name}.graphql")).unwrap();
        let prepared = Prepared::new(&text);
        let request = prepared.request(&variables.to_string());
        let watch = host.watch(request.clone());
        let item = host
            .watched(watch)
            .pop()
            .unwrap_or_else(|| panic!("{name}: no answer"));
        host.unwatch(watch);
        let read = prepared.read(&item.answer);
        assert!(
            read.get("errors")
                .is_none_or(|e| e.is_null() || e.as_array().is_some_and(|a| a.is_empty())),
            "{name}: {read}"
        );
        let data = read["data"]
            .as_object()
            .unwrap_or_else(|| panic!("{name}: {read}"));
        assert!(
            data.values().all(|v| !v.is_null()),
            "{name}: a field is not answered: {read}"
        );
        fixture.insert(name.to_string(), json!({ "variables": variables, "request": hex(&request), "answer": hex(&item.answer), "data": read["data"] }));
    }
    // What the page's test expects, said by the model.
    let m = &host.chain.model.markets[&1];
    let order = host
        .chain
        .model
        .orders
        .iter()
        .find(|(_, o)| o.owner == "alice")
        .map(|(id, _)| *id)
        .unwrap();
    let last = m.last.unwrap();
    fixture.insert(
        "model".into(),
        json!({
            "last": { "m": last.m, "x": last.x }, "pool": { "base": m.x.to_string(), "quote": m.y.to_string() }, "order": order.to_string(),
            "spot": host.chain.model.ledger.balance(&Address::spot("alice"), BASE).to_string(),
        }),
    );
    // THE HISTORY WHERE IT HAS NO ROWS, AND WHERE IT COULD NOT BE READ (the token service answers no read
    // of one pair's transfers): the two answers a page must tell apart, as the plugin writes them. The
    // first has an empty list; the second has no list, and the words of whoever failed it.
    let text = std::fs::read_to_string(format!("{QUERIES}/history.graphql")).unwrap();
    let prepared = Prepared::new(&text);
    let request = prepared.request(
        &json!({ "market": null, "what": null, "order": null, "last": 20, "before": null })
            .to_string(),
    );
    let mut none = Host::with_market();
    let watch = none.watch(request.clone());
    let item = none.watched(watch).pop().expect("history-none: no answer");
    let read = prepared.read(&item.answer);
    assert_eq!(read["data"]["history"], json!([]), "{read}");
    fixture.insert(
        "history-none".into(),
        json!({ "answer": hex(&item.answer), "data": read["data"] }),
    );
    let mut refused = Host::with_market();
    refused.chain.tokens.ends = Some(ENDED.into());
    let watch = refused.watch(request.clone());
    let item = refused
        .watched(watch)
        .pop()
        .expect("history-unread: no answer");
    let read = prepared.read(&item.answer);
    assert!(
        read["data"]["history"].is_null()
            && read["errors"][0]["message"]
                .as_str()
                .is_some_and(|m| !m.is_empty()),
        "{read}"
    );
    fixture.insert(
        "history-unread".into(),
        json!({ "answer": hex(&item.answer), "errors": read["errors"] }),
    );
    // THE HISTORY'S STATE WHERE THE HISTORY IS NOT WHAT THE EXCHANGE HOLDS NOW, as the plugin writes it: behind
    // (the index stands still: it has not said her trade when her lines are read), and failed (the read of
    // her lines did not come; the words of whoever failed it).
    let state = Prepared::new(
        &std::fs::read_to_string(format!("{QUERIES}/history-state.graphql")).unwrap(),
    );
    let mut late = Host::with_market();
    late.watch(request.clone());
    late.chain.index_stopped = true;
    let took = late.intent(
        "take",
        psio::to_pssz(&(
            1u32,
            "BUY".to_string(),
            5_000u64,
            api::RatioInput {
                quote: 1_000,
                base: 1,
            },
            0u64,
        )),
    );
    assert_eq!(took.state, api::state::APPLIED, "{took:?}");
    late.block();
    let watch = late.watch(state.request("{}"));
    let item = late
        .watched(watch)
        .pop()
        .expect("history-state-behind: no answer");
    let read = state.read(&item.answer);
    assert_eq!(
        read["data"]["historyState"],
        json!({ "behind": true, "failed": null }),
        "{read}"
    );
    fixture.insert(
        "history-state-behind".into(),
        json!({ "answer": hex(&item.answer), "data": read["data"] }),
    );
    let mut lost = Host::with_market();
    lost.fail_reads = true;
    lost.watch(request.clone());
    let watch = lost.watch(state.request("{}"));
    let item = lost
        .watched(watch)
        .pop()
        .expect("history-state-failed: no answer");
    let read = state.read(&item.answer);
    assert!(
        read["data"]["historyState"]["behind"] == json!(false)
            && read["data"]["historyState"]["failed"]
                .as_str()
                .is_some_and(|words| !words.is_empty()),
        "{read}"
    );
    fixture.insert(
        "history-state-failed".into(),
        json!({ "answer": hex(&item.answer), "data": read["data"] }),
    );
    // THE WALLET'S LIST WHERE THE WALLET HAS NOT LET THIS APP READ: null, and no failure of anybody's (a page
    // must tell it from a list with no lines).
    let text = std::fs::read_to_string(format!("{QUERIES}/wallet-tokens.graphql")).unwrap();
    let prepared = Prepared::new(&text);
    let mut unread = Host::with_market();
    unread.wallet.read = None;
    let watch = unread.watch(prepared.request("{}"));
    let item = unread
        .watched(watch)
        .pop()
        .expect("wallet-tokens-unread: no answer");
    let read = prepared.read(&item.answer);
    assert!(
        read["data"]["walletTokens"].is_null()
            && read
                .get("errors")
                .is_none_or(|e| e.is_null() || e.as_array().is_some_and(|a| a.is_empty())),
        "{read}"
    );
    fixture.insert(
        "wallet-tokens-unread".into(),
        json!({ "answer": hex(&item.answer), "data": read["data"] }),
    );
    // A MARKET WHOSE MAKER NAMED ITS TWO TOKENS (the market of the play above has no names: its two are ""):
    // the list of markets as the plugin writes it then.
    let text = std::fs::read_to_string(format!("{QUERIES}/markets.graphql")).unwrap();
    let prepared = Prepared::new(&text);
    let mut titled = Host::start();
    titled
        .act(
            "carol",
            Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: 10_000_000,
                quote_amount: 20_000_000,
                fee_ppm: 3000,
                base_name: "BTC".into(),
                quote_name: "USD2027".into(),
            },
        )
        .unwrap();
    titled.block();
    let watch = titled.watch(prepared.request(&json!({ "first": 100, "after": null }).to_string()));
    let item = titled
        .watched(watch)
        .pop()
        .expect("markets-named: no answer");
    let read = prepared.read(&item.answer);
    fixture.insert(
        "markets-named".into(),
        json!({ "answer": hex(&item.answer), "data": read["data"] }),
    );
    let text = serde_json::to_string_pretty(&Value::Object(fixture)).unwrap() + "\n";
    let file = format!("{QUERIES}/answers.fixture.json");
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&file).expect("answers.fixture.json (PSIO_WRITE_FIXTURES=1 writes it)"), text, "the plugin answers the page's queries otherwise than the fixture: write it again and run the page's tests");
}
