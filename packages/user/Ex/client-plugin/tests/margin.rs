//! MARGIN, part 2, as the plugin says it: what a person owes, their
//! collateral, the interest, the order that borrows at its posting, and
//! the quote before a press. The chain is the mock, which plays the model;
//! every figure a view is told is held here to what the CHAIN then does
//! (the same action on a copy of it), never to the plugin's own working.

mod common;
use common::*;
use ex_client_plugin::api::{refusal, state, OrderInput as Order, RatioInput, Receipt};
use ex_client_plugin::picture::{Base, Ev, Mine, Open, Picture};
use ex_client_plugin::wire;
use ex_mock_backends::ex::Sent;
use ex_model::cover::{forced_cover, CoverEvent, LineOf};
use ex_model::margin;
use ex_model::math::Px;
use ex_model::params::bit;
use ex_model::scenarios2::{play_streams, StreamOp, BTC, PLAY_WORLD, USD};
use ex_model::stage2::{Action2, Event2};
use ex_model::{Event, Outcome};
use serde_json::{json, Value};

/// Every part the exchange has, open: margin and the protections.
const ALL: u32 = 3;

const LIST: &str = "{ markets { id } }";
const POSITION: &str = "{ positions(market: 1) { market held { base quote } inOrders { base quote } claimable { base quote } owes { token amount collateralToken collateral ratePpm interestDay at { base quote } inADay { base quote } dueAt holds level borrowed cost entry { quote base } asOf details { step units counted } } } }";
const POSITIONS: &str = "{ positions { market owes { token amount } held { base quote } } }";
const MARGIN_MARKET: &str = "{ marginMarket(market: 1) { market open openMarginPpm base { token borrowed ratePpm minBorrow } quote { token borrowed ratePpm minBorrow } asOf } }";
const ORDERS: &str =
    "{ orders(market: 1) { id side kind mode remaining claimable cancelRepays claimRepays } }";

const HISTORY: &str = "{ history(last: 100) { what market side order token amount incoming base quote fee mode borrowed repaid interest loanToken to time } historyState { behind failed } }";

/// The history as a view shows it: the newest answer, kept while no other comes.
struct Shown {
    query: Query,
    said: Value,
}

impl Shown {
    fn open(host: &mut Host) -> Shown {
        let query = host.open(HISTORY);
        let said = host.latest(&query);
        Shown { query, said }
    }

    /// The lines, newest first; the history is not behind.
    fn now(&mut self, host: &mut Host) -> Vec<Value> {
        if let Some((_, _, answer)) = host.answers(&self.query).pop() {
            self.said = answer["data"].clone();
        }
        assert_eq!(
            self.said["historyState"],
            json!({ "behind": false, "failed": null }),
            "{}",
            self.said
        );
        self.said["history"].as_array().expect("lines").clone()
    }
}

/// One market (1: BASE/QUOTE, 0.1%) of 100,000,000 base and 200,000,000
/// quote atoms, made by carol on a chain whose open parts are `bits`.
fn world(bits: u32) -> Host {
    let mut host = Host::start();
    if bits != 0 {
        host.act("ex", Action::Two(Action2::SetOpen { bits }))
            .unwrap();
    }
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

fn n(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

fn pair(v: &Value) -> (u64, u64) {
    (n(&v["base"]), n(&v["quote"]))
}

/// The quote a form is given as it is typed: `at_least` none, a limit order.
fn quote(
    host: &mut Host,
    mode: &str,
    side: &str,
    amount: u64,
    limit: (u64, u64),
    at_least: Option<u64>,
) -> Value {
    let at_least = at_least.map_or("null".to_string(), |a| a.to_string());
    host.now(&format!(
        "{{ quote(market: 1, mode: \"{mode}\", side: \"{side}\", amount: {amount}, limitQuote: {}, limitBase: {}, atLeast: {at_least}) {{ base quote fee atMost rests returned minimum leastTake refused surcharge refusal {{ kind token more most mostBorrow least leastOrder below {{ m x }} above {{ m x }} }} margin {{ uses borrows borrowsNow repays heldAfter {{ base quote }} owesToken owesAfter collateralAfter interestDayAfter holdsAfter levelAfter atAfter {{ base quote }} inADayAfter {{ base quote }} }} }} }}",
        limit.0, limit.1
    ))["quote"]
        .clone()
}

fn move_quote(host: &mut Host, token: u32, amount: u64, from: &str, to: &str) -> Value {
    host.now(&format!(
        "{{ marginMove(market: 1, token: {token}, amount: {amount}, from: \"{from}\", to: \"{to}\") {{ repays heldAfter {{ base quote }} owesAfter holdsAfter levelAfter most refused refusal {{ kind token most leastOrder }} }} }}"
    ))["marginMove"]
        .clone()
}

fn order(mode: &str, side: &str, amount: u64, limit: (u64, u64)) -> Vec<u8> {
    psio::to_pssz(&(Order {
        market: 1,
        mode: mode.into(),
        side: side.into(),
        amount,
        limit: RatioInput {
            quote: limit.0,
            base: limit.1,
        },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    },))
}

/// A market order's intent: any price.
fn take_body(mode: Option<&str>, side: &str, amount: u64) -> Vec<u8> {
    let worst = if side == "SELL" {
        (1, 1_000)
    } else {
        (1_000, 1)
    };
    psio::to_pssz(&(
        1u32,
        side.to_string(),
        amount,
        RatioInput {
            quote: worst.0,
            base: worst.1,
        },
        0u64,
        mode.map(str::to_string),
    ))
}

fn moved(host: &mut Host, method: &str, token: u32, amount: u64) -> Receipt {
    host.intent(method, psio::to_pssz(&(1u32, token, amount)))
}

/// The model's action of a market order from the margin account.
fn margin_take(side: u8, amount: u64) -> Action {
    Action::Take {
        market: 1,
        mode: 1,
        side,
        amount,
        worst_price: if side == 1 {
            Ratio {
                quote: 1,
                base: 1_000,
            }
        } else {
            Ratio {
                quote: 1_000,
                base: 1,
            }
        },
        at_least: 0,
    }
}

fn margin_order(side: u8, amount: u64, limit: (u64, u64)) -> Action {
    Action::PlaceLimit(OrderInput {
        market: 1,
        mode: 1,
        side,
        amount,
        limit: Ratio {
            quote: limit.0,
            base: limit.1,
        },
        kind: 0,
    })
}

/// The chain as it would be if its open block had THE TIME THE PICTURE IS
/// OF (the time of the newest event the plugin heard of market 1): what a
/// view is told is as of that time. (A press lands in a later block, and
/// the interest of the seconds between is charged before it: by then a
/// figure can be an atom another. `asOf` says of when it is.)
fn chain_as_pictured(host: &Host) -> MockEx {
    let mut chain = host.chain.clone();
    let held = ex_client_plugin::held();
    let pictured = held.open.get(&1).expect("market 1 is open").chain_time;
    assert!(pictured <= chain.time);
    chain.time = pictured;
    chain
}

/// What the CHAIN would do with an action at the time the picture is of: on a copy of it.
fn chain_would(host: &Host, who: &str, action: &Action) -> Result<Outcome, String> {
    chain_as_pictured(host).act(who, action)
}

fn row(host: &Host, who: &str, token: u32) -> u64 {
    host.chain
        .model
        .ledger
        .balance(&Address::margin(who, 1), token)
}

fn position(host: &Host, who: &str) -> Option<margin::Position> {
    host.chain
        .model
        .s2
        .margin
        .positions
        .get(&(who.to_string(), 1))
        .cloned()
}

/// What `who` owes on a chain, atoms: the model's own figure, of the loan
/// as it truly is now (the model's own read of it, which says it brought
/// to date whatever forced covers its group has had since it was written).
fn owed_on(chain: &MockEx, who: &str) -> u64 {
    let now = chain.model.position(who, 1).expect("a loan");
    let d = &chain.model.s2.margin.debts[&(1, now.token)];
    margin::owed(now.units, d.sd, d.shares)
}

/// `who`'s margin account (base, quote) as it truly is now: its two rows,
/// less what the row of the collateral has yet to hand the pool for a
/// forced cover (the model's own read says it; nothing where none waits).
fn account(host: &Host, who: &str) -> (u64, u64) {
    let (mut base, mut quote) = (row(host, who, BASE), row(host, who, QUOTE));
    if let Some(now) = host.chain.model.position(who, 1) {
        if now.token == BASE {
            quote -= now.owes;
        } else {
            base -= now.owes;
        }
    }
    (base, quote)
}

fn owed(host: &Host, who: &str) -> u64 {
    owed_on(&host.chain, who)
}

/// What an action paid back and borrowed, by its own transfers.
fn lent(out: &Outcome) -> (u64, u64) {
    let sum = |what: &str| -> u64 {
        out.transfers
            .iter()
            .filter(|t| t.data.w == what)
            .map(|t| t.amount)
            .sum()
    };
    (
        sum(margin::transfer::BORROW.0),
        sum(margin::transfer::REPAY.0),
    )
}

/// A fresh read of everything the plugin holds of `who`, by the plugin's
/// own queries, as of the block finished last.
fn fresh(host: &Host, who: &str, chain_time: u32) -> Picture {
    let mut chain = host.chain.clone();
    // (The turn of the day goes by the newest chain time the plugin heard.)
    if chain_time > 0 {
        chain.time = chain_time;
    }
    let block = chain.head();
    let base: Base = wire::base(chain.answer(None, &wire::base_query()).as_bytes(), block).unwrap();
    let open: Open = wire::open(
        chain.answer(None, &wire::open_query(1, 100)).as_bytes(),
        block,
    )
    .unwrap()
    .unwrap();
    let (mine, _): (Mine, _) = wire::mine(
        chain
            .answer(Some(who), &wire::mine_query(number(who)))
            .as_bytes(),
        block,
        number(who),
    )
    .unwrap();
    Picture {
        base: Some(base),
        open: [(1, open)].into(),
        mine: Some(mine),
    }
}

/// The block ends; what the plugin holds is what a reload would read.
fn block_and_compare(host: &mut Host, seconds: u32, at: &str) {
    host.block_after(seconds);
    let held = ex_client_plugin::held();
    if let Err(why) = agrees(&held, &fresh(host, "alice", held.chain_time())) {
        panic!("{at}: {why}");
    }
}

/// THE PICTURE FOLDED EVENT BY EVENT IS THE PICTURE A RELOAD READS, over a
/// stream of the mock in which every stage 2 event the plugin folds is
/// sent: the clock (8), the surcharge pots (9), the person's own position
/// (10, also the one that says nothing is owed any more), the debts (11),
/// the parameters (16) and the open parts (17); with another person's
/// loans in the same market throughout.
#[test]
fn the_picture_folded_event_by_event_is_the_picture_a_reload_reads() {
    // (The market is made while margin is closed: its debt rows come with the first step of its clock
    // once margin is open.)
    let mut host = world(bit::BAND);
    let views: Vec<Query> = [LIST, POSITION, MARGIN_MARKET, ORDERS]
        .iter()
        .map(|text| host.open(text))
        .collect();
    block_and_compare(&mut host, 1, "the views are open");
    let said = host.latest(&views[2]);
    assert_eq!(said["marginMarket"]["open"], false, "{said}");
    host.act(
        "ex",
        Action::Two(Action2::SetOpen {
            bits: bit::BAND | bit::MARGIN,
        }),
    )
    .unwrap();
    block_and_compare(&mut host, 1, "margin is opened");
    let said = host.latest(&views[2]);
    assert_eq!(said["marginMarket"]["open"], true, "{said}");

    // Collateral in, and a short sale from the margin account: a loan.
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    block_and_compare(&mut host, 30, "collateral moved in");
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    block_and_compare(&mut host, 30, "a short sale on margin");
    assert!(position(&host, "alice").is_some());

    // Another person borrows in the same market: the debt is everybody's to hear, the position theirs alone.
    host.act(
        "bob",
        Action::ToMargin {
            market: 1,
            token: QUOTE,
            amount: 30_000_000,
        },
    )
    .unwrap();
    host.act("bob", margin_take(1, 2_000_000)).unwrap();
    block_and_compare(&mut host, 3_600 * 5, "another person's loan");

    // Hours on, anybody's action steps the market's clock: interest is charged.
    host.act("bob", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    block_and_compare(&mut host, 60, "the clock's step, hours on");

    // A large spot trade away from the average pays the surcharge into the market's pot.
    let out = host.act("carol", take(1, 0, 4_000_000, 1_000, 1)).unwrap();
    assert!(
        out.more.take.is_some_and(|t| t.surcharge > 0),
        "this play has a surcharge to fold"
    );
    block_and_compare(&mut host, 60, "a trade that pays the surcharge");

    // A margin order that rests: it borrows at its posting.
    assert_eq!(
        host.intent("place_limit", order("MARGIN", "SELL", 500_000, (9, 4)))
            .state,
        state::APPLIED
    );
    block_and_compare(&mut host, 60, "a margin order rests");
    let resting: Vec<u64> = host
        .chain
        .model
        .orders
        .iter()
        .filter(|(_, o)| o.owner == "alice")
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(resting.len(), 1);

    // Somebody buys into it; its proceeds are claimed into the margin account; the rest is cancelled, and
    // what comes back pays the loan down.
    host.act("carol", take(1, 0, 6_000_000, 1_000, 1)).unwrap();
    block_and_compare(&mut host, 60, "the margin order is filled in part or whole");
    let _ = host.intent("claim", psio::to_pssz(&(resting[0],)));
    block_and_compare(&mut host, 60, "its proceeds are claimed");
    let _ = host.intent("cancel", psio::to_pssz(&(resting[0],)));
    block_and_compare(&mut host, 60, "it is cancelled");

    // The parameters of the market change (part 3's two among them), and the open parts.
    let mut params = host.chain.model.s2.markets[&1].params;
    params.pos.min_borrow = 20_000;
    (params.cover.cover_min, params.cover.chase_window) = (20_001, 601);
    host.act("ex", Action::Two(Action2::SetParams { market: 1, params }))
        .unwrap();
    block_and_compare(&mut host, 60, "the market's parameters");

    // (Somebody sells the price back to its average: a purchase is then not cut short by the pool's
    // protection.)
    host.act("carol", take(1, 1, 9_000_000, 1, 1_000)).unwrap();
    block_and_compare(&mut host, 3_600, "the price comes back");
    // The loan is paid back whole by a purchase from the margin account: nothing is owed any more.
    let owes = owed(&host, "alice");
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "BUY", owes + owes / 50))
            .state,
        state::APPLIED,
        "{:?}",
        host.refused.last()
    );
    block_and_compare(&mut host, 60, "the loan is paid back");
    assert!(
        position(&host, "alice").is_none(),
        "the chain: nothing is owed"
    );
    let said = host.latest(&views[1]);
    assert!(said["positions"][0]["owes"].is_null(), "{said}");

    // What is left goes out again: to the exchange balance, and to the person's own.
    assert_eq!(
        moved(&mut host, "to_spot", QUOTE, 1_000_000).state,
        state::APPLIED
    );
    assert_eq!(
        moved(&mut host, "withdraw_margin", QUOTE, 2_000_000).state,
        state::APPLIED
    );
    block_and_compare(&mut host, 60, "funds moved out");

    host.act("ex", Action::Two(Action2::SetOpen { bits: ALL }))
        .unwrap();
    block_and_compare(&mut host, 60, "one more part is opened");
}

/// Event 10 is sent to its account alone. One that names ANOTHER account
/// is not folded into the person's own, whoever hands it over; their own
/// is.
#[test]
fn another_persons_position_is_not_folded_into_mine() {
    let mut host = world(ALL);
    let view = host.open(POSITIONS);
    host.block();
    for who in ["alice", "bob"] {
        host.act(
            who,
            Action::ToMargin {
                market: 1,
                token: QUOTE,
                amount: 30_000_000,
            },
        )
        .unwrap();
    }
    host.block();
    // Bob borrows. What the node sends BOB of that block, handed to alice's part of the picture:
    let block = host.chain.block;
    host.act("bob", margin_take(1, 2_000_000)).unwrap();
    let mut mine = ex_client_plugin::held().mine.expect("alice's part");
    let mut tenth = 0;
    for body in host.chain.events(block, Some("bob")) {
        if let Some(e) = wire::event(&body, number("ex")) {
            tenth += matches!(e, Ev::PositionChanged { .. }) as u32;
            mine.apply(block, &e);
        }
    }
    assert_eq!(tenth, 1, "bob's own event was among them");
    assert!(mine.owes.is_empty(), "{:?}", mine.owes);
    // And through the node as it is: alice hears nothing of it, and owes nothing.
    host.block();
    let said = host.latest(&view);
    assert_eq!(
        said["positions"].as_array().map(Vec::len),
        Some(1),
        "{said}"
    );
    assert!(said["positions"][0]["owes"].is_null(), "{said}");
    // Her own loan is hers: by her own event.
    host.act("alice", margin_take(1, 1_000_000)).unwrap();
    host.block();
    let said = host.latest(&view);
    assert_eq!(
        n(&said["positions"][0]["owes"]["amount"]),
        owed(&host, "alice"),
        "{said}"
    );
    assert_ne!(owed(&host, "alice"), owed(&host, "bob"));
}

/// WHAT IS OWED HAS THE INTEREST IN IT, as of the chain's time the figure
/// is of; the collateral is the wallet's figure of the margin account; the
/// forced-cover line is the model's function on the chain's rows.
#[test]
fn what_is_owed_has_the_interest_in_it_as_of_the_chains_time() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    let market = host.open(MARGIN_MARKET);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    host.block();
    let said = host.latest(&view)["positions"][0].clone();
    assert_eq!(pair(&said["held"]), (0, 20_000_000), "{said}");
    assert!(said["owes"].is_null(), "{said}");
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    let at = host.chain.time;
    host.block();
    let p = position(&host, "alice").expect("a loan");
    let said = host.latest(&view)["positions"][0].clone();
    let owes = &said["owes"];
    assert_eq!(n(&owes["token"]), BASE as u64, "{said}");
    assert_eq!(n(&owes["amount"]), owed(&host, "alice"), "{said}");
    assert_eq!(n(&owes["borrowed"]), p.principal, "{said}");
    assert_eq!(n(&owes["cost"]), p.cost, "{said}");
    assert_eq!(
        (n(&owes["entry"]["quote"]), n(&owes["entry"]["base"])),
        (p.cost, p.principal),
        "{said}"
    );
    assert_eq!(n(&owes["collateralToken"]), QUOTE as u64, "{said}");
    assert_eq!(n(&owes["collateral"]), row(&host, "alice", QUOTE), "{said}");
    assert_eq!(
        pair(&said["held"]),
        (row(&host, "alice", BASE), row(&host, "alice", QUOTE)),
        "{said}"
    );
    assert_eq!(
        n(&owes["ratePpm"]),
        50_000,
        "the rate a market starts at: {said}"
    );
    assert_eq!(n(&owes["asOf"]), at as u64, "{said}");
    assert_eq!(owes["holds"], true, "{said}");
    // The forced-cover price, the same a day on and when interest alone brings it: the model's function on
    // the chain's own rows (here of a loan of the base token).
    assert_eq!(said_line(owes), chains_line(&host, "alice"), "{said}");
    let day = n(&owes["interestDay"]);
    assert!(day > 0, "{said}");
    let before = n(&owes["amount"]);
    let m = host.latest(&market)["marginMarket"].clone();
    assert_eq!(
        (m["open"].as_bool(), n(&m["openMarginPpm"])),
        (Some(true), 1_250_000),
        "{m}"
    );
    assert_eq!(n(&m["base"]["borrowed"]), before, "one borrower: {m}");
    assert_eq!(n(&m["base"]["minBorrow"]), 10_000, "{m}");
    assert_eq!(n(&m["quote"]["borrowed"]), 0, "{m}");

    // Ten days on nothing has happened in the market: the figures stand still, and say of when they are.
    host.block_after(10 * 86_400);
    host.block();
    let still = host.latest(&view)["positions"][0]["owes"].clone();
    assert_eq!(
        (n(&still["amount"]), n(&still["asOf"])),
        (before, at as u64),
        "{still}"
    );
    // Somebody's action steps the market's clock: the interest of the ten days is charged, and is owed.
    host.act("bob", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    let stepped = host.chain.time;
    host.block();
    let said = host.latest(&view);
    let owes = said["positions"][0]["owes"].clone();
    let now = n(&owes["amount"]);
    assert_eq!(now, owed(&host, "alice"), "{owes}");
    assert_eq!(n(&owes["asOf"]), stepped as u64, "{owes}");
    assert_eq!(
        n(&owes["borrowed"]),
        p.principal,
        "what was borrowed has no interest in it: {owes}"
    );
    assert!(now > p.principal, "{owes}");
    // (Ten days at the rate that stood: ten times the day's figure, give or take the rounding of each.)
    assert!((now - before).abs_diff(10 * day) <= 11, "{owes} {day}");
    let m = host.latest(&market)["marginMarket"].clone();
    assert_eq!(
        (n(&m["base"]["borrowed"]), n(&m["asOf"])),
        (now, stepped as u64),
        "{m}"
    );
    // A RELOAD READS THE SAME: the module as new, the views opened again.
    host.sign_in("alice");
    let (view, market) = (host.open(POSITION), host.open(MARGIN_MARKET));
    assert_eq!(host.latest(&view), said);
    assert_eq!(host.latest(&market)["marginMarket"], m);
}

