//! THE PAGE'S OWN QUERIES (ui/src/queries/*.graphql, prepared when the page
//! is built) against the plugin: every one of them fits the published
//! schema with the variables the page's hooks give it, and is answered from
//! the picture without an error. The answers are kept as a file
//! (ui/src/queries/answers.fixture.json) that the page's test reads with
//! the page's own prepared queries: the bytes the page reads are the bytes
//! the plugin writes.

mod common;
use common::*;
use ex_model::scenarios2::{play_streams, StreamOp, PLAY_WORLD};
use ex_model::stage2::Action2;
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

/// The query files of the margin account, answered on the margin play (a chain on which margin is open).
fn margin_cases() -> Vec<(&'static str, Value)> {
    vec![
        ("margin-market", json!({ "market": 1 })),
        ("positions", json!({ "market": null })),
        (
            "margin-move",
            json!({ "market": 1, "token": QUOTE, "amount": "1000000", "from": "MARGIN", "to": "SPOT" }),
        ),
        (
            "order-most",
            json!({ "market": 1, "side": "SELL", "limitQuote": "9", "limitBase": "4", "taking": false }),
        ),
    ]
}

/// The plugin's answer to one of the page's query files, as the fixture keeps it.
fn answer_of(host: &mut Host, file: &str, variables: Value) -> Value {
    let text = std::fs::read_to_string(format!("{QUERIES}/{file}.graphql")).unwrap();
    let prepared = Prepared::new(&text);
    let request = prepared.request(&variables.to_string());
    let watch = host.watch(request);
    let item = host
        .watched(watch)
        .pop()
        .unwrap_or_else(|| panic!("{file} {variables}: no answer"));
    host.unwatch(watch);
    let read = prepared.read(&item.answer);
    json!({ "variables": variables, "answer": hex(&item.answer), "data": read["data"] })
}

/// A margin order's body, and a move's.
fn margin_order(side: &str, amount: u64, limit: (u64, u64)) -> Vec<u8> {
    psio::to_pssz(&(api::OrderInput {
        market: 1,
        mode: "MARGIN".into(),
        side: side.into(),
        amount,
        limit: api::RatioInput {
            quote: limit.0,
            base: limit.1,
        },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    },))
}

fn margin_take(side: &str, amount: u64) -> Vec<u8> {
    let worst = if side == "SELL" {
        (1, 1_000)
    } else {
        (1_000, 1)
    };
    psio::to_pssz(&(
        1u32,
        side.to_string(),
        amount,
        api::RatioInput {
            quote: worst.0,
            base: worst.1,
        },
        0u64,
        Some("MARGIN".to_string()),
    ))
}

/// A chain on which every part is open, with one market (1: BASE/QUOTE, 0.1%) made by carol.
fn margin_world() -> Host {
    let mut host = Host::start();
    host.act("ex", Action::Two(Action2::SetOpen { bits: 35 }))
        .unwrap();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 100_000_000,
            quote_amount: 200_000_000,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    host
}

