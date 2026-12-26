//! Margin, part 2 (src/margin.rs): positions on the tested ladder, interest
//! by the second, the rate. Each play is run clean and then once for every
//! fault planted in the model that it names, and the named check must be
//! the one that turns red.

use ex_model::check::check_invariants;
use ex_model::cover::{self, Chase, CoverEvent};
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::margin::{self, text, Pool};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::{Action2, Event2};
use ex_model::wide::w as wide;
use ex_model::{Address, Ledger, Model, Outcome, Ratio, Token};
#[path = "common/picture2.rs"]
mod picture2;
use picture2::Picture2;

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;
const RICH: u64 = 1 << 58;
/// The tested model's first pool.
const X: u64 = 1_000_000_000;
const Y: u64 = 150_000_000_000;
const PPM: u128 = 1_000_000;

type Play = Result<(), String>;

struct World {
    m: Model,
    now: u32,
    /// What a page holds: one read at the start, then the events alone.
    picture: Picture2,
}

/// The ladder's figure of a step, over 2^112.
fn rung(step: i32) -> ex_model::wide::W {
    margin::rung(step, Faults::NONE)
}

fn check(label: &str, ok: bool, what: impl FnOnce() -> String) -> Play {
    if ok {
        Ok(())
    } else {
        Err(format!("[{label}] {}", what()))
    }
}

impl World {
    /// A pool of `x` base and `y` quote at 0.1%, the clock's protections and margin open.
    fn of(f: Faults, x: u64, y: u64, precisions: (u8, u8)) -> World {
        World::among(f, x, y, precisions, &[])
    }

    /// The same with more people funded.
    fn among(f: Faults, x: u64, y: u64, precisions: (u8, u8), more: &[String]) -> World {
        let mut ledger = Ledger::default();
        for (id, precision) in [(BASE, precisions.0), (QUOTE, precisions.1)] {
            ledger.tokens.insert(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            );
            ledger.accepted.insert(id);
            let people = ["lp", "ann", "bea", "cyd", "dan"].into_iter();
            for who in people.chain(more.iter().map(String::as_str)) {
                let funds = if who == "lp" {
                    x.max(y).max(RICH)
                } else if more.iter().any(|m| m == who) {
                    1 << 40
                } else {
                    RICH
                };
                ledger.fund(&Address::spot(who), id, funds, terms::SPOT);
            }
        }
        let mut m = Model::new(ledger);
        m.faults = f;
        m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 35 }))
            .expect("the parts");
        m.apply(
            1,
            "lp",
            &Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: x,
                quote_amount: y,
                fee_ppm: 1_000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .expect("the market");
        let picture = Picture2::read(&m);
        World { m, now: 1, picture }
    }

    fn new(f: Faults) -> World {
        World::of(f, X, Y, (4, 4))
    }

    /// One action. The invariants are held after every accepted one, and a
    /// picture kept by the events alone equals a fresh read.
    fn act(&mut self, who: &str, a: Action) -> Result<Outcome, String> {
        let (next, out) = self.m.step(self.now, who, &a)?;
        check_invariants(&self.m, who, &a, &next, &out)
            .map_err(|t| format!("[invariants] after {who} {a:?}: {t}"))?;
        self.m = next;
        self.picture.step(&out);
        self.picture
            .agrees(&self.m)
            .map_err(|t| format!("[the picture] after {who} {a:?}: {t}"))?;
        Ok(out)
    }

    /// An action the play says is accepted.
    fn ok(&mut self, label: &str, who: &str, a: Action) -> Result<Outcome, String> {
        self.act(who, a.clone()).map_err(|t| {
            if t.starts_with('[') {
                t
            } else {
                format!("[{label}] {who} {a:?} was refused: {t}")
            }
        })
    }

    /// An action the play says is refused with `text`.
    fn no(&mut self, label: &str, who: &str, a: Action, text: &str) -> Play {
        match self.act(who, a.clone()) {
            Err(t) if t == text => Ok(()),
            Err(t) if t.starts_with('[') => Err(t),
            other => Err(format!(
                "[{label}] {who} {a:?}: `{text}` was to be the answer, it is {:?}",
                other.map(|_| "accepted")
            )),
        }
    }

    /// What a spot take of the same size would trade now: base, quote, fee.
    fn dry(&self, side: u8, amount: u64) -> (u64, u64, u64) {
        let (_, out) = self
            .m
            .step(self.now, "lp", &take(0, side, amount))
            .expect("a spot take");
        taken(&out)
    }

    fn poke(&mut self, label: &str) -> Result<Outcome, String> {
        self.ok(label, "lp", Action::Two(Action2::Poke { market: MK }))
    }

    fn params(&mut self, set: impl FnOnce(&mut margin::PositionParams)) {
        let mut params = self.m.s2.markets[&MK].params;
        set(&mut params.pos);
        self.act("ex", Action::Two(Action2::SetParams { market: MK, params }))
            .expect("the params");
    }

    fn held(&self, who: &str, token: u32) -> u64 {
        self.m.ledger.balance(&Address::margin(who, MK), token)
    }

    /// The read `position`: what `who` owes and holds now, whatever covers its group has
    /// had since its row was written. None: nothing is owed.
    fn position(&self, who: &str) -> Option<margin::Now> {
        position_of(&self.m, who)
    }

    fn debt(&self, token: u32) -> &margin::Debt {
        &self.m.s2.margin.debts[&(MK, token)]
    }

    fn owed(&self, who: &str) -> u64 {
        self.position(who).map_or(0, |p| {
            let d = self.debt(p.token);
            margin::owed(p.units, d.sd, d.shares)
        })
    }
}

fn to_margin(token: u32, amount: u64) -> Action {
    Action::ToMargin {
        market: MK,
        token,
        amount,
    }
}