/// A MARGIN ORDER BORROWS AT ITS POSTING: the quote says, before the
/// press, what the order borrows while it waits, and the chain then lends
/// exactly that. What its cancel would pay back is said with the order.
#[test]
fn a_margin_order_borrows_at_its_posting_and_the_quote_says_so_before_the_press() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    let orders = host.open(ORDERS);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    host.block();
    // A sale above the market (at 2.25, a price of the coarse grid): all of it rests.
    let (amount, limit) = (2_000_000, (9, 4));
    let q = quote(&mut host, "MARGIN", "SELL", amount, limit, None);
    let would = chain_would(&host, "alice", &margin_order(1, amount, limit)).unwrap();
    let (borrowed, _) = lent(&would);
    assert!(q["refused"].is_null(), "{q}");
    assert_eq!(
        (n(&q["rests"]), n(&q["base"])),
        (amount, 0),
        "it rests whole: {q}"
    );
    assert_eq!(borrowed, amount, "the chain lends what rests");
    let m = &q["margin"];
    assert_eq!(
        (n(&m["borrows"]), m["borrowsNow"].as_bool(), n(&m["uses"])),
        (borrowed, Some(true), 0),
        "{q}"
    );
    assert_eq!(
        (n(&m["owesToken"]), n(&m["owesAfter"])),
        (BASE as u64, borrowed),
        "{q}"
    );
    assert_eq!(n(&m["collateralAfter"]), 20_000_000, "{q}");
    assert_eq!(pair(&m["heldAfter"]), (0, 20_000_000), "{q}");
    assert_eq!(m["holdsAfter"], true, "{q}");
    assert!(n(&m["interestDayAfter"]) > 0, "{q}");
    let after = (pair(&m["atAfter"]), pair(&m["inADayAfter"]));
    // The press.
    assert_eq!(
        host.intent("place_limit", order("MARGIN", "SELL", amount, limit))
            .state,
        state::APPLIED
    );
    host.block();
    let p = position(&host, "alice").expect("the loan was made at the posting");
    assert_eq!(p.principal, borrowed);
    let said = host.latest(&view)["positions"][0].clone();
    assert_eq!(n(&said["owes"]["borrowed"]), borrowed, "{said}");
    assert_eq!(pair(&said["inOrders"]), (amount, 0), "{said}");
    // The forced-cover price the quote said of the loan made at the posting is the one the loan then has.
    assert_eq!(
        (pair(&said["owes"]["at"]), pair(&said["owes"]["inADay"])),
        after,
        "{said}"
    );
    // The order says its mode, and what its cancel would pay back now.
    let row = host.latest(&orders)["orders"][0].clone();
    assert_eq!(
        (row["mode"].as_str(), row["kind"].as_str()),
        (Some("MARGIN"), Some("STANDARD")),
        "{row}"
    );
    let id = n(&row["id"]);
    let (_, repaid) = lent(&chain_would(&host, "alice", &Action::Cancel { order: id }).unwrap());
    assert!(repaid > 0);
    assert_eq!(n(&row["cancelRepays"]), repaid, "{row}");
    assert_eq!(n(&row["claimRepays"]), 0, "nothing of it is filled: {row}");
    // A spot order of the same person is no part of the margin account.
    assert_eq!(
        host.intent("place_limit", order("SPOT", "SELL", 300_000, (5, 2)))
            .state,
        state::APPLIED
    );
    host.block();
    let said = host.latest(&view)["positions"][0].clone();
    assert_eq!(pair(&said["inOrders"]), (amount, 0), "{said}");
    // And the margin order is no part of the exchange balance's orders.
    let balances = host.now("{ balances(tokens: [1]) { token { id } inOrders claimable } }");
    assert_eq!(
        n(&balances["balances"][0]["inOrders"]),
        300_000,
        "{balances}"
    );
    let rows = host.latest(&orders)["orders"].clone();
    let spot = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["mode"] == "SPOT")
        .unwrap_or_else(|| panic!("{rows}"));
    assert!(
        spot["cancelRepays"].is_null() && spot["claimRepays"].is_null(),
        "{rows}"
    );
}

/// ONE AND A QUARTER MUST HOLD AFTER THE MOVEMENT. An order whose loan the
/// collateral would not carry is refused before the press with figures:
/// the largest amount that passes (the chain takes it, and refuses one
/// atom more) and the collateral that is missing (with it in, the chain
/// takes the order; with one atom less, not). Collateral taken out is
/// held to the same: the most that can leave is said, and is so.
#[test]
fn one_and_a_quarter_is_held_after_the_movement_and_the_figures_are_the_chains() {
    let mut host = world(ALL);
    let _view = host.open(POSITION);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 300_000).state,
        state::APPLIED
    );
    host.block();
    let amount = 1_000_000;
    let q = quote(&mut host, "MARGIN", "SELL", amount, (1, 1_000), Some(0));
    assert_eq!(
        chain_would(&host, "alice", &margin_take(1, amount)).unwrap_err(),
        margin::text::UNDER_OPENING
    );
    assert_eq!(
        q["refused"].as_str(),
        Some(margin::text::UNDER_OPENING),
        "{q}"
    );
    let r = &q["refusal"];
    assert_eq!(r["kind"].as_str(), Some(refusal::UNDER_OPENING), "{q}");
    assert!(q["margin"].is_null(), "{q}");
    // The largest amount that passes.
    let most = n(&r["most"]);
    assert!(most > 0 && most < amount, "{q}");
    let passes = chain_would(&host, "alice", &margin_take(1, most)).unwrap();
    assert_eq!(n(&r["mostBorrow"]), lent(&passes).0, "{q}");
    assert_eq!(
        chain_would(&host, "alice", &margin_take(1, most + 1)).unwrap_err(),
        margin::text::UNDER_OPENING
    );
    // The collateral that is missing for the amount asked.
    let more = n(&r["more"]);
    assert_eq!(n(&r["token"]), QUOTE as u64, "{q}");
    let with = |extra: u64| {
        let mut chain = chain_as_pictured(&host);
        chain
            .act(
                "alice",
                &Action::ToMargin {
                    market: 1,
                    token: QUOTE,
                    amount: extra,
                },
            )
            .unwrap();
        chain.act("alice", &margin_take(1, amount)).map(|_| ())
    };
    assert_eq!(with(more), Ok(()), "{q}");
    assert_eq!(
        with(more - 1),
        Err(margin::text::UNDER_OPENING.to_string()),
        "{q}"
    );
    // The press of what passes; and the receipt of what does not says its kind.
    let receipt = host.intent("take", take_body(Some("MARGIN"), "SELL", amount));
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.refused.as_deref(),
            receipt.kind.as_deref()
        ),
        (
            state::REFUSED,
            Some(margin::text::UNDER_OPENING),
            Some(refusal::UNDER_OPENING)
        )
    );
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", most))
            .state,
        state::APPLIED
    );
    host.block();

    // The loan stands at the edge of its 1.25. The price moves against it: by the service's own test, on
    // the pool as it stands, it no longer holds, and the view says so.
    let view = host.open(POSITION);
    assert_eq!(host.latest(&view)["positions"][0]["owes"]["holds"], true);
    host.act("carol", take(1, 0, 3_000_000, 1_000, 1)).unwrap();
    host.block();
    let holds = {
        let model = &host.chain.model;
        let p = position(&host, "alice").unwrap();
        let (d, mk) = (&model.s2.margin.debts[&(1, BASE)], &model.markets[&1]);
        margin::opening_ok(
            d.shares,
            d.sd,
            model
                .s2
                .margin
                .ratio(1, BASE, p.step, ex_model::Faults::NONE),
            margin::Pool {
                xd: mk.x,
                xc: mk.y,
                k: mk.k,
            },
            mk.fee_ppm,
            &model.s2.markets[&1].params.pos,
            ex_model::Faults::NONE,
        )
    };
    assert!(!holds, "this play moves the price far enough");
    assert_eq!(host.latest(&view)["positions"][0]["owes"]["holds"], false);
    host.act("carol", take(1, 1, 3_000_000, 1, 1_000)).unwrap();
    host.block();

    // Collateral out: the most that can leave now, by the chain's own test after the move.
    let held = row(&host, "alice", QUOTE);
    let out = |amount: u64| Action::ToSpot {
        market: 1,
        token: QUOTE,
        amount,
    };
    let all = move_quote(&mut host, QUOTE, held, "MARGIN", "SPOT");
    assert_eq!(
        chain_would(&host, "alice", &out(held)).unwrap_err(),
        margin::text::IN_USE
    );
    assert_eq!(
        (
            all["refused"].as_str(),
            all["refusal"]["kind"].as_str(),
            all["holdsAfter"].as_bool()
        ),
        (
            Some(margin::text::IN_USE),
            Some(refusal::COLLATERAL_IN_USE),
            Some(true)
        ),
        "{all}"
    );
    let most = n(&all["most"]);
    assert_eq!(n(&all["refusal"]["most"]), most, "{all}");
    // (A move is no order: its refusal says no smallest order.)
    assert!(all["refusal"]["leastOrder"].is_null(), "{all}");
    assert!(most < held, "{all}");
    if most > 0 {
        assert!(chain_would(&host, "alice", &out(most)).is_ok(), "{all}");
    }
    assert_eq!(
        chain_would(&host, "alice", &out(most + 1)).unwrap_err(),
        margin::text::IN_USE,
        "{all}"
    );
    // Funds of the token owed that come in pay the loan first: said before the press, and so.
    let owes = owed(&host, "alice");
    let pays = move_quote(&mut host, BASE, 400_000, "SPOT", "MARGIN");
    let would = chain_would(
        &host,
        "alice",
        &Action::ToMargin {
            market: 1,
            token: BASE,
            amount: 400_000,
        },
    )
    .unwrap();
    assert!(pays["refused"].is_null(), "{pays}");
    assert_eq!(n(&pays["repays"]), lent(&would).1, "{pays}");
    assert!(n(&pays["repays"]) > 399_000, "{pays}");
    assert!(n(&pays["owesAfter"]) < owes, "{pays}");
    // FROM THE WALLET, more than her exchange balance holds: the amount is taken to arrive (what the
    // wallet holds is the wallet's to say, at its own question), and the figures are the chain's own
    // for that deposit: a copy of the chain on which the amount has arrived. From her exchange balance
    // the same amount is refused, and the most that can go from there is what it holds.
    let spot = host
        .chain
        .model
        .ledger
        .balance(&Address::spot("alice"), BASE);
    let (more, over) = (300_000, spot + 300_000);
    let short = move_quote(&mut host, BASE, over, "SPOT", "MARGIN");
    assert_eq!(
        (
            short["refused"].as_str(),
            n(&short["most"]),
            n(&short["repays"])
        ),
        (Some("insufficient funds"), spot, 0),
        "{short}"
    );
    let arrives = move_quote(&mut host, BASE, over, "WALLET", "MARGIN");
    let mut funded = chain_as_pictured(&host);
    funded
        .model
        .ledger
        .issue(&Address::spot("alice"), BASE, more, terms::SPOT)
        .unwrap();
    let would = funded
        .act(
            "alice",
            &Action::ToMargin {
                market: 1,
                token: BASE,
                amount: over,
            },
        )
        .unwrap();
    assert!(
        lent(&would).1 > 0
            && !funded
                .model
                .s2
                .margin
                .positions
                .contains_key(&("alice".to_string(), 1)),
        "this play pays the whole loan with it"
    );
    assert!(arrives["refused"].is_null(), "{arrives}");
    assert_eq!(n(&arrives["repays"]), lent(&would).1, "{arrives}");
    assert_eq!(n(&arrives["owesAfter"]), 0, "{arrives}");
    assert_eq!(
        pair(&arrives["heldAfter"]),
        (
            funded
                .model
                .ledger
                .balance(&Address::margin("alice", 1), BASE),
            funded
                .model
                .ledger
                .balance(&Address::margin("alice", 1), QUOTE)
        ),
        "{arrives}"
    );
    no_level(
        &arrives["levelAfter"],
        &arrives["holdsAfter"],
        &funded,
        "all paid from the wallet",
    );
    // (the wallet's figure is the wallet's: the plugin says no most for it)
    assert!(arrives["most"].is_null(), "{arrives}");
    // A pair of places that is no move of a margin account is refused, whatever the amount.
    for (from, to) in [
        ("WALLET", "SPOT"),
        ("SPOT", "WALLET"),
        ("MARGIN", "MARGIN"),
        ("WALLET", "WALLET"),
    ] {
        let none = move_quote(&mut host, BASE, 1, from, to);
        assert_eq!(
            none["refused"].as_str(),
            Some("bad target"),
            "{from} to {to}: {none}"
        );
    }
    let receipt = moved(&mut host, "to_spot", QUOTE, held);
    assert_eq!(
        (receipt.state.as_str(), receipt.kind.as_deref()),
        (state::REFUSED, Some(refusal::COLLATERAL_IN_USE))
    );
}

/// The reserves and the product of market 1's pool on a chain: what the service's test reads.
fn pool(chain: &MockEx) -> (u64, u64, u128) {
    let m = &chain.model.markets[&1];
    (m.x, m.y, m.k)
}

/// THE CHAIN'S OWN OPENING TEST of alice's loan in market 1 as the chain has it filed, against the pool
/// `pool`, with `figure` in the 1.25's place. None: she owes nothing there.
fn chains_test(chain: &MockEx, pool: (u64, u64, u128), figure: u32) -> Option<bool> {
    let model = &chain.model;
    let p = model.s2.margin.positions.get(&("alice".to_string(), 1))?;
    let (d, mk) = (&model.s2.margin.debts[&(1, p.token)], &model.markets[&1]);
    let (xd, xc) = if p.token == mk.base {
        (pool.0, pool.1)
    } else {
        (pool.1, pool.0)
    };
    let pos = margin::PositionParams {
        open_margin_ppm: figure,
        ..model.s2.markets[&1].params.pos
    };
    Some(margin::opening_ok(
        d.shares,
        d.sd,
        model
            .s2
            .margin
            .ratio(1, p.token, p.step, ex_model::Faults::NONE),
        margin::Pool { xd, xc, k: pool.2 },
        mk.fee_ppm,
        &pos,
        ex_model::Faults::NONE,
    ))
}

/// The market's figure for a loan (the 1.25), as the chain has it.
fn figure(chain: &MockEx) -> u32 {
    chain.model.s2.markets[&1].params.pos.open_margin_ppm
}

/// THE LEVEL A VIEW IS TOLD IS THE CHAIN'S: with it in the 1.25's place the chain's own test of her
/// position holds, and with one millionth more it does not (4,294,967,295 is the largest figure the test
/// takes: it stands for that and anything over); and `holds` is the level being at or over the market's own
/// figure. What was said.
fn level_is(level: &Value, holds: &Value, chain: &MockEx, pool: (u64, u64, u128), of: &str) -> u32 {
    let test = |figure: u32| {
        chains_test(chain, pool, figure).unwrap_or_else(|| panic!("{of}: in this play she owes"))
    };
    let said = u32::try_from(n(level)).unwrap_or_else(|_| panic!("{of}: {level}"));
    assert!(
        test(said),
        "{of}: the chain's test does not hold at the level said, {said}"
    );
    assert!(
        said == u32::MAX || !test(said + 1),
        "{of}: the chain's test still holds over the level said, {said}"
    );
    assert_eq!(
        holds.as_bool(),
        Some(said >= figure(chain)),
        "{of}: the level said is {said}"
    );
    said
}

/// NOTHING IS OWED on that chain: no level is said, and it holds.
fn no_level(level: &Value, holds: &Value, chain: &MockEx, of: &str) {
    let owes = chain
        .model
        .s2
        .margin
        .positions
        .get(&("alice".to_string(), 1));
    assert!(owes.is_none(), "{of}: in this play she owes nothing");
    assert_eq!(
        (level, holds.as_bool()),
        (&Value::Null, Some(true)),
        "{of}: nothing is owed"
    );
}

/// THE MARGIN LEVEL AS A FIGURE, where a view was told only that 1.25 holds: on what is owed, on a margin
/// order's quote and on a move's quote (after the action). It is the service's own test asked how far it
/// holds: the largest figure in the 1.25's place with which the chain's test of the position holds. So it is
/// under the market's figure exactly where `holds` is false. Nothing owed: none.
#[test]
fn the_margin_level_is_how_far_the_chains_own_test_holds() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 300_000).state,
        state::APPLIED
    );
    host.block();
    let owes = |host: &mut Host| host.latest(&view)["positions"][0]["owes"].clone();
    let pays = |amount: u64| Action::ToMargin {
        market: 1,
        token: BASE,
        amount,
    };

    // NOTHING IS OWED: there is no level after a move, nor after a purchase the account pays for itself.
    let q = move_quote(&mut host, QUOTE, 100_000, "MARGIN", "SPOT");
    no_level(
        &q["levelAfter"],
        &q["holdsAfter"],
        &host.chain,
        "a move, nothing owed",
    );
    let q = quote(&mut host, "MARGIN", "BUY", 10_000, (1_000, 1), Some(0));
    let mut after = chain_as_pictured(&host);
    after.act("alice", &margin_take(0, 10_000)).unwrap();
    let m = &q["margin"];
    no_level(
        &m["levelAfter"],
        &m["holdsAfter"],
        &after,
        "a purchase she pays for",
    );

    // A SHORT SALE, the largest the collateral carries. Its quote says the level after it: of the position
    // the action leaves, against the pool as it stood BEFORE the action's own trade, as the service tests.
    let refused = quote(&mut host, "MARGIN", "SELL", 1_000_000, (1, 1_000), Some(0));
    let most = n(&refused["refusal"]["most"]);
    let q = quote(&mut host, "MARGIN", "SELL", most, (1, 1_000), Some(0));
    let before = pool(&host.chain);
    let mut after = chain_as_pictured(&host);
    after.act("alice", &margin_take(1, most)).unwrap();
    let m = &q["margin"];
    level_is(
        &m["levelAfter"],
        &m["holdsAfter"],
        &after,
        before,
        "a sale's quote",
    );

    // THE PRESS. What is owed says its level on the pool as it stands now.
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", most))
            .state,
        state::APPLIED
    );
    host.block();
    let said = owes(&mut host);
    level_is(
        &said["level"],
        &said["holds"],
        &host.chain,
        pool(&host.chain),
        "after the sale",
    );
    // A PURCHASE THAT PAYS PART OF THE LOAN BACK: its quote says the level the position has AFTER it (on the
    // pool before the purchase, as the service tests), not the level it has now.
    let q = quote(&mut host, "MARGIN", "BUY", 100_000, (1_000, 1), Some(0));
    let before = pool(&host.chain);
    let mut after = chain_as_pictured(&host);
    after.act("alice", &margin_take(0, 100_000)).unwrap();
    let m = &q["margin"];
    level_is(
        &m["levelAfter"],
        &m["holdsAfter"],
        &after,
        before,
        "a purchase's quote",
    );

    // THE PRICE MOVES AGAINST HER: the level is under the market's figure, and `holds` is false.
    host.act("carol", take(1, 0, 3_000_000, 1_000, 1)).unwrap();
    host.block();
    assert_eq!(
        chains_test(&host.chain, pool(&host.chain), figure(&host.chain)),
        Some(false),
        "this play moves the price far enough"
    );
    let said = owes(&mut host);
    let under = level_is(
        &said["level"],
        &said["holds"],
        &host.chain,
        pool(&host.chain),
        "the price against her",
    );
    // More collateral in: the move's quote says the level after it.
    let q = move_quote(&mut host, QUOTE, 100_000, "SPOT", "MARGIN");
    let mut after = chain_as_pictured(&host);
    let more = |amount: u64| Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount,
    };
    after.act("alice", &more(100_000)).unwrap();
    level_is(
        &q["levelAfter"],
        &q["holdsAfter"],
        &after,
        pool(&after),
        "collateral in",
    );
    // A move that is refused says the account as it stands: the level it has.
    let held = row(&host, "alice", QUOTE);
    let q = move_quote(&mut host, QUOTE, held, "MARGIN", "SPOT");
    assert_eq!(
        (&q["levelAfter"], &q["holdsAfter"]),
        (&json!(under), &json!(false)),
        "{q}"
    );

    // THE PRICE COMES BACK, and she pays part of the loan: the level after the payment.
    host.act("carol", take(1, 1, 3_000_000, 1, 1_000)).unwrap();
    host.block();
    let q = move_quote(&mut host, BASE, 50_000, "SPOT", "MARGIN");
    let mut after = chain_as_pictured(&host);
    after.act("alice", &pays(50_000)).unwrap();
    level_is(
        &q["levelAfter"],
        &q["holdsAfter"],
        &after,
        pool(&after),
        "a payment",
    );
    // All of it paid: nothing is owed after, and no level is said.
    let all = 2 * owed(&host, "alice");
    let q = move_quote(&mut host, BASE, all, "SPOT", "MARGIN");
    let mut after = chain_as_pictured(&host);
    after.act("alice", &pays(all)).unwrap();
    no_level(&q["levelAfter"], &q["holdsAfter"], &after, "all paid");

    // NEARLY ALL OF IT PAID, and collateral thousands of times what is left: the level is the largest
    // figure the test takes, which stands for it.
    let nearly = owed(&host, "alice") - 100;
    let q = move_quote(&mut host, BASE, nearly, "SPOT", "MARGIN");
    let mut after = chain_as_pictured(&host);
    after.act("alice", &pays(nearly)).unwrap();
    assert_eq!(
        chains_test(&after, pool(&after), u32::MAX),
        Some(true),
        "this play leaves collateral over 4,294 times what the loan needs"
    );
    level_is(
        &q["levelAfter"],
        &q["holdsAfter"],
        &after,
        pool(&after),
        "nearly all paid",
    );
}

/// THE SAME OF A LOAN OF THE QUOTE TOKEN (a purchase on loan, the base its collateral): the test reads the
/// pool's reserve of the token OWED, whichever of the two it is.
#[test]
fn the_margin_level_of_a_purchase_on_loan_is_the_chains_too() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    assert_eq!(
        moved(&mut host, "to_margin", BASE, 150_000).state,
        state::APPLIED
    );
    host.block();
    let refused = quote(&mut host, "MARGIN", "BUY", 100_000_000, (1_000, 1), Some(0));
    let most = n(&refused["refusal"]["most"]);
    let q = quote(&mut host, "MARGIN", "BUY", most, (1_000, 1), Some(0));
    let before = pool(&host.chain);
    let mut after = chain_as_pictured(&host);
    after.act("alice", &margin_take(0, most)).unwrap();
    let owes = &after.model.s2.margin.positions[&("alice".to_string(), 1)];
    assert_eq!(owes.token, QUOTE, "this play borrows the quote");
    let m = &q["margin"];
    level_is(
        &m["levelAfter"],
        &m["holdsAfter"],
        &after,
        before,
        "a purchase's quote",
    );
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "BUY", most))
            .state,
        state::APPLIED
    );
    host.block();
    let said = host.latest(&view)["positions"][0]["owes"].clone();
    level_is(
        &said["level"],
        &said["holds"],
        &host.chain,
        pool(&host.chain),
        "after the purchase",
    );
}

// ----- what a loan has won or lost, and near a forced cover ------------------

const WON: &str = "{ positions(market: 1) { inOrders { base quote } owes { token amount borrowed cost level holds near profit { amount loss ppm interest } } } }";

/// A profit as (amount, loss, millionths, interest); none: none is said.
type Won = Option<(u64, bool, u32, u64)>;

fn won(p: Option<ex_client_plugin::api::live::Profit>) -> Won {
    p.map(|p| (p.amount, p.loss, p.ppm, p.interest))
}

