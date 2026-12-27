//! THE ROUNDING ALLOWANCE (22 Dec).
//!
//! A cover buys whole atoms and pays whole atoms: the debt is rounded up to an atom, and the
//! purchase, the fee and a group's share of a batch each round up an atom. A position whose
//! collateral is a few atoms can then cost its cover an atom or two more than it holds,
//! though every test of "enough collateral" passed. THE ALLOWANCE: those tests count
//! `roundingAtoms` atoms of collateral FEWER than the margin row holds and `roundingDebt`
//! atoms of debt MORE than is owed; the atoms stay locked in the borrower's own row and a
//! cover may spend them.
//!
//! What is here: A SEARCH FOR A COUNTER-EXAMPLE. A borrower borrows, pays back all but a few
//! atoms and takes his collateral out to the last atom the rules let go; then the price
//! moves against him, up to his line and past it. After every action the state is held to
//! every invariant, NO DEFAULT among them (were every position covered whole now, each
//! step's collateral pays its own cover in full), and no action may end in an alarm. Both
//! tokens owed; pools where an atom of the one token is worth 150, 1 and 1/150 of the
//! other's; alone, beside a large position and beside another small one.
//!
//! Held, each with what turns it red:
//! - with the allowance at its defaults no play of the search is a counter-example (three
//!   planted faults: the atoms not counted, the debt's atom not counted, the atoms counted
//!   and not locked);
//! - with no allowance the search finds one, the case of the brief among them; with the
//!   atoms alone it finds one where an atom of the token owed is worth many of the
//!   collateral, and with the debt's atom alone where it is worth few: the least figures
//!   the search leaves standing are the pair `LEAST`.

use ex_model::check::check_invariants;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::margin::owed;
use ex_model::model::Action;
use ex_model::stage2::Action2;
use ex_model::{Address, Ledger, Model, Ratio, Token};

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;

/// Who else owes the same token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Other {
    Nobody,
    /// A loan of 20,000 atoms, kept whole: a cover of all is a batch of a large step and
    /// a small one.
    Large,
    /// A second borrower who leaves this many atoms owed and one atom of collateral more
    /// than he must: a batch of two small steps.
    Small(u64),
}

/// One play of the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Case {
    /// The pool: base, quote.
    pool: (u64, u64),
    /// The token he borrows: the quote (he buys base with it) or the base (he sells it).
    quote_owed: bool,
    /// About the atoms he borrows; the atoms he leaves owed; the seconds between his
    /// actions.
    borrow: u64,
    left: u64,
    wait: u32,
    other: Other,
    /// How many times the price then moves against him by 4% (the average follows each).
    moves: u8,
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

/// A play as it runs. `found`: THE COUNTER-EXAMPLE, an action the model accepted that left
/// a state which does not hold, or an action that ended in an alarm.
struct Game {
    m: Model,
    now: u32,
    case: Case,
    found: Option<String>,
}

