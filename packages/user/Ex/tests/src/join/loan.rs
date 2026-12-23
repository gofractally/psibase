//! THE JOIN PLAYS A LOAN: a second world, in which margin is open.
//!
//! The first world of the join never opens margin, so everything the
//! margin side of the plugin says is held there only where nothing is
//! lent. Here the market's pool lends: bob has sold base he borrowed (a
//! short) and alice has bought base with quote she borrowed (a long that
//! stands), an hour passes and the market's clock is stepped, so interest
//! is in what both owe.
//!
//! - The picture the plugin keeps of alice by the chain's events equals a
//!   fresh read, through the loan and the interest.
//! - What `positions` says of her is THE SERVICE'S OWN ROWS: what she owes
//!   (her position's row and the debt's row, by the model's `owed`), what
//!   she borrowed and what it cost (the position's row), what her margin
//!   account holds (the token service's rows of it).
//! - The page's margin queries as the plugin answers them over the chain
//!   and over the mock, for the same state.
//! - The quote of a margin order against what the chain's rows are after
//!   the order is pressed.
//!
//! NOT HELD TO THE SERVICE, here or anywhere: see [`COVERS_OWN`].

use super::fold::fresh;
use super::played::{self, Prepared, Query};
use super::rig::{parted, real, Rig};
use super::*;
use crate::tables::{DebtRow, PositionRow};
use crate::tests::bench::acct;
use ex_client_plugin::api::{state, RatioInput};
use model::stage2::Action2;
use psibase::*;
use psibase_client_plugin::store::Store;
use serde_json::Value;

const POSITIONS: &str = include_str!("../../../ui/src/queries/positions.graphql");
const MARGIN_MARKET: &str = include_str!("../../../ui/src/queries/margin-market.graphql");
const MARGIN_MOVE: &str = include_str!("../../../ui/src/queries/margin-move.graphql");
const QUOTE: &str = include_str!("../../../ui/src/queries/quote.graphql");

/// THE PRICES AT WHICH A POSITION WOULD BE COVERED (`at`, `inADay` of a
/// position; `atAfter`, `inADayAfter` of a quote). The plugin works them
/// out by the model's forced cover. The service has no cover yet, so
/// NOTHING OF THE SERVICE STANDS AGAINST THEM: here they are required to be
/// said, equal over the chain and over the mock, and held to nothing else.
/// The day the service covers, they are to be held to it.
const COVERS_OWN: [&str; 2] = ["at", "inADay"];
const COVERS_OWN_AFTER: [&str; 2] = ["atAfter", "inADayAfter"];

fn number(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

fn pair(v: &Value) -> (u64, u64) {
    (number(&v["base"]), number(&v["quote"]))
}

/// A market order from the margin account, at any price: the intent's bytes.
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
        RatioInput {
            quote: worst.0,
            base: worst.1,
        },
        0u64,
        Some("MARGIN".to_string()),
    ))
}

/// The signed-in person's intent, applied by the chain and the model alike
/// (the rig holds the two to each other); then the block ends.
fn applied(rig: &mut Rig, method: &str, body: Vec<u8>) {
    let receipt = rig.intent(method, body);
    assert_eq!(receipt.state, state::APPLIED, "{method}: {receipt:?}");
    rig.roll();
}

/// What the plugin holds by the chain's events is what a fresh read of the
/// real query service gives.
fn agrees(rig: &mut Rig, at: &str) {
    let mut held = ex_client_plugin::held();
    held.roll(rig.mock.time);
    if let Err(why) = played::agrees(&held, &fresh(rig)) {
        panic!("{at}: what the plugin holds by the chain's events is not what a fresh read gives: {why}");
    }
}