/// A loan's record, for the arithmetic alone.
fn loan(token: u32, principal: u64, cost: u64) -> ex_client_plugin::picture::Owed {
    ex_client_plugin::picture::Owed {
        token,
        principal,
        cost,
        ..Default::default()
    }
}

/// What a view is told a loan has won or lost.
fn said_won(owes: &Value) -> Won {
    let p = &owes["profit"];
    (!p.is_null()).then(|| {
        (
            n(&p["amount"]),
            p["loss"].as_bool().expect("loss"),
            n(&p["ppm"]) as u32,
            n(&p["interest"]),
        )
    })
}

/// THE SAME OF THE CHAIN'S OWN ROWS of alice's loan in market 1: its record (what was borrowed and is not
/// paid back, what that was traded for), what is owed with its interest, and the pool. `waits`: what of the
/// token owed her waiting margin orders hold and what that will fetch at their prices, as the play placed
/// them.
fn chains_won(host: &Host, waits: (u64, u64)) -> Won {
    let p = position(host, "alice").expect("a loan");
    let (x, y, _) = pool(&host.chain);
    won(ex_client_plugin::preview::profit(
        &loan(p.token, p.principal, p.cost),
        p.token == BASE,
        owed(host, "alice"),
        (x, y),
        waits,
    ))
}

/// WHAT A LOAN HAS WON OR LOST, THE ARITHMETIC, on figures a person can check by hand. In atoms of the
/// quote token, at the pool's price (its quote over its base): one who owes the quote has what the borrowed
/// funds bought, at that price, less what is owed; one who owes the base has what the borrowed was sold for,
/// less what buying back what is owed costs at that price. Beside it the same in millionths of the quote
/// side of what traded, and the interest so far.
#[test]
fn a_loans_profit_is_what_it_was_traded_for_at_the_price_now_less_what_is_owed() {
    type Loan = ex_client_plugin::picture::Owed;
    let of = |p: &Loan, amount: u64, pool: (u64, u64), waits: (u64, u64)| {
        won(ex_client_plugin::preview::profit(
            p,
            p.token == BASE,
            amount,
            pool,
            waits,
        ))
    };
    let none = (0, 0);
    // A LONG: 4,000 of the quote were borrowed and bought 40 of the base; 4,010 are owed, 10 of them interest.
    // A SHORT: 40 of the base were borrowed and sold for 4,400; 41 are owed, 1 of them interest.
    let (long, short) = (loan(QUOTE, 4_000, 40), loan(BASE, 40, 4_400));
    let at = |price: u64| (1_000, 1_000 * price);
    // THE INTEREST SO FAR IS COUNTED IN. The long at 110: the 40 are worth 4,400, 390 over the 4,010 owed,
    // 9.75% of the 4,000; at 90 they are worth 3,600, 410 under. The short at 100: buying the 41 back costs
    // 4,100, 300 under the 4,400, 6.8181% of them; at 120 it costs 4,920, 520 over.
    assert_eq!(
        [
            of(&long, 4_010, at(110), none),
            of(&long, 4_010, at(90), none),
            of(&short, 41, at(100), none),
            of(&short, 41, at(120), none)
        ],
        [
            Some((390, false, 97_500, 10)),
            Some((410, true, 102_500, 10)),
            Some((300, false, 68_181, 1)),
            Some((520, true, 118_181, 1))
        ]
    );
    // ROUNDED AGAINST THE PERSON. A pool of 3 and 1,000: buying the 41 back costs 13,666.67, counted as
    // 13,667; the long's 40 are worth 13,333.33, counted as 13,333.
    let thirds = (3, 1_000);
    assert_eq!(
        [of(&short, 41, thirds, none), of(&long, 4_010, thirds, none)],
        [
            Some((9_267, true, 2_106_136, 1)),
            Some((9_323, false, 2_330_750, 10))
        ]
    );
    // WHAT OF THE LOAN STILL WAITS IN AN ORDER HAS WON OR LOST NOTHING. Of the long's 4,000, 1,000 wait in a
    // bid at 100, to buy 10: 3,000 traded, for 30 of the base, worth 3,300 at 110; 3,010 of what is owed is
    // theirs: 290, of 3,000. Of the short's 40, 10 wait in an ask at 110, to sell for 1,100: 30 were sold
    // for 3,300, and 31 are bought back for 3,100: 200.
    assert_eq!(
        [
            of(&long, 4_010, at(110), (1_000, 10)),
            of(&short, 41, at(100), (10, 1_100))
        ],
        [
            Some((290, false, 96_666, 10)),
            Some((200, false, 60_606, 1))
        ]
    );
    // WHAT WAITS IS LEFT OUT AT ITS OWN ORDER'S PRICE, not at the loan's average. The long's 1,000 wait in a
    // bid at 50, to buy 20: then the 3,000 that traded bought 20, worth 2,200 at 110, against 3,010: 810
    // lost. The short's 10 wait in an ask at 140, to sell for 1,400: the 30 that traded sold for 3,000,
    // against 3,100 to buy 31 back: 100 lost.
    assert_eq!(
        [
            of(&long, 4_010, at(110), (1_000, 20)),
            of(&short, 41, at(100), (10, 1_400))
        ],
        [Some((810, true, 270_000, 10)), Some((100, true, 33_333, 1))]
    );
    // ALL OF IT WAITS (her orders hold as much as the loan, or more: some of that is her own): nothing has
    // traded, and nothing is said.
    assert_eq!(
        [
            of(&long, 4_010, at(110), (4_000, 40)),
            of(&short, 41, at(100), (55, 6_050))
        ],
        [None, None]
    );
    // NO PRICE: a pool that lacks either token says nothing.
    assert_eq!(
        [
            of(&long, 4_010, (0, 0), none),
            of(&short, 41, (0, 5), none),
            of(&short, 41, (5, 0), none)
        ],
        [None, None, None]
    );
}

/// A VIEW IS TOLD WHAT THE LOAN HAS WON OR LOST BY THE CHAIN'S OWN ROWS: the loan's record, what is owed
/// with the interest the chain has charged, and the pool as another's trade left it.
#[test]
fn a_position_says_what_its_loan_has_won_or_lost_by_the_chains_rows_and_the_pool() {
    let mut host = world(ALL);
    let view = host.open(WON);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    host.block();
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    host.block();
    let owes = |host: &mut Host| host.latest(&view)["positions"][0]["owes"].clone();
    // A SHORT SALE ON LOAN, just made: the pool is where her own sale left it.
    let said = said_won(&owes(&mut host));
    assert_eq!(
        (said, said.is_some()),
        (chains_won(&host, (0, 0)), true),
        "just sold"
    );
    // TEN DAYS ON, the market's clock stepped: the interest of the ten days is owed, and is in the figure.
    host.block_after(10 * 86_400);
    host.act("bob", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    host.block();
    let interest = owed(&host, "alice") - position(&host, "alice").expect("a loan").principal;
    assert!(interest > 0, "this play charges interest");
    let said = said_won(&owes(&mut host));
    assert_eq!(
        (said, said.map(|w| w.3)),
        (chains_won(&host, (0, 0)), Some(interest)),
        "ten days on"
    );
    // THE PRICE MOVES AGAINST HER (another buys): a loss, said as one, and larger than the fee and the
    // interest had made it.
    let before = said.map_or(0, |w| w.0);
    host.act("carol", take(1, 0, 3_000_000, 1_000, 1)).unwrap();
    host.block();
    let said = said_won(&owes(&mut host));
    assert_eq!(
        (said.map(|w| (w.1, w.0 > before)), said),
        (Some((true, true)), chains_won(&host, (0, 0))),
        "the price against her"
    );
}

/// NEAR A FORCED COVER is the lowest third of the way from 1.00 times (where the cover's own test fails) up
/// to the market's figure: a loan that is under the market's figure is not yet near.
#[test]
fn near_a_forced_cover_is_the_lowest_third_of_the_way_from_one_to_the_markets_figure() {
    let mut host = world(ALL);
    let view = host.open(WON);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 300_000).state,
        state::APPLIED
    );
    host.block();
    let refused = quote(&mut host, "MARGIN", "SELL", 1_000_000, (1, 1_000), Some(0));
    let most = n(&refused["refusal"]["most"]);
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", most))
            .state,
        state::APPLIED
    );
    host.block();
    let needed = figure(&host.chain) as u64;
    let line = 1_000_000 + (needed - 1_000_000) / 3;
    // The price moves against her step by step, until her level is under that line. (The pool stops a
    // twentieth from its slow average: half an hour between the steps lets the average follow.)
    let mut rows = Vec::new();
    for _ in 0..16 {
        let o = host.latest(&view)["positions"][0]["owes"].clone();
        let level = n(&o["level"]);
        rows.push((level, o["near"].as_bool().expect("near")));
        if level < line {
            break;
        }
        host.block_after(1_800);
        host.act("carol", take(1, 0, 2_000_000, 1_000, 1)).unwrap();
        host.block();
    }
    // (THE PLAY: she stands well, then under the market's figure and over the line, then under the line.)
    let has = |from: u64, under: u64| rows.iter().any(|r| r.0 >= from && r.0 < under);
    assert!(
        has(needed, u64::MAX) && has(line, needed) && has(0, line),
        "{rows:?}"
    );
    assert_eq!(
        rows.iter().map(|r| r.1).collect::<Vec<_>>(),
        rows.iter().map(|r| r.0 < line).collect::<Vec<_>>(),
        "{rows:?}"
    );
}

/// WHAT OF A SALE ON LOAN STILL WAITS IN AN ORDER is left out of what the loan has won or lost: while all
/// of it waits nothing is said, and once more is sold at the market the figure is of that part alone.
#[test]
fn what_of_a_sale_on_loan_still_waits_in_an_order_is_left_out_of_what_it_has_won_or_lost() {
    let mut host = world(ALL);
    let view = host.open(WON);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    host.block();
    // A sale above the market (at 2.25): all of it rests, on a loan of all of it.
    assert_eq!(
        host.intent("place_limit", order("MARGIN", "SELL", 2_000_000, (9, 4)))
            .state,
        state::APPLIED
    );
    host.block();
    let first = host.latest(&view)["positions"][0].clone();
    // 1,000,000 more are sold at the market: 3,000,000 are owed, and 2,000,000 of them still wait.
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    host.block();
    let then = host.latest(&view)["positions"][0].clone();
    // (THE PLAY: the order holds 2,000,000, which at 2.25 will sell for 4,500,000: what the loan cost says.)
    assert_eq!(
        (
            pair(&first["inOrders"]),
            pair(&then["inOrders"]),
            n(&first["owes"]["cost"])
        ),
        ((2_000_000, 0), (2_000_000, 0), 4_500_000),
        "the play"
    );
    let said = said_won(&then["owes"]);
    assert_eq!(
        (
            n(&first["owes"]["borrowed"]),
            said_won(&first["owes"]),
            said.is_some(),
            said
        ),
        (
            2_000_000,
            None,
            true,
            chains_won(&host, (2_000_000, 4_500_000))
        ),
        "{first} {then}"
    );
}

/// THE SAME OF A PURCHASE ON LOAN, whose order holds the quote token.
#[test]
fn what_of_a_purchase_on_loan_still_waits_in_an_order_is_left_out_too() {
    let mut host = world(ALL);
    let view = host.open(WON);
    assert_eq!(
        moved(&mut host, "to_margin", BASE, 10_000_000).state,
        state::APPLIED
    );
    host.block();
    // A bid under the market (for 1,000,000 at 1.75): it offers 1,750,000 of the quote, all of it lent.
    assert_eq!(
        host.intent("place_limit", order("MARGIN", "BUY", 1_000_000, (7, 4)))
            .state,
        state::APPLIED
    );
    host.block();
    let first = host.latest(&view)["positions"][0].clone();
    // 500,000 more of the base are bought at the market, on loan too: of what is owed 1,750,000 still wait.
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "BUY", 500_000))
            .state,
        state::APPLIED
    );
    host.block();
    let then = host.latest(&view)["positions"][0].clone();
    // (THE PLAY: the order holds 1,750,000, which at 1.75 will buy 1,000,000: what the loan cost says.)
    assert_eq!(
        (
            pair(&first["inOrders"]),
            pair(&then["inOrders"]),
            n(&first["owes"]["cost"])
        ),
        ((0, 1_750_000), (0, 1_750_000), 1_000_000),
        "the play"
    );
    let said = said_won(&then["owes"]);
    assert_eq!(
        (
            n(&first["owes"]["borrowed"]),
            said_won(&first["owes"]),
            said.is_some(),
            said
        ),
        (
            1_750_000,
            None,
            true,
            chains_won(&host, (1_750_000, 1_000_000))
        ),
        "{first} {then}"
    );
}

/// THE REFUSAL IS THE FIRST TEST THAT FAILS, IN THE SERVICE'S ORDER. With
/// margin closed a margin order at a price off the grid is refused as
/// margin not open (the grid is asked later). With margin open the price
/// off the grid is refused before the loan is looked at, with the nearest
/// prices either side at which an order may rest; and a loan under the
/// least is refused as that before its collateral is looked at.
#[test]
fn the_refusal_is_the_first_test_that_fails_in_the_services_order() {
    // 2.201 quote atoms a base atom, a tenth above the average of 2: a price with too many digits there.
    let off = (2_201, 1_000);
    let mut host = world(bit::BAND);
    let _view = host.open(POSITION);
    host.block();
    let q = quote(&mut host, "MARGIN", "SELL", 1_000_000, off, None);
    assert_eq!(
        chain_would(&host, "alice", &margin_order(1, 1_000_000, off)).unwrap_err(),
        margin::text::NOT_OPEN
    );
    assert_eq!(
        (q["refused"].as_str(), q["refusal"]["kind"].as_str()),
        (Some(margin::text::NOT_OPEN), Some(refusal::NOT_OPEN)),
        "{q}"
    );
    let receipt = host.intent("place_limit", order("MARGIN", "SELL", 1_000_000, off));
    assert_eq!(
        (receipt.state.as_str(), receipt.kind.as_deref()),
        (state::REFUSED, Some(refusal::NOT_OPEN))
    );
    // The same price as a spot order: off the grid.
    let spot = quote(&mut host, "SPOT", "SELL", 1_000_000, off, None);
    assert_eq!(
        spot["refusal"]["kind"].as_str(),
        Some(refusal::OFF_GRID),
        "{spot}"
    );

    let mut host = world(ALL);
    let _view = host.open(POSITION);
    host.block();
    // No collateral at all: the loan would fail its 1.25 too. The grid is asked first.
    let q = quote(&mut host, "MARGIN", "SELL", 1_000_000, off, None);
    let said = chain_would(&host, "alice", &margin_order(1, 1_000_000, off)).unwrap_err();
    assert_eq!(q["refused"].as_str(), Some(said.as_str()), "{q}");
    assert_eq!(
        q["refusal"]["kind"].as_str(),
        Some(refusal::OFF_GRID),
        "{q}"
    );
    // The nearest prices either side: the chain rests a spot order at each, and at the price asked not.
    let price = |v: &Value| ex_model::Price {
        m: n(&v["m"]) as u16,
        x: v["x"].as_i64().unwrap() as i8,
    };
    let (below, above) = (price(&q["refusal"]["below"]), price(&q["refusal"]["above"]));
    let asked = ex_model::math::back(
        1,
        Ratio {
            quote: off.0,
            base: off.1,
        },
        ex_model::Faults::NONE,
    )
    .unwrap();
    assert!(below.rank() < asked.rank() && asked.rank() < above.rank());
    let rests_at = |p: ex_model::Price| {
        // (The price as a fraction: m * 2^x, x negative here.)
        let limit = Ratio {
            quote: p.m as u64,
            base: 1u64 << (-(p.x as i32)) as u32,
        };
        chain_would(
            &host,
            "alice",
            &Action::PlaceLimit(OrderInput {
                market: 1,
                mode: 0,
                side: 1,
                amount: 1_000_000,
                limit,
                kind: 0,
            }),
        )
        .map(|_| ())
    };
    assert_eq!(rests_at(below), Ok(()));
    assert_eq!(rests_at(above), Ok(()));
    assert!(rests_at(asked).is_err());
    // Every price between the two is off the grid too: they are the NEAREST.
    for index in below.index() + 1..above.index() {
        assert!(
            rests_at(ex_model::Price::at(index)).is_err(),
            "{index} is nearer"
        );
    }
    // A loan under the least, with no collateral: refused as too small, with the least.
    let q = quote(&mut host, "MARGIN", "SELL", 5_000, (1, 1_000), Some(0));
    assert_eq!(
        chain_would(&host, "alice", &margin_take(1, 5_000)).unwrap_err(),
        margin::text::BORROW_SMALL
    );
    assert_eq!(
        (
            q["refusal"]["kind"].as_str(),
            n(&q["refusal"]["least"]),
            n(&q["refusal"]["token"])
        ),
        (Some(refusal::BORROW_TOO_SMALL), 10_000, BASE as u64),
        "{q}"
    );
}

/// A margin market order: what the quote says it borrows, uses of the
/// account's own and pays back is what the chain does; and a purchase
/// that brings the token owed pays the loan down.
#[test]
fn a_margin_market_order_is_quoted_as_the_chain_makes_it() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    // Some of the base it sells is its own: the loan is for what lacks.
    assert_eq!(
        moved(&mut host, "to_margin", BASE, 250_000).state,
        state::APPLIED
    );
    host.block();
    let q = quote(&mut host, "MARGIN", "SELL", 1_000_000, (1, 1_000), Some(0));
    let would = chain_would(&host, "alice", &margin_take(1, 1_000_000)).unwrap();
    let (borrowed, repaid) = lent(&would);
    assert!(q["refused"].is_null(), "{q}");
    let m = &q["margin"];
    assert_eq!(
        (n(&m["borrows"]), n(&m["repays"]), m["borrowsNow"].as_bool()),
        (borrowed, repaid, Some(false)),
        "{q}"
    );
    assert_eq!(n(&m["uses"]), 250_000, "all the account had of it: {q}");
    assert_eq!(n(&q["atMost"]), borrowed + 250_000, "{q}");
    assert!(n(&q["surcharge"]) > 0, "{q}");
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    host.block();
    let said = host.latest(&view)["positions"][0].clone();
    assert_eq!(pair(&said["held"]), pair(&m["heldAfter"]), "{said} {q}");
    assert_eq!(n(&said["owes"]["amount"]), n(&m["owesAfter"]), "{said} {q}");
    assert_eq!(
        n(&said["owes"]["collateral"]),
        n(&m["collateralAfter"]),
        "{said} {q}"
    );
    assert_eq!(
        n(&said["owes"]["interestDay"]),
        n(&m["interestDayAfter"]),
        "{said} {q}"
    );
    // A purchase from the margin account pays the loan with what it buys.
    let q = quote(&mut host, "MARGIN", "BUY", 400_000, (1_000, 1), Some(0));
    let mut chain = chain_as_pictured(&host);
    let (borrowed, repaid) = lent(&chain.act("alice", &margin_take(0, 400_000)).unwrap());
    assert!(borrowed == 0 && repaid > 399_000, "{repaid}");
    let m = &q["margin"];
    assert_eq!((n(&m["borrows"]), n(&m["repays"])), (0, repaid), "{q}");
    assert_eq!(n(&m["owesAfter"]), owed_on(&chain, "alice"), "{q}");
    assert!(n(&m["owesAfter"]) < owed(&host, "alice"), "{q}");
}

/// The spot quote on a chain whose protections are open: the surcharge is
/// in what the order hands over, by the chain's own figures.
#[test]
fn a_spot_quote_pays_the_surcharge_the_chain_charges() {
    let mut host = world(ALL);
    let _view = host.open(POSITION);
    host.block();
    let amount = 5_000_000;
    let q = quote(&mut host, "SPOT", "SELL", amount, (1, 1_000), Some(0));
    let before = host
        .chain
        .model
        .ledger
        .balance(&Address::spot("alice"), BASE);
    let mut chain = chain_as_pictured(&host);
    let out = chain.act("alice", &take(1, 1, amount, 1, 1_000)).unwrap();
    let ex_model::Answer::Take(t) = &out.result else {
        panic!("a take's answer")
    };
    let surcharge = out.more.take.as_ref().map_or(0, |t| t.surcharge);
    assert!(surcharge > 0, "this play has a surcharge");
    assert!(q["refused"].is_null(), "{q}");
    assert_eq!(
        (
            n(&q["base"]),
            n(&q["quote"]),
            n(&q["fee"]),
            n(&q["surcharge"])
        ),
        (t.base, t.quote, t.fee, surcharge),
        "{q}"
    );
    assert_eq!(
        n(&q["atMost"]),
        before - chain.model.ledger.balance(&Address::spot("alice"), BASE),
        "{q}"
    );
    assert!(q["margin"].is_null() && q["refusal"].is_null(), "{q}");
}

/// The intents: a deposit into a margin account is ONE transaction through
/// the wallet (the payment into the exchange balance, then the move); a
/// market order's body without a mode is a spot order, as it was.
#[test]
fn the_intents_move_funds_and_a_take_without_a_mode_is_spot() {
    let mut host = world(ALL);
    let view = host.open(POSITION);
    host.block();
    let wallet = |host: &Host| {
        host.chain
            .model
            .ledger
            .balance(&Address::wallet("alice"), QUOTE)
    };
    let spot = |host: &Host| {
        host.chain
            .model
            .ledger
            .balance(&Address::spot("alice"), QUOTE)
    };
    let (own, at_ex) = (wallet(&host), spot(&host));
    let sent = host.applied.len();
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(QUOTE, 7_000_000u64, "MARGIN".to_string(), Some(1u32), false)),
    );
    assert_eq!(receipt.state, state::APPLIED, "{:?}", receipt.refused);
    assert_eq!(host.applied.len(), sent + 1, "one transaction");
    assert_eq!(
        (wallet(&host), spot(&host), row(&host, "alice", QUOTE)),
        (own - 7_000_000, at_ex, 7_000_000)
    );
    host.block();
    assert_eq!(
        pair(&host.latest(&view)["positions"][0]["held"]),
        (0, 7_000_000)
    );
    // Out again: into the exchange balance, and into the person's own.
    assert_eq!(
        moved(&mut host, "to_spot", QUOTE, 1_000_000).state,
        state::APPLIED
    );
    assert_eq!(
        moved(&mut host, "withdraw_margin", QUOTE, 2_000_000).state,
        state::APPLIED
    );
    assert_eq!(
        (wallet(&host), spot(&host), row(&host, "alice", QUOTE)),
        (own - 5_000_000, at_ex + 1_000_000, 4_000_000)
    );
    host.block();
    assert_eq!(
        pair(&host.latest(&view)["positions"][0]["held"]),
        (0, 4_000_000)
    );
    // A deposit that names no market, and a move of more than is there.
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(QUOTE, 1u64, "MARGIN".to_string(), None::<u32>, false)),
    );
    assert_eq!(receipt.state, state::REFUSED);
    let receipt = moved(&mut host, "to_spot", QUOTE, 4_000_001);
    assert_eq!(
        (receipt.state.as_str(), receipt.kind.as_deref()),
        (state::REFUSED, Some(refusal::INSUFFICIENT))
    );
    // A market order as a view of before sends it (five fields): a spot order.
    let base = host
        .chain
        .model
        .ledger
        .balance(&Address::spot("alice"), BASE);
    let body = psio::to_pssz(&(
        1u32,
        "SELL".to_string(),
        100_000u64,
        RatioInput {
            quote: 1,
            base: 1_000,
        },
        0u64,
    ));
    assert_eq!(host.intent("take", body).state, state::APPLIED);
    assert!(
        host.chain
            .model
            .ledger
            .balance(&Address::spot("alice"), BASE)
            < base
    );
    assert!(position(&host, "alice").is_none());
    assert_eq!(row(&host, "alice", QUOTE), 4_000_000);
}