/// A margin order: `amount` base at `quarters / 4` quote a base atom.
fn order(side: u8, amount: u64, quarters: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode: 1,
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

fn to_spot(token: u32, amount: u64) -> Action {
    Action::ToSpot {
        market: MK,
        token,
        amount,
    }
}

fn take(mode: u8, side: u8, amount: u64) -> Action {
    Action::Take {
        market: MK,
        mode,
        side,
        amount,
        worst_price: if side == BUY {
            Ratio {
                quote: u64::MAX,
                base: 1,
            }
        } else {
            Ratio {
                quote: 1,
                base: u64::MAX,
            }
        },
        at_least: 0,
    }
}

fn taken(out: &Outcome) -> (u64, u64, u64) {
    match &out.result {
        Answer::Take(t) => (t.base, t.quote, t.fee),
        other => panic!("not a take: {other:?}"),
    }
}

/// The play clean, then with each fault planted: the named check is red.
fn red(name: &str, play: fn(Faults) -> Play, faults: &[(Fault, &str)]) {
    if let Err(t) = play(Faults::NONE) {
        panic!("{name}: {t}");
    }
    for (f, label) in faults {
        match play(Faults::one(*f)) {
            Ok(()) => panic!("{name}: {f:?} is planted and nothing is red"),
            Err(t) => assert!(
                t.starts_with(&format!("[{label}]")),
                "{name}: {f:?} is planted and another check is red: {t}"
            ),
        }
    }
}

// ----- a loan by a sell ----------------------------------------------------------

/// ann puts 1,000,000,000 quote and 4,000,000 base in her margin rows and
/// sells 10,000,000 base from them.
fn a_sell_borrows(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", to_margin(BASE, 4_000_000))?;
    // (The step is taken without the invariants, so that each check below speaks for itself.)
    let (next, out) =
        w.m.step(w.now, "ann", &take(1, SELL, 10_000_000))
            .map_err(|t| format!("[the loan is what the row lacks] refused: {t}"))?;
    w.m = next;
    w.picture.step(&out);
    let (base, quote, fee) = taken(&out);
    let need = base + fee;
    let lent = out.more.lent.expect("a margin take says what it borrowed");
    check(
        "the loan is what the row lacks",
        lent.borrowed == need - 4_000_000,
        || {
            format!(
                "it handed {need}, held 4,000,000 and borrowed {}",
                lent.borrowed
            )
        },
    )?;
    let p = w.position("ann").expect("a position").clone();
    check(
        "custody",
        w.held("ann", QUOTE) == 1_000_000_000 + quote && w.held("ann", BASE) == 0,
        || {
            format!(
                "her rows hold {} quote and {} base",
                w.held("ann", QUOTE),
                w.held("ann", BASE)
            )
        },
    )?;
    // Filed at the step at or under her collateral: the next one is over it.
    let at = margin::counted(p.units, rung(p.step)).unwrap();
    let above = margin::counted(p.units, rung(p.step + 2)).unwrap();
    let row = w.held("ann", QUOTE);
    check("filed at or under", at <= row && row < above, || {
        format!(
            "step {} counts {at}, the next {above}, the row holds {row}",
            p.step
        )
    })?;
    // What it cost: the part of the receipt the borrowed atoms fetched.
    let fetched = (quote as u128 * lent.borrowed as u128 / need as u128) as u64;
    check(
        "cost",
        p.principal == lent.borrowed && p.cost == fetched,
        || {
            format!(
                "principal {} cost {} (the loan fetched {fetched})",
                p.principal, p.cost
            )
        },
    )
}

#[test]
fn a_margin_sell_borrows_what_its_row_lacks() {
    red(
        "a sell that borrows",
        a_sell_borrows,
        &[
            (Fault::MgBorrowsAll, "the loan is what the row lacks"),
            (Fault::MgCollateralPooled, "custody"),
            (Fault::MgFiledAbove, "filed at or under"),
            (Fault::MgCostNotKept, "cost"),
            (Fault::MgFetchedRoundsUp, "cost"),
        ],
    );
}

// ----- the tests of a loan ---------------------------------------------------------

/// What a first loan of `borrowed` atoms of base needs: the least quote in
/// the margin row, in whole millions, with which the model's own opening
/// test (read clean) passes against the pool before the trade; and the
/// million under it.
fn least_collateral(w: &World, borrowed: u64, proceeds: u64) -> (u64, u64) {
    let pp = w.m.s2.markets[&MK].params.pos;
    let m = &w.m.markets[&MK];
    let pool = Pool {
        xd: m.x,
        xc: m.y,
        k: m.k,
    };
    let (units, sd) = (borrowed as u128 * margin::UNIT, (borrowed as u128) << 32);
    let passes = |c: u64| {
        margin::file(units, c + proceeds, Faults::NONE).is_some_and(|step| {
            margin::opening_ok(units, sd, rung(step), pool, 1_000, &pp, Faults::NONE)
        })
    };
    let ok = (0..5_000u64)
        .map(|i| i * 1_000_000)
        .find(|c| passes(*c))
        .expect("some collateral is enough");
    (ok - 1_000_000, ok)
}

fn loans_are_tested(f: Faults) -> Play {
    // The 1.25, against the pool before the trade.
    let mut w = World::new(f);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (short, enough) = least_collateral(&w, base + fee, quote);
    w.act("bea", to_margin(QUOTE, short))?;
    w.no(
        "under 1.25 against the pool before the trade",
        "bea",
        take(1, SELL, 10_000_000),
        text::UNDER_OPENING,
    )?;
    w.act("bea", to_margin(QUOTE, enough - short))?;
    w.act("bea", take(1, SELL, 10_000_000))?;
    // One debt, in one token.
    w.no(
        "one debt in one token",
        "bea",
        take(1, BUY, 40_000_000),
        text::OWES_OTHER,
    )?;
    // The least loan.
    let (base, _, fee) = w.dry(SELL, 2_000_000);
    w.act("cyd", to_margin(QUOTE, 2_000_000_000))?;
    w.act("cyd", to_margin(BASE, base + fee - 9_999))?;
    w.no(
        "the least loan",
        "cyd",
        take(1, SELL, 2_000_000),
        text::BORROW_SMALL,
    )?;
    // The debt limit: 1.1% of the reserve is 11.1 million, under what the two would owe.
    w.params(|p| p.debt_limit_ppm = 11_000);
    w.act("dan", to_margin(QUOTE, 5_000_000_000))?;
    w.no(
        "the debt limit",
        "dan",
        take(1, SELL, 10_000_000),
        text::DEBT_LIMIT,
    )?;
    // A step's capacity: a thousandth of the tested one holds under half a
    // million at his step, and he would owe more.
    w.params(|p| {
        p.debt_limit_ppm = 500_000;
        p.step_cap_ppm = 1_000;
    });
    w.no(
        "a step's capacity",
        "dan",
        take(1, SELL, 10_000_000),
        text::STEP_FULL,
    )?;
    // The cap on occupied steps.
    w.params(|p| {
        p.step_cap_ppm = 1_000_000;
        p.steps_max = 1;
    });
    // (No step is free: Dan, who has more than Bea's group counts, joins it.)
    w.ok(
        "the cap on occupied steps",
        "dan",
        take(1, SELL, 10_000_000),
    )?;
    let step = |who: &str| w.m.s2.margin.positions[&(who.to_string(), MK)].step;
    check(
        "the cap on occupied steps",
        step("dan") == step("bea") && w.debt(BASE).steps == 1,
        || {
            format!(
                "one occupied step is allowed; Dan stands on {} and Bea on {}, and {} are occupied",
                step("dan"),
                step("bea"),
                w.debt(BASE).steps
            )
        },
    )
}

#[test]
fn a_loan_is_held_to_the_tested_tests() {
    red(
        "the tests of a loan",
        loans_are_tested,
        &[
            (
                Fault::MgOpeningAtOne,
                "under 1.25 against the pool before the trade",
            ),
            (
                Fault::MgPoolAfterTrade,
                "under 1.25 against the pool before the trade",
            ),
            (Fault::MgOwesBoth, "one debt in one token"),
            (Fault::MgMinBorrowOff, "the least loan"),
            (Fault::MgDebtLimitOff, "the debt limit"),
            (Fault::MgStepCapOff, "a step's capacity"),
            (Fault::MgStepsMaxOff, "the cap on occupied steps"),
        ],
    );
}

/// GROUPS OF BORROWERS A TOKEN (settled 25 Dec): `stepsMax` is 16 as a market is made, and
/// 16 is the most it may be set to (rule 21's `bad params` over it). The tested model has
/// 32 and no top.
fn the_groups_of_a_token(f: Faults) -> Play {
    let mut w = World::new(f);
    let is = |w: &World| w.m.s2.markets[&MK].params.pos.steps_max;
    check(
        "sixteen groups a token as a market is made",
        is(&w) == 16,
        || format!("a market is made with `stepsMax` {}", is(&w)),
    )?;
    // Down to one and back to the most: both are taken.
    w.params(|p| p.steps_max = 1);
    w.params(|p| p.steps_max = 16);
    let mut params = w.m.s2.markets[&MK].params;
    params.pos.steps_max = 17;
    // (The step is taken without the invariants, so that the check speaks for itself.)
    let said =
        w.m.step(
            w.now,
            "ex",
            &Action::Two(Action2::SetParams { market: MK, params }),
        )
        .map(|_| "accepted");
    check(
        "`stepsMax` over 16 is refused",
        said == Err("bad params".to_string()) && is(&w) == 16,
        || format!("`stepsMax` 17: {said:?}; it is {}", is(&w)),
    )
}

#[test]
fn a_token_has_sixteen_groups_of_borrowers_at_the_most() {
    red(
        "the groups of a token",
        the_groups_of_a_token,
        &[(Fault::MgStepsNoTop, "`stepsMax` over 16 is refused")],
    );
}

// ----- taking collateral out ---------------------------------------------------------

fn collateral_stays(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    w.no(
        "what backs the loan does not leave",
        "ann",
        to_spot(QUOTE, 900_000_000),
        text::IN_USE,
    )?;
    // A second action of hers files her again: the step she left counts her no more.
    w.act("ann", to_spot(QUOTE, 1_000))?;
    Ok(())
}

#[test]
fn collateral_in_use_does_not_leave() {
    red(
        "taking collateral out",
        collateral_stays,
        &[
            (Fault::MgOutUntested, "what backs the loan does not leave"),
            (Fault::MgStepNotLeft, "invariants"),
            (Fault::MgPositionEventSkipsMoves, "the picture"),
        ],
    );
}

// ----- interest and the rate -----------------------------------------------------------

fn interest_runs(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    for secs in [1u32, 3_598] {
        let d = w.debt(BASE).clone();
        w.now += secs;
        w.poke("interest by the second")?;
        let charged = wide(d.sd)
            .mul(wide(d.rate))
            .mul(wide(secs as u64))
            .shr(64)
            .to_u128()
            .unwrap();
        check(
            "interest by the second",
            w.debt(BASE).sd == d.sd + charged && charged > 0,
            || {
                format!(
                    "after {secs} s the debt is {}, it was {} and {charged} was due",
                    w.debt(BASE).sd,
                    d.sd
                )
            },
        )?;
    }
    Ok(())
}

#[test]
fn interest_is_charged_by_the_second_and_booked_to_the_pool() {
    red(
        "interest",
        interest_runs,
        &[
            (Fault::MgInterestByTheHour, "interest by the second"),
            (Fault::MgInterestNotBooked, "invariants"),
            (Fault::MgDebtEventLate, "the picture"),
        ],
    );
}

fn the_rate_steps(f: Faults) -> Play {
    // Nothing lent: three hours, three steps of 5% of the rate down.
    let mut w = World::new(f);
    let start = w.debt(BASE).rate;
    w.now += 3 * 3_600;
    w.poke("a step a period")?;
    let down = |r: u128| r - r * 50_000 / PPM;
    check(
        "a step a period",
        w.debt(BASE).rate == down(down(down(start))),
        || format!("from {start} the rate went to {}", w.debt(BASE).rate),
    )?;
    // Debt at its limit: the largest step up every period, whatever is lent.
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    w.params(|p| p.debt_limit_ppm = 9_000);
    let rate = w.debt(BASE).rate;
    w.now += 3_600;
    w.poke("up at the limit")?;
    check(
        "up at the limit",
        w.debt(BASE).rate == rate + rate * 50_000 / PPM,
        || format!("from {rate} the rate went to {}", w.debt(BASE).rate),
    )
}

#[test]
fn the_rate_steps_as_the_tested_one() {
    red(
        "the rate",
        the_rate_steps,
        &[
            (Fault::MgRateOneStep, "a step a period"),
            (Fault::MgRateLimitIgnored, "up at the limit"),
        ],
    );
}

// ----- paying back -----------------------------------------------------------------------

fn the_opposite_trade_pays_back(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    w.now += 1_000;
    w.poke("a payment by parts per million")?;
    let (p, d) = (w.position("ann").unwrap().clone(), w.debt(BASE).clone());
    let owe = w.owed("ann");
    let out = w.ok(
        "a payment by parts per million",
        "ann",
        take(1, BUY, 3_000_000),
    )?;
    // The tested model's payment, worked out apart.
    let ppm = 3_000_000u128 * PPM / owe as u128;
    let n = p.units * ppm / PPM;
    let removed = (n * d.sd).div_ceil(d.shares);
    let pay = removed.div_ceil(1 << 32) as u64;
    let q = w.position("ann").unwrap().clone();
    check(
        "a payment by parts per million",
        out.more
            .lent
            .is_some_and(|l| l.repaid == pay && l.borrowed == 0)
            && q.units == p.units - n
            && w.held("ann", BASE) == 3_000_000 - pay,
        || {
            format!(
                "{pay} was to be paid for {n} units; it says {:?}, units {} of {}",
                out.more.lent, q.units, p.units
            )
        },
    )?;
    let part = |v: u64| v - (v as u128 * n / p.units) as u64;
    check(
        "what it cost falls with the units",
        (q.principal, q.cost) == (part(p.principal), part(p.cost)),
        || {
            format!(
                "principal {} cost {} from {} and {}",
                q.principal, q.cost, p.principal, p.cost
            )
        },
    )?;
    // All of it: nothing is owed, and the rounding of the last atom is booked.
    w.act("ann", take(1, BUY, 8_000_000))?;
    Ok(())
}

#[test]
fn the_opposite_trade_pays_the_loan_back() {
    red(
        "paying back",
        the_opposite_trade_pays_back,
        &[
            (Fault::MgPaymentRoundsUp, "a payment by parts per million"),
            (
                Fault::MgCostStaysAtPayment,
                "what it cost falls with the units",
            ),
            (Fault::MgPartRoundsUp, "what it cost falls with the units"),
            (Fault::MgResidualDropped, "invariants"),
        ],
    );
}

fn a_later_loan(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    w.now += 86_400;
    w.poke("a later loan adds nothing to another's debt")?;
    let d0 = w.debt(BASE).clone();
    w.act("bea", to_margin(QUOTE, 1_000_000_000))?;
    let out = w.ok(
        "a later loan adds nothing to another's debt",
        "bea",
        take(1, SELL, 3_333_333),
    )?;
    let d1 = w.debt(BASE).clone();
    // A unit owes no more than before: the newcomer's units are rounded against her.
    check(
        "a later loan adds nothing to another's debt",
        out.more.lent.is_some_and(|l| l.borrowed > 0)
            && wide(d1.sd).mul(wide(d0.shares)) <= wide(d0.sd).mul(wide(d1.shares)),
        || {
            format!(
                "the debt was {} for {} units and is {} for {}",
                d0.sd, d0.shares, d1.sd, d1.shares
            )
        },
    )
}

#[test]
fn a_later_loan_is_rounded_against_the_borrower() {
    red(
        "a later loan",
        a_later_loan,
        &[(
            Fault::MgUnitsRoundDown,
            "a later loan adds nothing to another's debt",
        )],
    );
}

// ----- a cover is due ------------------------------------------------------------------------

/// How many covers an action made (events 13).
fn covers(out: &Outcome) -> u32 {
    out.more.covers.map_or(0, |c| c.covers)
}

fn a_cover_is_due(f: Faults) -> Play {
    let mut w = World::new(f);
    // With no 1.25 the opening test is the line itself, at the pool before the trade.
    w.params(|p| p.open_margin_ppm = 1_000_000);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (_, enough) = least_collateral(&w, base + fee, quote);
    w.act("ann", to_margin(QUOTE, enough))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    // The pool's price leaves the average in the same second: no cover is due for that.
    let out = w.ok(
        "a trade makes no cover due by moving the pool",
        "cyd",
        take(0, BUY, 21_500_000),
    )?;
    check(
        "a trade makes no cover due by moving the pool",
        covers(&out) == 0,
        || "the pool's price moved inside one second and a cover was made".into(),
    )?;
    // The average follows over the next blocks: then one is, and it is made.
    let mut made = false;
    for _ in 0..20 {
        w.now += 600;
        let out = w.ok("the price rises", "cyd", take(0, BUY, 5_000_000))?;
        made |= covers(&out) > 0;
    }
    check("a cover that is due is made", made, || {
        "the price rose for twenty blocks over a position at its line and no cover was made".into()
    })
}

#[test]
fn a_cover_is_made_when_the_average_passes_the_line() {
    red(
        "a cover is due",
        a_cover_is_due,
        &[
            (
                Fault::MgLineAtSpot,
                "a trade makes no cover due by moving the pool",
            ),
            (Fault::CvDueSkipped, "invariants"),
        ],
    );
}

// ----- margin, part 3: forced covers ---------------------------------------------------------

/// The read `position` of `who` in the market: none where nothing is owed.
fn position_of(m: &Model, who: &str) -> Option<margin::Now> {
    m.position(who, MK).filter(|n| n.units != 0)
}

/// WHAT THE COVERS TOOK OF `who`, as (atoms sold out of its row, atoms repaid, its part of
/// the charge): from the event 15 of the action `out` where that action handed over for
/// it; else what the read says its row has yet to hand over (the same arithmetic, before
/// it is written). `next`: the state the action left.
fn taken_of(next: &Model, out: &Outcome, who: &str) -> Option<(u64, u64, u64)> {
    let said = out.more.events.iter().find_map(|e| match e {
        Event2::Cover(CoverEvent::Covered {
            account,
            sold,
            repaid,
            charge,
            ..
        }) if account == who => Some((*sold, *repaid, *charge)),
        _ => None,
    });
    said.or_else(|| {
        next.position(who, MK)
            .filter(|n| n.covers > 0)
            .map(|n| (n.owes, n.repaid, n.charge))
    })
}

/// What of `who`'s margin row of `token` is its own in `m`: the row less what it has yet
/// to hand the pool's row for its group's covers (the read's `owes`; 0 once handed over).
fn own_row(m: &Model, who: &str, token: u32) -> u64 {
    let owes = m
        .position(who, MK)
        .filter(|n| n.token != token)
        .map_or(0, |n| n.owes);
    m.ledger.balance(&Address::margin(who, MK), token) - owes
}

/// The covers an action made (events 13) and the hand-overs it made (events 15).
fn cover_events(out: &Outcome) -> (Vec<CoverEvent>, Vec<CoverEvent>) {
    let (mut made, mut touched) = (vec![], vec![]);
    for e in &out.more.events {
        match e {
            Event2::Cover(c @ CoverEvent::CoverMade { .. }) => made.push(c.clone()),
            Event2::Cover(c @ CoverEvent::Covered { .. }) => touched.push(c.clone()),
            _ => {}
        }
    }
    (made, touched)
}

/// Ann owes base with her collateral at the line itself (no 1.25).
fn short_at_the_line(f: Faults) -> Result<World, String> {
    let mut w = World::new(f);
    w.params(|p| p.open_margin_ppm = 1_000_000);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (_, enough) = least_collateral(&w, base + fee, quote);
    w.act("ann", to_margin(QUOTE, enough))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    Ok(w)
}

fn a_cover_in_part(f: Faults) -> Play {
    let mut w = short_at_the_line(f)?;
    w.ok("the price rises", "cyd", take(0, BUY, 21_500_000))?;
    for _ in 0..20 {
        w.now += 600;
        let a = take(0, BUY, 5_000_000);
        let (next, out) =
            w.m.step(w.now, "cyd", &a)
                .map_err(|t| format!("[the price rises] {t}"))?;
        if covers(&out) == 0 {
            w.ok("the price rises", "cyd", a)?;
            continue;
        }
        let (made, touched) = cover_events(&out);
        let (
            [CoverEvent::CoverMade {
                token,
                cause,
                bought,
                sold,
                fee,
                charge,
                part_ppm,
                accounts,
                ..
            }],
            Some((paid, _, her_charge)),
        ) = (&made[..], taken_of(&next, &out, "ann"))
        else {
            return Err(format!(
                "[one cover of one position] the action made {made:?} and touched {touched:?}"
            ));
        };
        let (paid, her_charge) = (&paid, &her_charge);
        let was = w.position("ann").expect("she owes").clone();
        let is = position_of(&next, "ann");
        let is = is.as_ref();
        check(
            "only the part that brings her group back is covered",
            (1..1_000_000).contains(part_ppm)
                && is.is_some_and(|p| p.units > 0 && p.units < was.units && p.step == was.step)
                && (*token, *accounts) == (BASE, 1)
                && touched
                    .iter()
                    .all(|c| matches!(c, CoverEvent::Covered { account, .. } if account == "ann"))
                // (Made in the gap since the last block, at the first second of it at
                // which the average, moved over the gap, has her group past its line.)
                && *cause == 0,
            || format!("she stood as {was:?} and stands as {is:?} after {made:?}"),
        )?;
        let is = is.expect("she still owes");
        // What left her row: the purchase with its fee, the charge, and the atom or two
        // the written ratio is rounded down by.
        check(
            "she pays what the purchase cost, the charge and the rounding",
            (0..=2).contains(&(*paid as i128 - *sold as i128 - *charge as i128))
                && *fee as u128 == ((*sold - *fee) as u128 * 1_000).div_ceil(PPM)
                && *bought > 0,
            || {
                format!("{paid} left her row for a purchase of {sold} (fee {fee}) and a charge of {charge}")
            },
        )?;
        check(
            "the charge is a thousandth of what the cover cost",
            *charge as u128 == (*sold as u128 * 1_000).div_ceil(PPM) && her_charge == charge,
            || format!("the cover cost {sold} and the charge is {charge}, hers {her_charge}"),
        )?;
        // (Her row's own: what it holds less what it has yet to hand over. With `sweep` at
        // its default the action that made the cover handed over for her at once.)
        let hers = own_row(&next, "ann", QUOTE);
        check(
            "her own row pays it",
            w.held("ann", QUOTE) - hers == *paid,
            || {
                format!(
                    "her row held {} and {hers} of it is hers now; the cover says {paid} leaves it",
                    w.held("ann", QUOTE),
                )
            },
        )?;
        // T: the exact collateral a unit of what is left, a hair down, on the same step.
        // THE ROUNDING ALLOWANCE STAYS ASIDE: the atoms no test counted are not in what is
        // left, and what is left is counted for her units and the atom more of debt.
        let step0 = &w.m.s2.margin.steps[&(MK, BASE, was.step)];
        let rest = step0.locked - step0.allow - sold - charge;
        let exact = wide(((rest - 1) as u128) << 64)
            .div_floor(wide(is.units + step0.extra))
            .shl(64);
        let step1 = &next.s2.margin.steps[&(MK, BASE, was.step)];
        check(
            "the group's exact collateral a unit is written on its step",
            step1.ratio == exact && exact > rung(was.step),
            || {
                format!(
                    "the step holds {step1:?}; {rest} for {} units is {exact}",
                    is.units
                )
            },
        )?;
        // What her loan cost falls with the units covered, as at a payment of them.
        let cut = was.units - is.units;
        let left = |v: u64| v - (v as u128 * cut / was.units) as u64;
        check(
            "what her loan cost falls with the units covered",
            (is.principal, is.cost) == (left(was.principal), left(was.cost)),
            || {
                format!(
                    "principal {} cost {} from {} and {}, {cut} of {} units covered",
                    is.principal, is.cost, was.principal, was.cost, was.units
                )
            },
        )?;
        // The same action with every invariant and the picture; then an action of her
        // own, which hands over first what her row owes the pool's.
        w.ok("the cover's action", "cyd", a)?;
        w.ok("her own next action", "ann", to_margin(QUOTE, 1))?;
        return Ok(());
    }
    Err(
        "[a cover that is due is made] the price rose for twenty blocks and no cover was made"
            .into(),
    )
}

#[test]
fn a_due_group_is_covered_in_part_at_its_members_cost() {
    red(
        "a cover in part",
        a_cover_in_part,
        &[
            (
                Fault::CvAlwaysWhole,
                "only the part that brings her group back is covered",
            ),
            (
                Fault::CvChargeDropped,
                "the charge is a thousandth of what the cover cost",
            ),
            (
                Fault::CvChargeDoubled,
                "the charge is a thousandth of what the cover cost",
            ),
            (
                Fault::CvAtPoolPrice,
                "she pays what the purchase cost, the charge and the rounding",
            ),
            (Fault::CvCollateralStays, "her own row pays it"),
            // (With no ratio written no part brings the group back: it is covered whole.)
            (
                Fault::CvRatioNotWritten,
                "only the part that brings her group back is covered",
            ),
            (
                Fault::CvRatioNoHair,
                "the group's exact collateral a unit is written on its step",
            ),
            // (The model's own alarm: her row still holds its allowance, which the group's
            // record no longer counts, and the books of the cover do not add up.)
            (Fault::RaSpentInPart, "the price rises"),
            (
                Fault::MgPartRoundsUp,
                "what her loan cost falls with the units covered",
            ),
            (Fault::CvAverageStays, "invariants"),
            // (The books: what the covered paid is all counted, in a pot or as rounding.)
            (Fault::CvChargeNotBooked, "invariants"),
            (Fault::CvDustNotBooked, "invariants"),
        ],
    );
}

fn a_loan_covers_others_first(f: Faults) -> Play {
    let mut w = short_at_the_line(f)?;
    // Bea borrows base too, with collateral to spare. All that is owed rises, what the
    // pool would have left of the base falls, and Ann's line moves past her: Ann is
    // covered FIRST, from the pool as it stood, and then Bea's loan is made.
    w.act("bea", to_margin(QUOTE, 30_000_000_000))?;
    let loan = take(1, SELL, 50_000_000);
    let (_, out) =
        w.m.step(w.now, "bea", &loan)
            .map_err(|t| format!("[bea's loan] {t}"))?;
    let (made, touched) = cover_events(&out);
    let last_cover = out.transfers.iter().rposition(|t| t.data.w == "cover");
    let first_own = out.transfers.iter().position(|t| t.data.w != "cover");
    let said: Vec<&str> = out.transfers.iter().map(|t| t.data.w).collect();
    // The numbers on the tape say the order too: a cover made before the action's own
    // trade carries the lower one.
    let trade = out.events.iter().find_map(|e| match e {
        ex_model::Event::Traded { seq, .. } => Some(*seq),
        _ => None,
    });
    check(
        "a cover an action makes due is made before the action's own effect",
        covers(&out) > 0
            && made.iter().all(
                |c| matches!(c, CoverEvent::CoverMade { cause: 2, seq, .. } if Some(*seq) < trade),
            )
            && touched
                .iter()
                .all(|c| matches!(c, CoverEvent::Covered { account, .. } if account == "ann"))
            && (last_cover.is_none() || last_cover < first_own)
            && said.contains(&"borrow"),
        || format!("the transfers are {said:?}; the covers {made:?}; the trade {trade:?}"),
    )?;
    // The same action with every invariant and the picture.
    w.ok("bea's loan", "bea", loan).map(|_| ())
}

#[test]
fn a_cover_an_action_makes_due_is_made_before_its_own_effect() {
    red(
        "covers first",
        a_loan_covers_others_first,
        &[(
            Fault::CvAfterAction,
            "a cover an action makes due is made before the action's own effect",
        )],
    );
}

/// FILING MEETS A WRITTEN RATIO (the coordinator's reading). Ann's group is covered in part,
/// so its step carries the exact collateral a unit the cover left, above the ladder's figure
/// of that step. Dan then borrows with the collateral the ladder files on that same step.
fn a_filing_under_a_written_ratio(f: Faults) -> Play {
    let mut w = short_at_the_line(f)?;
    let step = w.position("ann").expect("she owes").step;
    // Bea's loan moves Ann's line past her: Ann is covered in part, first.
    w.act("bea", to_margin(QUOTE, 30_000_000_000))?;
    let out = w.ok("bea's loan", "bea", take(1, SELL, 50_000_000))?;
    let written = w.m.s2.margin.steps[&(MK, BASE, step)].ratio;
    check(
        "the play: a cover in part wrote the group's collateral a unit",
        covers(&out) > 0 && written > rung(step) && w.position("ann").is_some(),
        || {
            format!(
                "the step holds {:?}",
                w.m.s2.margin.steps.get(&(MK, BASE, step))
            )
        },
    )?;
    // Bea buys back all she owes, and the line is where it was.
    let owes = w.owed("bea");
    w.ok("bea pays back", "bea", take(1, BUY, owes + owes / 500))?;
    check(
        "the play: bea owes nothing",
        w.position("bea").is_none(),
        || format!("bea stands as {:?}", w.position("bea")),
    )?;
    // The price falls a little and the average follows, so that the step under Ann's is
    // inside the line and above the bound for a new loan.
    w.ok("the price falls", "cyd", take(0, SELL, 14_000_000))?;
    w.now += 3_000;
    w.poke("the average follows")?;
    // Dan: a small loan, with just the collateral that the ladder files on Ann's step.
    let (base, quote, fee) = w.dry(SELL, 100_000);
    let debt = w.debt(BASE).clone();
    let units = wide((base + fee) as u128)
        .shl(32)
        .mul(wide(debt.shares))
        .div_ceil(wide(debt.sd))
        .to_u128()
        .expect("units");
    // (The filing counts the rounding allowance: the atoms kept aside, and the collateral
    // for the atom more of debt.)
    let allowance = w.m.s2.markets[&MK].params.cover;
    let extra = wide((allowance.rounding_debt as u128) << 32)
        .mul(wide(debt.shares))
        .div_ceil(wide(debt.sd))
        .to_u128()
        .expect("units");
    let aside = allowance.rounding_atoms as u64;
    let puts = (0..4_000_000u64)
        .step_by(100)
        .find(|c| margin::file(units + extra, c + quote - aside, Faults::NONE) == Some(step))
        .ok_or("[the play: some collateral files on her step] none does")?;
    w.ok("dan's collateral", "dan", to_margin(QUOTE, puts))?;
    let loan = take(1, SELL, 100_000);
    let (next, _) =
        w.m.step(w.now, "dan", &loan)
            .map_err(|t| format!("[dan's loan is accepted] {t}"))?;
    let dan = next.s2.margin.positions[&("dan".to_string(), MK)].clone();
    let held = next.ledger.balance(&Address::margin("dan", MK), QUOTE);
    let group = &next.s2.margin.steps[&(MK, BASE, step)];
    check(
        "he is filed on the next step down, whose collateral a unit he has",
        dan.step == step - margin::LADDER_STRIDE
            && group.members == 1
            && margin::counted(dan.units + dan.extra, rung(dan.step))
                .is_some_and(|c| c + dan.allow <= held),
        || format!("dan stands as {dan:?} with {held} in his row; her step holds {group:?}"),
    )?;
    // The same action with every invariant and the picture.
    w.ok("dan's loan", "dan", loan).map(|_| ())
}

#[test]
fn a_position_is_filed_under_a_step_whose_written_ratio_is_above_it() {
    red(
        "filing under a written ratio",
        a_filing_under_a_written_ratio,
        &[(
            Fault::CvFiledAtLadder,
            "he is filed on the next step down, whose collateral a unit he has",
        )],
    );
}

/// The least collateral of `token`, in steps of `by`, with which `who`'s `loan` is accepted.
fn least_put(w: &World, who: &str, token: u32, by: u64, loan: &Action) -> Result<u64, String> {
    (1..5_000u64)
        .map(|i| i * by)
        .find(|c| {
            w.m.step(w.now, who, &to_margin(token, *c))
                .is_ok_and(|(m, _)| m.step(w.now, who, loan).is_ok())
        })
        .ok_or(format!("[the play: {who}'s loan] no collateral is enough"))
}

/// A WHOLE COVER OF BOTH TOKENS IN ONE ROUND, WITH THE CROSSING (T `cover`, `settle`). Ann
/// owes base and Bea owes quote, each with the least collateral accepted. The least cover
/// is set above both debts, so that neither can be covered in part (at the default only a
/// group owing 10,000 atoms or less is covered whole). Then the maintenance margin is
/// raised: both are past their lines at once, and the one action covers both first.
fn both_whole_with_the_crossing(f: Faults) -> Play {
    let mut w = World::new(f);
    let mut params = w.m.s2.markets[&MK].params;
    params.pos.open_margin_ppm = 1_000_000;
    params.cover.cover_min = u32::MAX;
    w.act("ex", Action::Two(Action2::SetParams { market: MK, params }))?;
    let (short, long) = (take(1, SELL, 10_000_000), take(1, BUY, 10_000_000));
    let puts = least_put(&w, "ann", QUOTE, 1_000_000, &short)?;
    w.act("ann", to_margin(QUOTE, puts))?;
    w.act("ann", short)?;
    let puts = least_put(&w, "bea", BASE, 10_000, &long)?;
    w.act("bea", to_margin(BASE, puts))?;
    w.act("bea", long)?;
    // What stands before the cover.
    let (x, y) = (w.m.markets[&MK].x as u128, w.m.markets[&MK].y as u128);
    let want = [w.owed("ann") as u128, w.owed("bea") as u128];
    let rows = [w.held("ann", QUOTE), w.held("bea", BASE)];
    params.pos.maint_margin_ppm = 100_000;
    let raise = Action::Two(Action2::SetParams { market: MK, params });
    let (next, out) =
        w.m.step(w.now, "ex", &raise)
            .map_err(|t| format!("[the margin is raised] {t}"))?;
    let (made, touched) = cover_events(&out);
    let (
        [CoverEvent::CoverMade {
            token: BASE,
            cause: 2,
            bought: b_bought,
            sold: b_sold,
            fee: b_fee,
            charge: b_charge,
            from_pool: b_pool,
            crossed: b_crossed,
            part_ppm: 0,
            accounts: 1,
            ..
        }, CoverEvent::CoverMade {
            token: QUOTE,
            cause: 2,
            bought: q_bought,
            sold: q_sold,
            fee: q_fee,
            charge: q_charge,
            from_pool: q_pool,
            crossed: q_crossed,
            part_ppm: 0,
            accounts: 1,
            ..
        }],
        Some((ann_paid, ann_repaid, _)),
        Some((bea_paid, bea_repaid, _)),
    ) = (
        &made[..],
        taken_of(&next, &out, "ann"),
        taken_of(&next, &out, "bea"),
    )
    else {
        return Err(format!(
            "[both are covered whole in one round] the action made {made:?} and touched {touched:?}"
        ));
    };
    let (ann_paid, ann_repaid, bea_paid, bea_repaid) =
        (&ann_paid, &ann_repaid, &bea_paid, &bea_repaid);
    let book = &next.s2.margin;
    check(
        "both are covered whole in one round",
        position_of(&next, "ann").is_none()
            && position_of(&next, "bea").is_none()
            && [BASE, QUOTE]
                .iter()
                .all(|t| book.debts[&(MK, *t)].sd == 0 && book.debts[&(MK, *t)].shares == 0)
            && (*b_bought as u128, *q_bought as u128) == (want[0], want[1])
            && (*ann_repaid as u128, *bea_repaid as u128) == (want[0], want[1]),
        || format!("they owed {want:?}; the covers {made:?}; the book {book:?}"),
    )?;
    // T `settle`: the smaller of the two, at the pool's price before them, is paid by the
    // other's collateral and bought from nobody.
    let q_of_b = want[0] * y / x;
    let cross = if want[1] <= q_of_b {
        [want[1] * x / y, want[1]]
    } else {
        [want[0], q_of_b]
    };
    check(
        "the two covers pay each other at the pool's price before them",
        (*b_crossed as u128, *q_crossed as u128) == (cross[0], cross[1])
            && (*b_pool as u128, *q_pool as u128) == (want[0] - cross[0], want[1] - cross[1])
            && cross[0] > 0
            && cross[1] > 0,
        || {
            format!(
                "{want:?} owed with the pool at {x} and {y} cross {cross:?}; the covers {made:?}"
            )
        },
    )?;
    // What each cost: what the pool was paid for the rest, the other's crossed part, and
    // the market's fee on the purchase alone.
    let paid =
        |sold: u64, fee: u64, crossed_other: u128| sold as u128 - fee as u128 - crossed_other;
    let (b_paid, q_paid) = (
        paid(*b_sold, *b_fee, cross[1]),
        paid(*q_sold, *q_fee, cross[0]),
    );
    check(
        "the crossed part pays no fee",
        *b_fee as u128 == (b_paid * 1_000).div_ceil(PPM)
            && *q_fee as u128 == (q_paid * 1_000).div_ceil(PPM)
            && (b_paid == 0) == (*b_pool == 0)
            && (q_paid == 0) == (*q_pool == 0),
        || format!("the pool was paid {b_paid} and {q_paid}; the covers {made:?}"),
    )?;
    check(
        "the charge is a thousandth of what the cover cost",
        *b_charge as u128 == (*b_sold as u128 * 1_000).div_ceil(PPM)
            && *q_charge as u128 == (*q_sold as u128 * 1_000).div_ceil(PPM),
        || format!("the covers {made:?}"),
    )?;
    // Each row pays its own cover and charge, and what is left of the collateral stays.
    // (Each row's own: what it holds less what it has yet to hand over.)
    let left = [own_row(&next, "ann", QUOTE), own_row(&next, "bea", BASE)];
    check(
        "each row pays its cover and the charge, and the rest stays its own",
        rows[0] - left[0] == b_sold + b_charge
            && rows[1] - left[1] == q_sold + q_charge
            && (*ann_paid, *bea_paid) == (b_sold + b_charge, q_sold + q_charge)
            && left[0] > 0
            && left[1] > 0,
        || format!("the rows held {rows:?} and hold {left:?}; the covers {made:?} {touched:?}"),
    )?;
    // The same action with every invariant and the picture; then an action of each of
    // the two, which hands over first what its row owes the pool's.
    w.ok("the margin is raised", "ex", raise)?;
    w.ok("ann's own next action", "ann", to_margin(QUOTE, 1))?;
    w.ok("bea's own next action", "bea", to_margin(BASE, 1))
        .map(|_| ())
}

/// NO CHASE, THE ROW (T `nc_note`, `nc_now`). Ann owes base with the least collateral
/// accepted, and the maintenance margin is raised step by step: each raise covers her in
/// part first, and each cover buys base from the pool. The row of base says the pool's
/// price before the cover, after it, and when; a cover made while an earlier row still
/// stands keeps for its top the price still standing (on the straight line from the old top
/// to the old low), which is further from the pool's than the price before it; a cover made
/// when the window has just ended takes the price before it. `zero`: the same first cover
/// with `chaseWindow` 0 writes no row.
fn the_chase_row(f: Faults, zero: bool) -> Play {
    use ex_model::clock::lq;
    let mut w = World::new(f);
    let mut params = w.m.s2.markets[&MK].params;
    params.pos.open_margin_ppm = 1_000_000;
    if zero {
        params.cover.chase_window = 0;
    }
    w.act("ex", Action::Two(Action2::SetParams { market: MK, params }))?;
    let window = params.cover.chase_window;
    let short = take(1, SELL, 10_000_000);
    let puts = least_put(&w, "ann", QUOTE, 1_000_000, &short)?;
    w.act("ann", to_margin(QUOTE, puts))?;
    w.act("ann", short)?;
    let price = |w: &World| lq(w.m.markets[&MK].x, w.m.markets[&MK].y);
    let row = |w: &World| w.m.s2.margin.chases.get(&(MK, BASE)).copied();
    let raise = |w: &mut World, ppm: u32, label: &str| -> Result<(i64, i64), String> {
        let mut params = params;
        params.pos.maint_margin_ppm = ppm;
        let before = price(w);
        let out = w.ok(
            label,
            "ex",
            Action::Two(Action2::SetParams { market: MK, params }),
        )?;
        let (made, _) = cover_events(&out);
        check(
            label,
            made.iter().any(|e| matches!(e, CoverEvent::CoverMade { token: BASE, from_pool, .. } if *from_pool > 0))
                && price(w) > before,
            || format!("no cover bought base from the pool: {made:?}"),
        )?;
        Ok((before, price(w)))
    };
    // The first cover.
    let (top, low) = raise(
        &mut w,
        100_000,
        "the margin is raised and a cover buys from the pool",
    )?;
    if zero {
        return check(
            "with no window a cover writes no row",
            row(&w).is_none(),
            || format!("the row: {:?}", row(&w)),
        );
    }
    let first = Chase {
        top,
        low,
        since: w.now,
    };
    check(
        "the row says the pool's price before the cover, after it, and when",
        row(&w) == Some(first),
        || format!("the row {:?}; the prices and the time {first:?}", row(&w)),
    )?;
    // Half the window later, a second cover: the price still standing is half way down the
    // straight line, and further from the pool's than the price before this cover.
    w.now += window / 2;
    let (before, after) = raise(
        &mut w,
        150_000,
        "the margin is raised again inside the window",
    )?;
    let standing = first.low
        + ((first.top - first.low) as i128 * (window - window / 2) as i128 / window as i128) as i64;
    let second = Chase {
        top: standing,
        low: after,
        since: w.now,
    };
    check(
        "inside the window the top is the price still standing, on the straight line",
        standing < before && row(&w) == Some(second),
        || {
            format!(
                "the row {:?}; the first {first:?}; the price before this cover {before}, still standing {standing}, after {after}",
                row(&w)
            )
        },
    )?;
    // The margin goes back, so that a purchase covers nobody; the pool's price rises; and
    // exactly a window after the second cover a third is made: the old row says nothing.
    // (`params` still holds the first figure, 5.5%.)
    w.ok(
        "the margin goes back",
        "ex",
        Action::Two(Action2::SetParams { market: MK, params }),
    )?;
    w.ok("a purchase lifts the price", "cyd", take(0, BUY, 5_000_000))?;
    check(
        "a purchase lifts the price",
        price(&w) > second.low && row(&w) == Some(second),
        || {
            format!(
                "the price {} and the row {:?}; the second {second:?}",
                price(&w),
                row(&w)
            )
        },
    )?;
    w.now = second.since + window;
    // (A poke first: the second row has ended and nothing has written another; the read
    // still answers it, as the events' picture still holds it.)
    w.ok(
        "a poke at the window's end",
        "cyd",
        Action::Two(Action2::Poke { market: MK }),
    )?;
    let (before, after) = raise(
        &mut w,
        200_000,
        "the margin is raised when the window has just ended",
    )?;
    let third = Chase {
        top: before,
        low: after,
        since: w.now,
    };
    check(
        "at the window's end the old row says nothing: the top is the price before the cover",
        row(&w) == Some(third),
        || {
            format!(
                "the row {:?}; the prices and the time {third:?}; the second {second:?}",
                row(&w)
            )
        },
    )
}

#[test]
fn a_cover_that_buys_from_the_pool_writes_the_chase_row() {
    red(
        "the chase row",
        |f| the_chase_row(f, false),
        &[
            (
                Fault::ChaseNotWritten,
                "the row says the pool's price before the cover, after it, and when",
            ),
                        (Fault::ChaseEventNotSent, "the picture"),
            (Fault::ChaseReadDropsEnded, "the picture"),
            (
                Fault::ChaseTopForgotten,
                "inside the window the top is the price still standing, on the straight line",
            ),
            (
                Fault::ChaseFallNotStraight,
                "inside the window the top is the price still standing, on the straight line",
            ),
            (
                Fault::ChaseWindowOff,
                "at the window's end the old row says nothing: the top is the price before the cover",
            ),
        ],
    );
    red(
        "the chase row, no window",
        |f| the_chase_row(f, true),
        &[(
            Fault::ChaseZeroWrites,
            "with no window a cover writes no row",
        )],
    );
}

/// What a pool leg pays on top, band by band (part 1's arithmetic, done here): each part
/// of it inside a band pays `ceil(part * rate / (10^6 - rate))`, of which
/// `floor(that * fee / rate)` is the market's and the rest surcharge. All of it, and the
/// surcharge in it, for a reserve that goes from `from` to `to`.
fn on_top(bands: &[(u64, u64)], from: u64, to: u64) -> (u64, u64) {
    let (mut fee, mut surcharge) = (0u128, 0u128);
    for (i, (start, rate)) in bands.iter().enumerate() {
        let end = bands.get(i + 1).map_or(u64::MAX, |b| b.0);
        let (a, b) = ((*start).max(from), end.min(to));
        if a < b {
            let f = ((b - a) as u128 * *rate as u128).div_ceil(1_000_000 - *rate as u128);
            fee += f;
            surcharge += f - f * 1_000 / *rate as u128;
        }
    }
    (fee as u64, surcharge as u64)
}

/// NO CHASE, THE BANDS BY HAND (T `nc_sched`, `r4_schedule`). The pool and the row are set
/// so that every figure is a power of two: the pool holds 2^31 base and 2^49 quote (price
/// 2^18), and the chase row of base says a cover moved the price from 2^16 (`top`) to 2^17
/// (`low`). THE ROW IS PLACED BY HAND: no cover moves a pool that far (the debt limit); the
/// arithmetic is what is shown. A sale of base is a trade back. Right after the cover the
/// standing price is 2^16, where the pool would hold 2^32 base: sixteen bands of 2^27 atoms
/// from 2^31 to 2^32, the band that begins at `b` paying the fee and `1 - b^2 / 2^64`.
fn the_chase_bands(f: Faults) -> Play {
    let place = |x: u64, y: u64, low: i64| -> World {
        let mut w = World::of(f, x, y, (4, 4));
        w.m.s2.margin.chases.insert(
            (MK, BASE),
            Chase {
                top: 16 << 32,
                low,
                since: w.now,
            },
        );
        w
    };
    let w = place(1 << 31, 1 << 49, 17 << 32);
    let bands = w.m.bands(MK, true, w.now);
    // 1,000 + 10^6 - floor((16 + i)^2 * 10^6 / 1024), i = 0 to 15.
    let rates: [u64; 16] = [
        751_000, 718_774, 684_594, 648_461, 610_375, 570_336, 528_344, 484_399, 438_500, 390_649,
        340_844, 289_086, 235_375, 179_711, 122_094, 62_524,
    ];
    let by_hand: Vec<(u64, u64)> = std::iter::once((0, 1_000))
        .chain((0..16).map(|i| ((1u64 << 31) + (i << 27), rates[i as usize])))
        .collect();
    check(
        "sixteen bands between the pool and the standing price, each paying what brings its price to it",
        bands.len() == 18 && bands[..17] == by_hand[..],
        || format!("the bands {bands:?}; by hand {by_hand:?}"),
    )?;
    // From 2^32 on the no chase bands say the fee; the surcharge's band there is at its cap.
    check(
        "from the standing price on, the surcharge's band where it is the greater",
        bands[17] == (1 << 32, 30_000),
        || format!("the last band {:?}", bands[17]),
    )?;
    // Half the window later the standing price is half way down the line (in the log):
    // 2^16.5, where the pool would hold 2^31.75 = 3,611,622,602.8 base.
    let half = w.m.s2.markets[&MK].params.cover.chase_window / 2;
    let later = w.m.bands(MK, true, w.now + half);
    let ends = later
        .iter()
        .rev()
        .find(|b| b.1 > 30_000)
        .map(|_| later[later.len() - 1].0);
    check(
        "half the window later the bands end at the price half way down the line",
        ends == Some(3_611_622_602),
        || format!("the bands {later:?}"),
    )?;
    // A second before the window ends the bands stand (the pool is above `low`); at its end
    // there are none: the surcharge's bands alone, none over its cap.
    let window = w.m.s2.markets[&MK].params.cover.chase_window;
    let over = |at: u32| w.m.bands(MK, true, at).iter().any(|b| b.1 > 30_000);
    check(
        "the bands end with the window",
        over(w.now + window - 1) && !over(w.now + window),
        || {
            format!(
                "a second before {:?}; at the end {:?}",
                w.m.bands(MK, true, w.now + window - 1),
                w.m.bands(MK, true, w.now + window)
            )
        },
    )?;
    // THE CAP. A pool of 2^30 base (price 2^20) and the standing price 2^16: the first band
    // would pay 1,000 + 937,500 and the second 912,866; both pay 900,000, and the third
    // (from 2^30 * 22/16) its own 882,836.
    let w = place(1 << 30, 1 << 50, 20 << 32);
    let bands = w.m.bands(MK, true, w.now);
    check(
        "a band pays at most 900,000 ppm",
        bands[1] == (1 << 30, 900_000) && bands[2] == (1_476_395_008, 882_836),
        || format!("the bands {bands:?}"),
    )
}

#[test]
fn the_no_chase_bands_are_the_hand_figures() {
    red(
        "the no chase bands",
        the_chase_bands,
        &[
            (
                Fault::ChaseBandOffByOne,
                "sixteen bands between the pool and the standing price, each paying what brings its price to it",
            ),
            (
                Fault::ChaseDropsSurcharge,
                "from the standing price on, the surcharge's band where it is the greater",
            ),
            (
                Fault::ChaseFallNotStraight,
                "half the window later the bands end at the price half way down the line",
            ),
            (Fault::ChaseWindowOff, "the bands end with the window"),
            (Fault::ChaseCapOff, "a band pays at most 900,000 ppm"),
        ],
    );
}

/// NO CHASE, A TRADE BACK (r4 section 6: "the market maker shouldn't follow a liquidation
/// sell off immediately"). Ann owes 1,000,000 base (a short that leaves the pool where the
/// fee alone is paid: the surcharge of part 1 has no part in this play); the maintenance
/// margin is raised and her cover buys base from the pool: the price rises. The margin is
/// set back (nobody is covered from here on). Cyd sells 200,000 base in the same second,
/// across several of the bands and inside them: his sale hands the pool the token the cover
/// bought. He is paid the price BEFORE the cover, not the pool's: what he gets is no more
/// than all he hands over would fetch at that price less the market's fee, and what he pays
/// over the fee stays with the pool (the surcharge pot). Then a purchase lifts the price,
/// and a sale of 600,000 is made a second before the window ends (it still pays) and at its
/// end (the fee alone).
fn a_trade_back(f: Faults) -> Play {
    let mut w = World::new(f);
    let mut params = w.m.s2.markets[&MK].params;
    params.pos.open_margin_ppm = 1_000_000;
    w.act("ex", Action::Two(Action2::SetParams { market: MK, params }))?;
    let short = take(1, SELL, 1_000_000);
    let puts = least_put(&w, "ann", QUOTE, 1_000_000, &short)?;
    w.act("ann", to_margin(QUOTE, puts))?;
    w.act("ann", short)?;
    let pool = |w: &World| (w.m.markets[&MK].x, w.m.markets[&MK].y);
    let before = pool(&w);
    let mut raised = params;
    raised.pos.maint_margin_ppm = 100_000;
    w.ok(
        "the margin is raised and a cover buys from the pool",
        "ex",
        Action::Two(Action2::SetParams {
            market: MK,
            params: raised,
        }),
    )?;
    let (row, since) = (w.m.s2.margin.chases.get(&(MK, BASE)).copied(), w.now);
    check(
        "the margin is raised and a cover buys from the pool",
        pool(&w).0 < before.0,
        || format!("the pool was {before:?} and is {:?}", pool(&w)),
    )?;
    w.ok(
        "the margin goes back",
        "ex",
        Action::Two(Action2::SetParams { market: MK, params }),
    )?;
    // The sale, and what it paid.
    type Sale = ((u64, u64, u64), u64);
    let sale = |w: &mut World, label: &str, amount: u64| -> Result<Sale, String> {
        let bands = w.m.bands(MK, true, w.now);
        let x0 = w.m.markets[&MK].x;
        let out = w.ok(label, "cyd", take(0, SELL, amount))?;
        let surcharge = out.more.take.map_or(0, |t| t.surcharge);
        let by_hand = on_top(&bands, x0, w.m.markets[&MK].x);
        check(
            "a pool leg pays band by band, the bands laid out as the take begins",
            (taken(&out).2, surcharge) == by_hand,
            || {
                format!(
                    "{label}: fee and surcharge {:?}; by hand over {bands:?} from {x0} to {}: {by_hand:?}",
                    (taken(&out).2, surcharge),
                    w.m.markets[&MK].x
                )
            },
        )?;
        Ok((taken(&out), surcharge))
    };
    let pot = w.m.markets[&MK].sx;
    let ((base, quote, fee), surcharge) = sale(&mut w, "a sale right after the cover", 200_000)?;
    // All he hands over (base and fee), at the price before the cover, less the fee.
    let (got, most) = (
        quote as u128 * before.0 as u128 * 1_000_000,
        (base + fee) as u128 * before.1 as u128 * 999_000,
    );
    check(
        "a sale right after the cover is paid the price before it, not the pool's",
        surcharge > 0 && got <= most && w.m.markets[&MK].sx == pot + surcharge,
        || {
            format!(
                "he hands {base} and {fee} (surcharge {surcharge}) and gets {quote}; the pool before the cover {before:?}; the pot was {pot} and is {}",
                w.m.markets[&MK].sx
            )
        },
    )?;
    // A purchase lifts the price (it hands the pool quote: no trade back, and no row).
    w.ok("a purchase lifts the price", "dan", take(0, BUY, 2_000_000))?;
    check(
        "a purchase lifts the price",
        w.m.s2.margin.chases.get(&(MK, BASE)).copied() == row,
        || {
            format!(
                "the row {:?}; it was {row:?}",
                w.m.s2.margin.chases.get(&(MK, BASE))
            )
        },
    )?;
    let window = params.cover.chase_window;
    // The market's clock is stepped first (a poke): the surcharge's own bands are those of
    // that second, as the sale's are.
    let at = |secs: u32, label: &str| -> Result<u64, String> {
        let mut then = World {
            m: w.m.clone(),
            now: since + secs,
            picture: Picture2::read(&w.m),
        };
        then.ok(label, "lp", Action::Two(Action2::Poke { market: MK }))?;
        Ok(sale(&mut then, label, 600_000)?.1)
    };
    let (still, ended) = (
        at(window - 1, "a sale a second before the window ends")?,
        at(window, "a sale at the window's end")?,
    );
    check(
        "the charge ends with the window",
        still > 0 && ended == 0,
        || format!("the surcharge a second before the end {still}, at the end {ended}"),
    )
}

#[test]
fn a_trade_back_is_paid_the_price_before_the_cover() {
    red(
        "a trade back",
        a_trade_back,
        &[
            (
                Fault::ChaseNotWritten,
                "a sale right after the cover is paid the price before it, not the pool's",
            ),
            (
                Fault::ChaseBandsEachRound,
                "a pool leg pays band by band, the bands laid out as the take begins",
            ),
            (Fault::ChaseWindowOff, "the charge ends with the window"),
        ],
    );
}

/// A PLUGIN THAT LOADS INSIDE A WINDOW stands where one that heard event 7 stands. The file
/// `chase-again` is driven step by step. One picture is read before the first step and kept
/// by the events alone. Another is read (the market's read, `chase { token top low since }`)
/// right after the first cover, inside its window, and kept by the events from there. After
/// every later step the two hold the same chase rows.
fn a_load_inside_a_window(f: Faults) -> Play {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vectors/stage2/chase-again.vec.json");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the file")).expect("JSON");
    let mut m = ex_model::vector::setup(&v).expect("the file's world");
    m.faults = f;
    let mut heard = Picture2::read(&m);
    let mut loaded: Option<Picture2> = None;
    let (mut block, mut block_time, mut compared) = (0u32, None, 0);
    for (i, step) in v["steps"].as_array().expect("steps").iter().enumerate() {
        let time = step["time"].as_u64().expect("time") as u32;
        if block_time != Some(time) {
            block += 1;
            block_time = Some(time);
        }
        m.at_block(block);
        let act = ex_model::vector::action(step["action"].as_str().expect("action"), &step["args"])
            .expect("an action");
        let Ok((next, out)) = m.step(time, step["sender"].as_str().expect("sender"), &act) else {
            continue;
        };
        m = next;
        heard.step(&out);
        if let Some(loaded) = loaded.as_mut() {
            loaded.step(&out);
            compared += 1;
            check(
                "a plugin that loads inside a window stands where one that heard event 7 stands",
                loaded.chases == heard.chases,
                || {
                    format!(
                        "after step {i}: loaded {:?}, heard {:?}",
                        loaded.chases, heard.chases
                    )
                },
            )?;
        } else if let Some((_, row)) = ex_model::cover::chase_rows(&m, MK).first() {
            let window = m.s2.markets[&MK].params.cover.chase_window;
            check(
                "the plugin loads inside the first cover's window",
                time < row.since + window,
                || format!("the row {row:?} at second {time}"),
            )?;
            loaded = Some(Picture2::read(&m));
        }
    }
    check(
        "the plugin loads inside the first cover's window",
        compared > 0,
        || "no cover wrote a row: nothing was loaded".to_string(),
    )
}

