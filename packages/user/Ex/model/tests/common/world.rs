//! The world of the K2 question and of the adversarial reports: a pool, its
//! people, the moves of the scenarios, and the measures (I8's walk, what an
//! account is worth at the price outside).
#![allow(dead_code)]

use ex_model::check::check_invariants;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, kind, terms};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::{Action2, CoverWorst};
use ex_model::{Address, Ledger, Model, Outcome, Ratio, Token};

pub const BASE: u32 = 1;
pub const QUOTE: u32 = 2;
pub const MK: u32 = 1;
pub const BUY: u8 = 0;
pub const SELL: u8 = 1;
/// MARGIN, BAND, BORROW, COVER, LEND, QUEUE.
pub const PARTS: u32 = 63;
pub const RICH: u64 = 1 << 44;
pub const ANY_SELL: Ratio = Ratio {
    quote: 1,
    base: u64::MAX,
};
pub const PEOPLE: [&str; 12] = [
    "lp", "mm", "len1", "len2", "len3", "ann", "bea", "cyd", "tak", "kee", "mal", "mal2",
];

/// The rules a run is made under: actions-2.md, less what is planted off.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rules {
    pub name: &'static str,
    pub faults: Faults,
    /// The model's switch for run 4's candidate "a cover step has a worst price" (MEASURED,
    /// NOT ADOPTED). `Off` is the contract.
    pub worst: CoverWorst,
}
/// actions-2.md as it stands after run 5's 21:00 decisions: K2, K2a, B (K1 does not pass over
/// the sender's own position), a cover takes the least that leaves the position inside (K3),
/// a taking action's legs end while somebody is outside after K1 (K1a), rule 21 asks the tie.
pub const ADOPTED: Rules = Rules {
    name: "the rules      ",
    faults: Faults::NONE,
    worst: CoverWorst::Off,
};
/// The rules BEFORE run 5's 21:00 decisions, planted: a cover step takes a tenth of the debt,
/// an action's legs go on while somebody is outside, money leaves a margin row whoever is.
pub fn before_2100() -> Rules {
    Rules {
        name: "before 21:00   ",
        faults: Faults::one(Fault::CoverNotToInside)
            .with(Fault::LegsPastBacklog)
            .with(Fault::TakeOutPastBacklog)
            // Points 5 and 6 of the same decisions: no least position, no cover ahead.
            .with(Fault::LeastOff)
            .with(Fault::CoverLeavesDust)
            .with(Fault::NoCoverAhead)
            // And the 22:30 decisions (A, B, C): no K1 after a clock step's interest, the
            // interest in full, a slice down to what is lent.
            .with(Fault::ClockNoCover)
            .with(Fault::InterestBoundOff)
            .with(Fault::SliceIgnoresDebtLimit)
            // And the readings at rule 15 of 19 Dec: nothing sold was `nothing done`.
            .with(Fault::NothingSoldRefused),
        worst: CoverWorst::Off,
    }
}
/// The rules of runs 2 to 4, planted, for the reports of those runs whose subject is a choice
/// the 21:00 decisions closed (a cover step's size, a band of 5% at the default margin, K2 and
/// K2a beside each other): `before_2100` and rule 21 without the tie. Their pins are the pins
/// of their time, to the atom; what the rules do NOW is asserted where `ADOPTED` is named.
pub fn run4() -> Rules {
    Rules {
        name: "run 4's rules  ",
        faults: before_2100()
            .faults
            .with(Fault::CushionNotTied)
            .with(Fault::TieBandOff)
            .with(Fault::TieInterest)
            .with(Fault::LeastUnderFloor),
        worst: CoverWorst::Off,
    }
}
/// The rules of PART ONE of run 5's 21:00 decisions (points 1 to 4), planted: no least
/// position (point 5), no cover before the action that causes it (point 6). For the costs of
/// part two beside part one's.
pub fn part_one() -> Rules {
    Rules {
        name: "21:00 part one ",
        faults: Faults::one(Fault::LeastOff)
            .with(Fault::CoverLeavesDust)
            .with(Fault::LeastUnderFloor)
            .with(Fault::NoCoverAhead)
            // (Part one came before the 22:30 decisions A, B, C.)
            .with(Fault::ClockNoCover)
            .with(Fault::InterestBoundOff)
            .with(Fault::SliceIgnoresDebtLimit)
            .with(Fault::NothingSoldRefused),
        ..ADOPTED
    }
}
/// A set of run 4's rules with more planted off.
fn run4_less(name: &'static str, off: &[Fault]) -> Rules {
    Rules {
        name,
        faults: off.iter().fold(run4().faults, |s, f| s.with(*f)),
        ..run4()
    }
}
/// B planted off (run 3's rules, "A alone"): K1 passes over the sender's own position.
/// (This and the three sets after it stand on `run4`: they are that run's comparisons.)
pub fn a_alone() -> Rules {
    run4_less("B planted off  ", &[Fault::K1PassesOwn])
}
/// A planted off, B stays ("B alone"): K2a not applied.
pub fn b_alone() -> Rules {
    run4_less("K2a planted off", &[Fault::K2aOff])
}
/// K2 alone (run 2's "as written"): K2a and B planted off.
pub fn no_k2a() -> Rules {
    run4_less("K2a, B off     ", &[Fault::K2aOff, Fault::K1PassesOwn])
}
/// None of the three: any trade takes any lend level, K1 passes over the sender's own.
pub fn off() -> Rules {
    run4_less(
        "K2, K2a, B off ",
        &[Fault::K2Off, Fault::K2aOff, Fault::K1PassesOwn],
    )
}
/// The rules as they stand with one fault planted.
pub fn less(name: &'static str, f: Fault) -> Rules {
    Rules {
        name,
        faults: Faults::one(f),
        ..ADOPTED
    }
}

