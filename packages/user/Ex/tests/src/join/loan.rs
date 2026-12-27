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
//! - A FORCED COVER (the last part of this file): the price is moved past
//!   alice's line and her loan is covered, in part and then whole. What a
//!   view is told, with nothing opened anew, against the service's own
//!   reads asked at that moment (`me.margin`, `me.coverLine`,
//!   `public.trades`) and its events to her.

use super::fold::{by_time, fresh};
use super::played::{self, Prepared, Query};
use super::rig::{parted, real, Rig};
use super::walk::{cells, Open};
use super::*;
use crate::tables::{DebtRow, PositionRow};
use crate::tests::bench::acct;
use ex_cli_view::model::PROFIT_LOSS;
use ex_client_plugin::api::{state, RatioInput};
use model::stage2::Action2;
use psibase::*;
use psibase_client_plugin::store::Store;
use serde_json::Value;

const POSITIONS: &str = include_str!("../../../ui/src/queries/positions.graphql");
const MARGIN_MARKET: &str = include_str!("../../../ui/src/queries/margin-market.graphql");
const MARGIN_MOVE: &str = include_str!("../../../ui/src/queries/margin-move.graphql");
const QUOTE: &str = include_str!("../../../ui/src/queries/quote.graphql");
const ORDER_MOST: &str = include_str!("../../../ui/src/queries/order-most.graphql");