impl Game {
    /// Two tokens of 4 decimals; everybody is rich.
    fn new(f: Faults, c: &Case) -> Game {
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
            for who in ["lp", "ann", "bob", "cyd"] {
                ledger.fund(&Address::spot(who), id, 1 << 58, terms::SPOT);
            }
        }
        let mut m = Model::new(ledger);
        m.faults = f;
        Game {
            m,
            now: 1,
            case: *c,
            found: None,
        }
    }

    /// `Ok(false)`: the counter-example is found, the play ends. `Err`: the play itself
    /// could not be made (an action it needs was refused).
    fn go(&mut self, who: &str, a: Action) -> Result<bool, String> {
        match self.m.step(self.now, who, &a) {
            Err(t) if t.starts_with("fault:") => {
                self.found = Some(format!("{who} {a:?} ended in an alarm: {t}"));
                Ok(false)
            }
            Err(t) => Err(format!("{who} {a:?} was refused: {t}")),
            Ok((next, out)) => {
                let held = check_invariants(&self.m, who, &a, &next, &out);
                self.m = next;
                match held {
                    Ok(()) => Ok(true),
                    Err(t) => {
                        self.found = Some(format!("after {who} {a:?}: {t}"));
                        Ok(false)
                    }
                }
            }
        }
    }

    /// The token owed, the collateral, the side of the borrower's own trade.
    fn tokens(&self) -> (u32, u32, u8) {
        if self.case.quote_owed {
            (QUOTE, BASE, BUY)
        } else {
            (BASE, QUOTE, SELL)
        }
    }

    /// What `n` atoms of the token owed are worth in the collateral at the pool's first
    /// price, rounded up.
    fn worth(&self, n: u64) -> u64 {
        let (x, y) = (self.case.pool.0 as u128, self.case.pool.1 as u128);
        let v = if self.case.quote_owed {
            (n as u128 * x).div_ceil(y)
        } else {
            (n as u128 * y).div_ceil(x)
        };
        v as u64
    }

    /// A take names base atoms: what borrows about `n` atoms of the token owed.
    fn trade(&self, n: u64) -> u64 {
        if self.case.quote_owed {
            self.worth(n)
        } else {
            n
        }
    }

    /// `who` borrows about `borrow`, pays back all but `left` atoms and takes his
    /// collateral out to the last atom the rules let go, less `more`.
    fn borrower(&mut self, who: &str, borrow: u64, left: u64, more: u64) -> Result<bool, String> {
        let (td, tc, side) = self.tokens();
        let puts = Action::ToMargin {
            market: MK,
            token: tc,
            amount: self.worth(borrow) * 8 + 100,
        };
        if !self.go(who, puts)? || !self.go(who, take(1, side, self.trade(borrow)))? {
            return Ok(false);
        }
        self.now += self.case.wait;
        let p = self
            .m
            .position(who, MK)
            .ok_or(format!("{who} borrowed and has no position"))?;
        let debt = &self.m.s2.margin.debts[&(MK, td)];
        let owes = owed(p.units, debt.sd, debt.shares);
        if owes > left {
            let pays = Action::ToMargin {
                market: MK,
                token: td,
                amount: owes - left,
            };
            if !self.go(who, pays)? {
                return Ok(false);
            }
        }
        self.now += self.case.wait;
        let has = self.m.ledger.balance(&Address::margin(who, MK), tc);
        let out = |amount: u64| Action::ToSpot {
            market: MK,
            token: tc,
            amount,
        };
        let (mut lo, mut hi) = (0u64, has);
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if self.m.step(self.now, who, &out(mid)).is_ok() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        if lo > more {
            return self.go(who, out(lo - more));
        }
        Ok(true)
    }
}

fn market(pool: (u64, u64)) -> Action {
    Action::CreateMarket {
        base: BASE,
        quote: QUOTE,
        base_amount: pool.0,
        quote_amount: pool.1,
        fee_ppm: 1_000,
        base_name: String::new(),
        quote_name: String::new(),
    }
}

/// THE PLAY. `Ok(None)`: every state it passed held. `Ok(Some(why))`: a counter-example.
fn play(f: Faults, allowance: Option<(u32, u32)>, c: &Case) -> Result<Option<String>, String> {
    let mut g = Game::new(f, c);
    macro_rules! go {
        ($step:expr) => {
            if !$step? {
                return Ok(g.found);
            }
        };
    }
    go!(g.go("ex", Action::Two(Action2::SetOpen { bits: 35 })));
    go!(g.go("lp", market(c.pool)));
    if let Some((atoms, debt)) = allowance {
        let mut params = g.m.s2.markets[&MK].params;
        (params.cover.rounding_atoms, params.cover.rounding_debt) = (atoms, debt);
        go!(g.go("ex", Action::Two(Action2::SetParams { market: MK, params })));
    }
    let (_, tc, side) = g.tokens();
    match c.other {
        Other::Nobody => {}
        Other::Large => {
            let puts = Action::ToMargin {
                market: MK,
                token: tc,
                amount: g.worth(20_000) * 3 + 10,
            };
            go!(g.go("bob", puts));
            go!(g.go("bob", take(1, side, g.trade(20_000))));
        }
        Other::Small(left) => go!(g.borrower("bob", 12_000, left, 1)),
    }
    go!(g.borrower("ann", c.borrow, c.left, 0));
    // The price moves against the borrowers, 4% at a time, and the average follows.
    for _ in 0..c.moves {
        let x = g.m.markets[&MK].x as u128;
        let (side, amount) = if c.quote_owed {
            (SELL, x * 198 / 10_000)
        } else {
            (BUY, x * 194 / 10_000)
        };
        go!(g.go("cyd", take(0, side, amount as u64)));
        g.now += 3_000;
        go!(g.go("lp", Action::Two(Action2::Poke { market: MK })));
    }
    g.now += c.wait;
    go!(g.go("lp", Action::Two(Action2::Poke { market: MK })));
    Ok(g.found)
}