/// OUT OF A MARGIN ACCOUNT TO THE PERSON'S OWN BALANCE is ONE transaction of two movements: the exchange
/// moves the amount from the margin account to the exchange balance (the margin rule is judged there), then
/// the person's own withdrawal takes it home. The wallet asks them about that withdrawal, as it does for any,
/// and the amount is in their own balance at once. A No to the wallet's question sends NOTHING: the amount is
/// still in the margin account, not left in the exchange balance.
#[test]
fn margin_to_the_persons_own_balance_is_one_transaction_and_a_no_moves_nothing() {
    let mut host = world(ALL);
    let places = |host: &Host| {
        let ledger = &host.chain.model.ledger;
        (
            ledger.balance(&Address::wallet("alice"), QUOTE),
            ledger.balance(&Address::spot("alice"), QUOTE),
            row(host, "alice", QUOTE),
        )
    };
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 7_000_000).state,
        state::APPLIED
    );
    let (own, at_ex, in_margin) = places(&host);
    assert_eq!(in_margin, 7_000_000);
    let sent = host.applied.len();

    let receipt = moved(&mut host, "withdraw_margin", QUOTE, 2_000_000);
    assert_eq!(receipt.state, state::APPLIED, "{:?}", receipt.refused);
    let after = (own + 2_000_000, at_ex, 5_000_000);
    assert_eq!(
        places(&host),
        after,
        "in the person's own balance at once, and the exchange balance as it was"
    );
    assert_eq!(
        host.applied[sent..],
        [vec![
            Step::Ex("toSpot".into(), psio::to_pssz(&(1u32, QUOTE, 2_000_000u64))),
            Step::Pay {
                token: QUOTE,
                from: Address::spot("alice"),
                to: Address::wallet("alice"),
                amount: 2_000_000,
                memo: "withdraw".into()
            }
        ]],
        "one transaction: the move, then the person's own withdrawal"
    );

    // The wallet's question waits for the person: the call ends as the wallet said it, and nothing is sent.
    host.wallet.approve = false;
    let body = || psio::to_pssz(&(1u32, QUOTE, 1_000_000u64));
    let ended = host.view("withdraw_margin", body());
    assert!(
        ended
            .as_ref()
            .is_err_and(|e| e.starts_with("needs-user: tokens ")),
        "the wallet's own failure, as it said it: {ended:?}"
    );
    assert_eq!(
        (host.applied.len(), host.open_transactions(), places(&host)),
        (sent + 1, 0, after),
        "nothing is sent while the person has not decided"
    );
    // The person says no: heard as a refusal, and NOTHING has moved.
    let id = host.wallet.waiting()[0].clone();
    host.wallet.decide(&id, false);
    let receipt: Receipt = psio::from_pssz(&host.view("withdraw_margin", body()).unwrap()).unwrap();
    assert_eq!(
        (receipt.state.as_str(), receipt.refused.as_deref()),
        (state::REFUSED, Some("declined")),
        "the person's no"
    );
    assert_eq!(
        (host.applied.len(), host.open_transactions(), places(&host)),
        (sent + 1, 0, after),
        "a No moves nothing: the amount is still in the margin account"
    );
}

/// THE HISTORY: a margin trade is a FILL that says its mode and what it
/// borrowed; a margin order that borrowed at its posting and did not trade
/// is a line of its own; a payment says what was paid back and the
/// interest in it, the exchange's own figure; funds moved into and out of
/// a margin account are lines that say where to. A spot trade says SPOT
/// and no loan figures; a deposit says none of it.
#[test]
fn a_margin_trade_a_loan_at_a_posting_a_payment_and_a_move_each_leave_their_line() {
    let mut host = world(ALL);
    let orders = host.open(ORDERS);
    let _view = host.open(POSITION);
    let mut shown = Shown::open(&mut host);
    assert!(shown.now(&mut host).is_empty());

    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    let at = host.chain.time;
    host.block();
    let lines = shown.now(&mut host);
    assert_eq!(
        lines,
        vec![json!({
            "what": "MOVE", "market": 1, "side": null, "order": null, "token": QUOTE, "amount": 20_000_000,
            "incoming": true, "base": null, "quote": null, "fee": null, "mode": "MARGIN", "borrowed": 0,
            "repaid": 0, "interest": 0, "loanToken": null, "to": "MARGIN", "time": at,
        })]
    );

    // A short sale from the margin account: a FILL that says what it borrowed.
    let would = host
        .chain
        .clone()
        .act("alice", &margin_take(1, 1_000_000))
        .unwrap();
    let (borrowed, _) = lent(&would);
    let ex_model::Answer::Take(t) = &would.result else {
        panic!("a take's answer")
    };
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    let at = host.chain.time;
    host.block();
    let lines = shown.now(&mut host);
    assert!(borrowed > 1_000_000);
    assert_eq!(
        lines[0],
        json!({
            "what": "FILL", "market": 1, "side": "SELL", "order": null, "token": QUOTE, "amount": t.quote,
            "incoming": true, "base": t.base, "quote": t.quote, "fee": t.fee, "mode": "MARGIN",
            "borrowed": borrowed, "repaid": 0, "interest": 0, "loanToken": BASE, "to": null, "time": at,
        }),
        "{lines:?}"
    );

    // A margin order that rests: the loan is made at its posting, and is a line.
    assert_eq!(
        host.intent("place_limit", order("MARGIN", "SELL", 500_000, (9, 4)))
            .state,
        state::APPLIED
    );
    let at = host.chain.time;
    host.block();
    let id = n(&host.latest(&orders)["orders"][0]["id"]);
    let lines = shown.now(&mut host);
    assert_eq!(
        lines[0],
        json!({
            "what": "BORROW", "market": 1, "side": "SELL", "order": id, "token": BASE, "amount": 500_000,
            "incoming": true, "base": null, "quote": null, "fee": null, "mode": "MARGIN", "borrowed": 500_000,
            "repaid": 0, "interest": 0, "loanToken": BASE, "to": null, "time": at,
        }),
        "{lines:?}"
    );
    // (Which token a loan is of is the exchange's to say, on the line: its answer as it is reads with it; the
    // same answer without it on the loan's line is no answer the plugin takes.)
    let answer = host.chain.answer(
        Some("alice"),
        &wire::lines_query(number("alice"), 100, None, None),
    );
    let (read, _) = wire::lines(answer.as_bytes()).unwrap();
    assert_eq!(
        (read[0].order, read[0].loan_token, read[1].loan_token),
        (Some(id), Some(BASE), Some(BASE))
    );
    let mut without: Value = serde_json::from_str(&answer).unwrap();
    without["data"]["me"]["history"][0]["loanToken"] = Value::Null;
    let failed = wire::lines(without.to_string().as_bytes()).unwrap_err();
    assert!(failed.contains("history.loanToken"), "{failed}");
    // (A trade's line may say none: a margin trade that neither borrowed nor paid back.)
    without = serde_json::from_str(&answer).unwrap();
    without["data"]["me"]["history"][1]["loanToken"] = Value::Null;
    let (read, _) = wire::lines(without.to_string().as_bytes()).unwrap();
    assert_eq!(read[1].loan_token, None);

    // Ten days on the order is cancelled: what it gives back pays the loan, the interest of the ten days in it.
    host.block_after(10 * 86_400);
    let owed_before = position(&host, "alice").unwrap().principal;
    let would = host
        .chain
        .clone()
        .act("alice", &Action::Cancel { order: id })
        .unwrap();
    let (_, repaid) = lent(&would);
    assert_eq!(
        host.intent("cancel", psio::to_pssz(&(id,))).state,
        state::APPLIED
    );
    let at = host.chain.time;
    // (The interest in a payment: what was paid less what the loan's own sum fell by.)
    let interest = repaid - (owed_before - position(&host, "alice").unwrap().principal);
    assert!(interest > 0 && interest < repaid, "{interest} of {repaid}");
    host.block();
    let lines = shown.now(&mut host);
    assert_eq!(
        lines[0],
        json!({
            "what": "PAYOUT", "market": 1, "side": null, "order": id, "token": QUOTE, "amount": 0,
            "incoming": true, "base": null, "quote": null, "fee": null, "mode": "MARGIN", "borrowed": 0,
            "repaid": repaid, "interest": interest, "loanToken": BASE, "to": null, "time": at,
        }),
        "{lines:?}"
    );

    // A spot trade says so, and no loan figure.
    assert_eq!(
        host.intent("take", take_body(None, "BUY", 50_000)).state,
        state::APPLIED
    );
    host.block();
    let lines = shown.now(&mut host);
    assert_eq!(
        (
            &lines[0]["what"],
            &lines[0]["mode"],
            &lines[0]["borrowed"],
            &lines[0]["repaid"],
            &lines[0]["interest"],
            &lines[0]["loanToken"]
        ),
        (
            &json!("FILL"),
            &json!("SPOT"),
            &Value::Null,
            &Value::Null,
            &Value::Null,
            &Value::Null
        ),
        "{lines:?}"
    );

    // Out of the margin account to the person's own balance: ONE press, and the two movements it is made
    // of each leave their line: out of the margin account to the exchange balance, and the withdrawal home.
    assert_eq!(
        moved(&mut host, "withdraw_margin", QUOTE, 1_000_000).state,
        state::APPLIED
    );
    host.block();
    let lines = shown.now(&mut host);
    let top: Vec<(&Value, &Value, &Value, u64, u64)> = lines[..2]
        .iter()
        .map(|l| {
            (
                &l["what"],
                &l["to"],
                &l["incoming"],
                n(&l["token"]),
                n(&l["amount"]),
            )
        })
        .collect();
    let (moved_out, withdrawn) = (json!("MOVE"), json!("WITHDRAW"));
    let (spot, out) = (json!("SPOT"), json!(false));
    assert!(
        top.contains(&(&moved_out, &spot, &out, QUOTE as u64, 1_000_000)),
        "a line of the move to the exchange balance: {lines:?}"
    );
    assert!(
        top.contains(&(&withdrawn, &Value::Null, &out, QUOTE as u64, 1_000_000)),
        "a line of the withdrawal: {lines:?}"
    );
    assert_eq!(
        moved(&mut host, "to_spot", QUOTE, 2_000_000).state,
        state::APPLIED
    );
    host.block();
    let lines = shown.now(&mut host);
    assert_eq!(
        (&lines[0]["what"], &lines[0]["to"], &lines[0]["incoming"]),
        (&json!("MOVE"), &json!("SPOT"), &json!(false)),
        "{lines:?}"
    );
}

const SELL: u8 = 1;
const BUY: u8 = 0;

/// The least loan of market 1, as the market's keeper sets it.
fn least_loan(host: &mut Host, atoms: u32) {
    let mut params = host.chain.model.s2.markets[&1].params;
    params.pos.min_borrow = atoms;
    host.act("ex", Action::Two(Action2::SetParams { market: 1, params }))
        .unwrap();
    host.block();
}

/// The least a market order may hand over, as the exchange's keeper sets it.
fn least_handed_over(host: &mut Host, n: u64) {
    host.act("ex", Action::SetMinTake { n }).unwrap();
    host.block();
}

/// A world in which THE ORDER'S OWN SIZE is what can stand in the way of a
/// small loan: the least loan is one atom, and a market order hands over a
/// whole token of what it pays with at the least (10,000 base atoms, 100
/// quote atoms). The margin account is the collateral given, and nothing
/// is owed.
fn small_orders(token: u32, atoms: u64) -> Host {
    let mut host = world(ALL);
    least_loan(&mut host, 1);
    least_handed_over(&mut host, 10_000);
    collateral(&mut host, token, atoms);
    host
}

/// More collateral into the margin account.
fn collateral(host: &mut Host, token: u32, atoms: u64) {
    assert_eq!(moved(host, "to_margin", token, atoms).state, state::APPLIED);
    host.block();
}

/// The order a form asks of, from the margin account: a limit order at
/// `limit`, or (none) a market order at any price.
fn asked(host: &mut Host, side: u8, amount: u64, limit: Option<(u64, u64)>) -> Value {
    let name = if side == SELL { "SELL" } else { "BUY" };
    match (limit, side) {
        (Some(limit), _) => quote(host, "MARGIN", name, amount, limit, None),
        (None, SELL) => quote(host, "MARGIN", name, amount, (1, 1_000), Some(0)),
        (None, _) => quote(host, "MARGIN", name, amount, (1_000, 1), Some(0)),
    }
}

/// The same order as the chain's own action.
fn chains(side: u8, amount: u64, limit: Option<(u64, u64)>) -> Action {
    match limit {
        Some(limit) => margin_order(side, amount, limit),
        None => margin_take(side, amount),
    }
}

/// NONE PASSES, AND THE SMALLEST ORDER IS SAID. The order of 1,000,000 is
/// refused for its collateral; no `most` is offered; and `leastOrder` is
/// the amount under which the CHAIN refuses this same order as too small
/// an order and at which it refuses it for its collateral. So the chain
/// makes no amount of it: under the figure too small, from it on too
/// large. The figure is in the unit of the order's amount, whichever side.
fn none_passes(host: &mut Host, side: u8, limit: Option<(u64, u64)>) -> u64 {
    let q = asked(host, side, 1_000_000, limit);
    let r = &q["refusal"];
    assert_eq!(
        (r["kind"].as_str(), &r["most"], &r["mostBorrow"]),
        (Some(refusal::UNDER_OPENING), &Value::Null, &Value::Null),
        "{q}"
    );
    let least = n(&r["leastOrder"]);
    assert_eq!(
        chain_would(host, "alice", &chains(side, least - 1, limit)).unwrap_err(),
        "order too small",
        "one atom under the smallest order: {q}"
    );
    assert_eq!(
        chain_would(host, "alice", &chains(side, least, limit)).unwrap_err(),
        margin::text::UNDER_OPENING,
        "the smallest order: {q}"
    );
    least
}

/// AN AMOUNT PASSES: it is offered, and no smallest order is said. The
/// chain makes the order of that amount, and refuses one atom more for its
/// collateral.
fn most_offered(host: &mut Host, side: u8, limit: Option<(u64, u64)>) -> u64 {
    let q = asked(host, side, 1_000_000, limit);
    let r = &q["refusal"];
    assert!(r["leastOrder"].is_null(), "{q}");
    let most = n(&r["most"]);
    assert!(
        chain_would(host, "alice", &chains(side, most, limit)).is_ok(),
        "{q}"
    );
    assert_eq!(
        chain_would(host, "alice", &chains(side, most + 1, limit)).unwrap_err(),
        margin::text::UNDER_OPENING,
        "{q}"
    );
    most
}

/// A REFUSAL NEVER OFFERS A MOST THE ORDER'S OWN MINIMUM REFUSES: a limit
/// sale on loan. With collateral for less than the smallest order at its
/// price, none passes and that order is said. Collateral then comes an
/// atom at a time: THE FIRST AMOUNT OFFERED IS THE SMALLEST ORDER ITSELF
/// (a most equal to the minimum is offered). And where it is the least
/// LOAN that refuses the smallest order, not the order's size, none passes
/// and no smallest order is said.
#[test]
fn a_limit_sale_on_loan_is_offered_from_the_smallest_order_at_its_price_on() {
    let at = Some((9, 4));
    let mut host = small_orders(QUOTE, 10);
    let _view = host.open(POSITION);
    let least = none_passes(&mut host, SELL, at);
    for _ in 0..200 {
        if !asked(&mut host, SELL, 1_000_000, at)["refusal"]["most"].is_null() {
            break;
        }
        collateral(&mut host, QUOTE, 1);
    }
    assert_eq!(most_offered(&mut host, SELL, at), least);

    // The least loan is one atom over the smallest order: the order of that size is refused for its loan.
    least_loan(&mut host, least as u32 + 1);
    let small = asked(&mut host, SELL, least, at);
    let r = &small["refusal"];
    assert_eq!(
        (r["kind"].as_str(), n(&r["least"]), &r["leastOrder"]),
        (Some(refusal::BORROW_TOO_SMALL), least + 1, &Value::Null),
        "{small}"
    );
    let q = asked(&mut host, SELL, 1_000_000, at);
    let r = &q["refusal"];
    assert_eq!(
        (r["kind"].as_str(), &r["most"], &r["leastOrder"]),
        (Some(refusal::UNDER_OPENING), &Value::Null, &Value::Null),
        "{q}"
    );
}

/// The same of a limit purchase on loan, whose collateral is the base
/// token and whose loan is of the quote token: the smallest order is said
/// in the base token, as the amount is: with one atom of collateral and
/// with five; with twenty an amount passes.
#[test]
fn a_limit_purchase_on_loan_under_the_smallest_order_at_its_price_is_not_offered() {
    let at = Some((7, 4));
    let mut host = small_orders(BASE, 1);
    let _view = host.open(POSITION);
    none_passes(&mut host, BUY, at);
    collateral(&mut host, BASE, 4);
    none_passes(&mut host, BUY, at);
    collateral(&mut host, BASE, 15);
    most_offered(&mut host, BUY, at);
}

/// The same of a market sale on loan, whose least is measured on what the
/// order hands over (the amount and the fee): the smallest order is the
/// amount that hands over as much. And A MOST EQUAL TO THE SMALLEST ORDER
/// IS OFFERED: the least is raised to all that the sale of the most hands
/// over (the highest at which the chain still makes that sale) and an
/// amount is still offered; one atom more, at which the chain refuses that
/// sale as too small, and none passes.
#[test]
fn a_market_sale_on_loan_under_the_least_it_may_hand_over_is_not_offered() {
    let mut host = small_orders(QUOTE, 400);
    let _view = host.open(POSITION);
    none_passes(&mut host, SELL, None);
    least_handed_over(&mut host, 1);
    let most = most_offered(&mut host, SELL, None);
    let hands = ex_model::math::largest(10_000, |n| {
        let mut chain = chain_as_pictured(&host);
        chain.act("ex", &Action::SetMinTake { n }).unwrap();
        chain.act("alice", &margin_take(SELL, most)).is_ok()
    });
    least_handed_over(&mut host, hands);
    most_offered(&mut host, SELL, None);
    least_handed_over(&mut host, hands + 1);
    none_passes(&mut host, SELL, None);
}

/// The same of a market purchase on loan, whose least is in the QUOTE
/// token (what it pays with) while the amount is in the base token: the
/// smallest order is said in the amount's unit, by the chain's own run.
/// Collateral then comes an atom at a time, and at the first amount that
/// is offered the chain makes that order and not an atom more. (How many
/// atoms that takes is the chain's to say: its test of the collateral
/// counts a few atoms fewer than the account holds and an atom more than
/// is owed, the allowance for a forced cover's own roundings.)
#[test]
fn a_market_purchase_on_loan_under_the_least_it_may_hand_over_is_not_offered() {
    let mut host = small_orders(BASE, 5);
    let _view = host.open(POSITION);
    none_passes(&mut host, BUY, None);
    for _ in 0..200 {
        if !asked(&mut host, BUY, 1_000_000, None)["refusal"]["most"].is_null() {
            break;
        }
        none_passes(&mut host, BUY, None);
        collateral(&mut host, BASE, 1);
    }
    most_offered(&mut host, BUY, None);
}

/// NO AMOUNT AT ALL IS NOT TOO LARGE, where the smallest order is one atom
/// (the least a market order hands over and the least loan one atom each,
/// and nothing in the margin account): the smallest order said is that
/// atom, whose sale on loan the chain refuses for its collateral.
#[test]
fn where_no_amount_at_all_passes_the_smallest_order_is_said_all_the_same() {
    let mut host = world(ALL);
    let _view = host.open(POSITION);
    least_loan(&mut host, 1);
    let q = asked(&mut host, SELL, 1_000_000, None);
    let r = &q["refusal"];
    assert_eq!(
        chain_would(&host, "alice", &margin_take(SELL, n(&r["leastOrder"]))).unwrap_err(),
        margin::text::UNDER_OPENING,
        "{q}"
    );
    assert_eq!(
        (
            r["kind"].as_str(),
            &r["most"],
            &r["mostBorrow"],
            &r["leastOrder"]
        ),
        (
            Some(refusal::UNDER_OPENING),
            &Value::Null,
            &Value::Null,
            &json!(1)
        ),
        "{q}"
    );
}

/// THE KINDS THAT OFFER NO MOST SAY NO SMALLEST ORDER: an order where
/// margin is not open, a price off the grid, and a loan of the other
/// token than the one owed.
#[test]
fn a_refusal_that_offers_no_most_says_no_smallest_order() {
    let said = |q: &Value| {
        (
            q["refusal"]["kind"].as_str().map(str::to_string),
            q["refusal"]["leastOrder"].clone(),
        )
    };
    let no = |kind: &str| (Some(kind.to_string()), Value::Null);
    let mut host = world(bit::BAND);
    let _view = host.open(POSITION);
    host.block();
    let q = asked(&mut host, SELL, 1_000_000, Some((9, 4)));
    assert_eq!(said(&q), no(refusal::NOT_OPEN), "{q}");

    let mut host = world(ALL);
    let _view = host.open(POSITION);
    assert_eq!(
        moved(&mut host, "to_margin", QUOTE, 20_000_000).state,
        state::APPLIED
    );
    host.block();
    let q = asked(&mut host, SELL, 1_000_000, Some((2_201, 1_000)));
    assert_eq!(said(&q), no(refusal::OFF_GRID), "{q}");
    // A sale on loan; then a purchase for more than the account holds: its loan would be of the other token.
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), "SELL", 1_000_000))
            .state,
        state::APPLIED
    );
    host.block();
    let q = asked(&mut host, BUY, 20_000_000, Some((7, 4)));
    assert_eq!(said(&q), no(refusal::OWES_OTHER), "{q}");
}

