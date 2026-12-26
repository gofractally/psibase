//! WHAT A LOAN HAS WON OR LOST (src/profit.rs).
//!
//! (1) THE RULE ON ITS OWN CASES: figures a person can check by hand (a long
//! and a short that has won, and that has lost; each rounded against the
//! person; a part of the loan that waits in an order, at the order's own
//! price; nothing traded, and a pool with no price: no figure). Every case
//! the rule answers otherwise is named, not the first alone.
//!
//! (2) THE READ `Model::profit` asks the rule of the model's own rows. A
//! play: a long whose loan has traded in part while a part of it waits in
//! her margin bid; beside it, orders that are not the loan's (her spot bid,
//! her margin ask, which holds the token she does not owe, and another's
//! margin bid); an hour of interest; another's purchase moves the price.

use ex_model::fault::Faults;
use ex_model::ledger::{flags, terms};
use ex_model::margin;
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::profit::{profit, Loan, CASES};
use ex_model::stage2::Action2;
use ex_model::{Address, Ledger, Model, Outcome, Ratio, Token};

#[test]
fn the_rule_answers_every_case_as_the_case_says() {
    let otherwise: Vec<String> = CASES
        .iter()
        .filter_map(|case| {
            let rule = std::panic::catch_unwind(|| profit(case.loan, case.pool, case.waits))
                .map_or("it fails".to_string(), |said| format!("{said:?}"));
            (rule != format!("{:?}", case.says)).then(|| {
                format!(
                    "- {}\n    the rule: {rule}\n    the case: {:?}",
                    case.what, case.says
                )
            })
        })
        .collect();
    assert!(
        otherwise.is_empty(),
        "the rule answers {} of the {} cases otherwise:\n{}",
        otherwise.len(),
        CASES.len(),
        otherwise.join("\n")
    );
}

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;

/// A pool of 1,000,000,000 base and 150,000,000,000 quote at 0.1%, margin
/// open, and four people with funds at the exchange.
fn world() -> Model {
    let mut ledger = Ledger::default();
    for id in [BASE, QUOTE] {
        ledger.tokens.insert(
            id,
            Token {
                precision: 4,
                flags: flags::LISTABLE,
                may_proxy: 0,
                issuer: "issuer".into(),
                supply: 0,
                denies_ex: false,
            },
        );
        ledger.accepted.insert(id);
        for who in ["lp", "ann", "bea", "cyd"] {
            ledger.fund(&Address::spot(who), id, 1 << 58, terms::SPOT);
        }
    }
    let mut m = Model::new(ledger);
    m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 35 }))
        .expect("the parts");
    m.apply(
        1,
        "lp",
        &Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 1_000_000_000,
            quote_amount: 150_000_000_000,
            fee_ppm: 1_000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .expect("the market");
    m
}

/// An action the play says is accepted.
fn does(m: &mut Model, time: u32, who: &str, a: Action) -> Outcome {
    let (next, out) = m
        .step(time, who, &a)
        .unwrap_or_else(|refused| panic!("{who} {a:?} is refused: {refused}"));
    *m = next;
    out
}

fn to_margin(token: u32, amount: u64) -> Action {
    Action::ToMargin {
        market: MK,
        token,
        amount,
    }
}

/// A limit order (`mode` 1: from the margin account): `amount` base at
/// `quarters / 4` quote a base atom.
fn order(mode: u8, side: u8, amount: u64, quarters: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode,
        side,
        amount,
        limit: Ratio {
            quote: quarters,
            base: 4,
        },
        kind: 0,
    })
}

fn placed(out: &Outcome) -> u64 {
    match &out.result {
        Answer::Place(p) => p.order,
        other => panic!("not a placement: {other:?}"),
    }
}

/// A market order, at any price.
fn take(mode: u8, side: u8, amount: u64) -> Action {
    let worst_price = match side {
        BUY => Ratio {
            quote: u64::MAX,
            base: 1,
        },
        _ => Ratio {
            quote: 1,
            base: u64::MAX,
        },
    };
    Action::Take {
        market: MK,
        mode,
        side,
        amount,
        worst_price,
        at_least: 0,
    }
}

#[test]
fn the_read_asks_the_rule_of_her_loans_rows_and_leaves_out_what_her_waiting_margin_bid_holds() {
    let mut m = world();
    // HER LONG: 600,000,000 of the quote in her margin account buy 6,000,000 base at about 150, on a loan
    // of what she lacks.
    does(&mut m, 1, "ann", to_margin(QUOTE, 600_000_000));
    does(&mut m, 1, "ann", take(1, BUY, 6_000_000));
    // A PART OF THE LOAN THAT WAITS: her margin bid for 1,000,000 base at 149.75, under the pool's price.
    let bid = placed(&does(&mut m, 1, "ann", order(1, BUY, 1_000_000, 599)));
    // NOT THE LOAN'S: her bid from her spot funds; her margin ask, which holds base (she owes quote);
    // another's margin bid.
    does(&mut m, 1, "ann", order(0, BUY, 500_000, 599));
    does(&mut m, 1, "ann", order(1, SELL, 500_000, 612));
    does(&mut m, 1, "cyd", to_margin(BASE, 10_000_000));
    does(&mut m, 1, "cyd", order(1, BUY, 1_000_000, 599));
    // An hour on, another's purchase: the market's clock steps (interest), and the price rises.
    does(&mut m, 3_601, "bea", take(0, BUY, 2_000_000));

    // THE ROWS, read here one by one: her position as it is now, what is owed on it, the pool, and what
    // her one waiting margin bid holds and will fetch at its price.
    let now = m.position("ann", MK).expect("her position");
    let debt = &m.s2.margin.debts[&(MK, QUOTE)];
    let loan = Loan {
        base_owed: false,
        principal: now.principal,
        cost: now.cost,
        owed: margin::owed(now.units, debt.sd, debt.shares),
    };
    let pool = (m.markets[&MK].x, m.markets[&MK].y);
    let holds = m.order_figures(bid).expect("her margin bid").0;
    let fetches = margin::fetched_at(holds, BUY, m.orders[&bid].price, Faults::NONE);
    let waits = (holds, fetches.expect("what her bid will fetch"));
    let rule = profit(loan, pool, waits);
    assert_eq!(
        (m.profit("ann", MK), true, true, true),
        (
            rule,
            rule.is_some(),
            holds > 0 && holds < loan.principal,
            loan.owed > loan.principal
        ),
        "the read is not the rule's answer to her loan ({loan:?}), the pool {pool:?} and what her one waiting margin bid holds and will fetch {waits:?}; or the play is not the one meant (a figure; a part of the loan waits; interest is in what is owed)"
    );
}