/// THE PRICES AT WHICH A POSITION WOULD BE COVERED (`at`, `inADay` of a
/// position; `atAfter`, `inADayAfter` of a quote). The plugin works them
/// out by the model's forced cover. In the tests of a loan that stands they
/// are required to be said, and equal over the chain and over the mock. A
/// POSITION'S ARE HELD TO THE SERVICE'S OWN READ (`me.coverLine`) in the
/// play of a forced cover below ([`told_as_read`]). A quote's (`atAfter`,
/// `inADayAfter`) are held to nothing of the service here: its read
/// `me.coverLineAfter` is not asked by this file.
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
const LOAN_PAGE: [(&str, &str, &str); 11] = [
    ("positions", POSITIONS, "{}"),
    ("positions of the market", POSITIONS, r#"{"market":1}"#),
    ("margin-market", MARGIN_MARKET, r#"{"market":1}"#),
    // Into margin: it pays the loan first.
    (
        "move in",
        MARGIN_MOVE,
        r#"{"market":1,"token":Q,"amount":"100000","from":"SPOT","to":"MARGIN"}"#,
    ),
    // More than her exchange balance has.
    (
        "move in, too much",
        MARGIN_MOVE,
        r#"{"market":1,"token":Q,"amount":"2000000000","from":"SPOT","to":"MARGIN"}"#,
    ),
    // Out of margin: collateral the loan does not need.
    (
        "move out",
        MARGIN_MOVE,
        r#"{"market":1,"token":B,"amount":"1000","from":"MARGIN","to":"SPOT"}"#,
    ),
    // Collateral the loan needs.
    (
        "move out, too much",
        MARGIN_MOVE,
        r#"{"market":1,"token":B,"amount":"150000","from":"MARGIN","to":"SPOT"}"#,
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
    // The most of each of those two orders, said before an amount is typed.
    (
        "the most of a margin purchase",
        ORDER_MOST,
        r#"{"market":1,"side":"BUY","limitQuote":"1000","limitBase":"1","taking":true}"#,
    ),
    (
        "the most of a margin sale",
        ORDER_MOST,
        r#"{"market":1,"side":"SELL","limitQuote":"1","limitBase":"1000","taking":true}"#,
    ),
];

/// The queries of `page` (name, text, variables) AS THE PLUGIN ANSWERS THEM
/// OVER THE CHAIN AND OVER THE MOCK, for the same state: every place the
/// two part fails. What it answers over the chain.
fn over_both(rig: &mut Rig, page: &[(&str, &str, String)]) -> Vec<Value> {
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
    for (((name, text, _), chain), mock) in page.iter().zip(&over_chain).zip(&over_mock) {
        assert!(
            chain.get("data").is_some_and(|d| !d.is_null())
                && chain.get("errors").is_none_or(Value::is_null),
            "{name}: the plugin does not answer over the chain: {chain}"
        );
        // (Her history: a line that is a transfer, a deposit or a withdrawal, is numbered by the token service,
        // and the mock's counts its own log. Its time is what both say of that number: `by_time`.)
        match *text == HISTORY {
            true => parted(name, &by_time(chain), &by_time(mock), &mut differences),
            false => parted(name, chain, mock, &mut differences),
        }
    }
    assert!(
        differences.is_empty(),
        "over the chain and over the mock: {differences:#?}"
    );
    over_chain
}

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
    let over_chain = over_both(rig, &page);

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
    // THE MOST OF AN ORDER is said, and is no less than what an order that passes trades.
    for (side, most, passes) in [("BUY", data(9), buys), ("SELL", data(10), sells)] {
        assert!(
            number(&most["orderMost"]["most"]) >= number(&passes["base"])
                && number(&passes["base"]) > 0
                && most["orderMost"]["refused"].is_null(),
            "{side}: the most of an order is less than an order that passes: {most}, {passes}"
        );
    }
    Ok(())
}

/// AN AMOUNT THAT IS WORKED OUT, AS THE PAGE WRITES ONE where it says what a
/// loan has won or lost (ui/src/lib/num.ts, `about` with at least two
/// places): four digits that say something and at least two places, never
/// more places than the token has, TO THE NEAREST; the whole part grouped,
/// noughts at the end left out. Stated here in whole numbers.
fn page_amount(atoms: u64, precision: u32) -> String {
    let digits = atoms.to_string().len() as i64;
    let wanted = match atoms {
        0 => 2,
        _ => (4 + precision as i64 - digits).max(2),
    };
    let places = wanted.min(precision as i64) as u32;
    let cut = 10u64.pow(precision - places);
    let (rounded, unit) = ((atoms + cut / 2) / cut, 10u64.pow(places));
    let whole: Vec<char> = (rounded / unit).to_string().chars().collect();
    let mut text = String::new();
    for (i, digit) in whole.iter().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(*digit);
    }
    let part = format!("{:0width$}", rounded % unit, width = places as usize);
    match part.trim_end_matches('0') {
        "" => text,
        part => format!("{text}.{part}"),
    }
}

/// A SHARE AS THE PAGE WRITES IT (ui/src/lib/num.ts, `share`): hundredths of
/// a percent TO THE NEAREST, a half going away from nothing (9,769
/// millionths read 0.98%, where a cut would read 0.97%); and whether that
/// is nothing at all, which is written with no sign.
fn page_share(ppm: u64) -> (String, bool) {
    let hundredths = (ppm + 50) / 100;
    (
        format!("{}.{:02}%", hundredths / 100, hundredths % 100),
        hundredths == 0,
    )
}

/// WHAT A LOAN HAS WON OR LOST AS THE PAGE WRITES IT of the plugin's answer
/// to the page's own query (`profit` of `owes`: quote atoms, a loss where it
/// says so, the share in millionths): the shape, the amount with its sign
/// and the share with the same sign (none before a share that is nothing);
/// and the atoms. Nothing said: the page's dash.
fn page_says(profit: &Value, precision: u32) -> (String, u64) {
    if profit.is_null() {
        return ("—".to_string(), 0);
    }
    let (atoms, ppm) = (number(&profit["amount"]), number(&profit["ppm"]));
    let (shape, sign) = match profit["loss"] == true {
        true => ("▼", "−"),
        false => ("▲", "+"),
    };
    let (share, nothing) = page_share(ppm);
    let figure = format!(
        "{shape} {sign}{} {}{share}",
        page_amount(atoms, precision),
        if nothing { "" } else { sign }
    );
    (figure, atoms)
}

/// THE TERMINAL'S DRAWN LINE of the same ("Profit / loss  ▲ +0.00036183
/// Token 5   +0.70%"), READ AS THE PAGE WOULD WRITE IT: its shape, its
/// amount by the page's rule (the terminal writes every place the token
/// has), its share letter for letter; and the atoms its own amount says. A
/// line with no amount in it: what it says in the amount's place.
fn terminal_says(line: &str, precision: u32) -> (String, u64) {
    let cells = cells(line);
    if cells.len() < 7 {
        return (cells[3..].join(" "), 0);
    }
    let (shape, amount, share) = (cells[3], cells[4], cells[cells.len() - 1]);
    let sign: String = amount.chars().take(1).collect();
    let figure = amount[sign.len()..].replace(',', "");
    let (whole, part) = figure.split_once('.').unwrap_or((figure.as_str(), ""));
    let atoms: u64 = format!("{whole}{part:0<width$}", width = precision as usize)
        .parse()
        .unwrap_or_else(|_| panic!("the amount of the terminal's line: {line:?}"));
    (
        format!("{shape} {sign}{} {share}", page_amount(atoms, precision)),
        atoms,
    )
}

/// THE TERMINAL'S LINE AND THE PAGE'S FIGURE ARE ONE WORD OF THE PLUGIN'S,
/// read with the chain standing at one block (the view is at rest, and
/// nothing ends between the two reads): the line the terminal view draws
/// now, against what the page writes of the newest answer to its own
/// query. And the case is the one meant: a loan that has `lost`, or one that
/// has won, by the shape both write.
fn one_word(open: &mut Open, page: &Query, precision: u32, lost: bool, at: &str) {
    open.sync();
    let said = open.rig.newest(page);
    let line = open.line(PROFIT_LOSS);
    let profit = &said["data"]["positions"][0]["owes"]["profit"];
    let (written, meant) = (page_says(profit, precision), if lost { "▼" } else { "▲" });
    assert_eq!(
        (terminal_says(&line, precision), meant),
        (written.clone(), written.0.split(' ').next().unwrap_or("")),
        "{at}: the terminal's line {line:?} is not what the page writes of the plugin's answer to its own query at the same block ({profit}), or the loan has not {}",
        if lost { "lost" } else { "won" }
    );
}

/// The page and the terminal are two views of the same client plugin: the
/// page asks `positions` with its own prepared text, the terminal view with
/// another, and each writes what the loan has won or lost by its own code.
/// Here the REAL plugin over the REAL services answers both at one block,
/// the terminal view's own model draws its line of it, and that line is
/// held against the page's figure as the page writes one (`page_amount`,
/// `page_share`): the same atoms, the same shape and sign, the same share
/// to the nearest hundredth of a percent (the first case is one a cut
/// would write otherwise: 0.9769% lost reads 0.98%). After the borrower's
/// own market order moved the pool (the loan stands a little under, by
/// what the order was charged), after another's purchase raised the price
/// (a loan that has won), and after another's sale took the price under
/// what the loan bought at (a loan that has lost). The market's quote
/// token has 8 places: the terminal writes every one of them and the page
/// four digits that say something, so the two texts differ and it is the
/// amount that is held.
/// (The page's own code is held to the same rule by its own tests and, on a
/// node, by the margin walk.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_terminals_line_of_what_a_loan_has_won_or_lost_is_the_pages_figure_at_the_same_block(
    chain: Chain,
) -> Result<(), Error> {
    const PLACES: u32 = 8;
    let mut w = World::new(chain);
    let base = w.base;
    let fine = w.rig.token(PLACES as u8);
    for person in [ALICE, CAROL] {
        w.rig.give(person, fine, 3_000_000_000);
        w.rig.deposit(person, fine, 2_500_000_000);
    }
    w.rig
        .act(
            "ex",
            &model::Action::Two(Action2::SetOpen {
                bits: model::params::bit::MARGIN | model::params::bit::BAND,
            }),
        )
        .unwrap();
    // The market: 500,000,000 base atoms and 1,000,000,000 of the quote in its pool, which lends.
    w.rig
        .act(
            CAROL,
            &model::Action::CreateMarket {
                base,
                quote: fine,
                base_amount: 500_000_000,
                quote_amount: 1_000_000_000,
                fee_ppm: 3000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    // HER LONG: 5,000,000 of the quote into her margin account, and 5,000,000 base bought from it at the
    // market (a hundredth of the pool: about 10,300,000 of the quote with what an order that moves the
    // price is charged), on a loan of what she lacks.
    w.rig.sign_in(ALICE);
    applied(
        &mut w.rig,
        "to_margin",
        psio::to_pssz(&(1u32, fine, 5_000_000u64)),
    );
    applied(&mut w.rig, "take", margin_take("BUY", 5_000_000));
    // THE TERMINAL VIEW, open at her margin account of the market, AND THE PAGE'S OWN QUERY beside it, on the same plugin.
    let mut open = Open::over(w.rig, ALICE);
    let page = open.rig.open(POSITIONS, r#"{"market":1}"#);
    open.keys("1 Enter m");
    open.block();
    // (Her own order paid more than the pool's price after it, by the charges on it: what the loan bought
    // is worth a little less than the loan.)
    one_word(
        &mut open,
        &page,
        PLACES,
        true,
        "her own order moved the pool",
    );
    // ANOTHER BUYS AT THE MARKET, as much again: the pool's price rises over what her loan bought at.
    open.rig
        .act(CAROL, &played::take(1, 0, 5_000_000, 1_000, 1))
        .unwrap();
    one_word(
        &mut open,
        &page,
        PLACES,
        false,
        "another's purchase raised the price",
    );
    // ANOTHER SELLS AT THE MARKET: the pool's price falls under what her loan bought at.
    open.rig
        .act(CAROL, &played::take(1, 1, 12_500_000, 1, 1_000))
        .unwrap();
    one_word(
        &mut open,
        &page,
        PLACES,
        true,
        "another's sale lowered the price",
    );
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
        // The quote is of the time the picture is of: what the rows said was owed then, and what the order
        // borrows and pays back.
        assert_eq!(
            number(&m["owesAfter"]),
            owed_before + number(&m["borrows"]) - number(&m["repays"]),
            "{side}: what the quote says is owed after is not what the service's rows said was owed, with what it borrows and pays back: {said}"
        );
        // The press lands in a later block, and the interest of the seconds between is charged before it
        // (rounded up to an atom): the rows after say what the quote said, or one atom more.
        assert!(
            owed_after == number(&m["owesAfter"]) || owed_after == number(&m["owesAfter"]) + 1,
            "{side}: what the quote says is owed after is not what the service's rows then say ({owed_after}): {said}"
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

// ============================================================ a forced cover

const TRADES: &str = include_str!("../../../ui/src/queries/trades.graphql");
const HISTORY: &str = include_str!("../../../ui/src/queries/history.graphql");
const MARKET: &str = include_str!("../../../ui/src/queries/market.graphql");
const CANDLES: &str = include_str!("../../../ui/src/queries/candles.graphql");

/// The most of a market purchase on loan, as the form asks it.
const MOST_BUY: &str =
    r#"{"market":1,"side":"BUY","limitQuote":"1000","limitBase":"1","taking":true}"#;

/// What a play found unequal, each with where the play stood: all of them
/// are said together when the play has ended, not the first alone.
#[derive(Default)]
struct Found {
    lines: Vec<String>,
    /// THE PREVIEW'S CLOCK (issue 3008), not a fault of the play: where the
    /// forced-cover price a view is told and the service's read of it part
    /// by the time each is of alone ([`told_as_read`]).
    clock: Vec<String>,
    /// Where a view is told a time at which interest alone brings the
    /// cover and the service's read says none, the time being over a year
    /// on: the two say that figure to different reaches.
    beyond: Vec<String>,
}

impl Found {
    fn same<T: PartialEq + std::fmt::Debug>(&mut self, at: &str, what: &str, page: T, service: T) {
        if page != service {
            self.said(format!(
                "{at}: {what}: the page says {page:?}, the service {service:?}"
            ));
        }
    }

    /// (Said as it is found too: a play that stops early has said what it found so far.)
    fn said(&mut self, line: String) {
        println!("MEASURE found: {line}");
        self.lines.push(line);
    }

    /// What the plugin holds by the chain's events is what a fresh read of
    /// the real query service gives ([`agrees`], which stops at the first).
    fn agrees(&mut self, rig: &mut Rig, at: &str) {
        let mut held = ex_client_plugin::held();
        held.roll(rig.mock.time);
        if let Err(why) = played::agrees(&held, &fresh(rig)) {
            self.said(format!(
                "{at}: what the plugin holds by the chain's events is not what a fresh read gives: {why}"
            ));
        }
    }
}

/// A figure where one is said (a u64 is a number or its digits).
fn figure(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn figures(v: &Value) -> Option<(u64, u64)> {
    Some((figure(&v["base"])?, figure(&v["quote"])?))
}

/// The market's keeper sets how many covered accounts an action hands over
/// for besides its sender's own (`sweep`; 1 as a market is made). 0: a
/// cover waits for an action of the covered account's own.
fn collects(rig: &mut Rig, sweep: u32) {
    let mut params = rig.mock.model.s2.markets[&1].params;
    params.cover.sweep = sweep;
    rig.act(
        "ex",
        &model::Action::Two(Action2::SetParams { market: 1, params }),
    )
    .unwrap();
}

/// The covers made in the blocks that ended, from block `since` on (events
/// 13: the token owed, time, bought, sold, the part in ppm, the number on
/// the tape), and their hand-overs for alice (events 15: sold, repaid,
/// charge, how many covers, the time of the newest). They are the mock's;
/// the rig held the chain's events of each block to them byte for byte.
/// (An intent's block ends as it is applied and another after it: more than
/// one block can have ended since a play last looked.)
type Made = (u32, u32, u64, u64, u32, u64);
type Handed = (u64, u64, u64, u32, u32);

fn blocks_said(rig: &Rig, since: u32) -> (Vec<Made>, Vec<Handed>) {
    use ex_mock_backends::ex::Sent;
    use model::cover::CoverEvent;
    use model::stage2::Event2;
    let open = rig.mock.block;
    assert!(
        rig.mock.blocks.first().is_some_and(|b| b.number <= since),
        "the mock no longer keeps block {since}"
    );
    let ended = rig
        .mock
        .blocks
        .iter()
        .filter(|b| b.number >= since && b.number < open);
    let (mut made, mut handed) = (Vec::new(), Vec::new());
    for sent in ended.flat_map(|b| &b.sent) {
        match sent {
            Sent::Two(Event2::Cover(CoverEvent::CoverMade {
                token,
                time,
                bought,
                sold,
                part_ppm,
                seq,
                ..
            })) => made.push((*token, *time, *bought, *sold, *part_ppm, *seq)),
            Sent::Two(Event2::Cover(CoverEvent::Covered {
                account,
                sold,
                repaid,
                charge,
                covers,
                time,
                ..
            })) if account == ALICE => handed.push((*sold, *repaid, *charge, *covers, *time)),
            _ => {}
        }
    }
    (made, handed)
}

/// THE SERVICE'S OWN READ OF ALICE'S LOAN in market 1, asked now with her
/// session: her row of `me.margin` (the loan as it truly is, forced covers
/// in it; none: no row) and `me.coverLine` (null: nothing is owed).
fn her_read(rig: &mut Rig) -> (Option<Value>, Value) {
    let text = format!(
        "query {{ me(user: \"{ALICE}\") {{ margin(first: 100) {{ edges {{ node {{ market token units principal cost keeps owes covers seq time repaid charge }} }} }} coverLine(market: 1) {{ token at {{ base quote }} inADay {{ base quote }} dueAt }} }} }}"
    );
    let said: Value = serde_json::from_str(&rig.ask(Some(ALICE), &text)).unwrap();
    assert!(said.get("errors").is_none_or(Value::is_null), "{said}");
    let me = &said["data"]["me"];
    let row = me["margin"]["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("her rows: {said}"))
        .iter()
        .map(|edge| edge["node"].clone())
        .find(|node| figure(&node["market"]) == Some(1));
    (row, me["coverLine"].clone())
}

fn units(row: &Value) -> u128 {
    row["units"]
        .as_str()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_else(|| panic!("units: {row}"))
}

/// The views of the page that say a loan and a market's trades and prices,
/// open from the start of a play to its end: nothing is opened anew.
struct Views {
    positions: Query,
    trades: Query,
    history: Query,
    market: Query,
    candles: Query,
}

fn views(rig: &mut Rig) -> Views {
    Views {
        positions: rig.open(POSITIONS, r#"{"market":1}"#),
        trades: rig.open(TRADES, r#"{"market":1,"last":100}"#),
        history: rig.open(HISTORY, r#"{"market":1,"what":["FORCED_COVER"],"last":20}"#),
        market: rig.open(MARKET, r#"{"id":1}"#),
        candles: rig.open(CANDLES, r#"{"market":1,"interval":3600,"last":30}"#),
    }
}

/// WHAT A VIEW IS TOLD OF HER LOAN IS THE SERVICE'S OWN READ, asked at this
/// moment: what she owes (the read's units of the debt's row, by the
/// model's `owed`), what she borrowed and what it cost, her margin account
/// LESS WHAT THE COVERS SOLD OF IT (the token service's rows less the
/// read's `owes`, which leaves the account at the hand-over), and the
/// forced-cover price (`me.coverLine`: now, in a day, and when interest
/// alone brings it). Where the read says nothing is owed the view says no
/// loan. The read's row (none: no row), and the token service's rows of
/// her margin account (asked once a block: the tester takes one question
/// of a kind in a block).
fn told_as_read(
    rig: &mut Rig,
    v: &Views,
    tokens: (u32, u32),
    at: &str,
    found: &mut Found,
) -> (Option<Value>, (u64, u64)) {
    let (base, quote) = tokens;
    let said = rig.newest(&v.positions);
    assert!(
        said.get("errors").is_none_or(Value::is_null),
        "{at}: {said}"
    );
    let rows = said["data"]["positions"]
        .as_array()
        .unwrap_or_else(|| panic!("{at}: her positions: {said}"));
    let (read, line) = her_read(rig);
    let account = her_account(rig, base, quote);
    let owed_token = read.as_ref().and_then(|r| figure(&r["token"]));
    let waits = read.as_ref().and_then(|r| figure(&r["owes"])).unwrap_or(0);
    let kept = match owed_token {
        Some(token) if token == quote as u64 => (account.0 - waits, account.1),
        Some(_) => (account.0, account.1 - waits),
        None => account,
    };
    found.same(
        at,
        "her margin account, less what the covers sold of it",
        rows.first().map_or(Some((0, 0)), |p| figures(&p["held"])),
        Some(kept),
    );
    let owes = rows.first().map_or(&Value::Null, |p| &p["owes"]);
    found.same(
        at,
        "whether she has a loan",
        owes.is_object(),
        !line.is_null(),
    );
    if let Some(r) = read.as_ref().filter(|r| units(r) != 0) {
        let token = owed_token.expect("a token") as u32;
        let debt = rig.b.debt(1, token).expect("the debt's row");
        found.same(
            at,
            "what she owes",
            (figure(&owes["token"]), figure(&owes["amount"])),
            (
                Some(token as u64),
                Some(model::margin::owed(units(r), debt.sd, debt.shares)),
            ),
        );
        found.same(
            at,
            "what she borrowed and what it cost",
            (figure(&owes["borrowed"]), figure(&owes["cost"])),
            (figure(&r["principal"]), figure(&r["cost"])),
        );
        found.same(
            at,
            "the collateral",
            figure(&owes["collateral"]),
            Some(if token == quote { kept.0 } else { kept.1 }),
        );
        // THE FORCED-COVER PRICE, the same in a day, and when interest alone brings it. Three things stand
        // between what a view is told and the service's read (`me.coverLine`), and the model says each:
        // - THE TIME EACH IS OF. The read answers as of the block that is open; the plugin says the line as
        //   of the time its picture of the market is of, the last block that said something of the market:
        //   at least a second earlier (THE PREVIEW'S CLOCK, issue 3008).
        // - THE DUE TIME'S REACH. The read says none (0) where interest alone does not bring the cover
        //   within a year; the plugin says the time however far (none: not in any time a clock holds).
        // So the view's line must be the model's own figures (`forced_cover`, on the rows `line_of`
        // gathers) at the picture's time, to the atom, the due time as far as it reaches; the service's is
        // the model's read at its own time (or this play has lost its footing). Where the two then part,
        // it is by those two things alone, and each such place is kept (`clock`, `beyond`).
        const YEAR: u32 = 31_536_000;
        let said = (
            figures(&owes["at"]),
            figures(&owes["inADay"]),
            figure(&owes["dueAt"]),
        );
        let service = (
            figures(&line["at"]),
            figures(&line["inADay"]),
            figure(&line["dueAt"]).unwrap_or(0),
        );
        let pictured = ex_client_plugin::held()
            .open
            .get(&1)
            .map(ex_client_plugin::preview::as_of)
            .expect("the picture has the market");
        let now = rig.mock.time;
        let model = &rig.mock.model;
        assert_eq!(
            Some(service),
            model.cover_line(ALICE, 1, now).map(|l| (
                Some((l.at.base, l.at.quote)),
                Some((l.in_a_day.base, l.in_a_day.quote)),
                l.due_at as u64,
            )),
            "{at}: the service's read of the forced-cover price is not the model's at the open block's time"
        );
        let models = model
            .line_of(ALICE, 1)
            .and_then(|(_, of)| model::cover::forced_cover(&of, pictured, model::Faults::NONE))
            .map(|l| {
                (
                    Some((l.at.base, l.at.quote)),
                    Some((l.in_a_day.base, l.in_a_day.quote)),
                    l.due_at.map(u64::from),
                )
            });
        found.same(
            at,
            "the forced-cover price, the same in a day, and when interest alone brings it, as of the time the picture is of",
            Some(said),
            models,
        );
        let within = said.2.filter(|due| *due <= now as u64 + YEAR as u64);
        if (said.0, said.1, within.unwrap_or(0)) != service {
            found.clock.push(format!(
                "{at}: the view says {said:?} as of {pictured}, the service's read {service:?} as of {now}"
            ));
        }
        if let Some(due) = said.2.filter(|_| within.is_none()) {
            found.beyond.push(format!(
                "{at}: the view says interest alone brings the cover at {due} ({} days on), the service's read says none within a year",
                (due - now as u64) / 86_400
            ));
        }
    }
    (read, account)
}

/// A row of the list of trades: its number, side, base, quote, time, and
/// whether it is a forced cover's.
type TapeRow = (u64, String, u64, u64, u64, bool);

fn tape_rows(rows: &Value) -> Vec<TapeRow> {
    rows.as_array()
        .unwrap_or_else(|| panic!("rows: {rows}"))
        .iter()
        .map(|t| {
            (
                figure(&t["seq"]).expect("a number"),
                t["side"].as_str().unwrap_or_default().to_string(),
                figure(&t["base"]).expect("base"),
                figure(&t["quote"]).expect("quote"),
                figure(&t["time"]).expect("a time"),
                t["cover"] == true,
            )
        })
        .collect()
}

/// THE LIST OF TRADES A VIEW IS TOLD IS THE SERVICE'S (`public.trades`),
/// row for row, AND EVERY COVER OF THE PLAY HAS ITS OWN ROW IN IT, marked
/// as a cover's: the side (SELL: one who owed the quote had base sold),
/// what was sold and bought, the cover's own time, under the cover's own
/// number (`made`, the exchange's events 13, oldest first).
fn tape_as_read(
    rig: &mut Rig,
    v: &Views,
    tokens: (u32, u32),
    made: &[Made],
    at: &str,
    found: &mut Found,
) {
    let said = rig.newest(&v.trades);
    let page = tape_rows(&said["data"]["trades"]);
    let service: Value = serde_json::from_str(&rig.ask(
        None,
        "query { public { trades(market: 1, last: 100) { seq side base quote time cover } } }",
    ))
    .unwrap();
    found.same(
        at,
        "the list of trades",
        page.clone(),
        tape_rows(&service["data"]["public"]["trades"]),
    );
    let covers: Vec<TapeRow> = made
        .iter()
        .rev()
        .map(|&(token, time, bought, sold, _, seq)| {
            if token == tokens.1 {
                (seq, "SELL".to_string(), sold, bought, time as u64, true)
            } else {
                (seq, "BUY".to_string(), bought, sold, time as u64, true)
            }
        })
        .collect();
    found.same(
        at,
        "the rows of the list of trades that are a forced cover's",
        page.into_iter().filter(|row| row.5).collect::<Vec<_>>(),
        covers,
    );
}

/// A line of her history that says a forced cover, as far as it says
/// figures: the side, the token owed, what was paid back of it, base,
/// quote, the charge and the token it is in, and the time.
type CoverLine = (String, u64, u64, u64, u64, u64, u64, u64);

fn lines_said(rig: &mut Rig, v: &Views) -> Vec<CoverLine> {
    let said = rig.newest(&v.history);
    assert!(said.get("errors").is_none_or(Value::is_null), "{said}");
    said["data"]["history"]
        .as_array()
        .unwrap_or_else(|| panic!("her history: {said}"))
        .iter()
        .map(|l| {
            assert_eq!(
                (l["what"].as_str(), figure(&l["market"])),
                (Some("FORCED_COVER"), Some(1)),
                "{l}"
            );
            let n = |name: &str| figure(&l[name]).unwrap_or_else(|| panic!("`{name}`: {l}"));
            (
                l["side"].as_str().unwrap_or_default().to_string(),
                n("token"),
                n("amount"),
                n("base"),
                n("quote"),
                n("fee"),
                n("feeToken"),
                n("time"),
            )
        })
        .collect()
}

/// The line the exchange's figures of the covers of a loan make: `sold` of
/// the collateral paid `repaid` of what was owed back, `charge` in it, the
/// newest of them at `time`. (She owes the quote: base was SOLD. One who
/// owes the base: base was BOUGHT.)
fn line_of(
    tokens: (u32, u32),
    owed: u32,
    sold: u64,
    repaid: u64,
    charge: u64,
    time: u32,
) -> CoverLine {
    let (base, quote) = (tokens.0 as u64, tokens.1 as u64);
    if owed as u64 == quote {
        (
            "SELL".into(),
            quote,
            repaid,
            sold,
            repaid,
            charge,
            base,
            time as u64,
        )
    } else {
        (
            "BUY".into(),
            base,
            repaid,
            repaid,
            sold,
            charge,
            quote,
            time as u64,
        )
    }
}

/// The line of the covers her margin account has yet to hand over for, as
/// the service's read of her loan says them (none: it is to date).
fn line_that_waits(tokens: (u32, u32), read: &Option<Value>) -> Option<CoverLine> {
    let r = read.as_ref()?;
    let n = |name: &str| figure(&r[name]).unwrap_or_else(|| panic!("`{name}`: {r}"));
    (n("covers") > 0).then(|| {
        line_of(
            tokens,
            n("token") as u32,
            n("owes"),
            n("repaid"),
            n("charge"),
            n("time") as u32,
        )
    })
}

/// The last price, the day's figures and the hours' candles, as the views
/// of the market were last told them.
fn prices(rig: &mut Rig, v: &Views) -> ([Value; 3], Value) {
    let (market, candles) = (rig.newest(&v.market), rig.newest(&v.candles));
    let m = &market["data"]["market"];
    assert!(
        m.is_object() && candles["data"]["candles"].is_array(),
        "{market} {candles}"
    );
    (
        [m["last"].clone(), m["prevClose"].clone(), m["day"].clone()],
        candles["data"]["candles"].clone(),
    )
}

/// alice, signed in, her views open: 200,000 quote into her margin account
/// and a purchase on loan of 98 hundredths of the most the form offers her
/// (a long near the limit). Then HOUR AFTER HOUR carol steps the market's
/// clock and sells 300,000 base, so the price falls and its slow average
/// after it, until `until` says so (asked after each block with what that
/// block's covers and hand-overs were). Every cover of the play is kept in
/// `made`. What is checked after EVERY block of the play: the picture kept
/// by the events against a fresh read, her loan against the service's read,
/// the list of trades against the service's, her history's lines of covers
/// against `lines` (the hand-overs' events so far, newest first) with the
/// line of what waits before them. And ACROSS A BLOCK THAT HELD A COVER AND
/// NO TRADE (carol's step of the clock): the last price, the day's figures
/// and the candles are what they were.
struct Play {
    tokens: (u32, u32),
    v: Views,
    /// Every cover of the play, oldest first.
    made: Vec<Made>,
    /// Her history's lines of the hand-overs so far, newest first.
    lines: Vec<CoverLine>,
    found: Found,
    hours: u32,
    /// The token service's rows of her margin account (base, quote) after the last block.
    account: (u64, u64),
    /// The block that was open when the play last looked.
    looked: u32,
}

impl Play {
    fn start(w: &mut World) -> Play {
        let tokens = (w.base, w.quote);
        let rig = &mut w.rig;
        rig.sign_in(ALICE);
        let v = views(rig);
        applied(
            rig,
            "to_margin",
            psio::to_pssz(&(1u32, tokens.1, 200_000u64)),
        );
        let most = rig.now(ORDER_MOST, MOST_BUY);
        let most = figure(&most["data"]["orderMost"]["most"])
            .unwrap_or_else(|| panic!("the most of a purchase on loan: {most}"));
        applied(rig, "take", margin_take("BUY", most / 100 * 98));
        let mut play = Play {
            tokens,
            v,
            made: Vec::new(),
            lines: Vec::new(),
            found: Found::default(),
            hours: 0,
            account: (0, 0),
            looked: rig.mock.block,
        };
        play.block(rig, "her loan is made");
        play
    }

    /// The block that just ended: its covers and its hand-overs for her are
    /// taken up, and everything a view is told is held to the service.
    fn block(&mut self, rig: &mut Rig, at: &str) -> (Vec<Made>, Vec<Handed>, Option<Value>) {
        let (made, handed) = blocks_said(rig, self.looked);
        self.looked = rig.mock.block;
        self.made.extend(made.iter().copied());
        let (read, account) = told_as_read(rig, &self.v, self.tokens, at, &mut self.found);
        self.account = account;
        let owed = self.tokens.1;
        for &(sold, repaid, charge, _, time) in &handed {
            self.lines
                .insert(0, line_of(self.tokens, owed, sold, repaid, charge, time));
        }
        let mut lines: Vec<CoverLine> = line_that_waits(self.tokens, &read).into_iter().collect();
        lines.extend(self.lines.iter().cloned());
        let said = lines_said(rig, &self.v);
        self.found.same(
            at,
            "her history's lines of forced covers (what waits, then the hand-overs)",
            said,
            lines,
        );
        tape_as_read(rig, &self.v, self.tokens, &self.made, at, &mut self.found);
        self.found.agrees(rig, at);
        (made, handed, read)
    }

    /// An hour passes; carol steps the clock (a block with no trade), then
    /// sells. Each block's covers, hand-overs for her and the read after it.
    fn hour(&mut self, rig: &mut Rig) -> [(Vec<Made>, Vec<Handed>, Option<Value>); 2] {
        self.hours += 1;
        let hour = self.hours;
        assert!(hour < 60, "the play does not end: {:#?}", self.found.lines);
        rig.roll_after(3_600);
        let before = prices(rig, &self.v);
        rig.act(CAROL, &model::Action::Two(Action2::Poke { market: 1 }))
            .unwrap();
        let stepped = self.block(rig, &format!("hour {hour}, the clock is stepped"));
        if !stepped.0.is_empty() {
            self.found.same(
                &format!("hour {hour}, the clock is stepped"),
                "the last price, the day's figures and the hours' candles, across a block that held a cover and no trade",
                prices(rig, &self.v),
                before,
            );
        }
        // (Where the band lets nothing more be sold the hour passes all the same.)
        let _ = rig.act(CAROL, &played::take(1, 1, 300_000, 1, 1_000));
        let sold = self.block(rig, &format!("hour {hour}, carol has sold"));
        for (name, said) in [
            ("the clock is stepped", &stepped),
            ("carol has sold", &sold),
        ] {
            println!(
                "MEASURE cover play, hour {hour}, {name}: covers made {:?}, handed over for her {:?}, her read {}",
                said.0,
                said.1,
                said.2.as_ref().map_or("none".to_string(), Value::to_string)
            );
        }
        [stepped, sold]
    }

    /// Her own action, which hands over for every cover that waits: a
    /// deposit of one atom of the collateral.
    fn hands_over(&mut self, rig: &mut Rig, at: &str) -> (Vec<Made>, Vec<Handed>, Option<Value>) {
        applied(
            rig,
            "to_margin",
            psio::to_pssz(&(1u32, self.tokens.0, 1u64)),
        );
        let said = self.block(rig, at);
        println!(
            "MEASURE cover play, {at}: covers made {:?}, handed over for her {:?}, her read {}",
            said.0,
            said.1,
            said.2.as_ref().map_or("none".to_string(), Value::to_string)
        );
        said
    }
}

fn waiting(read: &Option<Value>) -> u64 {
    read.as_ref()
        .and_then(|r| figure(&r["covers"]))
        .unwrap_or(0)
}

/// A FORCED COVER, AS A PERSON'S VIEWS ARE TOLD IT, AGAINST THE SERVICE'S
/// OWN READS. alice is long near the limit and never opens anything anew.
///
/// 1. NOBODY COLLECTS FOR ANOTHER (`sweep` 0): the price falls until her
///    loan is covered in part, twice. Nothing of hers is written and no
///    event names her; her views say the loan as the service's read says
///    it, her account less what was sold, the forced-cover price of the
///    loan as it is, ONE line in her history for both, and each cover's own
///    row in the list of trades; the last price and the candles do not
///    move by a cover.
/// 2. AN ACTION OF HER OWN hands over: the line is the event's to her.
/// 3. ANOTHER'S ACTION COLLECTS (`sweep` 1): the next cover is handed over
///    in the action that made it.
/// 4. Nobody collects again, and the price falls until SHE IS COVERED
///    WHOLE: her views say no loan and what is left of the account; her own
///    action hands over, and the account is the token service's rows.
///
/// NO LOSS: after every block the model's own check of its state holds
/// (no step is left past its line, and were every loan covered whole now
/// nothing would be left owed); the rig held the chain to that model action
/// by action and event by event.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_forced_cover_is_told_as_the_services_own_reads_say_it(chain: Chain) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    collects(&mut w.rig, 0);
    let mut play = Play::start(&mut w);
    let rig = &mut w.rig;
    let sound = |rig: &Rig, at: &str| {
        if let Err(why) = model::cover::check_state(&rig.mock.model) {
            panic!("{at}: {why}");
        }
    };

    // 1. TWO COVERS WAIT.
    let mut seen = 0;
    while seen < 2 {
        for (made, handed, read) in play.hour(rig) {
            assert!(handed.is_empty(), "nobody collects for another: {handed:?}");
            if !made.is_empty() {
                assert!(
                    read.as_ref().is_some_and(|r| units(r) != 0),
                    "hour {}: a cover in part: {read:?}",
                    play.hours
                );
                assert_eq!(waiting(&read), seen + made.len() as u64, "{read:?}");
                seen = waiting(&read);
            }
        }
        sound(rig, "a cover waits");
    }
    let before = play.account;

    // 2. HER OWN ACTION HANDS OVER.
    let (_, handed, read) = play.hands_over(rig, "her own action has handed over");
    assert!(
        handed.len() == 1 && handed[0].3 as u64 >= seen && waiting(&read) == 0,
        "one hand-over, for every cover that waited ({seen}): {handed:?}, {read:?}"
    );
    assert_eq!(
        before.0 + 1 - play.account.0,
        handed[0].0,
        "what the hand-over says was sold left her margin account"
    );
    sound(rig, "her own action has handed over");

    // 3. ANOTHER'S ACTION COLLECTS: the cover and its hand-over in one action.
    collects(rig, 1);
    let mut collected = false;
    while !collected {
        for (made, handed, read) in play.hour(rig) {
            if !handed.is_empty() {
                assert!(
                    !made.is_empty() && waiting(&read) == 0,
                    "the action that covered her handed over: {made:?}, {read:?}"
                );
                collected = true;
            }
        }
        sound(rig, "another's action collected");
    }
    assert!(
        her_read(rig).0.is_some_and(|r| units(&r) != 0),
        "she still owes: the play goes on to the whole cover"
    );

    // 4. COVERED WHOLE, and it waits. (Nobody collects for another again; an action still hands over where
    // its own payment needs what a covered account holds, so a hand-over in another's action is not excluded
    // here.)
    collects(rig, 0);
    let mut whole = None;
    while whole.is_none() {
        for (_, _, read) in play.hour(rig) {
            if read.as_ref().is_none_or(|r| units(r) == 0) {
                whole = Some(read);
                break;
            }
        }
        sound(rig, "the price falls");
    }
    let whole = whole.flatten();
    assert!(
        whole
            .as_ref()
            .is_some_and(|r| waiting(&Some(r.clone())) > 0),
        "the whole cover waits for an action of her own: {whole:?}"
    );
    let (_, handed, read) = play.hands_over(rig, "covered whole, her own action has handed over");
    assert!(
        handed.len() == 1 && read.is_none(),
        "one hand-over, and no loan's row is left: {handed:?}, {read:?} (it waited as {whole:?})"
    );
    sound(rig, "covered whole");
    assert!(
        play.made.iter().any(|m| m.4 != 0) && play.made.iter().any(|m| m.4 == 0),
        "the play had a cover in part and a whole one: {:?}",
        play.made
    );
    for line in &play.found.clock {
        println!("MEASURE cover play: the preview's clock (issue 3008): {line}");
    }
    println!(
        "MEASURE cover play: a due time the view says and the service's read does not (over a year on): {} places, the first: {:?}",
        play.found.beyond.len(),
        play.found.beyond.first()
    );
    assert!(
        play.found.lines.is_empty(),
        "what a view was told is not what the service says: {:#?}",
        play.found.lines
    );
    Ok(())
}

/// What the page asks beside the loan's own queries where a cover shows:
/// the list of trades, her history (its lines of covers, and all of it),
/// the market's figures and the hours' candles.
const COVER_PAGE: [(&str, &str, &str); 5] = [
    ("trades", TRADES, r#"{"market":1,"last":100}"#),
    (
        "history of forced covers",
        HISTORY,
        r#"{"market":1,"what":["FORCED_COVER"],"last":20}"#,
    ),
    ("history", HISTORY, r#"{"last":20}"#),
    ("market", MARKET, r#"{"id":1}"#),
    (
        "candles of the hours",
        CANDLES,
        r#"{"market":1,"interval":3600,"last":30}"#,
    ),
];

/// THE PAGE'S QUERIES AT A FORCED COVER, OVER THE CHAIN AS OVER THE MOCK.
/// The same play to its first cover, which waits (nobody collects for
/// another): a new session on an empty device asks the loan's queries and
/// the ones a cover shows in, over the real services and over the played
/// ones, for the same state; and again once her own action has handed
/// over. What the played exchange says of a covered loan, of the cover's
/// row and of her history is what the real one says.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pages_queries_at_a_forced_cover_are_answered_over_the_chain_as_over_the_mock(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = with_a_short(chain);
    let (base, quote) = (w.base, w.quote);
    collects(&mut w.rig, 0);
    let mut play = Play::start(&mut w);
    let rig = &mut w.rig;
    let mut read = None;
    while waiting(&read) == 0 {
        for said in play.hour(rig) {
            read = said.2;
        }
    }
    let page: Vec<(&str, &str, String)> = LOAN_PAGE
        .iter()
        .chain(&COVER_PAGE)
        .map(|(name, text, variables)| {
            let variables = variables
                .replace("\"token\":B", &format!("\"token\":{base}"))
                .replace("\"token\":Q", &format!("\"token\":{quote}"));
            (*name, *text, variables)
        })
        .collect();
    let named = |name: &str| page.iter().position(|q| q.0 == name).expect("a query");

    // A COVER WAITS.
    let over_chain = over_both(rig, &page);
    let lines = &over_chain[named("history of forced covers")]["data"]["history"];
    let tape = tape_rows(&over_chain[named("trades")]["data"]["trades"]);
    assert!(
        lines.as_array().is_some_and(|l| l.len() == 1) && tape.iter().any(|row| row.5),
        "the state is the one meant: one line of what waits, and a cover's row: {lines}, {tape:?}"
    );

    // HER OWN ACTION HAS HANDED OVER. (A new device: the line of that hand-over was said by its event, once,
    // and the exchange keeps none.)
    applied(rig, "to_margin", psio::to_pssz(&(1u32, base, 1u64)));
    let over_chain = over_both(rig, &page);
    let owes = &over_chain[named("positions")]["data"]["positions"][0]["owes"];
    assert!(owes.is_object(), "she still owes: {owes}");
    println!(
        "MEASURE cover play, a new device after the hand-over: her history's lines of forced covers: {}",
        over_chain[named("history of forced covers")]["data"]["history"]
    );
    assert!(
        play.found.lines.is_empty(),
        "what a view was told is not what the service says: {:#?}",
        play.found.lines
    );
    Ok(())
}