/// THE WORLD OF THE MODEL'S PLAYS (`scenarios2::PLAY_WORLD`, as the plugin's own tests stand on it): a token of 8
/// places against one of 4, 1,000 and 54,000,000 of them in the pool at 0.1%, every part open, the market's first
/// clock step made. alice is the play's borrower and carol its other trader.
fn cover_world() -> Host {
    let mut ledger = Ledger::default();
    for (id, precision) in [
        (BASE, PLAY_WORLD.precisions.0),
        (QUOTE, PLAY_WORLD.precisions.1),
    ] {
        ledger
            .create(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        ledger.accepted.insert(id);
        for person in ["alice", "bob", "carol"] {
            ledger
                .issue(&Address::spot(person), id, PLAY_WORLD.rich, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(person), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    let mut host = Host::on(ledger);
    host.act("ex", Action::Two(Action2::SetOpen { bits: 35 }))
        .unwrap();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: PLAY_WORLD.pool.0,
            quote_amount: PLAY_WORLD.pool.1,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.act("carol", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    host.block();
    host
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
    let mut named: Vec<&str> = cases()
        .iter()
        .chain(margin_cases().iter())
        .map(|c| c.0)
        .collect();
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
    // THE HISTORY WHERE IT HAS NO ROWS, AND WHERE IT COULD NOT BE READ (the wallet's read of her transfers
    // did not come: the node ended it): the two answers a page must tell apart, as the plugin writes them.
    // The first has an empty list; the second has no list, and the words of whoever failed it.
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
    // THE MOST OF AN ORDER WHERE THE WALLET CANNOT SAY THE PERSON'S ROWS: the field fails and says no figure (a
    // page must not take that for the nought of an account that was read).
    let mut unsaid = margin_world();
    unsaid.wallet.fail_held = Some("the node could not be asked for what ex holds".into());
    unsaid.sign_in("alice");
    let unread = answer_of(
        &mut unsaid,
        "order-most",
        json!({ "market": 1, "side": "SELL", "limitQuote": "9", "limitBase": "4", "taking": false }),
    );
    assert!(unread["data"]["orderMost"].is_null(), "{unread}");
    fixture.insert("order-most-unread".into(), unread);
    // THE MOST OF AN ORDER WHERE NONE CAN BE HAD (nothing in the margin account): nought, and the service's own
    // reason, which a page shows where its form says a refusal.
    let mut empty = margin_world();
    empty.sign_in("alice");
    let none = answer_of(
        &mut empty,
        "order-most",
        json!({ "market": 1, "side": "SELL", "limitQuote": "9", "limitBase": "4", "taking": false }),
    );
    let said = &none["data"]["orderMost"];
    assert!(
        said["most"].to_string().trim_matches('"') == "0"
            && said["refused"].as_str().is_some_and(|why| !why.is_empty()),
        "{none}"
    );
    fixture.insert("order-most-refused".into(), none);
    // THE MARGIN PLAY: alice moves collateral in, sells short at market (a loan), posts a margin order
    // that borrows at its posting and a spot order, an hour passes, another margin order is posted and
    // cancelled a day later (all it gives back pays the loan), and funds go out to the exchange balance
    // and to her own. Then the margin account's query files, and the answers a page must word: quotes
    // of margin orders accepted and refused, moves accepted and refused, her orders and her history.
    let mut host = margin_world();
    let positions =
        Prepared::new(&std::fs::read_to_string(format!("{QUERIES}/positions.graphql")).unwrap());
    // (Her margin account is watched throughout, as a page in Margin does.)
    let _held = host.watch(positions.request(&json!({ "market": null }).to_string()));
    fixture.insert(
        "positions-nothing".into(),
        answer_of(&mut host, "positions", json!({ "market": 1 })),
    );
    let sent = |host: &mut Host, method: &str, body: Vec<u8>| {
        let receipt = host.intent(method, body);
        assert_eq!(receipt.state, api::state::APPLIED, "{method}: {receipt:?}");
        host.block();
    };
    sent(
        &mut host,
        "to_margin",
        psio::to_pssz(&(1u32, QUOTE, 20_000_000u64)),
    );
    fixture.insert(
        "positions-holds".into(),
        answer_of(&mut host, "positions", json!({ "market": 1 })),
    );
    sent(&mut host, "take", margin_take("SELL", 1_000_000));
    sent(
        &mut host,
        "place_limit",
        margin_order("SELL", 500_000, (9, 4)),
    );
    sent(
        &mut host,
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: "SELL".into(),
            amount: 300_000,
            limit: api::RatioInput { quote: 5, base: 2 },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
    host.block_after(3_600);
    sent(
        &mut host,
        "place_limit",
        margin_order("SELL", 400_000, (19, 8)),
    );
    let second = *host
        .chain
        .model
        .orders
        .iter()
        .filter(|(_, o)| o.owner == "alice")
        .map(|(id, _)| id)
        .max()
        .unwrap();
    host.block_after(86_400);
    sent(&mut host, "cancel", psio::to_pssz(&(second,)));
    sent(
        &mut host,
        "to_spot",
        psio::to_pssz(&(1u32, QUOTE, 1_000_000u64)),
    );
    sent(
        &mut host,
        "withdraw_margin",
        psio::to_pssz(&(1u32, QUOTE, 2_000_000u64)),
    );
    for (name, variables) in margin_cases() {
        let mut case = answer_of(&mut host, name, variables.clone());
        let text = std::fs::read_to_string(format!("{QUERIES}/{name}.graphql")).unwrap();
        case["request"] = json!(hex(&Prepared::new(&text).request(&variables.to_string())));
        fixture.insert(name.to_string(), case);
    }
    let quote = |mode: &str, side: &str, amount: u64, limit: (u64, u64), at_least: Option<u64>| json!({ "market": 1, "mode": mode, "side": side, "amount": amount.to_string(), "limitQuote": limit.0.to_string(), "limitBase": limit.1.to_string(), "kind": "STANDARD", "atLeast": at_least.map(|a| a.to_string()) });
    let moved = |token: u32, amount: u64, from: &str, to: &str| json!({ "market": 1, "token": token, "amount": amount.to_string(), "from": from, "to": to });
    let held = host
        .chain
        .model
        .ledger
        .balance(&Address::margin("alice", 1), QUOTE);
    let spot = host
        .chain
        .model
        .ledger
        .balance(&Address::spot("alice"), BASE);
    for (name, file, variables) in [
        ("orders-margin", "orders", json!({ "market": null })),
        (
            "history-margin",
            "history",
            json!({ "market": null, "what": null, "order": null, "last": 50, "before": null }),
        ),
        // A sale above the market: all of it waits, and its loan is taken at the posting.
        (
            "quote-margin-rests",
            "quote",
            quote("MARGIN", "SELL", 400_000, (9, 4), None),
        ),
        // A sale at market: it borrows at the trade.
        (
            "quote-margin-takes",
            "quote",
            quote("MARGIN", "SELL", 600_000, (1, 1_000), Some(0)),
        ),
        // A purchase at market of the token owed: it pays the loan down.
        (
            "quote-margin-repays",
            "quote",
            quote("MARGIN", "BUY", 300_000, (1_000, 1), Some(0)),
        ),
        // A purchase at market of more than is owed: the loan is paid back whole.
        (
            "quote-margin-clears",
            "quote",
            quote("MARGIN", "BUY", 30_000_000, (1_000, 1), Some(0)),
        ),
        // Refused: a loan at the posting of more than the collateral carries; a price off the grid; a
        // loan of the market's other token.
        (
            "quote-under-opening",
            "quote",
            quote("MARGIN", "SELL", 30_000_000, (9, 4), None),
        ),
        (
            "quote-off-grid",
            "quote",
            quote("MARGIN", "SELL", 400_000, (2_201, 1_000), None),
        ),
        (
            "quote-owes-other",
            "quote",
            quote("MARGIN", "BUY", 30_000_000, (7, 4), None),
        ),
        // Moves: the token owed coming in pays the loan; out to the person's own balance; all of the
        // collateral out; more than the account holds.
        (
            "move-in-repays",
            "margin-move",
            moved(BASE, 400_000, "SPOT", "MARGIN"),
        ),
        (
            "move-to-wallet",
            "margin-move",
            moved(QUOTE, 500_000, "MARGIN", "WALLET"),
        ),
        (
            "move-in-use",
            "margin-move",
            moved(QUOTE, held, "MARGIN", "SPOT"),
        ),
        (
            "move-insufficient",
            "margin-move",
            moved(QUOTE, held + 1, "MARGIN", "WALLET"),
        ),
        // More of the token owed than the exchange balance holds: from that balance it is refused; from
        // the wallet the amount is taken to arrive, and the move pays the loan.
        (
            "move-over-spot",
            "margin-move",
            moved(BASE, spot + 400_000, "SPOT", "MARGIN"),
        ),
        (
            "move-from-wallet",
            "margin-move",
            moved(BASE, spot + 400_000, "WALLET", "MARGIN"),
        ),
    ] {
        fixture.insert(name.into(), answer_of(&mut host, file, variables));
    }
    // A loan under the least one action may make (an account with collateral and no loan), and margin
    // where it is not open (the chain of the first play).
    let mut small = margin_world();
    let _held = small.watch(positions.request(&json!({ "market": null }).to_string()));
    sent(
        &mut small,
        "to_margin",
        psio::to_pssz(&(1u32, QUOTE, 20_000_000u64)),
    );
    fixture.insert(
        "quote-too-small".into(),
        answer_of(
            &mut small,
            "quote",
            quote("MARGIN", "SELL", 5_000, (1, 1_000), Some(0)),
        ),
    );
    // NO AMOUNT PASSES. A world where an order's own size stands in the way of a small loan (the least loan is
    // one atom; a market order hands over 10,000 atoms at the least) and an account with collateral for less
    // than the smallest order: the refusal offers no most and says that smallest order, of a limit sale and
    // of a market purchase. Then the least loan is set over the smallest order: none passes still, and it is
    // the loan that refuses the smallest order, so no smallest order is said.
    let mut tiny = margin_world();
    let _held = tiny.watch(positions.request(&json!({ "market": null }).to_string()));
    let least_loan = |host: &mut Host, atoms: u32| {
        let mut params = host.chain.model.s2.markets[&1].params;
        params.pos.min_borrow = atoms;
        host.act("ex", Action::Two(Action2::SetParams { market: 1, params }))
            .unwrap();
        host.block();
    };
    least_loan(&mut tiny, 1);
    tiny.act("ex", Action::SetMinTake { n: 10_000 }).unwrap();
    tiny.block();
    sent(&mut tiny, "to_margin", psio::to_pssz(&(1u32, QUOTE, 10u64)));
    let none_passes = answer_of(
        &mut tiny,
        "quote",
        quote("MARGIN", "SELL", 1_000_000, (9, 4), None),
    );
    let smallest = none_passes["data"]["quote"]["refusal"]["leastOrder"]
        .as_u64()
        .unwrap_or(0);
    fixture.insert("quote-least-order".into(), none_passes);
    fixture.insert(
        "quote-least-order-buy".into(),
        answer_of(
            &mut tiny,
            "quote",
            quote("MARGIN", "BUY", 1_000_000, (1_000, 1), Some(0)),
        ),
    );
    least_loan(&mut tiny, smallest as u32 + 1);
    fixture.insert(
        "quote-small-collateral".into(),
        answer_of(
            &mut tiny,
            "quote",
            quote("MARGIN", "SELL", 1_000_000, (9, 4), None),
        ),
    );
    // A FORCED COVER: the model's play (a), long. alice moves her own quote token in and buys the base token at
    // market on a loan (the quote before the press says the forced-cover price the order leaves; her position
    // after it says the price, the same a day on and when interest alone brings it); carol then sells into the
    // pool hour by hour, as the play has it, until a first part of alice's collateral is sold for her loan. Her
    // position and her history after it (the cover's line, with its charge in the token sold), and a purchase
    // right after: the trade back pays more than the fee, and the quote says so.
    let mut covered = cover_world();
    let _held = covered.watch(positions.request(&json!({ "market": null }).to_string()));
    let steps = &play_streams()
        .iter()
        .find(|p| p.0 == "long")
        .expect("the play")
        .2;
    let (StreamOp::Put(_, 1, own), StreamOp::Buy(_, bought)) = (steps[0], steps[1]) else {
        panic!("the play begins with her own quote token and her purchase on loan")
    };
    sent(
        &mut covered,
        "to_margin",
        psio::to_pssz(&(1u32, QUOTE, own)),
    );
    for (name, file, variables) in [
        (
            "markets-cover",
            "markets",
            json!({ "first": 100, "after": null }),
        ),
        (
            "margin-market-cover",
            "margin-market",
            json!({ "market": 1 }),
        ),
        (
            "quote-cover-price",
            "quote",
            quote("MARGIN", "BUY", bought, (1_000, 1), Some(0)),
        ),
    ] {
        fixture.insert(name.into(), answer_of(&mut covered, file, variables));
    }
    sent(&mut covered, "take", margin_take("BUY", bought));
    fixture.insert(
        "positions-cover-price".into(),
        answer_of(&mut covered, "positions", json!({ "market": 1 })),
    );
    let units = |host: &Host| {
        host.chain
            .model
            .s2
            .margin
            .positions
            .get(&("alice".to_string(), 1))
            .map(|p| p.units)
    };
    let opened = units(&covered).expect("she owes");
    for step in &steps[2..] {
        match *step {
            StreamOp::Wait(seconds) => {
                covered.block_after(seconds);
                continue;
            }
            StreamOp::Take(_, false, base) => {
                covered.act("carol", take(1, 1, base, 1, 1_000)).unwrap()
            }
            other => panic!("the play goes on with hourly sales: {other:?}"),
        };
        if units(&covered).is_none_or(|now| now < opened) {
            break;
        }
    }
    assert!(
        units(&covered).is_none_or(|now| now < opened),
        "the play covers her"
    );
    covered.block();
    for (name, file, variables) in [
        ("positions-covered", "positions", json!({ "market": 1 })),
        (
            "trades-cover",
            "trades",
            json!({ "market": 1, "last": 50, "before": null }),
        ),
        (
            "markets-covered",
            "markets",
            json!({ "first": 100, "after": null }),
        ),
        (
            "history-cover",
            "history",
            json!({ "market": null, "what": null, "order": null, "last": 50, "before": null }),
        ),
        (
            "quote-after-cover",
            "quote",
            quote("SPOT", "BUY", bought / 100, (1_000, 1), Some(0)),
        ),
    ] {
        fixture.insert(name.into(), answer_of(&mut covered, file, variables));
    }
    let mut closed = Host::with_market();
    fixture.insert(
        "margin-market-closed".into(),
        answer_of(&mut closed, "margin-market", json!({ "market": 1 })),
    );
    fixture.insert(
        "quote-not-open".into(),
        answer_of(
            &mut closed,
            "quote",
            quote("MARGIN", "SELL", 1_000_000, (9, 4), None),
        ),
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