/// The most of an order from the margin account, as a form asks it when
/// "Max" is pressed, before anything is typed: a limit order at `at`, or
/// (`taking`) a market order whose worst price `at` is.
fn most_text(side: u8, at: (u64, u64), taking: bool) -> String {
    let name = if side == SELL { "SELL" } else { "BUY" };
    format!(
        "{{ orderMost(market: 1, side: \"{name}\", limitQuote: {}, limitBase: {}, taking: {taking}) {{ most refused }} }}",
        at.0, at.1
    )
}

/// What it is answered now: the amount.
fn most(host: &mut Host, side: u8, at: (u64, u64), taking: bool) -> u64 {
    n(&host.now(&most_text(side, at, taking))["orderMost"]["most"])
}

/// What it is answered now: why no order can be had (null: one can).
fn why_none(host: &mut Host, side: u8, at: (u64, u64), taking: bool) -> Value {
    host.now(&most_text(side, at, taking))["orderMost"]["refused"].clone()
}

/// Any price, as a market order's form has it.
fn any(side: u8) -> (u64, u64) {
    if side == SELL {
        (1, 1_000)
    } else {
        (1_000, 1)
    }
}

/// The chain's own action of the same order.
fn chains_order(side: u8, amount: u64, at: (u64, u64), taking: bool) -> Action {
    if taking {
        Action::Take {
            market: 1,
            mode: 1,
            side,
            amount,
            worst_price: Ratio {
                quote: at.0,
                base: at.1,
            },
            at_least: 0,
        }
    } else {
        margin_order(side, amount, at)
    }
}

/// What the chain trades of a market order, base atoms.
fn trades(host: &Host, who: &str, order: &Action) -> u64 {
    match chain_would(host, who, order)
        .unwrap_or_else(|why| panic!("the chain refuses the order: {why}"))
        .result
    {
        ex_model::Answer::Take(trade) => trade.base,
        _ => panic!("the scene: a take's answer"),
    }
}

/// THE MOST OF AN ORDER IS SAID BEFORE ANYTHING IS TYPED, AND IT IS THE
/// CHAIN'S. With collateral for a loan in the margin account and nothing
/// owed: a sale and a purchase, each at a price where it waits and at the
/// market. The chain makes the order of the amount said and refuses the
/// order of one atom more for its collateral; and the amount said is the
/// one a refusal offers when more is typed.
#[test]
fn the_most_of_an_order_is_said_before_anything_is_typed_and_the_chain_makes_it_and_not_an_atom_more(
) {
    for (side, gives, at, taking) in [
        (SELL, QUOTE, (9, 4), false),
        (BUY, BASE, (7, 4), false),
        (SELL, QUOTE, any(SELL), true),
        (BUY, BASE, any(BUY), true),
    ] {
        let mut host = world(ALL);
        least_loan(&mut host, 1);
        collateral(&mut host, gives, 1_000_000);
        let _view = host.open(POSITION);
        let said = most(&mut host, side, at, taking);
        let of = format!("side {side} at {at:?}, at the market: {taking}: {said} is said");
        assert_eq!(
            why_none(&mut host, side, at, taking),
            Value::Null,
            "{of}: an order can be had, and no reason why none can is said"
        );
        if let Err(why) = chain_would(&host, "alice", &chains_order(side, said, at, taking)) {
            panic!("{of}, and the chain refuses the order of it: {why}");
        }
        assert_eq!(
            chain_would(&host, "alice", &chains_order(side, said + 1, at, taking)).unwrap_err(),
            margin::text::UNDER_OPENING,
            "{of}: the order of one atom more"
        );
        let typed = asked(&mut host, side, said + 1_000_000, (!taking).then_some(at));
        assert_eq!(n(&typed["refusal"]["most"]), said, "{of}: {typed}");
    }
}

/// A MARKET ORDER'S MOST IS WHAT IT WOULD TRADE. At a worst price close to
/// the market the pool gives less than the account could pay for (at any
/// price it is told more). The chain's order of twice the amount said
/// trades exactly the amount said and gives the rest back, and the order
/// of the amount said trades all of it.
#[test]
fn a_market_orders_most_is_what_the_market_gives_up_to_its_worst_price() {
    let mut host = world(ALL);
    least_loan(&mut host, 1);
    collateral(&mut host, BASE, 10_000_000);
    let _view = host.open(POSITION);
    let worst = (201, 100);
    let said = most(&mut host, BUY, worst, true);
    assert!(
        most(&mut host, BUY, any(BUY), true) > said,
        "the scene: the account could pay for more than the pool gives up to 2.01"
    );
    assert_eq!(
        trades(&host, "alice", &chains_order(BUY, 2 * said, worst, true)),
        said,
        "what the chain trades of twice the amount said"
    );
    assert_eq!(
        trades(&host, "alice", &chains_order(BUY, said, worst, true)),
        said,
        "what the chain trades of the amount said"
    );
}

/// THE MOST IS NOUGHT WHERE THE SMALLEST ORDER IS TOO LARGE, AND THE
/// SMALLEST ORDER ONCE THAT PASSES: the scene of the limit sale on loan
/// above. With collateral for less than the smallest order at its price no
/// amount passes: 0. Collateral then comes an atom at a time: the first
/// amount said is the smallest order itself, which the chain makes.
#[test]
fn the_most_of_an_order_is_nought_until_the_smallest_order_passes() {
    let at = (9, 4);
    let mut host = small_orders(QUOTE, 10);
    let _view = host.open(POSITION);
    let least = none_passes(&mut host, SELL, Some(at));
    assert_eq!(most(&mut host, SELL, at, false), 0);
    // WHY NONE: what the chain refuses the smallest order with (`none_passes` held it to the chain).
    assert_eq!(
        why_none(&mut host, SELL, at, false),
        json!(margin::text::UNDER_OPENING)
    );
    for _ in 0..200 {
        if most(&mut host, SELL, at, false) != 0 {
            break;
        }
        collateral(&mut host, QUOTE, 1);
    }
    assert_eq!(most(&mut host, SELL, at, false), least);
    assert_eq!(why_none(&mut host, SELL, at, false), Value::Null);
    assert_eq!(most_offered(&mut host, SELL, Some(at)), least);
}

/// WHO HOLDS WHAT WAS BOUGHT ON A LOAN IS TOLD HOW MUCH OF IT CAN BE SOLD,
/// where a refusal offers nothing. In the join's loan world alice owes the
/// quote token and holds the base she bought with it. The most of her sale
/// at the market is said: the chain makes the sale of that amount, all of
/// which trades, and refuses one atom more, which would need a loan of the
/// base token while the quote token is owed. Typed, that larger sale is
/// refused as such and offers no most.
#[test]
fn the_most_of_a_sale_of_what_was_bought_on_a_loan_is_what_the_account_can_sell() {
    let mut host = loan_world("alice");
    host.sign_in("alice");
    let _view = host.open(POSITIONS);
    let said = most(&mut host, SELL, any(SELL), true);
    assert_eq!(trades(&host, "alice", &margin_take(SELL, said)), said);
    assert_eq!(
        chain_would(&host, "alice", &margin_take(SELL, said + 1)).unwrap_err(),
        margin::text::OWES_OTHER,
        "the sale of one atom more than the {said} said"
    );
    let typed = asked(&mut host, SELL, said + 1, None);
    assert_eq!(
        (typed["refusal"]["kind"].as_str(), &typed["refusal"]["most"]),
        (Some(refusal::OWES_OTHER), &Value::Null),
        "{typed}"
    );
}

/// WHERE NO ORDER ON A LOAN PASSES, THE MOST IS THE LARGEST THAT NEEDS
/// NONE. The margin account holds 500,000 of the base token and nothing a
/// loan of it could stand on, and the least loan is 1,000,000. A sale at a
/// price where it waits: the chain makes the sale of the amount said; one
/// atom more would need a loan under the least loan, and the chain refuses
/// it as that; a sale that needs the least loan it refuses for its
/// collateral.
#[test]
fn where_no_order_on_a_loan_passes_the_most_is_the_largest_that_needs_none() {
    let at = (9, 4);
    let mut host = world(ALL);
    least_loan(&mut host, 1_000_000);
    collateral(&mut host, BASE, 500_000);
    let _view = host.open(POSITION);
    let said = most(&mut host, SELL, at, false);
    if let Err(why) = chain_would(&host, "alice", &margin_order(SELL, said, at)) {
        panic!("{said} is said, and the chain refuses the sale of it: {why}");
    }
    assert_eq!(
        chain_would(&host, "alice", &margin_order(SELL, said + 1, at)).unwrap_err(),
        margin::text::BORROW_SMALL,
        "the sale of one atom more than the {said} said"
    );
    assert_eq!(
        chain_would(&host, "alice", &margin_order(SELL, said + 1_000_000, at)).unwrap_err(),
        margin::text::UNDER_OPENING,
        "the scene: a sale that needs the least loan"
    );
}

/// WHERE NO ORDER CAN BE HAD AND THE SMALLER ONES ONLY LACK A LOAN LARGE
/// ENOUGH, THE REASON IS THE LARGER ONES'. The margin account holds 500,000
/// of the quote token and none of the base, and the least loan is
/// 1,000,000. A sale at a price where it waits needs a loan of all it
/// sells: under 1,000,000 the chain refuses it as a loan too small, from
/// 1,000,000 on for its collateral. No amount passes, and what is said is
/// why no larger one does: the collateral.
#[test]
fn the_most_is_nought_and_the_reason_is_the_one_of_the_first_order_with_a_loan_large_enough() {
    let at = (9, 4);
    let mut host = world(ALL);
    least_loan(&mut host, 1_000_000);
    collateral(&mut host, QUOTE, 500_000);
    let _view = host.open(POSITION);
    assert_eq!(
        chain_would(&host, "alice", &margin_order(SELL, 999_999, at)).unwrap_err(),
        margin::text::BORROW_SMALL,
        "the scene: a sale that needs a loan under the least loan"
    );
    assert_eq!(
        chain_would(&host, "alice", &margin_order(SELL, 1_000_000, at)).unwrap_err(),
        margin::text::UNDER_OPENING,
        "the scene: the first sale whose loan is large enough"
    );
    assert_eq!(most(&mut host, SELL, at, false), 0);
    assert_eq!(
        why_none(&mut host, SELL, at, false),
        json!(margin::text::UNDER_OPENING)
    );
}

/// A MARKET ORDER WHOSE WORST PRICE THE MARKET IS BEYOND GETS NOTHING, AND
/// IS TOLD SO. A purchase no worse than a thousandth of the market's
/// price, with collateral for a loan in the account: the chain refuses the
/// order of any amount as one that does nothing; the most is nought and
/// that is the reason said.
#[test]
fn the_most_of_a_market_order_the_market_gives_nothing_for_is_nought_and_says_so() {
    let worst = (1, 1_000);
    let mut host = world(ALL);
    least_loan(&mut host, 1);
    collateral(&mut host, BASE, 10_000_000);
    let _view = host.open(POSITION);
    let chains =
        chain_would(&host, "alice", &chains_order(BUY, 1_000_000, worst, true)).unwrap_err();
    assert_eq!(chains, "nothing done", "the scene");
    assert_eq!(most(&mut host, BUY, worst, true), 0);
    assert_eq!(why_none(&mut host, BUY, worst, true), json!(chains));
}

/// NOBODY SIGNED IN HAS NO MARGIN ACCOUNT: the most of an order fails as
/// not signed in. (It is not nought: "no amount passes" is an answer about
/// an account.)
#[test]
fn nobody_signed_in_is_told_no_most_of_an_order() {
    let mut host = loan_world("alice");
    host.sign_in("");
    let view = host.open(&most_text(SELL, any(SELL), true));
    let said = host.latest_response(&view);
    assert_eq!(
        (
            said["errors"][0]["message"].clone(),
            said["data"]["orderMost"].clone()
        ),
        (
            json!(ex_client_plugin::api::live::NOT_SIGNED_IN),
            Value::Null
        ),
        "{said}"
    );
}

/// THE PLAYS' WORLD of the model (`scenarios2::PLAY_WORLD`): a token of 8
/// decimals for BTC and one of 4 for USD, 1,000 BTC and 54,000,000 USD in
/// the pool at a fee of 0.1%, every part open, every parameter at its
/// default, the market's first clock step made. alice stands where the
/// play's borrower does and carol where its other trader does.
fn play_world() -> Host {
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
    host.act("ex", Action::Two(Action2::SetOpen { bits: ALL }))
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

/// A play of the model's, by its name: its steps as the model has them.
fn play(name: &str) -> &'static [StreamOp] {
    &play_streams()
        .iter()
        .find(|p| p.0 == name)
        .expect("the play")
        .2
}

/// A PLAY'S FIRST TWO STEPS, as alice's own presses: her own USD into the
/// margin account, then her market order on a loan. The quote of that
/// order, asked before the press, is answered.
fn opens(host: &mut Host, name: &str) -> Value {
    let steps = play(name);
    let StreamOp::Put(_, 1, own) = steps[0] else {
        panic!("the play begins with her own USD: {:?}", steps[0])
    };
    let (side, word, base) = match steps[1] {
        StreamOp::Buy(_, base) => (BUY, "BUY", base),
        StreamOp::Sell(_, base) => (SELL, "SELL", base),
        other => panic!("then her order: {other:?}"),
    };
    collateral(host, QUOTE, own);
    let q = asked(host, side, base, None);
    assert_eq!(
        host.intent("take", take_body(Some("MARGIN"), word, base))
            .state,
        state::APPLIED
    );
    host.block();
    q
}

/// The forced-cover figures: the price and the same a day on, each as the
/// pool standing at it (base, quote), and when interest alone brings it.
type Line = ((u64, u64), (u64, u64), Option<u64>);

/// As a view is told them of what the person owes.
fn said_line(owes: &Value) -> Line {
    (
        pair(&owes["at"]),
        pair(&owes["inADay"]),
        owes["dueAt"].as_u64(),
    )
}

/// As the model's ONE function says them of rows `of` at `time`.
fn line_of(of: &LineOf, time: u32) -> Line {
    let line = forced_cover(of, time, ex_model::Faults::NONE).expect("a price brings a cover");
    (
        (line.at.base, line.at.quote),
        (line.in_a_day.base, line.in_a_day.quote),
        line.due_at.map(u64::from),
    )
}

/// By the CHAIN's own rows of `who`, at the time the picture is of.
fn chains_line(host: &Host, who: &str) -> Line {
    let chain = chain_as_pictured(host);
    let (_, of) = chain.model.line_of(who, 1).expect("a loan");
    line_of(&of, chain.time)
}

fn owes_now(host: &mut Host, view: &Query) -> Value {
    host.latest(view)["positions"][0]["owes"].clone()
}

/// THE FORCED-COVER PRICE IS THE MODEL'S, TO THE ATOM. The first steps of
/// the model's play (a), long and short, made through the plugin: right
/// after the loan the price a view is told is the figure the model's own
/// test holds (`forced_cover.rs`: the pool at 1,126.22973418 BTC and
/// 47,947,588.6322 USD, a price of 42,573.54; short 892.21002106 BTC and
/// 60,523,866.2706 USD, 67,835.89). It is the model's one function on the
/// chain's own rows, the same a day on and the time interest alone brings
/// it too; and the quote said the price and the day-on price before the
/// press.
#[test]
fn the_forced_cover_price_of_play_a_is_the_models_to_the_atom() {
    for (name, at) in [
        ("long", (112_622_973_418, 479_475_886_322)),
        ("short", (89_221_002_106, 605_238_662_706)),
    ] {
        let mut host = play_world();
        let view = host.open(POSITION);
        let q = opens(&mut host, name);
        let owes = owes_now(&mut host, &view);
        assert_eq!(pair(&owes["at"]), at, "{name}: {owes}");
        assert_eq!(said_line(&owes), chains_line(&host, "alice"), "{name}");
        let m = &q["margin"];
        assert_eq!(
            (pair(&m["atAfter"]), pair(&m["inADayAfter"])),
            (pair(&owes["at"]), pair(&owes["inADay"])),
            "{name}: {q}"
        );
    }
}

/// IT MOVES WHEN ANOTHER BORROWS THE SAME TOKEN, and nothing of her own
/// changed: bob buys 5 BTC on a loan of USD. Her price is then the
/// function's on the chain's new rows, and it is NOT what her rows of
/// before give at that time (the block's interest in it). Before a loan
/// that leaves nothing owed, a quote says no price.
#[test]
fn the_forced_cover_price_moves_when_another_borrows_the_same_token() {
    let mut host = play_world();
    let view = host.open(POSITION);
    // (Funds of her own for the whole purchase: nothing is borrowed, nothing owed after it.)
    collateral(&mut host, QUOTE, 10_000 * USD);
    let own = asked(&mut host, BUY, BTC / 10, None);
    assert_eq!(
        (
            n(&own["margin"]["owesAfter"]),
            &own["margin"]["atAfter"],
            &own["margin"]["inADayAfter"]
        ),
        (0, &Value::Null, &Value::Null),
        "{own}"
    );
    assert_eq!(
        moved(&mut host, "to_spot", QUOTE, 10_000 * USD).state,
        state::APPLIED
    );
    host.block();
    opens(&mut host, "long");
    let (_, alone) = host.chain.model.line_of("alice", 1).expect("she owes");
    host.act(
        "bob",
        Action::ToMargin {
            market: 1,
            token: QUOTE,
            amount: 100_000 * USD,
        },
    )
    .unwrap();
    host.act("bob", margin_take(BUY, 5 * BTC)).unwrap();
    host.block();
    let owes = owes_now(&mut host, &view);
    let pictured = chain_as_pictured(&host).time;
    assert_ne!(
        pair(&owes["at"]),
        line_of(&alone, pictured).0,
        "it stood still: {owes}"
    );
    assert_eq!(said_line(&owes), chains_line(&host, "alice"), "{owes}");
}

/// Play (a), `name` (long, short), goes on as the model has it (another
/// sells, or buys, 5 BTC an hour) until a first part of alice's collateral
/// is sold for her loan. Answers the units she owed before it, and what
/// the chain did in the action that covered her (carol's).
fn to_her_first_cover(host: &mut Host, name: &str) -> (u128, Outcome) {
    let opened = position(host, "alice").expect("she owes").units;
    for step in &play(name)[2..] {
        let out = match *step {
            StreamOp::Wait(seconds) => {
                host.block_after(seconds);
                continue;
            }
            StreamOp::Take(_, false, base) => host.act("carol", take(1, SELL, base, 1, 1_000)),
            StreamOp::Take(_, true, base) => host.act("carol", take(1, BUY, base, 1_000, 1)),
            other => panic!("the play goes on with hourly trades: {other:?}"),
        }
        .unwrap();
        if position(host, "alice").is_none_or(|p| p.units < opened) {
            return (opened, out);
        }
    }
    panic!("the play covers her");
}

/// A FORCED COVER IN PART OF HER GROUP WRITES THE PRICE ANEW. Play (a),
/// long, goes on as the model has it (another sells 5 BTC an hour) until
/// a first part of her BTC is sold. What she owes and holds is then what
/// the chain's rows say; the picture folded is the picture a reload reads
/// (the figure the cover wrote on her group among it); and her price is
/// the function's on the chain's rows, which read that figure.
#[test]
fn a_forced_cover_in_part_changes_what_is_owed_and_writes_the_price_anew() {
    let mut host = play_world();
    let view = host.open(POSITION);
    opens(&mut host, "long");
    let (opened, _) = to_her_first_cover(&mut host, "long");
    block_and_compare(&mut host, 1, "after the first forced cover");
    let said = host.latest(&view)["positions"][0].clone();
    let p = position(&host, "alice").expect("a part was covered, not all");
    let written = host.chain.model.s2.margin.steps[&(1, p.token, p.step)].ratio;
    assert!(p.units < opened && !written.is_zero(), "{p:?}");
    assert_eq!(
        (n(&said["owes"]["amount"]), pair(&said["held"])),
        (
            owed_on(&chain_as_pictured(&host), "alice"),
            account(&host, "alice")
        ),
        "{said}"
    );
    assert_eq!(
        said_line(&said["owes"]),
        chains_line(&host, "alice"),
        "{said}"
    );
}

/// What a spot purchase of `amount` BTC is quoted, and what the chain would
/// charge for it at the picture's own time: each as (base, quote, fee,
/// what is paid over the fee).
fn purchase(host: &mut Host, amount: u64) -> ([u64; 4], [u64; 4]) {
    let q = quote(host, "SPOT", "BUY", amount, (1_000, 1), Some(0));
    assert!(q["refused"].is_null(), "{q}");
    let out = chain_would(host, "bob", &take(1, BUY, amount, 1_000, 1)).unwrap();
    let ex_model::Answer::Take(t) = &out.result else {
        panic!("a take's answer")
    };
    (
        [
            n(&q["base"]),
            n(&q["quote"]),
            n(&q["fee"]),
            n(&q["surcharge"]),
        ],
        [
            t.base,
            t.quote,
            t.fee,
            out.more.take.as_ref().map_or(0, |t| t.surcharge),
        ],
    )
}