/// A grid price near 1: `m / 1024`.
pub fn px(m: u64) -> Ratio {
    Ratio {
        quote: m,
        base: 1024,
    }
}

pub struct World {
    pub m: Model,
    pub now: u32,
    /// What a base atom is worth outside, as a ratio of quote to base.
    pub outside: (i128, i128),
    /// K6's losses booked by the actions so far, covers made, trades K2 ended.
    pub booked: u64,
    /// C4's bound (the 22:30 decision, B): the interest clock steps did not charge, and
    /// how many of them it bound.
    pub forgone: u64,
    pub bound: u32,
    pub covers: u32,
    pub ended: u32,
    /// The worst `walk_short` seen after any step: (step, what was unpaid);
    /// and the worst seen after a step that left the weakest INSIDE its line.
    pub worst: (usize, u64),
    pub worst_inside: u64,
    /// Takes that took from a lendable level and left the weakest outside its line.
    pub unprotected: u32,
    pub steps: usize,
    /// With a planted fault the checks of the steps are not run (it breaks them by intent).
    pub checked: bool,
    /// `liquidate_all` is not run after every step (the long streams of `what_k2a_costs_a_taker`).
    pub quick: bool,
    /// I16, no default (run 5): the steps after which it did not hold, and the first of them.
    pub defaults: u32,
    pub first_default: Option<(usize, u32, String)>,
    /// Run 5, after the coordinator's 21:00 decisions: a world under the rules as they stand
    /// (no fault planted, no candidate switched on) is HELD to "no default": a step after
    /// which I16 does not hold, or in which K6 books a loss, panics. A world that is not held
    /// says why where it sets this to `false` (a state set by hand past rule 21's tie; a case
    /// that waits for the 21:00 decision's points 5 and 6) and pins what it shows instead.
    pub held: bool,
    /// What a stream says of itself in a failure of the two (its seed).
    pub tag: String,
    /// The leavers' waits in this world (R1): `check2::Leavers`.
    pub leavers: ex_model::check2::Leavers,
}

/// `EX_I16=1`: a measuring aid (run 5). Every world that ends having broken "no default" (I16)
/// after a step, or with a loss booked by K6, says so on stderr: one line a world.
impl Drop for World {
    fn drop(&mut self) {
        if std::env::var_os("EX_I16").is_some() && (self.defaults > 0 || self.booked > 0) {
            eprintln!(
                "I16-world: faults {}, {} steps, broke I16 after {} of them, K6 booked {}; first: {}",
                if self.m.faults == Faults::NONE { "none" } else { "planted" },
                self.steps,
                self.defaults,
                self.booked,
                self.first_default.as_ref().map_or(String::new(), |f| format!("step {} at {}: {}", f.0, f.1, f.2.chars().take(90).collect::<String>()))
            );
        }
    }
}