#[test]
fn a_plugin_that_loads_inside_a_window_holds_what_the_events_say() {
    red(
        "a load inside a window",
        a_load_inside_a_window,
        &[
            (
                Fault::ChaseNotWritten,
                "the plugin loads inside the first cover's window",
            ),
            (
                Fault::ChaseEventNotSent,
                "a plugin that loads inside a window stands where one that heard event 7 stands",
            ),
        ],
    );
}

#[test]
fn whole_covers_of_both_tokens_pay_each_other_first() {
    red(
        "both whole, with the crossing",
        both_whole_with_the_crossing,
        &[
            (
                Fault::CvNoCross,
                "the two covers pay each other at the pool's price before them",
            ),
            (Fault::CvFeeOnCrossed, "the crossed part pays no fee"),
            (
                Fault::CvChargeDropped,
                "the charge is a thousandth of what the cover cost",
            ),
            (
                Fault::CvChargeDoubled,
                "the charge is a thousandth of what the cover cost",
            ),
            (
                Fault::CvSurplusTaken,
                "each row pays its cover and the charge, and the rest stays its own",
            ),
            (
                Fault::CvCollateralStays,
                "each row pays its cover and the charge, and the rest stays its own",
            ),
        ],
    );
}

fn interest_alone(f: Faults) -> Play {
    let mut w = short_at_the_line(f)?;
    // The rate climbs to its top (five times the debt a year) whatever is lent.
    w.params(|p| p.rate_target_ppm = 1);
    w.now += 30 * 86_400;
    w.poke("the rate climbs")?;
    let t0 = w.now;
    // What the read tells her now: when interest alone will have made the cover due.
    let told = w.m.cover_line("ann", MK, t0).expect("she owes").due_at;
    // Nobody trades. Three days on, somebody pokes.
    w.now += 3 * 86_400;
    let out = w.poke("the poke after three days")?;
    let (made, _) = cover_events(&out);
    let inside = made.first().is_some_and(|c| {
        matches!(c, CoverEvent::CoverMade { cause: 0, time, part_ppm, .. }
            if *time > t0 && *time < w.now && *part_ppm > 0 && *time == told)
    });
    check(
        "interest alone makes a cover due, at the moment the read foretold, inside the gap",
        inside,
        || {
            format!(
                "from {t0} to {} the poke made {made:?}; the read said {told}",
                w.now
            )
        },
    )
}