/// AFTER A FORCED COVER A TRADE BACK PAYS MORE THAN THE FEE, AND THE QUOTE
/// SAYS WHAT THE CHAIN CHARGES. Her cover sold BTC to the pool for USD, so
/// the market keeps a no-chase row of USD: for the ten minutes after it a
/// purchase (which hands the pool USD) is held to the price before the
/// cover, on a line that falls to the pool's own. The picture has the row
/// by its event as a reload reads it, the quote of a purchase is the
/// chain's to the atom, and what it pays over the fee falls as the line
/// falls.
#[test]
fn a_trade_back_after_a_forced_cover_is_quoted_as_the_chain_charges_it() {
    let mut host = play_world();
    let _view = host.open(POSITION);
    opens(&mut host, "long");
    to_her_first_cover(&mut host, "long");
    block_and_compare(&mut host, 1, "after the first forced cover");
    let rows = ex_model::cover::chase_rows(&host.chain.model, 1);
    assert_eq!(
        rows.iter().map(|r| r.0).collect::<Vec<_>>(),
        [QUOTE],
        "her cover bought USD from the pool"
    );
    let amount = BTC / 10;
    let (said, charged) = purchase(&mut host, amount);
    assert!(charged[3] > 0, "this play's trade back pays over the fee");
    assert_eq!(said, charged);

    // THE WINDOW ENDS. The average follows the price down for some minutes yet, and each action that
    // steps the clock may sell a little more of her BTC and write the row anew; once an action covers
    // nobody, ten minutes on the row still stands (a reload reads it too) and says nothing: a purchase
    // pays the fee alone, in the quote as on the chain.
    let poke = Action::Two(Action2::Poke { market: 1 });
    let mut quiet = 0;
    for _ in 0..24 {
        host.block_after(600);
        let out = host.act("carol", poke.clone()).unwrap();
        // (Each purchase a cover makes from the pool is a leg of its action.)
        quiet = if out.more.cover_legs.is_empty() {
            quiet + 1
        } else {
            0
        };
        if quiet == 2 {
            break;
        }
    }
    assert_eq!(quiet, 2, "the covers end");
    block_and_compare(&mut host, 1, "after the no-chase window");
    let rows = ex_model::cover::chase_rows(&host.chain.model, 1);
    assert_eq!(rows.len(), 1, "the row stands after its window");
    let (later, charged_later) = purchase(&mut host, amount);
    assert_eq!(later, charged_later);
    assert_eq!(later[3], 0, "{later:?} after {said:?}");
}

const COVERS: &str = "{ history(last: 100, what: [\"FORCED_COVER\"]) { what market side order token amount incoming base quote fee feeToken avg { quote base } mode borrowed repaid interest loanToken to time } historyState { behind failed } }";

/// What the exchange says of alice's forced covers at ONE hand-over, or of
/// those her margin account has yet to hand over for: what was sold of her
/// collateral, what of the loan that paid back, the charge, and the time
/// of the newest of those covers (the cover's own second).
type Handed = (u64, u64, u64, u32);

/// The hand-overs for alice in one action, in their order: what the chain
/// says of each to her alone (its events 15). `owed`: the token they must
/// name.
fn her_covers(out: &Outcome, owed: u32) -> Vec<Handed> {
    out.more
        .events
        .iter()
        .filter_map(|e| match e {
            Event2::Cover(CoverEvent::Covered {
                account,
                token,
                sold,
                repaid,
                charge,
                time,
                ..
            }) if account == "alice" => {
                assert_eq!(*token, owed);
                Some((*sold, *repaid, *charge, *time))
            }
            _ => None,
        })
        .collect()
}

/// The covers alice's margin account has YET to hand over for, as the
/// model's own read of her loan says them (none: it is to date).
fn yet_to_hand_over(host: &Host) -> Option<Handed> {
    let now = host.chain.model.position("alice", 1)?;
    (now.covers > 0).then_some((now.owes, now.repaid, now.charge, now.time))
}

/// Her history's lines of `hers` (in the order they came), newest first.
/// `side`: SELL, BTC was sold for the USD owed; BUY, BTC was bought back
/// with her USD. A line's time is the time the exchange says of it.
fn cover_lines(hers: &[Handed], side: &str) -> Vec<Value> {
    let (owed, sold_token) = if side == "SELL" {
        (QUOTE, BASE)
    } else {
        (BASE, QUOTE)
    };
    hers.iter()
        .rev()
        .map(|&(sold, repaid, charge, time)| {
            let (base, quote) = if side == "SELL" {
                (sold, repaid)
            } else {
                (repaid, sold)
            };
            json!({
                "what": "FORCED_COVER", "market": 1, "side": side, "order": null, "token": owed,
                "amount": repaid, "incoming": false, "base": base, "quote": quote, "fee": charge,
                "feeToken": sold_token, "avg": { "quote": quote, "base": base }, "mode": "MARGIN",
                "borrowed": 0, "repaid": repaid, "interest": null, "loanToken": owed, "to": null,
                "time": time,
            })
        })
        .collect()
}

/// A FORCED COVER IS A LINE OF THE COVERED PERSON'S HISTORY, though she
/// did nothing: another person's action handed over for it. Play (a), long
/// and short, to the first hand-over (in another's trade), and five
/// minutes on a second (another's poke, which leaves its sender no line at
/// all). Each line says what the exchange says of the hand-over (its event
/// to her alone): what was sold of her collateral, what of the loan that
/// paid back, the charge, in atoms of the token sold, which the line
/// names, and the cover's own time. Long: BTC was sold for the USD owed
/// (SELL; the charge is BTC). Short: BTC was bought back with her USD
/// (BUY; the charge is USD). A cover her account has yet to hand over for
/// is a line too, as the exchange's read of her loan says it. What the
/// lines of the hand-overs say was sold is what left her margin account.
#[test]
fn a_forced_cover_is_a_line_of_the_covered_persons_history() {
    for (name, side, owed, sold_token) in
        [("long", "SELL", QUOTE, BASE), ("short", "BUY", BASE, QUOTE)]
    {
        let mut host = play_world();
        let _view = host.open(POSITION);
        let history = host.open(COVERS);
        opens(&mut host, name);
        assert_eq!(host.latest(&history)["history"], json!([]), "{name}");
        let had = row(&host, "alice", sold_token);
        // The lines of the hand-overs so far and, the newest, of what waits.
        let lines = |host: &Host, handed: &[Handed]| {
            let mut all = handed.to_vec();
            all.extend(yet_to_hand_over(host));
            cover_lines(&all, side)
        };

        // ANOTHER'S TRADE hands over for her first cover.
        let (_, out) = to_her_first_cover(&mut host, name);
        host.block();
        let mut handed = her_covers(&out, owed);
        assert!(!handed.is_empty(), "{name}: the trade handed over for her");
        let shown = host.latest(&history);
        assert_eq!(
            shown["historyState"],
            json!({ "behind": false, "failed": null }),
            "{name}: {shown}"
        );
        let first = lines(&host, &handed);
        assert_eq!(shown["history"], json!(first), "{name}");
        assert!(
            handed.iter().all(|h| h.2 > 0 && h.2 < h.0),
            "{name}: {handed:?}"
        );

        // ANOTHER'S POKE covers her again: an action that leaves its sender no line.
        host.block_after(300);
        let out = host
            .act("carol", Action::Two(Action2::Poke { market: 1 }))
            .unwrap();
        host.block();
        handed.extend(her_covers(&out, owed));
        let second = lines(&host, &handed);
        assert!(second.len() > first.len(), "{name}: the poke covered her");
        assert_eq!(host.latest(&history)["history"], json!(second), "{name}");
        assert_eq!(
            had - row(&host, "alice", sold_token),
            handed.iter().map(|h| h.0).sum::<u64>(),
            "{name}: what the lines of the hand-overs say was sold left her margin account"
        );
    }
}

/// A FORCED COVER IS SAID AT ONCE, BEFORE HER MARGIN ACCOUNT HAS HANDED
/// OVER FOR IT, and with no press of hers. A cover writes the record of
/// the group her loan stands in and nothing of hers: no event names her,
/// her loan's row and her margin account's rows stand as they were. (Here
/// no action hands over for another's loan: the market's keeper set that
/// count to nought, so hers waits for an action of her own.) Play (a),
/// long and short, until another's trade covers her, and five minutes on
/// another's poke covers her again. Each time what a view is told is what
/// the exchange's own read of her loan says: what she owes after the
/// covers, her margin account LESS what they sold (which leaves it at the
/// hand-over), the forced-cover price of the loan as it now is, and ONE
/// line in her history for all of them. THEN AN ACTION OF HER OWN HANDS
/// OVER (a deposit of one atom, made on another device): the exchange's
/// event to her says the covers the hand-over was for, the line is that
/// event's, the account is its rows, and what is held is what a reload
/// reads.
#[test]
fn a_forced_cover_is_said_before_the_margin_account_has_handed_over_for_it() {
    for (name, side, owed, sold_token) in
        [("long", "SELL", QUOTE, BASE), ("short", "BUY", BASE, QUOTE)]
    {
        let mut host = play_world();
        let mut params = host.chain.model.s2.markets[&1].params;
        params.cover.sweep = 0;
        host.act("ex", Action::Two(Action2::SetParams { market: 1, params }))
            .unwrap();
        host.block();
        let view = host.open(POSITION);
        let history = host.open(COVERS);
        opens(&mut host, name);
        let had = (row(&host, "alice", BASE), row(&host, "alice", QUOTE));
        let written = position(&host, "alice").expect("she owes");
        let rows = |host: &Host| (row(host, "alice", BASE), row(host, "alice", QUOTE));
        let mut lines = host.latest(&history);
        // (The newest answer; the one before while no other came.)
        let mut history_now = |host: &mut Host| {
            if let Some((_, _, answer)) = host.answers(&history).pop() {
                lines = answer["data"].clone();
            }
            lines.clone()
        };
        let current = json!({ "behind": false, "failed": null });
        // What a view is told of her loan, her account and her history is what the exchange's read says.
        let mut as_read = |host: &mut Host, waits: Handed, at: &str| {
            let said = host.latest(&view)["positions"][0].clone();
            assert_eq!(
                (n(&said["owes"]["amount"]), pair(&said["held"])),
                (
                    owed_on(&chain_as_pictured(host), "alice"),
                    account(host, "alice")
                ),
                "{name}, {at}: {said}"
            );
            let held = pair(&said["held"]);
            let sold = if sold_token == BASE {
                had.0 - held.0
            } else {
                had.1 - held.1
            };
            assert_eq!(sold, waits.0, "{name}, {at}: {said}");
            assert_eq!(
                said_line(&said["owes"]),
                chains_line(host, "alice"),
                "{name}, {at}: {said}"
            );
            assert_eq!(
                history_now(host),
                json!({ "history": cover_lines(&[waits], side), "historyState": current }),
                "{name}, {at}"
            );
        };

        // ANOTHER'S TRADE covers her. Nothing of hers is written and nothing is said to her.
        let mut covered = None;
        for step in &play(name)[2..] {
            let out = match *step {
                StreamOp::Wait(seconds) => {
                    host.block_after(seconds);
                    continue;
                }
                StreamOp::Take(_, false, base) => host.act("carol", take(1, SELL, base, 1, 1_000)),
                StreamOp::Take(_, true, base) => host.act("carol", take(1, BUY, base, 1_000, 1)),
                other => panic!("the play goes on with hourly trades: {other:?}"),
            }
            .unwrap();
            if yet_to_hand_over(&host).is_some() {
                covered = Some(out);
                break;
            }
        }
        let out = covered.expect("the play covers her");
        host.block();
        let first = yet_to_hand_over(&host).expect("a cover");
        let now = host.chain.model.position("alice", 1).expect("her loan");
        assert!(now.units < written.units && first.0 > 0, "{name}: {now:?}");
        assert_eq!(
            (
                her_covers(&out, owed),
                position(&host, "alice"),
                rows(&host)
            ),
            (vec![], Some(written.clone()), had),
            "{name}: nothing was handed over"
        );
        as_read(&mut host, first, "after another's trade");

        // ANOTHER'S POKE covers her again, and she has still done nothing.
        host.block_after(300);
        let out = host
            .act("carol", Action::Two(Action2::Poke { market: 1 }))
            .unwrap();
        host.block();
        let both = yet_to_hand_over(&host).expect("two covers");
        assert!(both.0 > first.0 && both.3 > first.3, "{name}: {both:?}");
        assert_eq!(
            (
                her_covers(&out, owed),
                position(&host, "alice"),
                rows(&host)
            ),
            (vec![], Some(written), had),
            "{name}: nothing was handed over"
        );
        as_read(&mut host, both, "after another's poke");

        // HER OWN ACTION hands over. (Its clock step comes first and may cover her once more: what the
        // exchange's read says after another's poke at that same second, on a copy of the chain, is what
        // her hand-over is for.)
        let mut copy = host.chain.clone();
        copy.act("carol", &Action::Two(Action2::Poke { market: 1 }))
            .unwrap();
        let due = copy
            .model
            .position("alice", 1)
            .map(|now| (now.owes, now.repaid, now.charge, now.time))
            .expect("her loan");
        let out = host
            .act(
                "alice",
                Action::ToMargin {
                    market: 1,
                    token: sold_token,
                    amount: 1,
                },
            )
            .unwrap();
        assert_eq!(her_covers(&out, owed), [due], "{name}");
        block_and_compare(&mut host, 1, "after her hand-over");
        assert_eq!(yet_to_hand_over(&host), None, "{name}");
        let said = host.latest(&view)["positions"][0].clone();
        assert_eq!(
            (n(&said["owes"]["amount"]), pair(&said["held"])),
            (owed_on(&chain_as_pictured(&host), "alice"), rows(&host)),
            "{name}: {said}"
        );
        assert_eq!(
            history_now(&mut host),
            json!({ "history": cover_lines(&[due], side), "historyState": current }),
            "{name}: after her hand-over"
        );
    }
}

/// A COVER MADE AFTER THE HAND-OVER, IN THE SAME ACTION, IS NOT MISSED.
/// One action can hand over for her and THEN cover her again: its clock
/// step covers her (the average moved over the hour) and hands over, and
/// its own effect then makes a further cover due (bob buys on a loan of
/// the token she owes), for which it hands over no more. The exchange's
/// events come by their kind, not in the order they were made: both
/// covers' events first, then her hand-over's and her loan's row as the
/// hand-over wrote it. That row is not her loan as it truly is: the second
/// cover is not in it. A view is told what the exchange's read says: what
/// she owes after both, her account less what the second sold, a line for
/// the hand-over and a line for the cover that waits.
#[test]
fn a_cover_made_after_the_hand_over_in_the_same_action_is_not_missed() {
    let mut host = play_world();
    let view = host.open(POSITION);
    let history = host.open(COVERS);
    opens(&mut host, "long");
    // (bob's own USD, for his purchase on loan later.)
    host.act(
        "bob",
        Action::ToMargin {
            market: 1,
            token: QUOTE,
            amount: 100_000 * USD,
        },
    )
    .unwrap();
    let (_, out) = to_her_first_cover(&mut host, "long");
    let mut handed = her_covers(&out, QUOTE);
    assert_eq!(yet_to_hand_over(&host), None, "handed over in that action");

    host.block_after(3600);
    let out = host.act("bob", margin_take(BUY, 5 * BTC)).unwrap();
    host.block();
    let then = her_covers(&out, QUOTE);
    let waits = yet_to_hand_over(&host);
    assert!(
        !then.is_empty() && waits.is_some(),
        "the action handed over for her and then covered her again: {then:?}, {waits:?}"
    );
    handed.extend(then);
    let said = host.latest(&view)["positions"][0].clone();
    assert_eq!(
        (n(&said["owes"]["amount"]), pair(&said["held"])),
        (
            owed_on(&chain_as_pictured(&host), "alice"),
            account(&host, "alice")
        ),
        "{said}"
    );
    assert_eq!(
        said_line(&said["owes"]),
        chains_line(&host, "alice"),
        "{said}"
    );
    handed.extend(waits);
    assert_eq!(
        host.latest(&history)["history"],
        json!(cover_lines(&handed, "SELL"))
    );
    block_and_compare(&mut host, 1, "after a cover that followed the hand-over");
}

/// The history's lines with every figure a forced cover's line has.
const LINES: &str = "{ history(last: 100) { what market side order token amount incoming base quote fee feeToken avg { quote base } mode borrowed repaid interest loanToken to time } }";

/// A FORCED COVER'S LINE IS KEPT BACK LIKE HER OTHER LINES WHILE HER
/// TRANSFERS ARE NOT READ DOWN TO IT. Play (a), long, to her first cover;
/// then sixty deposits of hers, and her transfers come a short page at a
/// time (the token service walks so many records a call). A view that asks
/// for 26 lines is given her 26 newest deposits, read page after page, and
/// not the first short page of them with the cover's line put under it (a
/// deposit that was not read yet belongs above that line). Once her
/// transfers are read down to the oldest, the cover's line stands right
/// under her sixty deposits, as the exchange says it.
#[test]
fn a_forced_covers_line_is_not_shown_above_deposits_that_were_not_read_yet() {
    let mut host = play_world();
    let _view = host.open(POSITION);
    opens(&mut host, "long");
    let (_, out) = to_her_first_cover(&mut host, "long");
    host.block();
    host.block_after(100);
    for k in 0..60u64 {
        host.chain
            .transfer(
                "alice",
                BASE,
                &Address::wallet("alice"),
                &Address::spot("alice"),
                1 + k,
                "deposit",
            )
            .unwrap();
        if k % 7 == 6 {
            host.block();
        }
    }
    host.block();
    // What the exchange says of her covers: the hand-over's and, the newest, what waits.
    let mut covers = her_covers(&out, QUOTE);
    covers.extend(yet_to_hand_over(&host));
    host.chain.tokens.walk_cap = 25;

    let page = host.now("{ history(last: 26) { what amount } }");
    let said: Vec<(String, u64)> = page["history"]
        .as_array()
        .unwrap_or_else(|| panic!("the history: {page}"))
        .iter()
        .map(|l| (l["what"].as_str().unwrap().to_string(), n(&l["amount"])))
        .collect();
    let newest: Vec<(String, u64)> = (0..26).map(|k| ("DEPOSIT".to_string(), 60 - k)).collect();
    assert_eq!(said, newest, "her 26 newest deposits");

    // All of it: her sixty deposits, and right under them the cover's line.
    let whole = host.now(LINES);
    let all = whole["history"]
        .as_array()
        .unwrap_or_else(|| panic!("the history: {whole}"));
    let (above, under) = all.split_at(all.len().min(60));
    let forced: Vec<Value> = under
        .iter()
        .take_while(|l| l["what"] == json!("FORCED_COVER"))
        .cloned()
        .collect();
    assert_eq!(
        (
            above.iter().all(|l| l["what"] == json!("DEPOSIT")),
            forced.is_empty(),
            json!(forced)
        ),
        (true, false, json!(cover_lines(&covers, "SELL"))),
        "{whole}"
    );
}

// ------------------------------------------------------------- the tape

const TAPE: &str = "{ trades(market: 1, last: 100) { seq side base quote px { m x } time cover } }";

/// What a forced cover feeds nothing of: the market's last price, the
/// close before today and the day's figures, and the hour's candles.
const FIGURES: &str = "{ market(id: 1) { last { m x } prevClose { m x } day { start open { m x } high { m x } low { m x } close { m x } base quote } } candles(market: 1, interval: 3600, last: 3) { start open { m x } high { m x } low { m x } close { m x } base quote } }";

/// A row of the tape as a view is told it: its number, the side, the base
/// and the quote, the price's two figures, the time, the mark.
type TapeRow = (u64, String, u64, u64, u64, i64, u64, bool);

fn tape_said(answer: &Value) -> Vec<TapeRow> {
    answer["trades"]
        .as_array()
        .expect("the tape's rows")
        .iter()
        .map(|v| {
            (
                n(&v["seq"]),
                v["side"].as_str().expect("a side").to_string(),
                n(&v["base"]),
                n(&v["quote"]),
                n(&v["px"]["m"]),
                v["px"]["x"].as_i64().expect("x"),
                n(&v["time"]),
                v["cover"].as_bool().expect("the mark"),
            )
        })
        .collect()
}

/// THE TAPE AS THE EXCHANGE'S OWN EVENTS SAY IT, newest first: every event
/// 3 and every event 13 of market 1 the chain sent, by their numbers.
/// Event 3 is a trade's row as it stands. Event 13 is read here by the
/// rule itself (not by the plugin, not by the mock's ring): where the
/// QUOTE was owed, base was SOLD for it (`sold` the base, `bought` the
/// quote); where the BASE was owed, it was BOUGHT back (`bought` the
/// base, `sold` the quote); the price is the quote over the base; the time
/// is the event's own; the row is marked. NO ROW where either amount is 0.
fn chains_tape(chain: &MockEx) -> Vec<TapeRow> {
    let word = |side: u8| if side == BUY { "BUY" } else { "SELL" }.to_string();
    let mut rows: Vec<TapeRow> = Vec::new();
    for sent in chain.blocks.iter().flat_map(|b| &b.sent) {
        match sent {
            Sent::One(Event::Traded {
                market: 1,
                side,
                base,
                quote,
                px,
                time,
                seq,
                ..
            }) => rows.push((
                *seq,
                word(*side),
                *base,
                *quote,
                px.m as u64,
                px.x as i64,
                *time as u64,
                false,
            )),
            Sent::Two(Event2::Cover(CoverEvent::CoverMade {
                market: 1,
                token,
                time,
                bought,
                sold,
                seq,
                ..
            })) => {
                let (side, base, quote) = if *token == QUOTE {
                    (SELL, *sold, *bought)
                } else {
                    (BUY, *bought, *sold)
                };
                if let Some(px) = Px::floor(quote, base) {
                    rows.push((
                        *seq,
                        word(side),
                        base,
                        quote,
                        px.m as u64,
                        px.x as i64,
                        *time as u64,
                        true,
                    ));
                }
            }
            _ => {}
        }
    }
    rows.sort();
    rows.reverse();
    rows
}

/// The events 13 of one action, in their order: the token owed, what was
/// bought of it, what was sold for it, the cover's own time, its number.
fn covers_made(out: &Outcome) -> Vec<(u32, u64, u64, u32, u64)> {
    out.more
        .events
        .iter()
        .filter_map(|e| match e {
            Event2::Cover(CoverEvent::CoverMade {
                token,
                bought,
                sold,
                time,
                seq,
                ..
            }) => Some((*token, *bought, *sold, *time, *seq)),
            _ => None,
        })
        .collect()
}

/// The number of the action's own trade (its event 3), if it traded.
fn trade_made(out: &Outcome) -> Option<u64> {
    out.events.iter().find_map(|e| match e {
        Event::Traded { seq, .. } => Some(*seq),
        _ => None,
    })
}