impl World {
    /// A pool of `x` base and `y` quote at `fee` ppm, every part open.
    pub fn new(rules: Rules, x: u64, y: u64, fee: u32) -> World {
        let faults = rules.faults;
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
            for who in PEOPLE {
                ledger.fund(&Address::spot(who), id, RICH, terms::SPOT);
            }
        }
        let mut m = Model::new(ledger);
        m.faults = faults;
        m.s2.cover_worst = rules.worst;
        // The parts 2c, 2d and what a trade needs of 2e, for this question only.
        m.s2.built = PARTS;
        m.apply(
            1,
            "lp",
            &Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: x,
                quote_amount: y,
                fee_ppm: fee,
            },
        )
        .expect("the market");
        m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: PARTS }))
            .expect("the parts");
        let mut w = World {
            m,
            now: 1,
            outside: (y as i128, x as i128),
            booked: 0,
            forgone: 0,
            bound: 0,
            covers: 0,
            ended: 0,
            worst: (0, 0),
            worst_inside: 0,
            unprotected: 0,
            steps: 0,
            checked: faults == Faults::NONE,
            quick: false,
            defaults: 0,
            first_default: None,
            held: faults == Faults::NONE && rules.worst == CoverWorst::Off,
            tag: String::new(),
            leavers: Default::default(),
        };
        for who in PEOPLE {
            for token in [BASE, QUOTE] {
                w.ok(who, Action::Two(Action2::OpenMargin { market: MK, token }));
            }
        }
        w
    }

    pub fn act(&mut self, who: &str, a: Action) -> Result<Outcome, String> {
        let (next, out) = self.m.step(self.now, who, &a)?;
        // A fill the sender was paid out of a level that was lendable.
        let lendable = out.transfers.iter().any(|t| {
            t.data.w == "fill"
                && t.from.kind == kind::LEVEL
                && self
                    .m
                    .s2
                    .lend
                    .keys()
                    .any(|(key, _)| Address::level(key.0, key.1, key.2) == t.from)
        });
        if self.checked {
            check_invariants(&self.m, who, &a, &next, &out).unwrap_or_else(|t| {
                panic!("step {} ({who} {a:?}): {t}\n{}", self.steps, lines(&next))
            });
        }
        self.m = next;
        self.steps += 1;
        self.leavers.after(&self.m, self.now);
        self.booked += out.more.losses.iter().map(|l| l.2).sum::<u64>();
        self.forgone += out.more.forgone.iter().map(|f| f.2).sum::<u64>();
        self.bound += !out.more.forgone.is_empty() as u32;
        if let Err(t) = ex_model::check2::no_default(&self.m) {
            assert!(
                !self.held,
                "{}step {} at {} ({who} {a:?}): {t}\n{}",
                self.tag,
                self.steps,
                self.now,
                lines(&self.m)
            );
            self.defaults += 1;
            self.first_default.get_or_insert((self.steps, self.now, t));
        }
        // I16 AT THE POOL AS IT STANDS (run 5, the coordinator's word on rule 15, thing 3):
        // beside I16, in every world that is held.
        if self.held {
            if let Err(t) = ex_model::check2::no_default_at(&self.m, true) {
                panic!(
                    "{}step {} at {} ({who} {a:?}): {t}\n{}",
                    self.tag,
                    self.steps,
                    self.now,
                    lines(&self.m)
                );
            }
        }
        assert!(
            !self.held || out.more.losses.is_empty(),
            "{}step {} at {} ({who} {a:?}): K6 booked {:?}",
            self.tag,
            self.steps,
            self.now,
            out.more.losses
        );
        self.covers += out.more.covers.len() as u32;
        self.ended += out.more.take.is_some_and(|t| t.stopped == 2) as u32;
        let short = if self.quick { 0 } else { self.short() };
        if short > self.worst.1 {
            self.worst = (self.steps, short);
        }
        let inside = [0, 1].iter().all(|t| {
            self.m
                .s2
                .weakest(MK, *t, None)
                .is_none_or(|(_, p)| self.m.inside_position(MK, p))
        });
        if inside {
            self.worst_inside = self.worst_inside.max(short);
        } else if lendable {
            self.unprotected += 1;
        }
        Ok(out)
    }

    pub fn ok(&mut self, who: &str, a: Action) -> Outcome {
        self.act(who, a.clone())
            .unwrap_or_else(|t| panic!("step {} ({who} {a:?}) was refused: {t}", self.steps))
    }

    pub fn wait(&mut self, secs: u32) {
        self.now += secs;
    }

    /// I8's second half now: what covering everything whole would leave unpaid.
    pub fn short(&self) -> u64 {
        self.m
            .liquidate_all()
            .iter()
            .map(|s| (s.loss + s.stuck).saturating_sub(s.positions as u64))
            .sum()
    }

    pub fn value(&self, base: i128, quote: i128) -> i128 {
        base * self.outside.0 / self.outside.1 + quote
    }

    /// What the pool's shares are worth: reserves (what is lent is owed to
    /// it) and pots.
    pub fn equity(&self) -> i128 {
        let mk = &self.m.markets[&MK];
        self.value(mk.x as i128 + mk.fx as i128, mk.y as i128 + mk.fy as i128)
    }

    /// Everything an account has at the exchange, less what it owes, at the price outside.
    pub fn worth(&self, who: &str) -> i128 {
        let m = &self.m;
        let row = |a: Address, token| m.ledger.balance(&a, token) as i128;
        let mut base = row(Address::spot(who), BASE) + row(Address::margin(who, MK), BASE);
        let mut quote = row(Address::spot(who), QUOTE) + row(Address::margin(who, MK), QUOTE);
        if let Some(p) = m.s2.positions.get(&(who.to_string(), MK)) {
            base -= m.debt(MK, 0, p.ds[0]) as i128;
            quote -= m.debt(MK, 1, p.ds[1]) as i128;
        }
        for (id, o) in &m.orders {
            if o.owner == who {
                let (left, earned) = m.order_figures(*id).expect("the order");
                let earned = earned.unwrap_or(0) as i128;
                if o.side == BUY {
                    quote += left as i128;
                    base += earned;
                } else {
                    base += left as i128;
                    quote += earned;
                }
            }
        }
        let mk = &m.markets[&MK];
        let shares = row(Address::spot(who), mk.share_token);
        self.value(base, quote) + shares * self.equity() / mk.t as i128
    }

    pub fn position(&self, who: &str) -> (u64, u64) {
        self.m
            .s2
            .positions
            .get(&(who.to_string(), MK))
            .map_or((0, 0), |p| (p.held[0], self.m.debt(MK, 1, p.ds[1])))
    }

    // ----- the moves of the scenarios ---------------------------------------

    /// A long: `collateral` base into the margin account, `buy` base bought
    /// with borrowed quote from the asks at 1.
    pub fn long(&mut self, who: &str, collateral: u64, buy: u64) {
        self.ok(
            who,
            Action::ToMargin {
                market: MK,
                token: BASE,
                amount: collateral,
            },
        );
        let out = self.ok(
            who,
            Action::Take {
                market: MK,
                mode: 1,
                side: BUY,
                amount: buy,
                worst_price: px(1025),
                at_least: buy,
            },
        );
        assert!(
            out.more.take.is_some_and(|t| t.borrowed > 0),
            "{who} borrowed nothing"
        );
    }

    /// A short, the mirror: `collateral` quote into the margin account,
    /// `sell` borrowed base sold into the bids at 1.
    pub fn short_of(&mut self, who: &str, collateral: u64, sell: u64) {
        self.ok(
            who,
            Action::ToMargin {
                market: MK,
                token: QUOTE,
                amount: collateral,
            },
        );
        let out = self.ok(
            who,
            Action::Take {
                market: MK,
                mode: 1,
                side: SELL,
                amount: sell,
                worst_price: px(1023),
                at_least: sell,
            },
        );
        assert!(
            out.more.take.is_some_and(|t| t.borrowed > 0),
            "{who} borrowed nothing"
        );
    }

    /// The most collateral `who` may take back to spot now, less `keep`
    /// ppm of what stays: by trying (the model answers a copy).
    pub fn withdraw_to_the_line(&mut self, who: &str, keep_ppm: u64) -> u64 {
        // A long's collateral is base, a short's quote.
        let p = self
            .m
            .s2
            .positions
            .get(&(who.to_string(), MK))
            .cloned()
            .unwrap_or_default();
        let (token, held) = if p.ds[0] > 0 {
            (QUOTE, p.held[1])
        } else {
            (BASE, p.held[0])
        };
        let (mut lo, mut hi) = (0u64, held);
        while lo < hi {
            let mid = lo + (hi - lo + 1) / 2;
            if self
                .m
                .step(
                    self.now,
                    who,
                    &Action::ToSpot {
                        market: MK,
                        token,
                        amount: mid,
                    },
                )
                .is_ok()
            {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let amount = lo.saturating_sub(((held - lo) as u128 * keep_ppm as u128 / 1_000_000) as u64);
        if amount > 0 {
            self.ok(
                who,
                Action::ToSpot {
                    market: MK,
                    token,
                    amount,
                },
            );
        }
        amount
    }

    /// A lendable ask of `base` at `m / 512` (over the price). Answers the order.
    pub fn lend_ask(&mut self, who: &str, m: u64, base: u64) -> u64 {
        match self
            .ok(
                who,
                Action::PlaceLimit(OrderInput {
                    market: MK,
                    mode: 0,
                    side: SELL,
                    amount: base,
                    limit: Ratio {
                        quote: m,
                        base: 512,
                    },
                    kind: 2,
                }),
            )
            .result
        {
            Answer::Place(p) => p.order,
            other => panic!("{other:?}"),
        }
    }

    pub fn buy(&mut self, who: &str, amount: u64) -> (u64, u64, u8) {
        match self.act(
            who,
            Action::Take {
                market: MK,
                mode: 0,
                side: BUY,
                amount,
                worst_price: Ratio {
                    quote: u64::MAX,
                    base: 1,
                },
                at_least: 0,
            },
        ) {
            Ok(out) => match out.result {
                Answer::Take(t) => (t.base, t.quote, out.more.take.map_or(0, |t| t.stopped)),
                other => panic!("{other:?}"),
            },
            Err(_) => (0, 0, 9),
        }
    }

    /// A lendable bid for `quote` at `m / 1024`. Answers the order.
    pub fn lend_bid(&mut self, who: &str, m: u64, quote: u64) -> u64 {
        let amount = (quote as u128 * 1024 / m as u128) as u64;
        match self
            .ok(
                who,
                Action::PlaceLimit(OrderInput {
                    market: MK,
                    mode: 0,
                    side: BUY,
                    amount,
                    limit: px(m),
                    kind: 2,
                }),
            )
            .result
        {
            Answer::Place(p) => p.order,
            other => panic!("{other:?}"),
        }
    }

    pub fn sell(&mut self, who: &str, amount: u64) -> (u64, u64, u8) {
        match self.act(
            who,
            Action::Take {
                market: MK,
                mode: 0,
                side: SELL,
                amount,
                worst_price: ANY_SELL,
                at_least: 0,
            },
        ) {
            Ok(out) => match out.result {
                Answer::Take(t) => (t.base, t.quote, out.more.take.map_or(0, |t| t.stopped)),
                other => panic!("{other:?}"),
            },
            Err(_) => (0, 0, 9),
        }
    }

    /// Rule 14 until nothing is left to cover. Answers the steps made.
    pub fn cover_all(&mut self, who: &str) -> u32 {
        let mut n = 0;
        while let Ok(out) = self.act(who, Action::Two(Action2::Cover { market: MK, max: 8 })) {
            n += out.more.covers.len() as u32;
            if n > 2_000 {
                panic!("covers without end");
            }
        }
        n
    }

    /// One trade of `who` toward the price outside, as far as the band
    /// lets it in this block. Answers whether anything traded.
    pub fn toward_outside(&mut self, who: &str) -> bool {
        let mk = &self.m.markets[&MK];
        // Under the price outside: buy base; over it: sell.
        let cheap = (mk.y as i128) * self.outside.1 < (mk.x as i128) * self.outside.0;
        let limit = Ratio {
            quote: self.outside.0 as u64,
            base: self.outside.1 as u64,
        };
        self.act(
            who,
            Action::Take {
                market: MK,
                mode: 0,
                side: if cheap { BUY } else { SELL },
                amount: mk.x,
                worst_price: limit,
                at_least: 0,
            },
        )
        .is_ok()
    }

    /// The pool is traded back to the price outside by `who` (an
    /// arbitrageur, or the attacker when nobody else trades), a block at a
    /// time as far as the band lets it.
    pub fn back_to_outside(&mut self, who: &str) {
        for _ in 0..400 {
            if !self.toward_outside(who) {
                break;
            }
            self.wait(600);
        }
    }
}

/// Every position owing quote as M3 reads it (for a failure's message).
pub fn lines(m: &Model) -> String {
    let line = m.line(MK, 1);
    let walk = m.walk_w(MK, 1);
    let mut out = format!(
        "line: RR {} SD {} FF {}; W: {:?}; pool {:?}\n",
        line.rr,
        line.sd,
        line.ff,
        walk.iter()
            .map(|(k, _, size)| (ex_model::Price::from_rank(k.2), *size))
            .collect::<Vec<_>>(),
        (m.markets[&MK].x, m.markets[&MK].y)
    );
    for ((who, _), p) in &m.s2.positions {
        if p.ds[1] == 0 {
            continue;
        }
        let (c, d) = (p.held[0], m.debt(MK, 1, p.ds[1]));
        let b: u128 = walk
            .iter()
            .filter(|(k, _, _)| line.reaches(c, d, ex_model::Price::from_rank(k.2)))
            .map(|x| x.2 as u128)
            .sum();
        out += &format!(
            "  {who}: C {c} D {d} shares {} B {b} inside {}\n",
            p.ds[1],
            m.inside_position(MK, p)
        );
    }
    out
}