#[test]
fn interest_makes_a_cover_due_at_the_moment_it_does() {
    red(
        "interest alone",
        interest_alone,
        &[(
            Fault::CvGapIgnored,
            "interest alone makes a cover due, at the moment the read foretold, inside the gap",
        )],
    );
}

fn the_line_she_is_shown(f: Faults) -> Play {
    let w = short_at_the_line(f)?;
    let line = w.m.cover_line("ann", MK, w.now).expect("she owes");
    let p = w.position("ann").expect("she owes");
    let (d, m, pp) = (
        w.debt(BASE),
        &w.m.markets[&MK],
        w.m.s2.markets[&MK].params.pos,
    );
    // She owes base: the reserve of the base at the average with which her group still
    // holds, to the atom; the quote is the kept product over it.
    let holds = |r: u64| margin::line_ok(d.shares, d.sd, rung(p.step), r, m.k, 1_000, &pp);
    check(
        "the forced-cover price is the least reserve with which her group holds",
        line.token == BASE
            && holds(line.at.base)
            && !holds(line.at.base - 1)
            && line.at.quote as u128 == m.k / line.at.base as u128
            && line.in_a_day.base > line.at.base,
        || format!("the read says {line:?}"),
    )
}

#[test]
fn the_read_of_the_forced_cover_price_is_the_covers_own_test() {
    red(
        "the line",
        the_line_she_is_shown,
        &[(
            Fault::CvLineOff,
            "the forced-cover price is the least reserve with which her group holds",
        )],
    );
}