/// A FORCED COVER IS A ROW OF THE MARKET'S TAPE: marked, under its own
/// number, said from the exchange's event 13 as it is heard and read the
/// same from the node. Play (a), long.
///
/// Another's trade covers her: the tape has the cover's row (base SOLD for
/// the quote owed, at the cover's own price) and, under the number after,
/// that action's own trade, not marked. Five minutes on another's poke
/// covers her again, in a block with no trade at all: the cover is the
/// tape's newest row AND NOTHING ELSE MOVED (the last price, the day's
/// figures and the hour's candles are what they were). Then two covers
/// one of whose amounts is nothing (no play makes one; the mock is told
/// them) and a trade, in one block: each took a number, neither has a
/// row, and the trade's number is the one after. At every step the tape a
/// view is told is the exchange's events (a cover's row marked, a trade's
/// not), and the picture kept by events is the picture a reload reads.
#[test]
fn a_forced_cover_is_a_marked_row_of_the_tape_and_feeds_nothing_else() {
    let mut host = play_world();
    let _view = host.open(POSITION);
    let tape = host.open(TAPE);
    let figures = host.open(FIGURES);
    opens(&mut host, "long");
    let mut shown = [host.latest(&tape), host.latest(&figures)];
    // (The newest answer of a view; the one before while no other came.)
    let mut now = |host: &mut Host, of: &Query| {
        let at = if of.request == tape.request { 0 } else { 1 };
        if let Some((_, _, answer)) = host.answers(of).pop() {
            shown[at] = answer["data"].clone();
        }
        shown[at].clone()
    };

    // ANOTHER'S TRADE COVERS HER: the cover's row, and that action's own trade under the number after.
    let (_, out) = to_her_first_cover(&mut host, "long");
    host.block();
    // (The play: the action made a cover of the quote owed and then its own trade, which carries the
    // number after the cover's.)
    let (made, traded) = (covers_made(&out), trade_made(&out).expect("carol traded"));
    let &(token, _, _, _, seq) = made.last().expect("the trade covered her");
    assert_eq!((token, traded), (QUOTE, seq + 1));
    let said = tape_said(&now(&mut host, &tape));
    assert_eq!(said, chains_tape(&host.chain));
    block_and_compare(&mut host, 1, "after the first forced cover");

    // ANOTHER'S POKE COVERS HER AGAIN, in a block with no trade: nothing but the tape moved.
    host.block_after(300);
    let before = now(&mut host, &figures);
    assert!(
        !before["market"]["last"].is_null() && !before["candles"][0].is_null(),
        "{before}"
    );
    let out = host
        .act("carol", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    host.block();
    assert!(
        !covers_made(&out).is_empty() && trade_made(&out).is_none(),
        "the poke covered her and traded nothing"
    );
    assert_eq!(
        now(&mut host, &figures),
        before,
        "a cover feeds no last price, no day figure and no candle"
    );

    // TWO COVERS OF NOTHING, THEN A TRADE, in one block: each has its number and no row.
    let none_sold = host.chain.cover_made(1, QUOTE, 5, 0);
    let none_bought = host.chain.cover_made(1, QUOTE, 0, 5);
    let out = host.act("bob", take(1, BUY, 1_000, 1_000, 1)).unwrap();
    host.block();
    let after = covers_made(&out)
        .iter()
        .map(|c| c.4)
        .chain(trade_made(&out))
        .min()
        .expect("bob traded");
    assert_eq!(
        (none_bought, after),
        (none_sold + 1, none_sold + 2),
        "each took the block's next number, and what was made next carries the one after"
    );
    // (Neither number has a row: the exchange's events, read by the rule, give none.)
    let said = tape_said(&now(&mut host, &tape));
    assert_eq!(said, chains_tape(&host.chain));
    block_and_compare(&mut host, 1, "after two covers of nothing");
}

/// A SHORT'S FORCED COVER ON THE TAPE IS A PURCHASE. Play (a), short: she
/// owes BTC, and another's purchase makes the exchange buy BTC back with
/// her USD. The tape a view is told is the exchange's events: the cover's
/// row is BUY, the base what was bought, the quote what was sold for it,
/// at the cover's own price and time, marked, under that action's own
/// trade; and the picture kept by events is the picture a reload reads.
#[test]
fn a_shorts_forced_cover_is_a_purchase_on_the_tape() {
    let mut host = play_world();
    let _view = host.open(POSITION);
    let tape = host.open(TAPE);
    opens(&mut host, "short");
    let (_, out) = to_her_first_cover(&mut host, "short");
    host.block();
    // (The play: the action made a cover of the base owed.)
    let made = covers_made(&out);
    assert_eq!(made.last().map(|c| c.0), Some(BASE), "{made:?}");
    let said = tape_said(&host.latest(&tape));
    assert_eq!(said, chains_tape(&host.chain));
    block_and_compare(&mut host, 1, "after a short's forced cover");
}

/// THE PAGES OF THE TAPE ACROSS A FORCED COVER AND ACROSS A NUMBER THAT HAS
/// NO ROW. The chain has more rows than a page before the device opens the
/// market: play (a), long, to her first cover; a poke's cover five minutes
/// on; she pays the loan off, so nothing covers any more; then, in one
/// block, a cover of nothing (its number has no row) and a trade; and 99
/// trades after it. So the market's read gives the newest 100, whose
/// oldest is that trade: the number under it has no row and the row under
/// that is a cover's.
///
/// The view's first page is the newest 100. The page under it is read from
/// the node ONCE, asked with the oldest number held, and begins with the
/// cover's row, marked; the two pages together are the exchange's events,
/// each row once. From the picture then: a page asked with the number
/// that has no row begins with the row under it, and one asked with a
/// cover's number begins with the row under the cover. A row of the read
/// without the mark is no answer the plugin takes.
#[test]
fn the_pages_of_the_tape_cross_a_forced_cover_and_a_number_without_a_row() {
    let mut host = play_world();
    let steps = play("long");
    let StreamOp::Put(_, 1, own) = steps[0] else {
        panic!("the play begins with her own USD: {:?}", steps[0])
    };
    let StreamOp::Buy(_, base) = steps[1] else {
        panic!("then her purchase on loan: {:?}", steps[1])
    };
    let put = |amount: u64| Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount,
    };
    host.act("alice", put(own)).unwrap();
    host.block();
    host.act("alice", margin_take(BUY, base)).unwrap();
    host.block();
    let (_, out) = to_her_first_cover(&mut host, "long");
    let first = *covers_made(&out).last().expect("the trade covered her");
    host.block_after(300);
    let out = host
        .act("carol", Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    let poked = *covers_made(&out).last().expect("the poke covered her");
    host.block();
    // She pays the loan off: nothing covers any more, and each trade is one row. (The newest cover is the
    // poke's, or one her own payment's action made before it paid.)
    let owes = owed(&host, "alice");
    let out = host.act("alice", put(owes + owes / 100)).unwrap();
    assert!(position(&host, "alice").is_none(), "nothing is owed");
    let newest_cover = covers_made(&out).last().map_or(poked.4, |c| c.4);
    host.block();
    let nothing = host.chain.cover_made(1, QUOTE, 0, 5);
    let out = host.act("bob", take(1, BUY, 1_000, 1_000, 1)).unwrap();
    assert!(covers_made(&out).is_empty(), "{out:?}");
    let boundary = trade_made(&out).expect("bob traded");
    assert_eq!(boundary, nothing + 1);
    host.block();
    for i in 0..99 {
        let action = if i % 2 == 0 {
            take(1, SELL, 1_000, 1, 1_000)
        } else {
            take(1, BUY, 1_000, 1_000, 1)
        };
        let out = host.act("bob", action).unwrap();
        assert!(covers_made(&out).is_empty() && trade_made(&out).is_some());
        if i % 3 == 2 {
            host.block();
        }
    }
    host.block();
    let chains = chains_tape(&host.chain);
    assert!(chains.len() > 100 && chains.len() < 200, "{}", chains.len());
    assert_eq!(chains[99].0, boundary, "the newest 100 end at that trade");
    assert_eq!(
        (chains[100].0, chains[100].7),
        (newest_cover, true),
        "under it, past the number without a row, a cover"
    );

    // THE DEVICE OPENS THE MARKET: the newest 100.
    host.reads_taken();
    let tape = host.open(TAPE);
    assert_eq!(tape_said(&host.latest(&tape)), chains[..100]);
    // THE PAGE UNDER IT: read from the node once, asked with the oldest number held. It begins past the number
    // without a row, with a cover's row.
    let page = |before: u64| {
        format!("{{ trades(market: 1, last: 100, before: \"{before}\") {{ seq side base quote px {{ m x }} time cover }} }}")
    };
    let from = |host: &mut Host, before: u64| tape_said(&host.now(&page(before)));
    host.reads_taken();
    assert_eq!(
        from(&mut host, boundary),
        chains[100..],
        "the older rows, the covers marked"
    );
    // (One read, and no other: the node has none older, and is not asked again.)
    let asked: Vec<String> = host
        .reads_taken()
        .into_iter()
        .filter(|r| r.contains("trades("))
        .collect();
    assert_eq!(
        asked,
        [format!(
            "query {{ public {{ trades(market: 1, last: 100, before: {boundary}) {{ seq side base quote px {{ m x }} time cover }} }} }}"
        )]
    );
    // FROM THE PICTURE NOW. A page asked with the number that has no row begins with the row under it; one
    // asked with a cover's own number begins with the row under the cover.
    assert_eq!(from(&mut host, nothing), chains[100..]);
    let at = chains
        .iter()
        .position(|r| r.0 == first.4)
        .expect("the first cover's row");
    assert!(chains[at].7 && at + 1 < chains.len(), "{at}");
    assert_eq!(from(&mut host, first.4), chains[at + 1..]);

    // (The mark is the exchange's to say on every row: a row without it is no answer the plugin takes.)
    let answer = host.chain.answer(None, &wire::trades_query(1, boundary));
    assert_eq!(
        wire::trades(answer.as_bytes()).map(|rows| rows.len()),
        Ok(chains.len() - 100)
    );
    let mut without: Value = serde_json::from_str(&answer).unwrap();
    let row = without["data"]["public"]["trades"][0]
        .as_object_mut()
        .expect("a row");
    assert_eq!(row.remove("cover"), Some(json!(true)));
    let failed = wire::trades(without.to_string().as_bytes()).unwrap_err();
    assert!(failed.contains("cover"), "{failed}");
}

/// A name the coding of an account does not hold (its number's text is `#`
/// and 13 characters): names.rs. The tape is everybody's; the person
/// signed in is the one whose device keeps its pages.
const HASHED: &str = "tkbznonku";

/// The page of the tape under `before`, as a view asks it.
fn older(before: u64) -> String {
    format!("{{ trades(market: 1, last: 100, before: \"{before}\") {{ seq side base quote px {{ m x }} time cover }} }}")
}

/// Bob's small trades, `n` of them, three a block: each is one row of the tape.
fn small_trades(host: &mut Host, n: u32) {
    for i in 0..n {
        let action = if i % 2 == 0 {
            take(1, SELL, 1_000, 1, 1_000)
        } else {
            take(1, BUY, 1_000, 1_000, 1)
        };
        host.act("bob", action).unwrap();
        if i % 3 == 2 {
            host.block();
        }
    }
    host.block();
}

/// THE ONE PAGE THE DEVICE KEEPS (`ClosedPage`): its key in the device's
/// table, and the page, read by the library.
fn kept_page(host: &Host) -> (Vec<u8>, ex_client_plugin::ClosedPage) {
    let rows = &host.store.tables["ClosedPage"];
    let (key, row) = rows.iter().next().expect("a kept page");
    (key.clone(), psio::from_pssz(row).expect("the kept row"))
}

/// A page of the tape AS AN EARLIER FORM OF THE READ SAID IT: its rows
/// without the mark.
fn unmarked(text: &str, body: String) -> String {
    if !text.contains("trades(") {
        return body;
    }
    let mut body: Value = serde_json::from_str(&body).unwrap();
    for row in body["data"]["public"]["trades"]
        .as_array_mut()
        .expect("the page's rows")
    {
        row.as_object_mut()
            .expect("a row")
            .remove("cover")
            .expect("the mark");
    }
    body.to_string()
}

/// The page the device keeps is put back as an earlier form of the read
/// kept it (`unmarked`), by the library.
fn keep_unmarked(host: &mut Host) {
    let (key, mut page) = kept_page(host);
    page.body = unmarked("trades(", String::from_utf8(page.body).unwrap()).into_bytes();
    host.store
        .tables
        .get_mut("ClosedPage")
        .unwrap()
        .insert(key, psio::to_pssz(&page));
}

/// A PAGE OF OLDER TRADES KEPT ON THE DEVICE THAT IS NO ANSWER ANY MORE IS
/// DROPPED AND ASKED OF THE NODE AGAIN, ONCE. A kept page is never read
/// again; one kept under an earlier form of the read (here: rows without
/// the mark of a forced cover) would so fail on that device for good.
///
/// More rows than a page on the chain. The device reads the page under the
/// newest 100 and keeps it. That page is then on the device as the earlier
/// form kept it, and the module starts anew: the page asked again is the
/// older rows, as the node says them now, and what the node said is kept in
/// the other's place. Then the same, where THE NODE ITSELF ANSWERS IN THE
/// EARLIER FORM: the page is that query's failure, in the reader's words;
/// the node was asked ONCE; and the device keeps neither page. For a person
/// signed in under a name the coding holds and under one it does not.
#[test]
fn a_kept_page_of_the_tape_that_is_no_answer_any_more_is_dropped_and_asked_again_once() {
    for user in ["alice", HASHED] {
        let mut host = play_world();
        small_trades(&mut host, 130);
        let chains = chains_tape(&host.chain);
        let oldest = chains[99].0;
        host.sign_in(user);
        let tape = host.open(TAPE);
        host.latest(&tape);
        host.now(&older(oldest));
        let (key, _) = kept_page(&host);
        let as_the_node_said = host.store.get("ClosedPage", &key);

        // KEPT UNDER AN EARLIER FORM, and the module as new over the same device.
        keep_unmarked(&mut host);
        host.sign_in(user);
        let tape = host.open(TAPE);
        host.latest(&tape);
        assert_eq!(
            tape_said(&host.now(&older(oldest))),
            chains[100..],
            "{user}: the older rows, asked of the node again"
        );
        assert_eq!(
            host.store.get("ClosedPage", &key),
            as_the_node_said,
            "{user}: and what the node said is kept in the other's place"
        );

        // THE SAME, AND THE NODE ANSWERS IN THE EARLIER FORM TOO.
        keep_unmarked(&mut host);
        host.sign_in(user);
        host.reform = Some(unmarked);
        let tape = host.open(TAPE);
        host.latest(&tape);
        host.reads_taken();
        let page = host.open(&older(oldest));
        let said = host.latest_response(&page);
        assert!(
            said["data"]["trades"].is_null()
                && said["errors"][0]["message"]
                    .as_str()
                    .is_some_and(|words| words.contains("cover")),
            "{user}: the page is that query's failure: {said}"
        );
        let asked: Vec<String> = host
            .reads_taken()
            .into_iter()
            .filter(|r| r.contains("trades("))
            .collect();
        assert_eq!(
            asked,
            [format!(
                "query {{ public {{ trades(market: 1, last: 100, before: {oldest}) {{ seq side base quote px {{ m x }} time cover }} }} }}"
            )],
            "{user}: the node was asked once"
        );
        assert_eq!(
            host.store.get("ClosedPage", &key),
            None,
            "{user}: and the device keeps neither page"
        );
    }
}

/// "THE NODE HAS NONE OLDER" IS SAID ANEW WHEN A RELOAD REPLACES THE TAPE.
/// A market opened with fewer rows than a page has none older at the node,
/// and the node is not asked. That was said of THAT tape: after a reload
/// puts the newest 100 in its place, the rows under them are the node's to
/// give.
///
/// The device opens the market with five rows on its tape. It then hears
/// nothing (its subscription is lost) while more rows than a page are
/// made. The person refreshes: the newest 100 take the tape's place. The
/// page under the oldest of them is the older rows, as the exchange's
/// events say them. For a person signed in under a name the coding holds
/// and under one it does not.
#[test]
fn none_older_is_said_anew_when_a_reload_replaces_the_tape() {
    for user in ["alice", HASHED] {
        let mut host = play_world();
        small_trades(&mut host, 5);
        host.sign_in(user);
        let tape = host.open(TAPE);
        host.latest(&tape);
        host.end_subscriptions("lost");
        small_trades(&mut host, 130);
        host.view("refresh", psio::to_pssz(&())).unwrap();
        let chains = chains_tape(&host.chain);
        assert_eq!(
            tape_said(&host.now(&older(chains[99].0))),
            chains[100..],
            "{user}: the rows under the newest 100 are asked of the node"
        );
    }
}

/// THE JOIN'S LOAN WORLD (`Ex/tests`, the join's second world), on the
/// mock: margin and the band open; market 1 made by carol, 10,000,000 base
/// and 20,000,000 quote atoms in its pool at 0.3%, which is what lends; bob
/// short (2,000,000 quote in his margin account, 400,000 base sold from it
/// on a loan); `who` with 200,000 quote in their margin account and 200,000
/// base bought from it on a loan of the quote they lack. The block is
/// ended. Whoever a test has sign in, signs in after this.
fn loan_world(who: &str) -> Host {
    let mut ledger = ledger();
    if !["alice", "bob", "carol"].contains(&who) {
        for id in [BASE, QUOTE, OTHER] {
            ledger
                .issue(&Address::spot(who), id, 1_000_000_000, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(who), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    let mut host = Host::on(ledger);
    host.act(
        "ex",
        Action::Two(Action2::SetOpen {
            bits: bit::MARGIN | bit::BAND,
        }),
    )
    .unwrap();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 10_000_000,
            quote_amount: 20_000_000,
            fee_ppm: 3000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    for (person, collateral, side, amount) in [
        ("bob", 2_000_000, SELL, 400_000),
        (who, 200_000, BUY, 200_000),
    ] {
        host.act(
            person,
            Action::ToMargin {
                market: 1,
                token: QUOTE,
                amount: collateral,
            },
        )
        .unwrap();
        host.act(person, margin_take(side, amount)).unwrap();
    }
    host.block();
    host
}

/// The quote of a market order from the margin account, at any price, as a form asks it.
fn margin_quote(side: u8, amount: u64) -> String {
    let (side, limit) = if side == SELL {
        ("SELL", (1, 1_000))
    } else {
        ("BUY", (1_000, 1))
    };
    format!(
        "{{ quote(market: 1, mode: \"MARGIN\", side: \"{side}\", amount: {amount}, limitQuote: {}, limitBase: {}, atLeast: 0) {{ base quote fee atMost returned refused surcharge refusal {{ kind token most mostBorrow }} margin {{ uses borrows borrowsNow repays heldAfter {{ base quote }} owesToken owesAfter collateralAfter interestDayAfter holdsAfter levelAfter atAfter {{ base quote }} inADayAfter {{ base quote }} }} }} }}",
        limit.0, limit.1
    )
}

/// A MARGIN ORDER'S QUOTE ASKED ALONE IS THE ONE ASKED BESIDE THE PERSON'S
/// POSITIONS. `who` signs in and the quote is ALL that is asked of the
/// module. `who` signs in anew: the market is on show first (anybody's
/// view of it, which asks nothing of the person), and the quote is all
/// that is asked of the person. `who` signs in anew: their positions are
/// opened first (as they are on the page, beside the form) and the same
/// quote is asked. The three are one answer; it is handed back. (The
/// positions stay open.)
fn alone_as_beside_the_positions(host: &mut Host, who: &str, side: u8, amount: u64) -> Value {
    let text = margin_quote(side, amount);
    host.sign_in(who);
    let alone = host.now(&text);
    host.sign_in(who);
    let _market = host.open("{ market(id: 1) { pool { base quote } } }");
    let over_the_market = host.now(&text);
    host.sign_in(who);
    let _positions = host.open(POSITIONS);
    let beside = host.now(&text);
    assert_eq!(
        alone, beside,
        "{who}: the margin quote asked alone, and asked beside the person's positions"
    );
    assert_eq!(
        over_the_market, beside,
        "{who}: the margin quote asked with the market on show and nothing else of the person, and asked beside the person's positions"
    );
    alone["quote"].clone()
}

/// A MARGIN ORDER'S QUOTE, ASKED ALONE, IS THE PERSON'S OWN. (As it was
/// met by the join: with nothing else of the person asked, the quote of a
/// margin order was answered as nobody's, the figures of the trade with no
/// loan and no refusal.) In the join's loan world a purchase on a larger
/// loan and then a sale that pays part of it back are each quoted alone:
/// what the quote says is borrowed and paid back, what the account holds
/// after, what is owed after and the collateral are THE CHAIN'S OWN, the
/// same order made on a copy of the chain at the time the picture is of.
/// Then the order is made, and the block ends.
fn a_margin_quote_asked_alone_is_the_persons_own(who: &str) {
    let mut host = loan_world(who);
    for (side, amount) in [(BUY, 50_000u64), (SELL, 100_000)] {
        let q = alone_as_beside_the_positions(&mut host, who, side, amount);
        let m = &q["margin"];
        let mut chain = chain_as_pictured(&host);
        let made = chain
            .act(who, &margin_take(side, amount))
            .expect("the scene: the chain takes the order");
        assert_eq!(
            (n(&m["borrows"]), n(&m["repays"])),
            lent(&made),
            "{who}: what the quote says is borrowed and paid back is not what the chain lends and takes back: {q}"
        );
        // (The scene: the quote token is owed, before and after, so the base held is the collateral.)
        let row = |token: u32| chain.model.ledger.balance(&Address::margin(who, 1), token);
        assert_eq!(
            (
                pair(&m["heldAfter"]),
                n(&m["owesAfter"]),
                n(&m["collateralAfter"])
            ),
            ((row(BASE), row(QUOTE)), owed_on(&chain, who), row(BASE)),
            "{who}: what the quote says is held and owed after is not the chain's rows after: {q}"
        );
        host.act(who, margin_take(side, amount)).unwrap();
        host.block();
    }
}

#[test]
fn a_margin_quote_asked_alone_is_the_persons_own_under_a_name_that_is_spelled() {
    a_margin_quote_asked_alone_is_the_persons_own("alice");
}

/// The exchange names an account by NUMBER: a person whose name is hashed
/// is held to the same.
#[test]
fn a_margin_quote_asked_alone_is_the_persons_own_under_a_name_that_is_hashed() {
    a_margin_quote_asked_alone_is_the_persons_own(HASHED);
}

/// AND THE REFUSAL IS THE PERSON'S OWN. A purchase whose loan the person's
/// collateral does not carry (anybody with enough in the account would be
/// let make it): asked alone, the quote says the refusal the chain gives
/// the person for that order.
fn a_margin_quote_asked_alone_says_the_persons_own_refusal(who: &str) {
    let mut host = loan_world(who);
    let (side, amount) = (BUY, 600_000);
    let q = alone_as_beside_the_positions(&mut host, who, side, amount);
    let refused = chain_would(&host, who, &margin_take(side, amount))
        .expect_err("the scene: the chain refuses the order");
    assert_eq!(
        q["refused"],
        json!(refused),
        "{who}: the quote's refusal is not the chain's: {q}"
    );
}

#[test]
fn a_margin_quote_asked_alone_says_the_persons_own_refusal_under_a_name_that_is_spelled() {
    a_margin_quote_asked_alone_says_the_persons_own_refusal("alice");
}

#[test]
fn a_margin_quote_asked_alone_says_the_persons_own_refusal_under_a_name_that_is_hashed() {
    a_margin_quote_asked_alone_says_the_persons_own_refusal(HASHED);
}

/// NOBODY SIGNED IN, A MARGIN ORDER'S QUOTE ASKED ALONE says the trade
/// itself, as the chain would make it for somebody with the funds, and no
/// loan: nobody has a margin account (`Quote::margin`: null, nobody signed
/// in). It is answered, and not refused: a visitor is shown what the order
/// would trade at.
#[test]
fn nobody_signed_in_a_margin_quote_asked_alone_says_the_trade_and_no_loan() {
    let mut host = loan_world("alice");
    host.sign_in("");
    let view = host.open(&margin_quote(BUY, 50_000));
    let q = host.latest(&view)["quote"].clone();
    let would = chain_would(&host, "carol", &take(1, BUY, 50_000, 1_000, 1))
        .expect("the scene: the chain takes the order");
    let ex_model::Answer::Take(trade) = would.result else {
        panic!("the scene: a take's answer");
    };
    let figure = |name: &str| {
        let v = &q[name];
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    };
    assert_eq!(
        (
            (figure("base"), figure("quote"), figure("fee")),
            q["refused"].is_null(),
            q["margin"].is_null()
        ),
        (
            (Some(trade.base), Some(trade.quote), Some(trade.fee)),
            true,
            true
        ),
        "{q}"
    );
}

/// The quote of an order from the exchange balance, as a form asks it:
/// `limit` none, a market order at any price.
fn spot_quote(side: u8, amount: u64, limit: Option<(u64, u64)>) -> String {
    let word = if side == SELL { "SELL" } else { "BUY" };
    let (limit, least) = match limit {
        Some(limit) => (limit, ""),
        None if side == SELL => ((1, 1_000), ", atLeast: 0"),
        None => ((1_000, 1), ", atLeast: 0"),
    };
    format!(
        "{{ quote(market: 1, mode: \"SPOT\", side: \"{word}\", amount: {amount}, limitQuote: {}, limitBase: {}{least}) {{ base quote fee atMost rests returned refused surcharge refusal {{ kind token }} margin {{ borrows }} }} }}",
        limit.0, limit.1
    )
}

/// What entering the pool of market 1 with these amounts would do.
fn pool_entry(base: u64, quote: u64) -> String {
    format!("{{ poolEntry(market: 1, base: {base}, quote: {quote}) {{ shares returned {{ base quote }} refused }} }}")
}

/// A DRY RUN FROM THE EXCHANGE BALANCE ASKED ALONE IS THE ONE ASKED BESIDE
/// THE PERSON'S BALANCES. `who` signs in and `text` is ALL that is asked
/// of the module. `who` signs in anew: the market is on show first, and
/// `text` is all that is asked of the person. `who` signs in anew: their
/// balances are opened first (as they are on the page, beside the form)
/// and `text` is asked. The three are one answer; it is handed back. (The
/// balances stay open.)
fn alone_as_beside_the_balances(host: &mut Host, who: &str, text: &str) -> Value {
    host.sign_in(who);
    let alone = host.now(text);
    host.sign_in(who);
    let _market = host.open("{ market(id: 1) { pool { base quote } } }");
    let over_the_market = host.now(text);
    host.sign_in(who);
    let _balances = host.open("{ balances(tokens: [1, 2]) { token { id } spot } }");
    let beside = host.now(text);
    assert_eq!(
        alone, beside,
        "{who}: asked alone, and asked beside the person's balances"
    );
    assert_eq!(
        over_the_market, beside,
        "{who}: asked with the market on show and nothing else of the person, and asked beside the person's balances"
    );
    alone
}

/// A SPOT ORDER'S QUOTE, ASKED ALONE, IS THE PERSON'S OWN. A spot order is
/// run on the person's exchange balance: asked with nothing else of the
/// person, the quote was made with their funds left out, so a sale of more
/// than they have was not refused. A sale of more than the person has, to
/// rest above the market, is refused in the chain's words for that order;
/// and a sale they can make says the trade the chain makes of it, and no
/// refusal.
fn a_spot_quote_asked_alone_is_the_persons_own(who: &str) {
    let mut host = loan_world(who);
    let (amount, at) = (2_000_000_000, (9, 4));
    let q = alone_as_beside_the_balances(&mut host, who, &spot_quote(SELL, amount, Some(at)));
    // (The chain is asked as of the time the picture of the market is of: the market on show.)
    let on_show = "{ market(id: 1) { pool { base quote } } }";
    let _market = host.open(on_show);
    let refused = chain_would(&host, who, &limit(1, SELL, amount, at.0, at.1))
        .expect_err("the scene: the chain refuses the order");
    assert_eq!(
        q["quote"]["refused"],
        json!(refused),
        "{who}: the quote's refusal is not the chain's: {q}"
    );
    let q = alone_as_beside_the_balances(&mut host, who, &spot_quote(SELL, 100_000, None));
    let _market = host.open(on_show);
    let made = chain_would(&host, who, &take(1, SELL, 100_000, 1, 1_000))
        .expect("the scene: the chain takes the order");
    let ex_model::Answer::Take(trade) = made.result else {
        panic!("the scene: a take's answer");
    };
    let q = &q["quote"];
    assert_eq!(
        (
            (n(&q["base"]), n(&q["quote"]), n(&q["fee"])),
            q["refused"].clone()
        ),
        ((trade.base, trade.quote, trade.fee), Value::Null),
        "{who}: a sale the person can make: {q}"
    );
}

#[test]
fn a_spot_quote_asked_alone_is_the_persons_own_under_a_name_that_is_spelled() {
    a_spot_quote_asked_alone_is_the_persons_own("alice");
}

#[test]
fn a_spot_quote_asked_alone_is_the_persons_own_under_a_name_that_is_hashed() {
    a_spot_quote_asked_alone_is_the_persons_own(HASHED);
}

/// ENTERING THE POOL reads the same funds, the same way: asked alone, an
/// entry with more than the person has is refused as it is beside their
/// balances.
fn a_pool_entry_asked_alone_is_refused_for_what_the_person_lacks(who: &str) {
    let mut host = loan_world(who);
    let q = alone_as_beside_the_balances(&mut host, who, &pool_entry(2_000_000_000, 4_000_000_000));
    assert_eq!(
        q["poolEntry"]["refused"],
        json!("insufficient funds"),
        "{who}: {q}"
    );
}

#[test]
fn a_pool_entry_asked_alone_is_refused_for_what_the_person_lacks_under_a_name_that_is_spelled() {
    a_pool_entry_asked_alone_is_refused_for_what_the_person_lacks("alice");
}

#[test]
fn a_pool_entry_asked_alone_is_refused_for_what_the_person_lacks_under_a_name_that_is_hashed() {
    a_pool_entry_asked_alone_is_refused_for_what_the_person_lacks(HASHED);
}

/// NOBODY SIGNED IN, A SPOT ORDER'S QUOTE ASKED ALONE says the trade
/// itself, and nobody's funds refuse it: a sale of any size to rest above
/// the market rests whole, and a purchase at the market is the trade the
/// chain makes of it for somebody with the funds.
#[test]
fn nobody_signed_in_a_spot_quote_asked_alone_says_the_trade_and_refuses_for_no_funds() {
    let mut host = loan_world("alice");
    host.sign_in("");
    let rests = host.open(&spot_quote(SELL, 2_000_000_000, Some((9, 4))));
    let rests = host.latest(&rests)["quote"].clone();
    let buys = host.open(&spot_quote(BUY, 50_000, None));
    let buys = host.latest(&buys)["quote"].clone();
    let would = chain_would(&host, "carol", &take(1, BUY, 50_000, 1_000, 1))
        .expect("the scene: the chain takes the order");
    let ex_model::Answer::Take(trade) = would.result else {
        panic!("the scene: a take's answer");
    };
    let figure = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
    assert_eq!(
        (
            (figure(&rests["rests"]), rests["refused"].is_null()),
            (
                figure(&buys["base"]),
                figure(&buys["quote"]),
                figure(&buys["fee"])
            ),
            buys["refused"].is_null()
        ),
        (
            (Some(2_000_000_000), true),
            (Some(trade.base), Some(trade.quote), Some(trade.fee)),
            true
        ),
        "{rests} {buys}"
    );
}

/// NOBODY SIGNED IN, AN ENTRY INTO THE POOL is the entry itself, as it is
/// said to somebody who has the funds; nobody's funds refuse one of any
/// size; and nothing is asked for it but the market: the exchange's
/// subscription is the one of the market on show.
#[test]
fn nobody_signed_in_an_entry_into_the_pool_is_the_entry_and_nobodys_funds_refuse_none() {
    let mut host = loan_world("alice");
    host.sign_in("alice");
    let theirs = host.now(&pool_entry(1_000, 2_000));
    host.sign_in("");
    let _market = host.open("{ market(id: 1) { pool { base quote } } }");
    let the_market_alone = host.open_subscriptions();
    let nobodys = host.open(&pool_entry(1_000, 2_000));
    let nobodys = host.latest(&nobodys);
    let large = host.open(&pool_entry(2_000_000_000, 4_000_000_000));
    let large = host.latest(&large);
    assert_eq!(
        (
            nobodys,
            theirs["poolEntry"]["refused"].clone(),
            large["poolEntry"]["refused"].clone()
        ),
        (theirs.clone(), Value::Null, Value::Null),
        "{large}"
    );
    assert_eq!(
        host.open_subscriptions(),
        the_market_alone,
        "nobody signed in: an entry into the pool has more asked of the exchange than the market"
    );
}

/// How many parts of the exchange's subscription are the person's own.
fn parts_of_the_person(host: &Host) -> usize {
    host.open_subscriptions()
        .iter()
        .filter(|text| text.contains("me(user"))
        .count()
}

/// WHAT A DRY RUN FROM THE EXCHANGE BALANCE BRINGS, AND WHAT A VIEW WITHOUT
/// ONE DOES NOT. A view of somebody signed in that asks no dry run (a
/// market, its depth) has the wallet asked nothing and holds no part of the
/// person. A spot quote beside it has the wallet asked once, of the tokens
/// of the market, and holds the person's part of the exchange's
/// subscription once (their loan is in the book of the run). An entry into
/// the pool reads the funds alone: the wallet is asked once, and no part of
/// the person is held for it.
#[test]
fn a_spot_quote_brings_the_wallets_rows_and_the_persons_part_and_a_view_without_a_dry_run_neither()
{
    let no_dry_run = "{ market(id: 1) { pool { base quote } } depth(market: 1) { total } }";
    for who in ["alice", HASHED] {
        let mut host = loan_world(who);
        let share = host.chain.model.markets[&1].share_token;
        host.sign_in(who);
        let _market = host.open(no_dry_run);
        assert_eq!(
            (host.wallet.opened.clone(), parts_of_the_person(&host)),
            (Vec::<Vec<u32>>::new(), 0),
            "{who}: a view that asks no dry run"
        );
        let _quote = host.open(&spot_quote(SELL, 100_000, None));
        assert_eq!(
            (host.wallet.opened.clone(), parts_of_the_person(&host)),
            (vec![vec![BASE, QUOTE, share]], 1),
            "{who}: a spot quote beside it"
        );
        host.sign_in(who);
        host.wallet.opened.clear();
        let _market = host.open(no_dry_run);
        let _entry = host.open(&pool_entry(1_000, 2_000));
        assert_eq!(
            (host.wallet.opened.clone(), parts_of_the_person(&host)),
            (vec![vec![BASE, QUOTE, share]], 0),
            "{who}: an entry into the pool beside it"
        );
    }
}

/// What the wallet says in these tests where it cannot say the person's rows.
const ROWS_NOT_READ: &str = "the node could not be asked for what ex holds";

/// The newest answer of an open query, whole (`data`, and `errors` where a
/// field failed); `standing` where none came since it was last asked.
fn newest(host: &mut Host, query: &Query, standing: &Value) -> Value {
    host.answers(query)
        .pop()
        .map_or_else(|| standing.clone(), |answer| answer.2)
}

/// WHAT RESTS ON THE WALLET'S ROWS OF THE PERSON FAILS WHERE THE WALLET
/// COULD NOT SAY THEM, AND IS THE TRUE ANSWER ONCE IT HAS. In the join's
/// loan world the wallet cannot say `who`'s rows. `who` signs in and
/// `text`, a query of the one field `field`, is opened: the field fails in
/// the wallet's words and says nothing ("could not be read" is not
/// "nothing there").
/// The wallet recovers and says so with the next block: the SAME query,
/// with nothing started again and nothing opened, then says what a module
/// started anew reads at that block.
fn fails_unread_and_is_true_once_read(who: &str, text: &str, field: &str) {
    let mut host = loan_world(who);
    host.wallet.fail_held = Some(ROWS_NOT_READ.into());
    host.sign_in(who);
    let asked = host.open(text);
    let unread = host.latest_response(&asked);
    assert_eq!(
        (
            unread["errors"][0]["message"].clone(),
            unread["data"][field].clone()
        ),
        (json!(ROWS_NOT_READ), Value::Null),
        "{who}: `{field}` where the wallet could not say the person's rows: {unread}"
    );
    host.wallet.fail_held = None;
    host.block();
    let read = newest(&mut host, &asked, &unread);
    host.sign_in(who);
    let anew = host.open(text);
    let anew = host.latest_response(&anew);
    if anew["data"][field].is_null() {
        panic!("the scene: a module started anew is answered `{field}`: {anew}");
    }
    assert_eq!(
        (read["data"].clone(), read["errors"].clone()),
        (anew["data"].clone(), Value::Null),
        "{who}: `{field}` once the wallet has said the rows"
    );
}

/// What moving some of the collateral out of the margin account would do.
fn move_out() -> String {
    format!(
        "{{ marginMove(market: 1, token: {BASE}, amount: 10000, from: \"MARGIN\", to: \"SPOT\") {{ repays heldAfter {{ base quote }} owesAfter holdsAfter levelAfter most refused refusal {{ kind token most leastOrder }} }} }}"
    )
}

/// THE PERSON'S MARGIN ACCOUNT OF A MARKET (as it was met: an EMPTY list,
/// which the page drew as an account with nothing in it, for a person with
/// collateral and a loan).
fn a_position_unread(who: &str) {
    fails_unread_and_is_true_once_read(who, &POSITION.to_string(), "positions");
}

#[test]
fn a_position_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled()
{
    a_position_unread("alice");
}

#[test]
fn a_position_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed() {
    a_position_unread(HASHED);
}

/// AN ORDER FROM THE MARGIN ACCOUNT (as it was met: answered as nobody's,
/// the trade with no loan and no refusal).
fn a_margin_quote_unread(who: &str) {
    fails_unread_and_is_true_once_read(who, &margin_quote(BUY, 50_000), "quote");
}

#[test]
fn a_margin_quote_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled(
) {
    a_margin_quote_unread("alice");
}

#[test]
fn a_margin_quote_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed(
) {
    a_margin_quote_unread(HASHED);
}

/// AN ORDER FROM THE EXCHANGE BALANCE (as it was met: a sale of more than
/// the person has, not refused).
fn a_spot_quote_unread(who: &str) {
    fails_unread_and_is_true_once_read(
        who,
        &spot_quote(SELL, 2_000_000_000, Some((9, 4))),
        "quote",
    );
}

#[test]
fn a_spot_quote_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled(
) {
    a_spot_quote_unread("alice");
}

#[test]
fn a_spot_quote_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed()
{
    a_spot_quote_unread(HASHED);
}

/// AN ENTRY INTO THE POOL (as it was met: one of more than the person has,
/// not refused).
fn a_pool_entry_unread(who: &str) {
    fails_unread_and_is_true_once_read(who, &pool_entry(2_000_000_000, 4_000_000_000), "poolEntry");
}

#[test]
fn a_pool_entry_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled(
) {
    a_pool_entry_unread("alice");
}

#[test]
fn a_pool_entry_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed()
{
    a_pool_entry_unread(HASHED);
}

/// A MOVE OUT OF THE MARGIN ACCOUNT (as it was met: null, "not held yet",
/// for as long as the wallet could not say).
fn a_margin_move_unread(who: &str) {
    fails_unread_and_is_true_once_read(who, &move_out(), "marginMove");
}

#[test]
fn a_margin_move_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled(
) {
    a_margin_move_unread("alice");
}

#[test]
fn a_margin_move_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed(
) {
    a_margin_move_unread(HASHED);
}

/// THE MOST OF AN ORDER from the margin account (as a move's quote: not
/// null, "not held yet", and not nought, for as long as the wallet could
/// not say).
fn an_orders_most_unread(who: &str) {
    fails_unread_and_is_true_once_read(who, &most_text(SELL, any(SELL), true), "orderMost");
}

#[test]
fn the_most_of_an_order_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_spelled(
) {
    an_orders_most_unread("alice");
}

#[test]
fn the_most_of_an_order_whose_rows_the_wallet_could_not_say_fails_in_its_words_under_a_name_that_is_hashed(
) {
    an_orders_most_unread(HASHED);
}

/// THE PERSON'S ORDERS ARE THE EXCHANGE'S ROWS, AND ARE SAID WHERE THE
/// WALLET COULD NOT SAY ITS OWN. A purchase on a loan rests below the
/// market, and the wallet cannot say the person's rows: the order is said
/// as the exchange has it; what its cancel and its claim would pay back,
/// which is worked out of the margin account, is NOT SAID (null, as before
/// the wallet has said the account: not a nought). Once the wallet has
/// said the rows, the same query says both figures, as a module started
/// anew reads them.
fn an_order_is_said_where_the_wallet_could_not_say_the_rows_and_what_it_repays_is_not(who: &str) {
    let on_show = "{ market(id: 1) { pool { base quote } } }";
    let mut host = loan_world(who);
    host.act(who, margin_order(BUY, 50_000, (7, 4)))
        .expect("the scene: a purchase on a loan rests below the market");
    host.block();
    host.wallet.fail_held = Some(ROWS_NOT_READ.into());
    host.sign_in(who);
    // (The market open on this device, as the page has it: the two figures are said of such an order.)
    let _market = host.open(on_show);
    let asked = host.open(ORDERS);
    let unread = host.latest_response(&asked);
    let row = unread["data"]["orders"][0].clone();
    assert_eq!(
        (
            unread["errors"].clone(),
            row["mode"].as_str(),
            row["remaining"].as_u64(),
            row["cancelRepays"].clone(),
            row["claimRepays"].clone()
        ),
        (
            Value::Null,
            Some("MARGIN"),
            // (What rests of a purchase is the quote token it offers: 50,000 at 1.75.)
            Some(87_500),
            Value::Null,
            Value::Null
        ),
        "{who}: the orders where the wallet could not say the person's rows: {unread}"
    );
    host.wallet.fail_held = None;
    host.block();
    let read = newest(&mut host, &asked, &unread);
    host.sign_in(who);
    let _market = host.open(on_show);
    let anew = host.open(ORDERS);
    let anew = host.latest_response(&anew);
    if anew["data"]["orders"][0]["cancelRepays"].is_null() {
        panic!("the scene: a module started anew says what the cancel pays back: {anew}");
    }
    assert_eq!(
        (read["data"].clone(), read["errors"].clone()),
        (anew["data"].clone(), Value::Null),
        "{who}: the orders once the wallet has said the rows"
    );
}

#[test]
fn an_order_is_said_where_the_wallet_could_not_say_the_rows_under_a_name_that_is_spelled() {
    an_order_is_said_where_the_wallet_could_not_say_the_rows_and_what_it_repays_is_not("alice");
}

#[test]
fn an_order_is_said_where_the_wallet_could_not_say_the_rows_under_a_name_that_is_hashed() {
    an_order_is_said_where_the_wallet_could_not_say_the_rows_and_what_it_repays_is_not(HASHED);
}

/// What a receipt says became of its action: its state, and its outcome.
fn became(receipt: Receipt) -> (String, Option<String>) {
    (receipt.state, receipt.outcome)
}

/// A MOVE IN A BLOCK IS DONE, and its receipt says so with no answer read. The service never accepts a move
/// into or out of a margin account as a collection only: it is done, or refused. So the plugin sends it as an
/// action of one shape, and a view words its receipt as done, never as "submitted".
#[test]
fn a_move_in_a_block_is_done_with_no_answer_read() {
    let mut host = world(ALL);
    let done = (
        state::APPLIED.to_string(),
        Some(api::outcome::DONE.to_string()),
    );
    assert_eq!(
        [
            became(moved(&mut host, "to_margin", QUOTE, 7_000_000)),
            became(moved(&mut host, "to_spot", QUOTE, 1_000_000)),
        ],
        [done.clone(), done]
    );
}

/// A TRANSACTION MADE WITH THE WALLET IS ALL OR NOTHING, and in a block it is done with no answer read: every
/// action of the exchange it holds beside the person's own transfer has one shape (`open`; the move of a
/// deposit into a margin account; the move of a withdrawal from one). Were a move ever a collection only, the
/// transfer beside it would have gone alone: the service's rule, which the receipt rests on.
#[test]
fn a_transaction_with_the_wallet_in_a_block_is_done_with_no_answer_read() {
    let mut host = world(ALL);
    let deposit = |host: &mut Host, to: &str, market: Option<u32>| {
        let body = psio::to_pssz(&(QUOTE, 7_000_000u64, to.to_string(), market, false));
        became(host.intent("deposit", body))
    };
    let done = (
        state::APPLIED.to_string(),
        Some(api::outcome::DONE.to_string()),
    );
    assert_eq!(
        [
            deposit(&mut host, "SPOT", None),
            deposit(&mut host, "MARGIN", Some(1)),
            became(moved(&mut host, "withdraw_margin", QUOTE, 2_000_000)),
            became(host.intent("withdraw", psio::to_pssz(&(QUOTE, 345u64)))),
        ],
        [done.clone(), done.clone(), done.clone(), done]
    );
}