/// What buying 100 base atoms on margin borrows in the first pool, with no quote of his own.
fn brief_loan() -> u64 {
    let c = Case {
        pool: POOLS[0],
        quote_owed: true,
        borrow: 15_000,
        left: u64::MAX,
        wait: 0,
        other: Other::Nobody,
        moves: 0,
    };
    let mut g = Game::new(Faults::NONE, &c);
    for (who, a) in [
        ("ex", Action::Two(Action2::SetOpen { bits: 35 })),
        ("lp", market(c.pool)),
        (
            "ann",
            Action::ToMargin {
                market: MK,
                token: BASE,
                amount: 900,
            },
        ),
        ("ann", take(1, BUY, 100)),
    ] {
        assert_eq!(g.go(who, a), Ok(true));
    }
    g.m.position("ann", MK).expect("she owes").principal
}

/// A pool where a base atom is worth 150 quote atoms, one where it is worth one, and one
/// where it is worth a 150th.
const POOLS: [(u64, u64); 3] = [
    (1_000_000_000, 150_000_000_000),
    (30_000_000_000, 30_000_000_000),
    (150_000_000_000, 1_000_000_000),
];

/// The cases the search plays in one pool.
fn cases(pool: (u64, u64)) -> Vec<Case> {
    let mut all = vec![];
    for quote_owed in [true, false] {
        for borrow in [10_000u64] {
            for left in [1u64, 2, 5, 17, 50, 101, 150, 151, 300, 1_000] {
                for wait in [0u32, 86_400] {
                    for other in [Other::Nobody, Other::Large, Other::Small(16)] {
                        for moves in [0u8, 5, 6] {
                            all.push(Case {
                                pool,
                                quote_owed,
                                borrow,
                                left,
                                wait,
                                other,
                                moves,
                            });
                        }
                    }
                }
            }
        }
    }
    all
}

/// The first counter-example among `cases`, with its case.
fn first(f: Faults, allowance: Option<(u32, u32)>, cases: &[Case]) -> Option<(Case, String)> {
    for c in cases {
        match play(f, allowance, c) {
            Ok(None) => {}
            Ok(Some(why)) => return Some((*c, why)),
            Err(t) => panic!("the play {c:?} could not be made: {t}"),
        }
    }
    None
}

/// THE LEAST ALLOWANCE THE SEARCH LEAVES STANDING: atoms of collateral, atoms of debt.
const LEAST: (u32, u32) = (2, 1);

/// With the allowance at its defaults no play in `pool` is a counter-example; with each
/// planted fault one is.
fn the_defaults_hold(pool: (u64, u64)) {
    let all = cases(pool);
    if let Some((c, why)) = first(Faults::NONE, None, &all) {
        panic!("the allowance at its defaults, and a position its cover cannot pay: {c:?}: {why}");
    }
    for fault in [
        Fault::RaAtomsNotCounted,
        Fault::RaDebtNotCounted,
        Fault::RaNotLocked,
    ] {
        // (The debt's atom matters where an atom of the token owed is worth many of the
        // collateral: every pool here has such a side but the even one.)
        if fault == Fault::RaDebtNotCounted && pool.0 == pool.1 {
            continue;
        }
        assert!(
            first(Faults::one(fault), None, &all).is_some(),
            "{fault:?} is planted and the search finds no position its cover cannot pay"
        );
    }
}

#[test]
fn with_the_allowance_no_play_leaves_a_position_its_cover_cannot_pay_base_dear() {
    the_defaults_hold(POOLS[0]);
}