fn the_no_default_check(f: Faults) -> Play {
    let mut w = short_at_the_line(f)?;
    check(
        "a sound state passes the no-default check",
        cover::check_state(&w.m).is_ok(),
        || format!("{:?}", cover::check_state(&w.m)),
    )?;
    // By hand, what no action can do: half the pool's base is gone, the average
    // standing. Her collateral no longer buys what she owes.
    let pool = w.m.markets.get_mut(&MK).expect("the market");
    pool.x /= 2;
    let said = cover::check_state(&w.m);
    check(
        "a state in which a cover would fall short fails the no-default check",
        said.as_ref()
            .is_err_and(|t| t.starts_with("no default:") && t.ends_with(cover::text::SHORT)),
        || format!("the check says {said:?}"),
    )
}

#[test]
fn a_cover_that_would_fall_short_fails_the_no_default_check() {
    red(
        "no default",
        the_no_default_check,
        &[(
            Fault::CvNoDefaultSilent,
            "a state in which a cover would fall short fails the no-default check",
        )],
    );
}

// ----- margin orders ---------------------------------------------------------------------------

fn an_order_borrows_when_posted(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 2_000_000_000))?;
    // An ask of base she does not hold, a quarter above the pool's 150.
    let out = w.ok(
        "the loan is made when the order is posted",
        "ann",
        order(SELL, 5_000_000, 601),
    )?;
    let id = placed(&out);
    check(
        "the loan is made when the order is posted",
        out.more.lent.is_some_and(|l| l.borrowed == 5_000_000) && w.owed("ann") == 5_000_000,
        || format!("it says {:?} and she owes {}", out.more.lent, w.owed("ann")),
    )?;
    // Cancelled in the same second: what rested comes back to the margin row and pays the loan.
    w.ok(
        "a cancel returns and repays",
        "ann",
        Action::Cancel { order: id },
    )?;
    check(
        "a cancel returns and repays",
        w.position("ann").is_none() && w.held("ann", BASE) == 0,
        || {
            format!(
                "she has {:?} and holds {} base in margin",
                w.position("ann"),
                w.held("ann", BASE)
            )
        },
    )?;
    Ok(())
}

fn a_fill_lands_in_margin(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 2_000_000_000))?;
    // Filled by another's purchase: her claim lands in the margin row, and she owes as before.
    let out = w.ok(
        "a fill lands in the margin balance",
        "ann",
        order(SELL, 5_000_000, 601),
    )?;
    let id = placed(&out);
    w.ok(
        "a fill lands in the margin balance",
        "cyd",
        take(0, BUY, 8_000_000),
    )?;
    let before = w.held("ann", QUOTE);
    w.ok(
        "a fill lands in the margin balance",
        "ann",
        Action::Claim { order: id },
    )?;
    check(
        "a fill lands in the margin balance",
        w.held("ann", QUOTE) > before && w.owed("ann") == 5_000_000,
        || {
            format!(
                "her margin row held {before} quote and holds {}; she owes {}",
                w.held("ann", QUOTE),
                w.owed("ann")
            )
        },
    )
}

fn counted_collateral_does_not_rest(f: Faults) -> Play {
    let mut w = World::new(f);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (_, enough) = least_collateral(&w, base + fee, quote);
    // A hundred million more than the loan needs.
    w.act("bea", to_margin(QUOTE, enough + 100_000_000))?;
    w.act("bea", take(1, SELL, 10_000_000))?;
    w.no(
        "counted collateral never rests",
        "bea",
        order(BUY, 10_000_000, 560),
        text::IN_USE,
    )?;
    Ok(())
}

#[test]
fn a_margin_order_borrows_when_it_is_posted() {
    red(
        "a margin order",
        an_order_borrows_when_posted,
        &[
            (
                Fault::MgOrderLoanAtFill,
                "the loan is made when the order is posted",
            ),
            (Fault::MgClaimToSpot, "a cancel returns and repays"),
        ],
    );
    red(
        "a fill",
        a_fill_lands_in_margin,
        &[(Fault::MgClaimToSpot, "a fill lands in the margin balance")],
    );
    red(
        "what rests",
        counted_collateral_does_not_rest,
        &[
            (Fault::MgOutUntested, "counted collateral never rests"),
            (Fault::MgRestCounted, "invariants"),
        ],
    );
}

// ----- one writing of each rule (21 Dec) -------------------------------------------------
//
// The arithmetic a service calls beside the tests of a loan: a loan's units, the part
// a payment takes, what a loan fetched, the rate's whole periods, what the pool has
// lent. Each figure by hand through the model's own function; then in a run, which
// makes it by the same function.

mod common;

/// 100.125 quote atoms a base atom (801 / 8).
const AT: ex_model::math::Price = ex_model::math::Price { m: 801, x: -3 };

