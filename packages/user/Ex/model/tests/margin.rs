//! Margin, part 2 (src/margin.rs): positions on the tested ladder, interest
//! by the second, the rate. Each play is run clean and then once for every
//! fault planted in the model that it names, and the named check must be
//! the one that turns red.

use ex_model::check::check_invariants;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::margin::{self, text, Pool, Position};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::Action2;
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
            for who in ["lp", "ann", "bea", "cyd", "dan"] {
                let funds = if who == "lp" {
                    x.max(y).max(RICH)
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

    fn position(&self, who: &str) -> Option<&Position> {
        self.m.s2.margin.positions.get(&(who.to_string(), MK))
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
    w.no(
        "the cap on occupied steps",
        "dan",
        take(1, SELL, 10_000_000),
        text::STEPS_MAX,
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

fn a_cover_is_due(f: Faults) -> Play {
    let mut w = World::new(f);
    // With no 1.25 the opening test is the line itself, at the pool before the trade.
    w.params(|p| p.open_margin_ppm = 1_000_000);
    let (base, quote, fee) = w.dry(SELL, 10_000_000);
    let (_, enough) = least_collateral(&w, base + fee, quote);
    w.act("ann", to_margin(QUOTE, enough))?;
    w.act("ann", take(1, SELL, 10_000_000))?;
    // The pool's price leaves the average in the same second: no cover is due for that.
    w.ok(
        "a trade makes no cover due by moving the pool",
        "cyd",
        take(0, BUY, 21_500_000),
    )?;
    // The average follows over the next blocks: then one is, and the stream fails there.
    let mut due = false;
    for _ in 0..20 {
        w.now += 600;
        match w.act("cyd", take(0, BUY, 5_000_000)) {
            Err(t) if t == text::COVER_DUE => {
                due = true;
                break;
            }
            Err(t) if t.starts_with('[') => return Err(t),
            _ => {}
        }
    }
    check("a cover that is due is said", due, || {
        "the price rose for twenty blocks over a position at its line and nothing was said".into()
    })
}

#[test]
fn a_cover_that_is_due_fails_the_stream() {
    red(
        "a cover is due",
        a_cover_is_due,
        &[
            (
                Fault::MgLineAtSpot,
                "a trade makes no cover due by moving the pool",
            ),
            (Fault::MgCoverSilent, "a cover that is due is said"),
        ],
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