#[test]
fn with_the_allowance_no_play_leaves_a_position_its_cover_cannot_pay_even() {
    the_defaults_hold(POOLS[1]);
}

#[test]
fn with_the_allowance_no_play_leaves_a_position_its_cover_cannot_pay_quote_dear() {
    the_defaults_hold(POOLS[2]);
}

/// THE CASE OF THE BRIEF, and what each half of the allowance is for.
#[test]
fn without_the_allowance_the_search_finds_a_position_its_cover_cannot_pay() {
    // He buys 100 base atoms with 15,017 quote atoms he borrows, pays back all but 101 and
    // takes his base out to the last atom, which is worth 150 quote atoms.
    let brief = Case {
        pool: POOLS[0],
        quote_owed: true,
        borrow: 15_000,
        left: 101,
        wait: 0,
        other: Other::Nobody,
        moves: 0,
    };
    let why = play(Faults::NONE, Some((0, 0)), &brief)
        .expect("the play")
        .expect("no allowance, and the case of the brief holds");
    assert!(
        why.contains("no default") && why.contains("cover short"),
        "the case of the brief fails otherwise than by a cover that is short: {why}"
    );
    // (The loan is the brief's: he owes 101 of the 15,017 he borrowed.)
    assert_eq!(brief_loan(), 15_017, "the brief's loan");
    // With the allowance the same play holds.
    assert_eq!(play(Faults::NONE, None, &brief), Ok(None));

    // THE ATOMS ALONE DO NOT DO: where an atom of the token owed is worth many of the
    // collateral, the atom the cover's purchase rounds the debt up by costs more than any
    // few atoms kept aside. THE DEBT'S ATOM ALONE DOES NOT DO where it is worth few.
    for pool in [POOLS[0], POOLS[2]] {
        let all = cases(pool);
        for (allowance, what) in [
            ((0, 0), "no allowance"),
            ((3, 0), "three atoms of collateral and no atom of debt"),
            ((0, 1), "an atom of debt and no atom of collateral"),
        ] {
            assert!(
                first(Faults::NONE, Some(allowance), &all).is_some(),
                "{what} in the pool {pool:?}, and the search finds no position its cover cannot pay"
            );
        }
    }
    // ONE ATOM OF COLLATERAL UNDER THE LEAST: two small steps covered as one purchase, at
    // their line, and one of them is an atom short (its share of the purchase and of the
    // fee each round up).
    let under = (LEAST.0 - 1, LEAST.1);
    let (c, _) = first(Faults::NONE, Some(under), &cases(POOLS[0]))
        .expect("an atom of collateral under the least, and the search finds nothing");
    assert!(
        matches!(c.other, Other::Small(_)) && c.moves > 0,
        "under the least the first find is not the batch of two small steps at the line: {c:?}"
    );
}

/// THE LEAST: with `LEAST` no play of the search is a counter-example.
#[test]
fn the_least_allowance_the_search_leaves_standing_holds_in_every_play() {
    for pool in POOLS {
        if let Some((c, why)) = first(Faults::NONE, Some(LEAST), &cases(pool)) {
            panic!("the allowance {LEAST:?}, and a position its cover cannot pay: {c:?}: {why}");
        }
    }
}

#[test]
#[ignore = "prints what the search finds at each allowance; holds nothing"]
fn what_the_search_finds_at_each_allowance() {
    for allowance in [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 0),
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 1),
    ] {
        for pool in POOLS {
            for quote_owed in [true, false] {
                let (mut n, mut all, mut one) = (0, 0, String::new());
                for c in cases(pool).iter().filter(|c| c.quote_owed == quote_owed) {
                    all += 1;
                    if let Some(why) = play(Faults::NONE, Some(allowance), c).expect("the play") {
                        if n == 0 {
                            one = format!("{c:?}: {why}");
                        }
                        n += 1;
                    }
                }
                println!(
                    "allowance {allowance:?} pool {pool:?} quote owed {quote_owed}: {n} of {all} plays; first: {one}"
                );
            }
        }
    }
}