fn the_arithmetic_by_hand(f: Faults) -> Play {
    // The first loan of a token: 2^16 units an atom.
    let first = margin::loan_units(20_448_696, 0, 0, f);
    check(
        "the first loan's units",
        first == Some(1_340_125_741_056),
        || format!("20,448,696 atoms got {first:?} units"),
    )?;
    // A later one. The debt stands at 3 atoms and 2^-32 of one in 196,608 units: one
    // atom's part is 65,535.99999 units, rounded up against the borrower.
    let later = margin::loan_units(1, (3 << 32) + 1, 196_608, f);
    check("a later loan's units", later == Some(65_536), || {
        format!("one atom got {later:?} units")
    })?;
    // A payment of 1 unit of 3 takes a third of 1,000, rounded down.
    let part = margin::paid_part(1_000, 1, 3, f);
    check("the part a payment takes", part == 333, || {
        format!("a third of 1,000 is {part}")
    })?;
    // Of 100 atoms received for 3 handed over, the one borrowed atom fetched 33.
    let got = margin::fetched(100, 1, 3, f);
    check("what a loan fetched", got == 33, || {
        format!("a third of 100 is {got}")
    })?;
    // At 100.125: 5,000,001 base lent to an ask sell for 500,625,100.125 quote, and
    // 1,000 quote lent to a bid buy 9.98 base.
    let ask = margin::fetched_at(5_000_001, SELL, AT, f);
    check("a loan resting in an ask", ask == Some(500_625_100), || {
        format!("5,000,001 base at 100.125 fetch {ask:?}")
    })?;
    let bid = margin::fetched_at(1_000, BUY, AT, f);
    check("a loan resting in a bid", bid == Some(9), || {
        format!("1,000 quote at 100.125 fetch {bid:?}")
    })?;
    // An order hands over 4 at once and rests the rest; its row held none of them and
    // 10 are lent: 4 of the loan trade and 6 rest.
    let split = margin::loan_split(10, 4, 0, f);
    check("the loan of the part that trades", split == (4, 6), || {
        format!("of a loan of 10 with 4 handed over at once: {split:?}")
    })?;
    // It hands over 8 at once and the row held 3 of them: the row's own trade first,
    // 5 of the loan trade and 5 rest.
    let split = margin::loan_split(10, 8, 3, f);
    check("the row's own funds trade first", split == (5, 5), || {
        format!("of a loan of 10 with 8 handed over at once, 3 of them the row's: {split:?}")
    })?;
    // One second short of two hours: one period is whole.
    let (periods, _) = margin::rate_periods(7_199, 0, 3_600, f);
    check("the rate's whole periods", periods == 1, || {
        format!("7,199 seconds are {periods} periods of an hour")
    })?;
    // Counted from 1,100: at 8,299 one period is whole and the count stands at 4,700,
    // the 3,599 seconds of the next one still to come.
    let (_, to) = margin::rate_periods(8_299, 1_100, 3_600, f);
    check("the time the periods are counted to", to == 4_700, || {
        format!("from 1,100 the count stands at {to}")
    })?;
    // 12 atoms owed, of them 3 atoms less 5 / 2^32 interest charged and 5 / 2^32 the
    // rounding of a payment: 9 atoms are out of the pool's row. Nothing owed and 2
    // atoms of interest paid in, the rounding with them: the row holds 2 MORE.
    let lent = (
        margin::lent(12 << 32, (3 << 32) - 5, 5, f),
        margin::lent(0, (2 << 32) - 7, 7, f),
    );
    check("what the pool has lent", lent == (9, -2), || {
        format!("the two rows say {lent:?}")
    })
}

/// A margin order of `amount` base at `quarters / 4`, placed `kind` from `mode`.
fn order_as(mode: u8, kind: u8, side: u8, amount: u64, quarters: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode,
        side,
        amount,
        limit: Ratio {
            quote: quarters,
            base: 4,
        },
        kind,
    })
}

fn a_run_makes_the_same(f: Faults) -> Play {
    // The first loan's units.
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 1_000_000_000))?;
    let out = w.ok(
        "the first loan's units, in a run",
        "ann",
        take(1, SELL, 10_000_000),
    )?;
    let b = out.more.lent.expect("a margin take").borrowed;
    let units = w.position("ann").expect("a position").units;
    check(
        "the first loan's units, in a run",
        units == (b as u128) << 16 && w.debt(BASE).shares == units,
        || format!("{b} atoms lent are {units} units"),
    )?;
    // A loan that rests in an ask: 5,000,001 base at 150.25 will fetch 751,250,150.25.
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 2_000_000_000))?;
    w.ok(
        "a resting ask's loan, in a run",
        "ann",
        order(SELL, 5_000_001, 601),
    )?;
    let p = w.position("ann").expect("a position").clone();
    check(
        "a resting ask's loan, in a run",
        (p.principal, p.cost) == (5_000_001, 751_250_150),
        || format!("principal {} cost {}", p.principal, p.cost),
    )?;
    // And in a bid: 1,000,001 base at 149.75 offer 149,750,149.75 quote, rounded up
    // and all of it lent; 149,750,150 quote buy 1,000,001.002 base at that price.
    w.act("bea", to_margin(BASE, 20_000_000))?;
    w.ok(
        "a resting bid's loan, in a run",
        "bea",
        order(BUY, 1_000_001, 599),
    )?;
    let p = w.position("bea").expect("a position").clone();
    check(
        "a resting bid's loan, in a run",
        (p.token, p.principal, p.cost) == (QUOTE, 149_750_150, 1_000_001),
        || format!("principal {} cost {}", p.principal, p.cost),
    )?;
    // An order that trades AND rests. cyd holds 100,000,000 quote in her margin row
    // and bids for 6,000,001 base at 150.75, above the pool's 150: a part is bought at
    // once, the rest rests, and she borrows what the two lack. Her own quote trades
    // first: the loan's part that traded fetched its part of the base bought, and the
    // part that rests will fetch what it buys at 150.75.
    let mut w = World::new(f);
    w.act("cyd", to_margin(BASE, 20_000_000))?;
    w.act("cyd", to_margin(QUOTE, 100_000_000))?;
    let label = "an order that trades and rests, in a run";
    let out = w.ok(label, "cyd", order(BUY, 6_000_001, 603))?;
    let Answer::Place(got) = &out.result else {
        panic!("not a placement: {:?}", out.result)
    };
    let b = out.more.lent.expect("a margin order").borrowed;
    let handed = got.quote + got.fee;
    let trades = handed.saturating_sub(100_000_000);
    let rests = b.saturating_sub(trades);
    let by_hand =
        (got.base as u128 * trades as u128 / handed.max(1) as u128) as u64 + rests * 4 / 603;
    let p = w.position("cyd").expect("a position").clone();
    check(
        label,
        got.base > 0 && got.rested > 0 && trades > 0 && rests > 0 && p.cost == by_hand,
        || {
            format!(
                "bought {} for {handed}, {} rest; lent {b}: {trades} trade and {rests} rest; cost {} and by hand {by_hand}",
                got.base, got.rested, p.cost
            )
        },
    )?;
    // The rate's periods, nothing lent: 5% down a whole period. The rows were made
    // at second 1.
    let mut w = World::new(f);
    let start = w.debt(BASE).rate;
    let down = |r: u128| r - r * 50_000 / PPM;
    w.now += 3_599;
    w.poke("no step before a period is whole")?;
    check(
        "no step before a period is whole",
        w.debt(BASE).rate == start,
        || {
            format!(
                "after 3,599 s the rate went from {start} to {}",
                w.debt(BASE).rate
            )
        },
    )?;
    // 8,999 s on: two periods, and 1,799 s of the third; 1,801 s later it is whole.
    w.now += 5_400;
    w.poke("a period begun is counted on")?;
    w.now += 1_801;
    w.poke("a period begun is counted on")?;
    let d = w.debt(BASE);
    check(
        "a period begun is counted on",
        d.rate == down(down(down(start))) && d.rate_time == 10_801,
        || {
            format!(
                "after 10,800 s the rate went from {start} to {}, counted to {}",
                d.rate, d.rate_time
            )
        },
    )
}

#[test]
fn each_rule_a_service_calls_is_written_once() {
    red(
        "the arithmetic by hand",
        the_arithmetic_by_hand,
        &[
            (Fault::MgFirstUnitsPlain, "the first loan's units"),
            (Fault::MgUnitsRoundDown, "a later loan's units"),
            (Fault::MgPartRoundsUp, "the part a payment takes"),
            (Fault::MgFetchedRoundsUp, "what a loan fetched"),
            (Fault::MgRestAskFetchedUp, "a loan resting in an ask"),
            (Fault::MgRestBidFetchedUp, "a loan resting in a bid"),
            (Fault::MgSplitAllRests, "the loan of the part that trades"),
            (Fault::MgSplitLoanFirst, "the row's own funds trade first"),
            (Fault::MgRatePeriodBegun, "the rate's whole periods"),
            (
                Fault::MgRateTimeToNow,
                "the time the periods are counted to",
            ),
            (Fault::MgLentWithInterest, "what the pool has lent"),
        ],
    );
    red(
        "the same in a run",
        a_run_makes_the_same,
        &[
            (Fault::MgFirstUnitsPlain, "the first loan's units, in a run"),
            (Fault::MgRestAskFetchedUp, "a resting ask's loan, in a run"),
            (Fault::MgRestBidFetchedUp, "a resting bid's loan, in a run"),
            (
                Fault::MgSplitAllRests,
                "an order that trades and rests, in a run",
            ),
            (
                Fault::MgSplitLoanFirst,
                "an order that trades and rests, in a run",
            ),
            (Fault::MgRatePeriodBegun, "no step before a period is whole"),
            (Fault::MgRateTimeToNow, "a period begun is counted on"),
        ],
    );
}

// ----- the final answer names an order's kind as placed, the mode apart (21 Dec) ---------

/// Four bids of ann's under the pool's 150, from spot and from margin, each STANDARD
/// and POST_ONLY: what the final `me.orders` answer of a stage 2 file says of each.
fn the_final_answer_names_orders(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 2_000_000_000))?;
    let mut ids = vec![];
    for (mode, kind, quarters) in [(0u8, 0u8, 576u64), (0, 1, 560), (1, 0, 544), (1, 1, 512)] {
        let out = w.ok(
            "four orders rest",
            "ann",
            order_as(mode, kind, BUY, 1_000_000, quarters),
        )?;
        ids.push(placed(&out).to_string());
    }
    let fin = ex_model::vector::finals(&w.m, true);
    let said = |i: usize, field: &str| -> String {
        fin["queries"]
            .as_array()
            .expect("queries")
            .iter()
            .filter(|q| {
                let asked = q["query"].as_str().expect("a query");
                asked.starts_with("me(user: \"ann\") { orders ")
            })
            .flat_map(|q| {
                q["answer"]["me"]["orders"]["edges"]
                    .as_array()
                    .expect("edges")
            })
            .find(|e| e["node"]["id"] == ids[i].as_str())
            .unwrap_or_else(|| panic!("order {} is not in the answer", ids[i]))["node"][field]
            .as_str()
            .unwrap_or("nothing")
            .to_string()
    };
    check(
        "a margin order placed STANDARD is said STANDARD",
        said(2, "kind") == "STANDARD",
        || format!("its kind is said {}", said(2, "kind")),
    )?;
    check(
        "a margin order placed POST_ONLY is said POST_ONLY",
        said(3, "kind") == "POST_ONLY",
        || format!("its kind is said {}", said(3, "kind")),
    )?;
    let modes = [0, 1, 2, 3].map(|i| said(i, "mode"));
    check(
        "the mode is said apart",
        modes == ["SPOT", "SPOT", "MARGIN", "MARGIN"],
        || format!("the four modes are said {modes:?}"),
    )
}

#[test]
fn the_final_answer_says_the_kind_as_placed_and_the_mode_apart() {
    red(
        "the final answer",
        the_final_answer_names_orders,
        &[
            (
                Fault::MgFinalKindOfRow,
                "a margin order placed STANDARD is said STANDARD",
            ),
            (
                Fault::MgFinalKindStandard,
                "a margin order placed POST_ONLY is said POST_ONLY",
            ),
            (Fault::MgFinalModeSpot, "the mode is said apart"),
        ],
    );
}

// ----- the file that holds the pool BEFORE the trade (21 Dec) ----------------------------

/// The file `margin-pool-before-trade` played clean up to its step `at`, a margin
/// take the file says is `under the opening margin` (one atom more behind it and the
/// file's next take passes); that step is then taken with `f` planted.
fn the_file_refuses(f: Faults, at: usize, who: &str, side: u8, label: &str) -> Play {
    let name = "margin-pool-before-trade";
    let v = common::file(name);
    let step = &v["steps"][at];
    assert_eq!(
        (
            step["sender"].as_str(),
            step["action"].as_str(),
            step["args"]["side"].as_u64(),
            step["expect"]["refused"].as_str()
        ),
        (
            Some(who),
            Some("take"),
            Some(side as u64),
            Some(text::UNDER_OPENING)
        ),
        "{name}: step {at} is not the take looked for"
    );
    let mut m = common::state(name, at);
    m.faults = f;
    let act = ex_model::vector::action("take", &step["args"]).expect("the take");
    let time = step["time"].as_u64().expect("a time") as u32;
    let got = m.step(time, who, &act).map(|_| "taken");
    check(label, got == Err(text::UNDER_OPENING.to_string()), || {
        format!("{who}'s take of step {at} is {got:?}")
    })
}

fn the_file_s_sale(f: Faults) -> Play {
    the_file_refuses(
        f,
        2,
        "bob",
        SELL,
        "a margin sale is tested against the pool before it",
    )
}

fn the_file_s_purchase(f: Faults) -> Play {
    the_file_refuses(
        f,
        6,
        "carol",
        BUY,
        "a margin purchase is tested against the pool before it",
    )
}

#[test]
fn a_file_holds_the_pool_before_the_trade() {
    red(
        "the file's sale",
        the_file_s_sale,
        &[(
            Fault::MgPoolAfterTrade,
            "a margin sale is tested against the pool before it",
        )],
    );
    red(
        "the file's purchase",
        the_file_s_purchase,
        &[(
            Fault::MgPoolAfterTrade,
            "a margin purchase is tested against the pool before it",
        )],
    );
}

// ----- the files that hold a resting loan, a loan's split and the pool lent out (21 Dec) --

/// The file `margin-order-fetches` played clean up to its step `at`, a margin order of
/// `who`'s; that step is then taken with `f` planted. What the position cost after it
/// is the figure the file's own event 10 says.
fn the_file_s_order(f: Faults, at: usize, who: &str, cost: u64, label: &str) -> Play {
    let name = "margin-order-fetches";
    let v = common::file(name);
    let step = &v["steps"][at];
    let said = step["expect"]["events"]
        .as_array()
        .expect("events")
        .iter()
        .find(|e| e["name"] == "positionChanged" && e["fields"][0] == who)
        .map(|e| e["fields"][7].as_str().expect("a cost").to_string());
    assert_eq!(
        (
            step["sender"].as_str(),
            step["action"].as_str(),
            said.as_deref()
        ),
        (
            Some(who),
            Some("placeLimit"),
            Some(cost.to_string().as_str())
        ),
        "{name}: step {at} is not the order looked for"
    );
    let mut m = common::state(name, at);
    m.faults = f;
    let act = ex_model::vector::action("placeLimit", &step["args"]).expect("the order");
    let time = step["time"].as_u64().expect("a time") as u32;
    let got = m.step(time, who, &act).map(|(next, _)| {
        next.s2
            .margin
            .positions
            .get(&(who.to_string(), MK))
            .map(|p| p.cost)
    });
    check(label, got == Ok(Some(cost)), || {
        format!("{who}'s order of step {at} leaves a cost of {got:?}, the file says {cost}")
    })
}

fn the_file_s_ask(f: Faults) -> Play {
    the_file_s_order(
        f,
        2,
        "bob",
        504_375_100,
        "a file holds what a resting ask's loan will fetch",
    )
}

fn the_file_s_bid(f: Faults) -> Play {
    the_file_s_order(
        f,
        4,
        "carol",
        1_000_001,
        "a file holds what a resting bid's loan will fetch",
    )
}