/// The world's first part: margin and the band open, market 1 made by
/// carol (10,000,000 base and 20,000,000 quote atoms in its pool, which is
/// what lends), and bob short: 2,000,000 quote in his margin account and
/// 400,000 base sold from it, borrowed for what he lacks.
fn with_a_short(chain: Chain) -> World {
    let mut w = World::new(chain);
    let (base, quote) = (w.base, w.quote);
    w.rig
        .act(
            "ex",
            &model::Action::Two(Action2::SetOpen {
                bits: model::params::bit::MARGIN | model::params::bit::BAND,
            }),
        )
        .unwrap();
    w.rig
        .act(
            CAROL,
            &model::Action::CreateMarket {
                base,
                quote,
                base_amount: 10_000_000,
                quote_amount: 20_000_000,
                fee_ppm: 3000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    w.rig.sign_in(BOB);
    applied(
        &mut w.rig,
        "to_margin",
        psio::to_pssz(&(1u32, quote, 2_000_000u64)),
    );
    applied(&mut w.rig, "take", margin_take("SELL", 400_000));
    assert!(
        w.rig
            .b
            .position(acct(BOB), 1)
            .is_some_and(|p| p.token == base),
        "bob owes base"
    );
    w
}

/// alice, signed in: 200,000 quote into her margin account and 200,000 base
/// bought from it (about 410,000 quote), on a loan of the quote she lacks.
/// (Small beside the pool: no order of this world reaches the band's edge.
/// An order the band cuts short is cut where the market's clock stands,
/// and the clock moves between a quote and the block its press lands in.) `step`: called after
/// each of her actions.
fn her_long(w: &mut World, mut step: impl FnMut(&mut Rig, &str)) {
    let quote = w.quote;
    applied(
        &mut w.rig,
        "to_margin",
        psio::to_pssz(&(1u32, quote, 200_000u64)),
    );
    step(&mut w.rig, "her collateral is in");
    applied(&mut w.rig, "take", margin_take("BUY", 200_000));
    step(&mut w.rig, "her loan is made");
}

/// An hour passes and carol steps the market's clock: the hour's interest
/// is in the debts.
fn an_hour(w: &mut World) {
    w.rig.roll_after(3_600);
    w.rig
        .act(CAROL, &model::Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
}

/// alice's position and the debt of the token she owes: the service's rows.
fn her_rows(rig: &Rig) -> (PositionRow, DebtRow) {
    let position = rig
        .b
        .position(acct(ALICE), 1)
        .expect("alice's position row");
    let debt = rig.b.debt(1, position.token).expect("the debt's row");
    (position, debt)
}

/// What alice's margin account of market 1 holds: the token service's rows.
fn her_account(rig: &Rig, base: u32, quote: u32) -> (u64, u64) {
    let at = real(&model::Address::margin(ALICE, 1));
    (rig.b.at(base, at.clone()), rig.b.at(quote, at))
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_picture_of_a_loan_kept_by_the_chains_events_equals_a_fresh_read(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    w.rig.sign_in(ALICE);
    let _views: Vec<Query> = [POSITIONS, MARGIN_MARKET]
        .iter()
        .map(|text| w.rig.open(text, r#"{"market":1}"#))
        .collect();
    agrees(&mut w.rig, "the views are open");
    her_long(&mut w, agrees);
    an_hour(&mut w);
    agrees(&mut w.rig, "an hour's interest is charged");
    // Paid down in part by what a sale from the account brings.
    applied(&mut w.rig, "take", margin_take("SELL", 40_000));
    agrees(&mut w.rig, "part is paid back");
    assert!(
        ex_client_plugin::held()
            .mine
            .as_ref()
            .is_some_and(|mine| mine.owes.contains_key(&1)),
        "the picture has her position"
    );
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn her_position_as_the_plugin_says_it_is_the_services_own_rows(chain: Chain) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let (base, quote) = (w.base, w.quote);
    w.rig.sign_in(ALICE);
    let all = w.rig.open(POSITIONS, "{}");
    let one = w.rig.open(POSITIONS, r#"{"market":1}"#);
    her_long(&mut w, |_, _| {});
    let lent = her_rows(&w.rig).0.principal;
    an_hour(&mut w);
    let rig = &mut w.rig;
    let said = rig.newest(&all);
    assert!(said.get("errors").is_none_or(Value::is_null), "{said}");
    assert_eq!(
        said["data"],
        rig.newest(&one)["data"],
        "of every market and of market 1: the same one row"
    );
    let rows = said["data"]["positions"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{said}");
    let (p, owes) = (&rows[0], &rows[0]["owes"]);
    let (position, debt) = her_rows(rig);
    assert_eq!(position.token, quote, "she owes quote");
    // WHAT SHE OWES: her row's part of the debt's row, by the model's own `owed`.
    let owed = model::margin::owed(position.units, debt.sd, debt.shares);
    assert!(
        owed > lent && position.principal == lent,
        "the hour's interest is in what she owes: {owed}, lent {lent}"
    );
    assert_eq!(
        (number(&owes["token"]), number(&owes["amount"])),
        (position.token as u64, owed),
        "what she owes is not what the service's rows say: {said}"
    );
    // WHAT SHE BORROWED AND WHAT IT COST: the position's row.
    assert_eq!(
        (number(&owes["borrowed"]), number(&owes["cost"])),
        (position.principal, position.cost),
        "what she borrowed and its cost are not the position's row: {said}"
    );
    // WHAT HER MARGIN ACCOUNT HOLDS: the token service's rows of it.
    let account = her_account(rig, base, quote);
    assert_eq!(
        (pair(&p["held"]), number(&owes["collateral"])),
        (account, account.0),
        "what her margin account holds is not the token service's rows: {said}"
    );
    for name in COVERS_OWN {
        assert!(owes[name].is_object(), "`{name}` is not said: {said}");
    }
    Ok(())
}

/// (name, the query, its variables); `B` and `Q` stand for the tokens' numbers.
const LOAN_PAGE: [(&str, &str, &str); 9] = [
    ("positions", POSITIONS, "{}"),
    ("positions of the market", POSITIONS, r#"{"market":1}"#),
    ("margin-market", MARGIN_MARKET, r#"{"market":1}"#),
    // Into margin: it pays the loan first.
    (
        "move in",
        MARGIN_MOVE,
        r#"{"market":1,"token":Q,"amount":"100000","to":"MARGIN"}"#,
    ),
    // More than her exchange balance has.
    (
        "move in, too much",
        MARGIN_MOVE,
        r#"{"market":1,"token":Q,"amount":"2000000000","to":"MARGIN"}"#,
    ),
    // Out of margin: collateral the loan does not need.
    (
        "move out",
        MARGIN_MOVE,
        r#"{"market":1,"token":B,"amount":"1000","to":"SPOT"}"#,
    ),
    // Collateral the loan needs.
    (
        "move out, too much",
        MARGIN_MOVE,
        r#"{"market":1,"token":B,"amount":"150000","to":"SPOT"}"#,
    ),
    // A purchase on a larger loan, and a sale that pays part back.
    (
        "quote of a margin purchase",
        QUOTE,
        r#"{"market":1,"mode":"MARGIN","side":"BUY","amount":"50000","limitQuote":"1000","limitBase":"1","atLeast":"0"}"#,
    ),
    (
        "quote of a margin sale",
        QUOTE,
        r#"{"market":1,"mode":"MARGIN","side":"SELL","amount":"50000","limitQuote":"1","limitBase":"1000","atLeast":"0"}"#,
    ),
];

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pages_margin_queries_over_a_loan_are_answered_over_the_chain_as_over_the_mock(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let (base, quote) = (w.base, w.quote);
    w.rig.sign_in(ALICE);
    her_long(&mut w, |_, _| {});
    an_hour(&mut w);
    let rig = &mut w.rig;
    let page: Vec<(&str, &str, String)> = LOAN_PAGE
        .iter()
        .map(|(name, text, variables)| {
            let variables = variables
                .replace("\"token\":B", &format!("\"token\":{base}"))
                .replace("\"token\":Q", &format!("\"token\":{quote}"));
            (*name, *text, variables)
        })
        .collect();
    // The same state for both: the mock as it is now, before the chain goes on.
    let state = rig.mock.clone();

    // OVER THE CHAIN: a new session on an empty device opens every query; a block later its answers are taken.
    rig.store = Store::default();
    rig.sign_in(ALICE);
    let opened: Vec<Query> = page
        .iter()
        .map(|(_, text, variables)| rig.open(text, variables))
        .collect();
    rig.roll();
    let over_chain: Vec<Value> = opened.iter().map(|query| rig.latest(query)).collect();

    // OVER THE MOCK: the plugin's own played host, the same way.
    let mut host = played::Host::start();
    host.chain = state;
    host.sign_in(ALICE);
    let prepared: Vec<(Prepared, u64)> = page
        .iter()
        .map(|(_, text, variables)| {
            let prepared = Prepared::new(text);
            let watch = host.watch(prepared.request(variables));
            (prepared, watch)
        })
        .collect();
    host.block();
    let over_mock: Vec<Value> = prepared
        .iter()
        .map(|(prepared, watch)| {
            prepared.read(&host.watched(*watch).last().expect("an answer").answer)
        })
        .collect();

    let mut differences = Vec::new();
    for (((name, _, _), chain), mock) in page.iter().zip(&over_chain).zip(&over_mock) {
        assert!(
            chain.get("data").is_some_and(|d| !d.is_null())
                && chain.get("errors").is_none_or(Value::is_null),
            "{name}: the plugin does not answer over the chain: {chain}"
        );
        parted(name, chain, mock, &mut differences);
    }
    assert!(
        differences.is_empty(),
        "over the chain and over the mock: {differences:#?}"
    );

    // THE STATE IS THE ONE MEANT: what was compared says a loan.
    let data = |i: usize| &over_chain[i]["data"];
    let owes = &data(0)["positions"][0]["owes"];
    assert!(
        number(&owes["amount"]) > number(&owes["borrowed"]),
        "{owes}"
    );
    for name in COVERS_OWN {
        assert!(owes[name].is_object(), "`{name}` is not said: {owes}");
    }
    let lent = &data(2)["marginMarket"];
    assert!(
        lent["open"] == true
            && number(&lent["base"]["borrowed"]) > 0
            && number(&lent["quote"]["borrowed"]) > 0,
        "both tokens are lent: {lent}"
    );
    let moved = |i: usize| &data(i)["marginMove"];
    assert!(
        moved(3)["refused"].is_null() && number(&moved(3)["repays"]) == 100_000,
        "{}",
        moved(3)
    );
    assert_eq!(moved(4)["refused"], "insufficient funds", "{}", moved(4));
    assert!(moved(5)["refused"].is_null(), "{}", moved(5));
    assert_eq!(moved(6)["refused"], "collateral in use", "{}", moved(6));
    let (buys, sells) = (&data(7)["quote"], &data(8)["quote"]);
    assert!(
        buys["refused"].is_null() && number(&buys["margin"]["borrows"]) > 0,
        "{buys}"
    );
    assert!(
        sells["refused"].is_null() && number(&sells["margin"]["repays"]) > 0,
        "{sells}"
    );
    for quoted in [buys, sells] {
        for name in COVERS_OWN_AFTER {
            assert!(
                quoted["margin"][name].is_object(),
                "`{name}` is not said: {quoted}"
            );
        }
    }
    Ok(())
}

/// The quote of a margin order, then the order pressed: what the quote
/// said would be is what the service's rows are. `alone`: no other query
/// of hers is open when the quote is asked (issue 2995: a margin quote
/// wants the person's part itself); else her positions are open, as on
/// the page beside the form.
fn quote_then_rows(chain: Chain, alone: bool) {
    let mut w = with_a_short(chain);
    let (base, quote) = (w.base, w.quote);
    w.rig.sign_in(ALICE);
    let _positions = (!alone).then(|| w.rig.open(POSITIONS, "{}"));
    her_long(&mut w, |_, _| {});
    let rig = &mut w.rig;
    // (side, amount): a purchase on a larger loan; then a sale that pays part of it back.
    for (side, amount) in [("BUY", 50_000u64), ("SELL", 100_000)] {
        let variables = format!(
            r#"{{"market":1,"mode":"MARGIN","side":"{side}","amount":"{amount}","limitQuote":"{}","limitBase":"{}","atLeast":"0"}}"#,
            if side == "BUY" { 1_000 } else { 1 },
            if side == "BUY" { 1 } else { 1_000 },
        );
        // (A block with nothing of hers in it, as there nearly always is before a person presses again.)
        rig.roll();
        let said = rig.now(QUOTE, &variables);
        let q = &said["data"]["quote"];
        let m = &q["margin"];
        assert!(q["refused"].is_null() && m.is_object(), "{side}: {said}");
        if alone {
            // THE SAME QUOTE BESIDE HER POSITIONS, in the same state: nothing in it is other.
            let beside = rig.open(POSITIONS, "{}");
            let again = rig.now(QUOTE, &variables);
            assert_eq!(
                said, again,
                "{side}: the quote asked alone is not the quote asked beside her positions"
            );
            drop(beside);
        }
        let (before, debt_before) = her_rows(rig);
        let owed_before = model::margin::owed(before.units, debt_before.sd, debt_before.shares);
        applied(rig, "take", margin_take(side, amount));
        let (position, debt) = her_rows(rig);
        // WHAT IT BORROWS: what the position's row says was lent grew by.
        if side == "BUY" {
            assert!(
                number(&m["borrows"]) > 0 && number(&m["repays"]) == 0,
                "{said}"
            );
            assert_eq!(
                number(&m["borrows"]),
                position.principal - before.principal,
                "{side}: what the quote says is borrowed is not what the position's row grew by: {said}"
            );
        } else {
            assert!(
                number(&m["repays"]) > 0 && number(&m["borrows"]) == 0,
                "{said}"
            );
            assert!(
                position.principal < before.principal,
                "{side}: {position:?}"
            );
        }
        // WHAT IS OWED AFTER: her row's part of the debt's row, by the model's `owed`.
        let owed_after = model::margin::owed(position.units, debt.sd, debt.shares);
        assert_eq!(number(&m["owesToken"]), position.token as u64, "{said}");
        // THE QUOTE IS OF THE EARLIEST TIME THE NEXT BLOCK CAN HAVE, and here the press lands in that very
        // block (the blocks of this world come a second apart): the interest of the second between is in
        // the quote as it is in the rows, and the rows after say what the quote said, to the atom.
        assert_eq!(
            number(&m["owesAfter"]),
            owed_after,
            "{side}: what the quote says is owed after is not what the service's rows then say: {said}"
        );
        // (And it is what the rows said was owed before with what the order borrows and pays back, or an
        // atom more: the second's interest, rounded up.)
        let plain = owed_before + number(&m["borrows"]) - number(&m["repays"]);
        assert!(
            owed_after == plain || owed_after == plain + 1,
            "{side}: {owed_after} is not {plain} with at most an atom of interest: {said}"
        );
        // WHAT THE ACCOUNT HOLDS AFTER, and the collateral in it: the token service's rows.
        let account = her_account(rig, base, quote);
        assert_eq!(
            (pair(&m["heldAfter"]), number(&m["collateralAfter"])),
            (account, account.0),
            "{side}: what the quote says the account holds after is not the token service's rows: {said}"
        );
        for name in COVERS_OWN_AFTER {
            assert!(m[name].is_object(), "`{name}` is not said: {said}");
        }
    }
}

/// Her positions open beside the form, as on the page.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_margin_orders_quote_says_what_the_services_rows_then_are(chain: Chain) -> Result<(), Error> {
    quote_then_rows(chain, false);
    Ok(())
}

/// THE QUOTE ASKED ALONE (issue 2995): nothing else of hers is open. It
/// says her loan all the same, what the service's rows then are, and it
/// is the quote asked beside her positions.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_margin_orders_quote_asked_alone_says_what_the_services_rows_then_are(
    chain: Chain,
) -> Result<(), Error> {
    quote_then_rows(chain, true);
    Ok(())
}

/// THE SURCHARGE, WHERE THERE IS ONE. The join's first world never opens
/// the band, so there the service's quote and the plugin's both say a
/// surcharge of 0. Here the band is open and bob's sale has moved the
/// price off the slow average: the real query service's `quote` and the
/// plugin's own say the same trade, fee and surcharge, of market orders
/// and of limit orders that trade at once, and some of them above 0.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_services_quote_and_the_plugins_say_the_same_surcharge_where_the_band_is_open(
    chain: Chain,
) -> Result<(), Error> {
    same_trade_by_both_quotes(chain, ALICE, None);
    Ok(())
}

/// A MARGIN-MODE ORDER, NOBODY SIGNED IN (issue 3011). The service's quote
/// has no person and the plugin has none either: both say the trade
/// itself, the same figures, neither refuses, and the plugin says no loan.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_services_margin_mode_quote_is_the_plugins_with_nobody_signed_in(
    chain: Chain,
) -> Result<(), Error> {
    same_trade_by_both_quotes(chain, "", Some("MARGIN"));
    Ok(())
}

/// The orders of the surcharge's world, quoted by the real query service
/// and by the plugin of `who` (""; nobody signed in), in `mode` (none: the
/// default, spot).
fn same_trade_by_both_quotes(chain: Chain, who: &str, mode: Option<&str>) {
    let mut w = with_a_short(chain);
    // A DAY LATER, the clock stepped: the slow average has come to the pool's price. (The service quotes at
    // the head's time and the plugin at the time its picture is of, a block earlier; while the average is
    // still moving the two stand on other figures. Here it rests, and a surcharge is what the order's own
    // move of the price brings.)
    // (TO GO when the plugin makes its previews as of the block a press would land in: then the two quotes
    // are asked straight after the trade, with no day between.)
    w.rig.roll_after(86_400);
    w.rig
        .act(CAROL, &model::Action::Two(Action2::Poke { market: 1 }))
        .unwrap();
    let rig = &mut w.rig;
    rig.sign_in(who);
    let (in_mode, as_mode) = mode.map_or_else(Default::default, |m| {
        (format!("mode: {m}, "), format!(r#","mode":"{m}""#))
    });
    // (side, amount, limit quote/base, at least: a market order has one)
    // (Purchases: after bob's sale the band lets nothing more be sold, and a quote that is refused says no
    // figures.)
    let orders: [(&str, u64, u64, u64, Option<u64>); 4] = [
        ("BUY", 300_000, 1_000, 1, Some(0)),
        ("BUY", 20_000, 1_000, 1, Some(0)),
        ("BUY", 250_000, 250, 100, None),
        ("BUY", 400_000, 275, 100, None),
    ];
    const FIELDS: [&str; 4] = ["base", "quote", "fee", "surcharge"];
    let (mut takes, mut limits) = (0, 0);
    for (side, amount, quote, base, at_least) in orders {
        let least = at_least
            .map(|n| format!(", atLeast: {n}"))
            .unwrap_or_default();
        let asked = format!("query {{ public {{ quote(order: {{ market: 1, {in_mode}side: {side}, amount: {amount}, limit: {{ quote: {quote}, base: {base} }}, kind: STANDARD }}{least}) {{ base quote fee surcharge refused }} }} }}");
        let service: Value = serde_json::from_str(&rig.ask(None, &asked)).unwrap();
        assert!(service.get("errors").is_none(), "{asked}: {service}");
        let service = &service["data"]["public"]["quote"];
        let least = at_least
            .map(|n| format!(r#","atLeast":"{n}""#))
            .unwrap_or_default();
        let variables = format!(
            r#"{{"market":1,"side":"{side}","amount":"{amount}","limitQuote":"{quote}","limitBase":"{base}","kind":"STANDARD"{least}{as_mode}}}"#
        );
        let plugin = rig.now(QUOTE, &variables);
        let plugin = &plugin["data"]["quote"];
        if who.is_empty() {
            assert!(plugin["margin"].is_null(), "nobody has a loan: {plugin}");
        }
        assert!(
            service["refused"].is_null() && plugin["refused"].is_null(),
            "{variables}: {service} {plugin}"
        );
        let said = |v: &Value| FIELDS.map(|f| number(&v[f]));
        assert_eq!(
            said(service),
            said(plugin),
            "{variables}: the service's quote and the plugin's (base, quote, fee, surcharge)"
        );
        if number(&service["surcharge"]) > 0 {
            match at_least {
                Some(_) => takes += 1,
                None => limits += 1,
            }
        }
    }
    assert!(
        takes > 0 && limits > 0,
        "a market order and a limit order with a surcharge above 0: {takes}, {limits}"
    );
}

/// One order as both are asked it: the real query service's quote (at the
/// time of the block the query answers at) and the plugin's preview, of
/// whoever is signed in. (side, amount, limit quote/base, at least: a
/// market order has one.)
type Order = (&'static str, u64, u64, u64, Option<u64>);

/// (the service's quote, the plugin's): each the whole answer of `quote`.
fn both_quotes(rig: &mut Rig, order: Order) -> (Value, Value) {
    let (side, amount, quote, base, at_least) = order;
    let least = at_least
        .map(|n| format!(", atLeast: {n}"))
        .unwrap_or_default();
    let asked = format!("query {{ public {{ quote(order: {{ market: 1, side: {side}, amount: {amount}, limit: {{ quote: {quote}, base: {base} }}, kind: STANDARD }}{least}) {{ base quote fee surcharge refused }} }} }}");
    let service: Value = serde_json::from_str(&rig.ask(None, &asked)).unwrap();
    assert!(service.get("errors").is_none(), "{asked}: {service}");
    let plugin = rig.now(QUOTE, &quote_variables(order));
    assert!(plugin.get("errors").is_none(), "{order:?}: {plugin}");
    (
        service["data"]["public"]["quote"].clone(),
        plugin["data"]["quote"].clone(),
    )
}

fn quote_variables(order: Order) -> String {
    let (side, amount, quote, base, at_least) = order;
    let least = at_least
        .map(|n| format!(r#","atLeast":"{n}""#))
        .unwrap_or_default();
    format!(
        r#"{{"market":1,"side":"{side}","amount":"{amount}","limitQuote":"{quote}","limitBase":"{base}","kind":"STANDARD"{least}}}"#
    )
}

/// The figures of a quote that both say: (base, quote, fee, surcharge).
fn figures(v: &Value) -> [u64; 4] {
    ["base", "quote", "fee", "surcharge"].map(|f| number(&v[f]))
}

/// STRAIGHT AFTER A LARGE SALE (issue 3008). Bob has just sold 400,000
/// base into a pool of 10,000,000: the price has moved and the market's
/// slow average has not followed yet, so the band's place and the
/// surcharge move with every second of the market's clock. The plugin
/// makes its preview as of the earliest time the next block can have, with
/// the clock stepped to it, as the service's quote does: for a SELL and for
/// a BUY on the other side of the band the plugin's `refused` is the
/// service's, word for word, and where neither refuses the figures are the
/// same. No day is waited for the average to come to rest.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn straight_after_a_large_sale_the_plugins_quote_is_the_services(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let rig = &mut w.rig;
    rig.sign_in(ALICE);
    let orders: [Order; 6] = [
        ("SELL", 300_000, 1, 1_000, Some(0)),
        ("SELL", 20_000, 1, 1_000, Some(0)),
        ("SELL", 250_000, 150, 100, None),
        ("BUY", 300_000, 1_000, 1, Some(0)),
        ("BUY", 20_000, 1_000, 1, Some(0)),
        ("BUY", 250_000, 250, 100, None),
    ];
    let (mut refused, mut done, mut surcharged) = (0, 0, 0);
    for order in orders {
        let (service, plugin) = both_quotes(rig, order);
        assert_eq!(
            service["refused"], plugin["refused"],
            "{order:?}: the service's refusal and the plugin's: {service} {plugin}"
        );
        assert_eq!(
            figures(&service),
            figures(&plugin),
            "{order:?}: the service's quote and the plugin's (base, quote, fee, surcharge)"
        );
        match service["refused"].is_null() {
            true => done += 1,
            false => refused += 1,
        }
        if number(&service["surcharge"]) > 0 {
            surcharged += 1;
        }
    }
    // (What the world is for: the service refuses something here and takes something, and a surcharge is
    // charged while the average is behind.)
    assert!(
        refused > 0 && done > 0 && surcharged > 0,
        "an order refused, an order done and a surcharge above 0: {refused}, {done}, {surcharged}"
    );
    Ok(())
}

/// A QUIET MARKET (issue 3008). After the large sale five blocks go by
/// with nothing in them. No event of the market comes, so the plugin's
/// picture stays as it was; the market's clock, which the chain steps when
/// an action next names the market, has more to make up with each block.
/// At each block the plugin's quote of one buy is the service's, and over
/// the five blocks the service's own figures move (a plugin that stood at
/// the time its picture is of would fall behind by the whole quiet time).
/// The device's clock is an hour off all the while: no preview goes by it.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn on_a_quiet_market_the_plugins_quote_stays_the_services(chain: Chain) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let rig = &mut w.rig;
    rig.sign_in(ALICE);
    let buy: Order = ("BUY", 300_000, 1_000, 1, Some(0));
    let mut said: Vec<[u64; 4]> = Vec::new();
    for block in 0..=5 {
        if block > 0 {
            rig.roll();
        }
        rig.device_clock(rig.mock.time + 3_600);
        let (service, plugin) = both_quotes(rig, buy);
        assert!(
            service["refused"].is_null() && plugin["refused"].is_null(),
            "quiet block {block}: {service} {plugin}"
        );
        assert_eq!(
            figures(&service),
            figures(&plugin),
            "quiet block {block}: the service's quote and the plugin's (base, quote, fee, surcharge)"
        );
        said.push(figures(&service));
    }
    assert!(
        said.first() != said.last(),
        "the service's own quote moves over five quiet blocks: {said:?}"
    );
    Ok(())
}

/// THE TIME IS NOT KNOWN (the first answer after a connect usually says
/// no time of its block): a preview is not answered "as of now", and not
/// as a refusal. The query that asks one is not answered at all; the next
/// block's update says its time, and then it is answered, with the
/// service's figures.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn no_preview_is_answered_while_the_blocks_time_is_not_known(chain: Chain) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let rig = &mut w.rig;
    rig.says_time = false;
    rig.sign_in(ALICE);
    let buy: Order = ("BUY", 300_000, 1_000, 1, Some(0));
    let query = rig.open(QUOTE, &quote_variables(buy));
    assert_eq!(
        rig.newest(&query),
        Value::Null,
        "a quote asked while the host has said no block's time is not answered"
    );
    // (A reading is answered all the same: only previews wait.)
    let market = rig.now(MARGIN_MARKET, r#"{"market":1}"#);
    assert!(
        market.get("errors").is_none() && !market["data"].is_null(),
        "what the picture says the state is: {market}"
    );
    assert_eq!(rig.newest(&query), Value::Null, "still no quote");
    // The next block's update says its time.
    rig.says_time = true;
    rig.roll();
    let answer = rig.newest(&query);
    let plugin = &answer["data"]["quote"];
    assert!(
        answer.get("errors").is_none() && plugin["refused"].is_null(),
        "the quote, once the time is known: {answer}"
    );
    rig.unwatch(query.request);
    let (service, again) = both_quotes(rig, buy);
    assert_eq!(figures(&service), figures(plugin), "the service's figures");
    assert_eq!(figures(&again), figures(plugin), "asked anew: the same");
    Ok(())
}

/// What the wallet says in this world where it cannot say a person's rows.
const ROWS_NOT_READ: &str = "the node could not be asked for what ex holds";

/// WHERE THE WALLET CANNOT SAY HER ROWS (issue 3015). She has collateral
/// and a loan. The wallet cannot say what the exchange holds for her: her
/// positions and the quote of an order of hers FAIL, in the wallet's
/// words, and say nothing (not an empty account, not nobody's trade). The
/// wallet answers again with the next block: the same two queries, with
/// nothing opened anew, say the service's rows.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn what_the_wallet_could_not_say_fails_in_its_words_and_is_the_services_rows_once_it_has(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let (base, quote) = (w.base, w.quote);
    w.rig.sign_in(ALICE);
    her_long(&mut w, |_, _| {});
    let rig = &mut w.rig;
    rig.wallet.fail_held = Some(ROWS_NOT_READ.into());
    rig.sign_in(ALICE);
    let variables = r#"{"market":1,"mode":"MARGIN","side":"BUY","amount":"50000","limitQuote":"1000","limitBase":"1","atLeast":"0"}"#;
    let positions = rig.open(POSITIONS, r#"{"market":1}"#);
    let quoted = rig.open(QUOTE, variables);
    for (query, field) in [(&positions, "positions"), (&quoted, "quote")] {
        let unread = rig.latest(query);
        assert_eq!(
            (&unread["errors"][0]["message"], &unread["data"][field]),
            (&Value::from(ROWS_NOT_READ), &Value::Null),
            "`{field}` where the wallet could not say her rows: {unread}"
        );
    }
    // THE WALLET ANSWERS AGAIN, with the next block.
    rig.wallet.fail_held = None;
    rig.roll();
    let said = rig.latest(&positions);
    assert!(said.get("errors").is_none_or(Value::is_null), "{said}");
    let rows = said["data"]["positions"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{said}");
    let (position, debt) = her_rows(rig);
    let account = her_account(rig, base, quote);
    assert_eq!(
        (
            number(&rows[0]["owes"]["token"]),
            number(&rows[0]["owes"]["amount"]),
            pair(&rows[0]["held"]),
        ),
        (
            position.token as u64,
            model::margin::owed(position.units, debt.sd, debt.shares),
            account,
        ),
        "her position once the wallet has said the rows is not the service's rows: {said}"
    );
    // AND THE QUOTE: what it says is borrowed is what the position's row then grows by.
    let said = rig.latest(&quoted);
    let m = &said["data"]["quote"]["margin"];
    assert!(
        said.get("errors").is_none_or(Value::is_null)
            && said["data"]["quote"]["refused"].is_null()
            && number(&m["borrows"]) > 0,
        "{said}"
    );
    applied(rig, "take", margin_take("BUY", 50_000));
    assert_eq!(
        number(&m["borrows"]),
        her_rows(rig).0.principal - position.principal,
        "what the quote says is borrowed is not what the position's row grew by: {said}"
    );
    Ok(())
}