fn the_file_s_split(f: Faults) -> Play {
    the_file_s_order(
        f,
        7,
        "dave",
        5_003_772,
        "a file holds a loan split between what trades and what rests",
    )
}

/// The file `margin-lent-out` played clean up to its step 4, carol's order for a loan
/// of one atom more than the pool's row holds; that step is then taken with `f` planted.
fn the_file_s_loan(f: Faults) -> Play {
    let name = "margin-lent-out";
    let v = common::file(name);
    let step = &v["steps"][4];
    assert_eq!(
        (
            step["sender"].as_str(),
            step["action"].as_str(),
            step["expect"]["refused"].as_str()
        ),
        (Some("carol"), Some("placeLimit"), Some(text::LENT_OUT)),
        "{name}: step 4 is not the order looked for"
    );
    let mut m = common::state(name, 4);
    let row = m.ledger.balance(&Address::pool(MK), BASE);
    let asked = step["args"]["order"]["amount"]
        .as_str()
        .and_then(|a| a.parse::<u64>().ok())
        .expect("an amount");
    assert_eq!(
        asked,
        row + 1,
        "{name}: the order asks for {asked}, the pool's row holds {row}"
    );
    m.faults = f;
    let act = ex_model::vector::action("placeLimit", &step["args"]).expect("the order");
    let time = step["time"].as_u64().expect("a time") as u32;
    let got = m.step(time, "carol", &act).map(|_| "taken");
    check(
        "a pool's row asked for what it has lent says so",
        got == Err(text::LENT_OUT.to_string()),
        || format!("carol's order of step 4 is {got:?}"),
    )
}

#[test]
fn files_hold_a_resting_loan_its_split_and_the_pool_lent_out() {
    red(
        "the file's ask",
        the_file_s_ask,
        &[(
            Fault::MgRestAskFetchedUp,
            "a file holds what a resting ask's loan will fetch",
        )],
    );
    red(
        "the file's bid",
        the_file_s_bid,
        &[(
            Fault::MgRestBidFetchedUp,
            "a file holds what a resting bid's loan will fetch",
        )],
    );
    red(
        "the file's order that trades and rests",
        the_file_s_split,
        &[
            (
                Fault::MgSplitLoanFirst,
                "a file holds a loan split between what trades and what rests",
            ),
            (
                Fault::MgSplitAllRests,
                "a file holds a loan split between what trades and what rests",
            ),
        ],
    );
    red(
        "the file's loan the pool's row cannot pay",
        the_file_s_loan,
        &[(
            Fault::MgLentOutUnsaid,
            "a pool's row asked for what it has lent says so",
        )],
    );
}

// ----- the ladder beyond the tested one -----------------------------------------------------

/// A whole-unit token against one of 8 decimals: `price` quote units a base
/// unit, a million base units in the pool. One side borrows 1% of it: owing
/// base with the collateral in quote (half as much again as the sale
/// brings), or owing quote with the collateral in base (4,000 beside the
/// 10,000 bought). The step it is filed at.
fn far(f: Faults, price: u64, owing_base: bool) -> Result<i32, String> {
    let per_atom = price * 100_000_000;
    let mut w = World::of(f, 1_000_000, 1_000_000 * per_atom, (0, 8));
    let (put, side, c) = if owing_base {
        (to_margin(QUOTE, 5_000 * per_atom), SELL, QUOTE)
    } else {
        (to_margin(BASE, 4_500), BUY, BASE)
    };
    w.act("ann", put)?;
    // (Without the invariants, so that the filing's own check speaks.)
    let (next, _) =
        w.m.step(w.now, "ann", &take(1, side, 10_000))
            .map_err(|t| format!("[filed beyond the tested ladder] refused: {t}"))?;
    w.m = next;
    let p = w.position("ann").expect("a position").clone();
    let row = w.held("ann", c);
    let at = margin::counted(p.units, rung(p.step)).unwrap();
    let above = margin::counted(p.units, rung(p.step + 2)).unwrap();
    check(
        "filed at or under, far out",
        at <= row && row < above,
        || {
            format!(
                "step {} counts {at}, the next {above}, the row holds {row}",
                p.step
            )
        },
    )?;
    Ok(p.step)
}

#[test]
fn a_market_outside_the_tested_ladder_files_its_positions() {
    // Near 1: an atom of the one is 100,000,000 of the other. At 33,333: 3.3e12, the atom
    // ratio of tokens of 18 and 2 decimals at 3,000 (Tokens allows 8 decimals at most).
    let plays: [(&str, fn(Faults) -> Play); 4] = [
        ("near 1, owing base", |f| far(f, 1, true).map(|_| ())),
        ("near 1, owing quote", |f| far(f, 1, false).map(|_| ())),
        ("at 33,333, owing base", |f| {
            far(f, 33_333, true).map(|_| ())
        }),
        ("at 33,333, owing quote", |f| {
            far(f, 33_333, false).map(|_| ())
        }),
    ];
    for (name, play) in plays {
        red(
            name,
            play,
            &[
                (Fault::MgLadderEndsAtT, "filed beyond the tested ladder"),
                (Fault::MgFiledAbove, "filed at or under, far out"),
            ],
        );
    }
    let step = |price, owing_base| far(Faults::NONE, price, owing_base).unwrap();
    println!(
        "steps (owing base, owing quote): near 1: {}, {}; at 33,333: {}, {}",
        step(1, true),
        step(1, false),
        step(33_333, true),
        step(33_333, false)
    );
}

/// The tested recurrence, redone here: step 0 is 2^48, upward
/// `p + floor(p / 100)`, downward `floor(p * 100 / 101)`; under -700 it
/// goes on from the figure of -700 times 2^64. Every even step.
fn the_ladder_is_the_recurrence(f: Faults) -> Play {
    let mut up: u128 = 1 << 48;
    let mut down: u128 = 1 << 48;
    let figure = |step: i32| margin::rung_raw(step, f).expect("an even step");
    check(
        "the ladder is the tested recurrence",
        figure(0) == (1 << 48, 48),
        || format!("step 0 is {:?}", figure(0)),
    )?;
    for i in 1..=margin::LADDER_SPAN {
        up += up / 100;
        if i == margin::LADDER_TICKS + 1 {
            down <<= 64;
        }
        down = down * 100 / 101;
        if i % 2 != 0 {
            continue;
        }
        let bits = if i > margin::LADDER_TICKS { 112 } else { 48 };
        check(
            "the ladder is the tested recurrence",
            figure(i) == (up, 48) && figure(-i) == (down, bits),
            || {
                format!("steps {i} and -{i} are {:?} and {:?}; the recurrence gives {up} and {down} (over 2^{bits})", figure(i), figure(-i))
            },
        )?;
    }
    Ok(())
}

#[test]
fn the_ladder_is_the_tested_recurrence_carried_on() {
    red(
        "the ladder",
        the_ladder_is_the_recurrence,
        &[(
            Fault::MgLadderFigureOff,
            "the ladder is the tested recurrence",
        )],
    );
}

// ----- who is paid the interest: the pool, and a share's worth counts it ------------------

fn interest_is_in_a_shares_worth(f: Faults) -> Play {
    let mut w = World::new(f);
    w.act("ann", to_margin(QUOTE, 2_000_000_000))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    // A year of interest, charged a week at a time.
    for _ in 0..52 {
        w.now += 7 * 86_400;
        w.poke("interest is counted in a share's worth")?;
    }
    let earned = w.m.s2.margin.earned(MK, BASE) as u128;
    // What the shares are worth in each token: the reserve, the fee pot and the surcharge
    // pot (`totals`), and the interest charged counted once beside them (none in quote).
    let worth = |w: &World| {
        let m = &w.m.markets[&MK];
        let (x, y) = m.totals();
        (x + earned, y, m.t as u128)
    };
    let (base0, quote0, shares0) = worth(&w);
    // A newcomer enters with the two amounts in the proportion of what the
    // shares are worth (rule 4; nothing to convert).
    let base = w.m.markets[&MK].x / 10;
    let quote = (base as u128 * quote0).div_ceil(base0) as u64;
    w.ok(
        "interest is counted in a share's worth",
        "dan",
        Action::EnterPool {
            market: MK,
            base,
            quote,
            at_least: 0,
        },
    )?;
    let (base1, quote1, shares1) = worth(&w);
    // A share is worth no less than before in either token: the newcomer
    // paid for its part of the interest.
    check(
        "interest is counted in a share's worth",
        earned > 0 && base1 * shares0 >= base0 * shares1 && quote1 * shares0 >= quote0 * shares1,
        || {
            format!(
                "{earned} of interest; {base0} base and {quote0} quote for {shares0} shares before, {base1} and {quote1} for {shares1} after"
            )
        },
    )
}

#[test]
fn interest_charged_is_counted_in_a_shares_worth_at_entry() {
    red(
        "a share's worth",
        interest_is_in_a_shares_worth,
        &[(
            Fault::MgEarnedNotCounted,
            "interest is counted in a share's worth",
        )],
    );
}

// ----- under 1.25: only a market trade that borrows nothing and only repays ----------------

/// Ann sells 10,000,000 borrowed base on the least collateral that passes at
/// 1.25; ten minutes later another's purchase lifts the price about 4% from
/// where she sold. What she owes and holds as collateral: before her
/// reducing purchase, and after it.
fn under_the_opening_margin(f: Faults) -> Result<[(u64, u64); 2], String> {
    let mut w = World::new(f);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (_, enough) = least_collateral(&w, base + fee, quote);
    w.act("ann", to_margin(QUOTE, enough))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    w.now += 600;
    w.act("cyd", take(0, BUY, 20_000_000))?;
    w.no(
        "under 1.25 nothing more is borrowed",
        "ann",
        take(1, SELL, 1_000_000),
        text::UNDER_OPENING,
    )?;
    w.no(
        "under 1.25 collateral does not leave",
        "ann",
        to_spot(QUOTE, 100_000_000),
        text::IN_USE,
    )?;
    let before = (w.owed("ann"), w.held("ann", QUOTE));
    w.ok(
        "under 1.25 a market trade that only repays is accepted",
        "ann",
        take(1, BUY, 200_000),
    )?;
    Ok([before, (w.owed("ann"), w.held("ann", QUOTE))])
}

#[test]
fn under_the_opening_margin_one_can_only_reduce_by_market() {
    red(
        "under 1.25",
        |f| under_the_opening_margin(f).map(|_| ()),
        &[
            (Fault::MgOpeningAtOne, "under 1.25 nothing more is borrowed"),
            (Fault::MgOutUntested, "under 1.25 collateral does not leave"),
            (
                Fault::MgRepayHeldToOpening,
                "under 1.25 a market trade that only repays is accepted",
            ),
        ],
    );
}

// ----- the figures of the report's plays (printed; nothing is asserted here) ---------------

/// The largest `n` in `1..=most` that `ok` accepts (it accepts every smaller one).
fn largest(most: u64, ok: impl Fn(u64) -> bool) -> u64 {
    let (mut lo, mut hi) = (0, most);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[test]
#[ignore = "prints the figures of the report's plays; it asserts nothing"]
fn the_figures_of_the_plays() {
    // 1. The largest waiting order 1,000 of one token can back (4 decimals: 10,000,000 atoms).
    for (side, token, quarters, name) in [
        (SELL, QUOTE, 601u64, "1,000 quote, a waiting sale at 150.25"),
        (BUY, BASE, 599, "1,000 base, a waiting purchase at 149.75"),
    ] {
        let posts = |amount: u64| {
            let mut w = World::new(Faults::NONE);
            w.act("ann", to_margin(token, 10_000_000)).unwrap();
            w.act("ann", order(side, amount, quarters))
        };
        let most = largest(1 << 40, |n| posts(n).is_ok());
        println!(
            "{name}: at most {most} base atoms ({} quote atoms at its price); one atom more: {:?}",
            most as u128 * quarters as u128 / 4,
            posts(most + 1).err()
        );
    }
    // 2. A full step: a resting sale at 200 with collateral worth `times` the loan at 150.
    for times in [2u64, 3] {
        let posts = |amount: u64| {
            let mut w = World::new(Faults::NONE);
            w.act("ann", to_margin(QUOTE, amount * 150 * times))
                .unwrap();
            let done = w.act("ann", order(SELL, amount, 800));
            done.map(|_| w.position("ann").unwrap().step)
        };
        let most = largest(600_000_000, |n| posts(n).is_ok());
        if most == 0 {
            // (Since the grid far from the average: a sale resting at 200 beside a pool
            // at 150 is on no grid there.)
            println!(
                "a step with collateral {times} times the loan: no amount is accepted: {:?}",
                posts(1).err()
            );
            continue;
        }
        println!(
            "a step with collateral {times} times the loan: at most {most} base atoms of {X} in the pool, at step {:?}; one atom more: {:?}",
            posts(most).ok(),
            posts(most + 1).err()
        );
    }
    // 2b. Too many steps: with one occupied step allowed, bea stands on a step; which
    // collateral lets dan borrow the same 10,000,000 beside her (whole millions of quote).
    let beside = |collateral: u64| {
        let mut w = World::new(Faults::NONE);
        w.act("bea", to_margin(QUOTE, 1_000_000_000)).unwrap();
        w.act("bea", take(1, SELL, 10_000_000)).unwrap();
        let bea = w.position("bea").unwrap().step;
        w.params(|p| p.steps_max = 1);
        w.now += 600;
        w.act("dan", to_margin(QUOTE, collateral)).unwrap();
        let done = w.act("dan", take(1, SELL, 10_000_000));
        (bea, done.map(|_| w.position("dan").unwrap().step))
    };
    let accepted: Vec<u64> = (500..1_500u64)
        .map(|i| i * 1_000_000)
        .filter(|c| beside(*c).1.is_ok())
        .collect();
    println!(
        "one occupied step allowed, bea on step {}: dan is accepted with collateral from {:?} to {:?} quote atoms beside the sale's proceeds; with 900,000,000: {:?}; with 1,200,000,000: {:?}",
        beside(1_000_000_000).0,
        accepted.first(),
        accepted.last(),
        beside(900_000_000).1,
        beside(1_200_000_000).1
    );
    // 3. Under 1.25, reducing by market.
    let [before, after] = under_the_opening_margin(Faults::NONE).unwrap();
    println!(
        "under 1.25: owed {} base with {} quote of collateral; after buying 200,000 base by market: owed {} with {}",
        before.0, before.1, after.0, after.1
    );
}

#[test]
#[ignore = "prints the figures of part 3's plays; it asserts nothing"]
fn the_figures_of_the_covers() {
    // THE DUST PLAY: one person, a few atoms.
    let mut w = World::new(Faults::NONE);
    let say = |w: &World, what: &str| {
        let m = &w.m.markets[&MK];
        let p = w.position("ann");
        let step = p
            .as_ref()
            .and_then(|p| w.m.s2.margin.steps.get(&(MK, p.token, p.step)));
        println!(
            "dust: {what}: pool {} base, {} quote (price {:.4}); ann owes {} quote atoms, her margin row holds {} base atoms and {} quote atoms, counted collateral {:?}, position {:?}",
            m.x, m.y, m.y as f64 / m.x as f64, w.owed("ann"), w.held("ann", BASE), w.held("ann", QUOTE), step.map(|s| s.locked), p
        );
    };
    w.act("ann", to_margin(BASE, 40)).unwrap();
    let out = w.act("ann", take(1, BUY, 100)).unwrap();
    println!(
        "dust: the purchase of 100 base atoms: {:?}, lent {:?}",
        taken(&out),
        out.more.lent
    );
    say(&w, "after the loan");
    // She pays back all but about a hundred atoms.
    let owes = w.owed("ann");
    w.act("ann", to_margin(QUOTE, owes - 100)).unwrap();
    say(&w, "after paying back");
    // She takes out all the collateral the 1.25 lets her.
    let holds = w.held("ann", BASE);
    let most = largest(holds, |n| {
        n == 0 || w.m.step(w.now, "ann", &to_spot(BASE, n)).is_ok()
    });
    // (Applied with no check after it: the no-default check fails here at once.)
    w.m.apply(w.now, "ann", &to_spot(BASE, most)).unwrap();
    say(&w, &format!("after taking out {most} base atoms"));
    println!(
        "dust: the state check now says: {:?}",
        cover::check_state(&w.m)
    );
    {
        let m = &w.m.markets[&MK];
        let d = w.debt(QUOTE);
        let owed = margin::ceil_atoms(d.sd);
        let paid = m.k.div_ceil((m.y - owed) as u128) as u64 - m.x;
        println!(
            "dust: covering her whole now: {owed} quote atoms cost the pool's price {paid} base atoms (exactly {:.4}), the fee on top {}",
            owed as f64 * m.x as f64 / m.y as f64,
            cover::fee_on(paid, 1_000)
        );
    }
    // The price of the base falls, block after block.
    for block in 1..=40 {
        w.now += 600;
        match w.m.apply(w.now, "cyd", &take(0, SELL, 20_000_000)) {
            Ok(out) => {
                if covers(&out) > 0 {
                    println!("dust: block {block}: covered: {:?}", cover_events(&out));
                    say(&w, "after the cover");
                    break;
                }
            }
            Err(t) => {
                say(&w, &format!("block {block}: the sale is refused: {t}"));
                let m = &w.m.markets[&MK];
                let d = w.debt(QUOTE);
                let owed = margin::ceil_atoms(d.sd);
                let paid = m.k.div_ceil((m.y - owed) as u128) as u64 - m.x;
                let fee = cover::fee_on(paid, 1_000);
                println!(
                    "dust: the whole cover: all debt {} (2^-32 atoms) is {owed} quote atoms; from the pool they cost {paid} base atoms, the fee on top {fee}: {} base atoms against her counted collateral",
                    d.sd,
                    paid + fee
                );
                // Does anybody get through?
                for (who, a) in [
                    ("ann", to_margin(BASE, 1_000)),
                    ("ann", to_margin(QUOTE, 1_000)),
                    ("lp", Action::Two(Action2::Poke { market: MK })),
                    ("cyd", take(0, BUY, 1_000_000)),
                ] {
                    println!(
                        "dust: then {who} {a:?}: {:?}",
                        w.m.step(w.now, who, &a).map(|_| "accepted")
                    );
                }
                break;
            }
        }
    }
}

/// THE COST PLAY: `n` people owe base on one footing; the price rises until their
/// group is due; what the action that makes the cover does, counted from its outcome.
fn cost_of_one_cover(n: usize, whole: bool) {
    let names: Vec<String> = (0..n).map(|i| format!("m{i:04}")).collect();
    let f = if whole {
        Faults::one(Fault::CvAlwaysWhole)
    } else {
        Faults::NONE
    };
    // A pool a thousand times the usual one, so that a thousand least loans move nothing.
    let mut w = World::among(f, X * 1_000, Y * 1_000, (4, 4), &names);
    w.params(|p| p.open_margin_ppm = 1_000_000);
    for who in &names {
        w.m.apply(w.now, who, &to_margin(QUOTE, 120_000)).unwrap();
        w.m.apply(w.now, who, &take(1, SELL, 10_000)).unwrap();
    }
    let groups: Vec<(i32, u32)> =
        w.m.s2
            .margin
            .steps
            .iter()
            .map(|((_, _, step), s)| (*step, s.members))
            .collect();
    // The price rises 3% in one block; the average follows over the next.
    w.m.apply(w.now, "cyd", &take(0, BUY, 15_000_000_000))
        .unwrap();
    for block in 1..=40 {
        w.now += 600;
        let before = w.m.clone();
        let (next, out) =
            w.m.step(w.now, "lp", &Action::Two(Action2::Poke { market: MK }))
                .unwrap();
        w.m = next;
        if covers(&out) == 0 {
            continue;
        }
        let mut sent: std::collections::BTreeMap<&str, usize> = Default::default();
        for t in &out.transfers {
            *sent.entry(t.data.w).or_default() += 1;
        }
        let mut events: std::collections::BTreeMap<u8, usize> = Default::default();
        for e in &out.more.events {
            *events.entry(e.number()).or_default() += 1;
        }
        let (was, is) = (&before.s2.margin, &w.m.s2.margin);
        let positions = was
            .positions
            .iter()
            .filter(|(k, p)| is.positions.get(*k) != Some(*p))
            .count();
        let steps = was
            .steps
            .iter()
            .filter(|(k, p)| is.steps.get(*k) != Some(*p))
            .count();
        let debts = was
            .debts
            .iter()
            .filter(|(k, p)| is.debts.get(*k) != Some(*p))
            .count();
        let rows = before
            .ledger
            .rows
            .keys()
            .filter(|(a, t)| before.ledger.balance(a, *t) != w.m.ledger.balance(a, *t))
            .count();
        let (made, _) = cover_events(&out);
        println!(
            "cost: {n} people, groups (step, members) {groups:?}, {} cover: block {block}: transfers {sent:?}; events of stage 2 by number {events:?}, of stage 1 {}; rows changed: positions {positions}, groups {steps}, debts {debts}, token rows {rows}; the cover {:?}",
            if whole { "WHOLE" } else { "in part" },
            out.events.len(),
            made
        );
        return;
    }
    println!("cost: {n} people: no cover in forty blocks");
}

#[test]
#[ignore = "prints the cost play of part 3; it asserts nothing"]
fn the_cost_of_one_cover() {
    for n in [1, 10, 100, 1_000] {
        cost_of_one_cover(n, false);
        cost_of_one_cover(n, true);
    }
}

// ----- no step is free: the nearest group in use --------------------------------------

/// The figure of the refusal `needs more collateral: N`.
fn needs_more(t: &str) -> Option<u64> {
    t.strip_prefix(text::NEEDS_MORE)?.trim().parse().ok()
}

/// NO STEP IS FREE (the owner, 22 Dec): "He joins the nearest group in use that counts LESS
/// collateral than he has. The extra stays his and is free to take out, and the form shows
/// the forced-cover price he gets before he confirms. Only if he has less than every group
/// in use is he told how much more collateral he needs."
///
/// Ann, Bea and Dan owe the same 10,000,000 base with 900, 1,500 and 2,400 million quote of
/// their own: three groups. Eve brings 2,000 million, between Bea's and Dan's; Fay 300
/// million, under Ann's.
fn joining(f: Faults) -> Play {
    let mut w = World::among(f, X, Y, (4, 4), &["eve".to_string(), "fay".to_string()]);
    let loan = take(1, SELL, 10_000_000);
    for (who, own) in [
        ("ann", 900_000_000u64),
        ("bea", 1_500_000_000),
        ("dan", 2_400_000_000),
    ] {
        w.ok("the play: the groups", who, to_margin(QUOTE, own))?;
        w.ok("the play: the groups", who, loan.clone())?;
        // (Each sale moves the pool; the average follows before the next.)
        w.now += 3_000;
        w.poke("the play: the average follows")?;
    }
    let step = |m: &Model, who: &str| m.s2.margin.positions[&(who.to_string(), MK)].step;
    let members = |m: &Model, at: i32| m.s2.margin.steps[&(MK, BASE, at)].members;
    let (low, mid, high) = (step(&w.m, "ann"), step(&w.m, "bea"), step(&w.m, "dan"));
    // WHILE A STEP IS FREE NOTHING CHANGES: each stands on the ladder's own step for his
    // collateral, and so does Eve, between Bea's and Dan's.
    let label = "while a step is free a borrower is filed by the ladder, on a step of his own";
    check(label, low < mid && mid < high, || {
        format!("Ann, Bea and Dan stand on {low}, {mid} and {high}")
    })?;
    w.ok(
        "the play: eve's collateral",
        "eve",
        to_margin(QUOTE, 2_000_000_000),
    )?;

    let (free, _) =
        w.m.step(w.now, "eve", &loan)
            .map_err(|t| format!("[{label}] her loan was refused: {t}"))?;
    let own = step(&free, "eve");
    check(
        label,
        mid < own && own < high && members(&free, own) == 1,
        || format!("eve stands on step {own}; the groups on {low}, {mid} and {high}"),
    )?;

    // NO STEP IS FREE: three occupied steps are allowed, and three are occupied.
    w.params(|p| p.steps_max = 3);
    // THE DIRECTION OF THE JOIN: the group she joins counts less collateral than she has, so
    // its forced-cover price is reached NO LATER than the price of a step of her own would
    // be (base is owed: of two prices over the market's the lower is reached first). She
    // is covered a little sooner, and never stands past the line of what she really holds.
    let sooner = "joined, she is covered no later than on a step of her own would be";
    let own_line = free.cover_line("eve", MK, w.now);
    let joined =
        w.m.step(w.now, "eve", &loan)
            .ok()
            .and_then(|(next, _)| next.cover_line("eve", MK, w.now));
    let no_later = match (own_line, joined) {
        (Some(o), Some(j)) => {
            j.at.quote as u128 * o.at.base as u128 <= o.at.quote as u128 * j.at.base as u128
        }
        _ => false,
    };
    check(sooner, no_later, || {
        format!("on a step of her own her forced-cover price is {own_line:?}; joined, {joined:?}")
    })?;
    let label = "she joins the nearest group that counts less than she has";
    let shown =
        w.m.cover_line_after(w.now, "eve", MK, &loan)
            .map_err(|t| format!("[{label}] the read before she confirms was refused: {t}"))?;
    let (next, _) =
        w.m.step(w.now, "eve", &loan)
            .map_err(|t| format!("[{label}] her loan was refused: {t}"))?;
    let at = step(&next, "eve");
    check(label, at == mid && members(&next, mid) == 2, || {
        format!("eve stands on step {at}; the groups on {low} (Ann), {mid} (Bea) and {high} (Dan)")
    })?;
    w.ok("eve's loan", "eve", loan.clone())?;
    // THE FORCED-COVER PRICE SHE WAS SHOWN before she confirmed is the one she has, and it
    // is her group's.
    let (has, beas) = (
        w.m.cover_line("eve", MK, w.now),
        w.m.cover_line("bea", MK, w.now),
    );
    check(
        "the forced-cover price she is shown before she confirms is the one she then has",
        has.is_some() && shown == ex_model::cover::LineAfter::Line(has) && has == beas,
        || format!("she was shown {shown:?}; she has {has:?}; Bea, of her group, has {beas:?}"),
    )?;

    // WHAT SHE HOLDS BEYOND HER GROUP'S COUNT is not counted, and leaves when she says so.
    let eve = w.m.s2.margin.positions[&("eve".to_string(), MK)].clone();
    let extra = w.held("eve", QUOTE) - eve.held;
    check(
        "her group's collateral a unit is all that is counted of hers",
        extra > 0
            && margin::counted(eve.units + eve.extra, rung(mid)) == Some(eve.held - eve.allow),
        || {
            format!(
                "her row holds {} and {} of it is counted for {eve:?}",
                w.held("eve", QUOTE),
                eve.held
            )
        },
    )?;
    let label = "what she holds beyond her group's count is free to take out";
    w.ok(label, "eve", to_spot(QUOTE, extra / 2))?;
    w.ok(label, "eve", to_spot(QUOTE, extra - extra / 2))?;
    check(label, step(&w.m, "eve") == mid, || {
        format!(
            "after taking it out eve stands on step {}",
            step(&w.m, "eve")
        )
    })?;

    // ONLY WITH LESS THAN EVERY GROUP COUNTS IS SHE REFUSED, and the refusal says how much
    // more joins the lowest: with that much she stands in Ann's group, with an atom fewer
    // she is told one atom.
    let label = "with less than every group counts she is told how much more she needs";
    w.now += 3_000;
    w.poke("the play: the average follows")?;
    w.ok(
        "the play: fay's collateral",
        "fay",
        to_margin(QUOTE, 300_000_000),
    )?;
    let told = match w.m.step(w.now, "fay", &loan) {
        Err(t) => needs_more(&t).ok_or(format!("[{label}] her loan was refused: {t}"))?,
        Ok(_) => return Err(format!("[{label}] her loan was accepted")),
    };
    let with = |more: u64| -> Result<i32, String> {
        let mut m = w.m.clone();
        m.apply(w.now, "fay", &to_margin(QUOTE, more))?;
        let (next, _) = m.step(w.now, "fay", &loan)?;
        Ok(step(&next, "fay"))
    };
    check(
        label,
        told > 1
            && with(told) == Ok(low)
            && with(told - 1).is_err_and(|t| needs_more(&t) == Some(1)),
        || {
            format!(
                "she is told {told}; with that much more: {:?} (Ann's group is on {low}); with an atom fewer: {:?}",
                with(told),
                with(told - 1)
            )
        },
    )
}

#[test]
fn with_no_step_free_a_borrower_joins_the_nearest_group_that_counts_less_than_he_has() {
    red(
        "joining a group in use",
        joining,
        &[
            (
                Fault::JnAlways,
                "while a step is free a borrower is filed by the ladder, on a step of his own",
            ),
            (
                Fault::JnLowest,
                "she joins the nearest group that counts less than she has",
            ),
            (
                Fault::JnHigher,
                "joined, she is covered no later than on a step of her own would be",
            ),
            (
                Fault::JnQuoteFreeStep,
                "the forced-cover price she is shown before she confirms is the one she then has",
            ),
            (
                Fault::JnExtraLocked,
                "what she holds beyond her group's count is free to take out",
            ),
            (
                Fault::JnFigureOff,
                "with less than every group counts she is told how much more she needs",
            ),
        ],
    );
}
