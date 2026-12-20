//! Stage 2 (2a to 2d, 2f): deterministic streams of random actions over three
//! markets, six accounts and a stranger, with the clock moving in gaps of
//! none (the same block) to a year. After EVERY accepted action: every
//! invariant (I1' to I15 as far as this build has them), and the two
//! pictures of live.md and live-2.md against a fresh read. The seed and the
//! flavour are the whole input.
//!
//! Flavours (what the stream does most): 0 everything; 1 deposits by the
//! owner and by strangers and moves either way; 2 takes to the band's
//! edge, with the operator changing the parameters; 3 exits racing entries;
//! 4 the set-up package A2 reported against rule 18's first text: a request
//! to leave, an entry of what waits less a share (4n nets it), joiners, and
//! the operator moving `exit_generations_max`. 5 borrowing, covers and
//! repayments (BORROW and COVER open). 6 (19 Dec) flavour 5's mix on the
//! fixture with the grown coarse rows (`start_as(.., true)`), mostly in
//! markets 2 and 3, its borrowing draws of one to a few least positions;
//! its own seeds, so every pinned seed of flavours 0 to 5 is as it was.
//!
//! Beside the invariants, every stream keeps a SHADOW of each EXIT row from
//! the outcomes alone (the slices an action ran, the transfers it sent):
//! what the slices put aside for the row's stake, what it was paid. Rule
//! 18's three promises are checked on it after every step (`promises`).

#[path = "common/picture.rs"]
mod picture;
#[path = "common/picture2.rs"]
mod picture2;
use ex_model::check::{check_invariants, check_state};
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::math::mul_div_floor;
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::Action2;
use ex_model::wide::{w, W};
use ex_model::{Address, Ledger, Model, Outcome, Pair, Ratio, Token};
use picture::Picture;
use picture2::Picture2;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len() as u64) as usize]
    }
    fn amount(&mut self, usual: u64) -> u64 {
        match self.below(20) {
            0 => 0,
            1 => 1,
            2 => usual * 1000,
            3..=6 => 1 + self.below(40),
            _ => 1 + self.below(usual),
        }
    }
    /// One of `kinds.len()` kinds, by weight.
    fn weighted(&mut self, weights: &[u64]) -> usize {
        let mut roll = self.below(weights.iter().sum());
        for (i, w) in weights.iter().enumerate() {
            if roll < *w {
                return i;
            }
            roll -= w;
        }
        unreachable!()
    }
}

const PEOPLE: [&str; 6] = ["alice", "bob", "carol", "dave", "erin", "frank"];

thread_local! {
    /// THE LEAVER'S-WAIT TRIAL (run 5, 19 Dec; MEASURED, NOT A RULE): the shape the streams
    /// of this thread run under. `Off`: the rules as they stand; nothing but the trial's own
    /// test and the long runs' `EX_LEAVER` sets another.
    static LEAVER: std::cell::Cell<ex_model::stage2::LeaverTrial> =
        const { std::cell::Cell::new(ex_model::stage2::LeaverTrial::Off) };
}

/// `EX_LEAVER=B0|B1|B2`: a long run under one of the trial's shapes (unset: the rules).
fn leaver_from_env() {
    use ex_model::stage2::LeaverTrial;
    let shape = match std::env::var("EX_LEAVER").as_deref() {
        Ok("B0") => LeaverTrial::WithinLimit,
        Ok("B1") => LeaverTrial::Notice,
        Ok("B2") => LeaverTrial::ToLimit,
        Ok(other) => panic!("EX_LEAVER is B0, B1 or B2, not {other}"),
        Err(_) => LeaverTrial::Off,
    };
    if shape != LeaverTrial::Off {
        println!("THE LEAVER'S-WAIT TRIAL: these streams run under {shape:?} (EX_LEAVER), not under the rules");
    }
    LEAVER.with(|c| c.set(shape));
}

/// A STREAM'S OWN TIME, from its first block to its last, over some streams: (the shortest,
/// the median, the longest), in seconds. A stream's clock is `tick`: of 40 steps about 16
/// share the block before, 12 come a second later, 5 within half a minute, 3 after ten
/// minutes, 2 after an hour, 1 after a day and 1 after a week (five times in six) or a year.
fn spans(of: &mut [u32]) -> (u32, u32, u32) {
    of.sort();
    match of.len() {
        0 => (0, 0, 0),
        n => (of[0], of[n / 2], of[n - 1]),
    }
}
const RICH: u64 = 1 << 50;
const ANY: [Ratio; 2] = [
    Ratio {
        quote: u64::MAX,
        base: 1,
    },
    Ratio {
        quote: 1,
        base: u64::MAX,
    },
];

/// THE FIXTURE. `coarse` (19 Dec, flavour 6): the two markets with a coarse token have rows
/// in which a position of the least size is an ordinary one. As the fixture stood (and
/// stands for flavours 0 to 5, whose seeds are pinned): market 2's base row is 50,000 atoms
/// of a token of precision 0 and market 3's quote row 90,000 atoms, so the least position
/// (10,000 atoms) is a fifth and a ninth of the row, and one block's band lets about 620
/// and 1,100 atoms through: no position can be opened that borrows the coarse token. Here
/// both rows are 10,000,000 atoms at the same prices (140 quote atoms a base atom; 44,444
/// base atoms a quote atom): the least position is a thousandth of the row and about a
/// twelfth of what the band lets through in a block (a price move of 2.5%: some 1.2% of a
/// row).
fn start_as(faults: Faults, bits: u32, coarse: bool) -> Model {
    let mut ledger = Ledger::default();
    for (id, precision) in [(1, 4), (2, 4), (3, 0), (4, 8)] {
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
        for who in PEOPLE {
            ledger.fund(&Address::spot(who), id, RICH, terms::SPOT);
            ledger.fund(&Address::wallet(who), id, RICH, terms::OWN);
        }
        // A stranger with a wallet and nothing at the exchange.
        ledger.fund(&Address::wallet("mallory"), id, RICH, terms::OWN);
    }
    let mut m = Model::new(ledger);
    m.faults = faults;
    let rows = if coarse {
        [
            (3, 2, 10_000_000, 1_400_000_000, 3000),
            (4, 1, 444_444_444_444, 10_000_000, 0),
        ]
    } else {
        [
            (3, 2, 50_000, 7_000_000, 3000),
            (4, 1, 4_000_000_000, 90_000, 0),
        ]
    };
    for (base, quote, x, y, fee) in [
        (1u32, 2u32, 1_000_000_000u64, 100_000_000_000u64, 1000u32),
        rows[0],
        rows[1],
    ] {
        m.apply(
            1,
            "alice",
            &Action::CreateMarket {
                base,
                quote,
                base_amount: x,
                quote_amount: y,
                fee_ppm: fee,
            },
        )
        .expect("the markets");
    }
    // Every part this build has.
    m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits }))
        .expect("the parts");
    m
}

fn near(rng: &mut Rng, m: &Model, market: u32) -> Ratio {
    match m.markets.get(&market) {
        Some(mk) => Ratio {
            quote: (mk.y / 1000).max(1) * (970 + rng.below(61)),
            base: (mk.x / 1000).max(1) * 1000,
        },
        None => Ratio { quote: 1, base: 1 },
    }
}

/// The weights of the kinds of action, per flavour.
const WEIGHTS: [[u64; 23]; 7] = [
    [
        6, 3, 4, 8, 6, 4, 10, 5, 8, 8, 8, 6, 4, 5, 2, 8, 4, 1, 2, 1, 0, 0, 0,
    ],
    [
        16, 4, 8, 14, 12, 8, 10, 2, 3, 3, 2, 1, 1, 4, 1, 6, 2, 1, 0, 0, 0, 0, 0,
    ],
    [
        3, 2, 2, 6, 3, 2, 14, 22, 10, 3, 2, 1, 1, 8, 5, 12, 3, 1, 0, 0, 0, 0, 0,
    ],
    [
        2, 1, 1, 3, 2, 1, 4, 4, 4, 22, 20, 12, 10, 8, 3, 4, 2, 1, 2, 1, 0, 0, 0,
    ],
    [
        1, 0, 0, 1, 1, 0, 2, 1, 1, 5, 14, 9, 7, 10, 1, 2, 1, 0, 18, 3, 0, 0, 0,
    ],
    // 2c and 2d (BORROW and COVER open): collateral in and out, takes on
    // borrowed funds, pokes over long gaps, `cover`, `payBack`, and
    // collateral taken back to the line.
    [
        4, 8, 3, 14, 6, 3, 18, 10, 3, 2, 1, 1, 1, 8, 0, 8, 1, 0, 0, 0, 8, 8, 7,
    ],
    // 6 (19 Dec), THE COARSE MARKETS: flavour 5's mix on the fixture `start_as(.., true)`,
    // mostly in markets 2 and 3, its borrowing draws at or above the least position.
    [
        4, 8, 3, 14, 6, 3, 18, 10, 3, 2, 1, 1, 1, 8, 0, 8, 1, 0, 0, 0, 8, 8, 7,
    ],
];

fn action(rng: &mut Rng, m: &Model, flavour: usize) -> (&'static str, Action) {
    // 19 Dec (the due figure, rule 24): an account the pool owes sends `claimDue` one time
    // in four. Drawn ONLY WHILE A FIGURE STANDS, so a stream in which none ever does is the
    // stream it was, action for action.
    let owed = m.s2.positions.iter().find_map(|((who, market), p)| {
        let who = PEOPLE.iter().find(|name| **name == who.as_str())?;
        (p.due != [0, 0]).then_some((*who, *market))
    });
    if let Some((who, market)) = owed {
        if rng.below(4) == 0 {
            return (who, Action::Two(Action2::ClaimDue { market }));
        }
    }
    let market = if rng.below(40) == 0 {
        9
    } else if flavour == 6 {
        // Markets 2 and 3 nine times in ten.
        match rng.below(10) {
            0 => 1,
            n if n % 2 == 1 => 2,
            _ => 3,
        }
    } else {
        1 + rng.below(3) as u32
    };
    let (base, quote, share) = m
        .markets
        .get(&market)
        .map_or((1, 2, 0), |k| (k.base, k.quote, k.share_token));
    let usual = match (market, flavour == 6) {
        (1, _) => 2_000_000,
        (2, false) => 300,
        (_, false) => 20_000_000,
        // The same share of the grown rows (0.6% and 0.5%).
        (2, true) => 60_000,
        (_, true) => 2_220_000_000,
    };
    let who = *rng.pick(&PEOPLE);
    let token = match rng.below(14) {
        0 => 1 + rng.below(4) as u32,
        n if n % 2 == 0 => base,
        _ => quote,
    };
    let held = m.ledger.balance(&Address::margin(who, market), token);
    let side = if rng.below(60) == 0 {
        2
    } else {
        rng.below(2) as u8
    };
    let out_amount = |rng: &mut Rng| match rng.below(6) {
        0 | 1 => held,
        2 => held.saturating_add(1),
        _ if held > 0 => 1 + rng.below(held),
        _ => rng.amount(usual),
    };
    // Run 5 (the 22:30 decisions' THEN): the borrowing flavour draws amounts OF SIZE, at or
    // over the market's least position, nine times in ten, so that what it is for (borrows,
    // covers, repayments) is not refused `position too small`. The other flavours draw as
    // they did.
    let least =
        m.s2.markets
            .get(&market)
            .map_or(10_000, |k| k.params.min_position as u64);
    // Flavour 6: ONE UNIT is the least position in both of its tokens: the atoms of the
    // asked token that are at least `least` and worth at least `least` atoms of the other
    // at the pool's price. `parts`: how many units at most beside the first. Nine draws in
    // ten are of 1 to `1 + parts` units: within what the pool can lend (a half of a row of
    // a thousand units and more) and what the band lets through in a block (some twelve).
    let (px, py) = m
        .markets
        .get(&market)
        .map_or((1, 1), |k| (k.x.max(1), k.y.max(1)));
    let unit = |in_quote: bool| {
        let (of, other) = if in_quote { (py, px) } else { (px, py) };
        least.max((least as u128 * of as u128).div_ceil(other as u128) as u64)
    };
    let sized = |rng: &mut Rng, usual: u64, in_quote: bool, parts: u64| {
        if flavour == 6 && rng.below(10) != 0 {
            let unit = unit(in_quote);
            unit + rng.below(parts * unit)
        } else if flavour == 5 && rng.below(10) != 0 {
            least + rng.below(usual.max(least))
        } else {
            rng.amount(usual)
        }
    };
    let act = match rng.weighted(&WEIGHTS[flavour]) {
        0 => {
            // A deposit `ex` does not make: the owner's own, or a stranger's.
            let from = match rng.below(3) {
                0 => who,
                1 => "mallory",
                _ => *rng.pick(&PEOPLE),
            };
            return (
                from,
                Action::TokensTransfer {
                    token,
                    from: Address::wallet(from),
                    to: Address::margin(who, market),
                    amount: 1 + rng.below(usual),
                },
            );
        }
        1 => Action::Two(Action2::OpenMargin { market, token }),
        2 => Action::Two(Action2::Credit { market }),
        3 => Action::ToMargin {
            market,
            token,
            // (Flavour 6: collateral of 2 to 10 units, so that a borrow of 1 to 4 fits.)
            amount: sized(rng, usual, token == quote, 8)
                + if flavour == 6 {
                    unit(token == quote)
                } else {
                    0
                },
        },
        4 => Action::ToSpot {
            market,
            token,
            amount: out_amount(rng),
        },
        5 => Action::WithdrawMargin {
            market,
            token,
            amount: out_amount(rng),
        },
        6 => {
            let worst_price = if rng.below(3) == 0 {
                ANY[side as usize % 2]
            } else {
                near(rng, m, market)
            };
            Action::Take {
                market,
                mode: 1,
                side,
                amount: sized(rng, usual, false, 3),
                worst_price,
                at_least: 0,
            }
        }
        7 => {
            // To the band's edge: more than the band lets through, at any
            // price; in margin mode, all the account holds of what it pays.
            let side = (rng.below(2)) as u8;
            if rng.below(3) == 0 {
                let (x, y) = m.markets.get(&market).map_or((1, 1), |k| (k.x, k.y));
                let pays = m.ledger.balance(
                    &Address::margin(who, market),
                    if side == 0 { quote } else { base },
                );
                let amount = if side == 0 {
                    (pays as u128 * x as u128 / (y as u128 * 11 / 10).max(1)) as u64
                } else {
                    pays
                };
                Action::Take {
                    market,
                    mode: 1,
                    side,
                    amount,
                    worst_price: ANY[side as usize],
                    at_least: 0,
                }
            } else {
                let amount = m
                    .markets
                    .get(&market)
                    .map_or(1, |k| k.x / (1 + rng.below(12)));
                Action::Take {
                    market,
                    mode: 0,
                    side,
                    amount,
                    worst_price: ANY[side as usize],
                    at_least: 0,
                }
            }
        }
        8 => Action::PlaceLimit(OrderInput {
            market,
            mode: (rng.below(20) == 0) as u8,
            side,
            amount: rng.amount(usual),
            limit: near(rng, m, market),
            kind: if rng.below(50) == 0 {
                2
            } else {
                rng.below(2) as u8
            },
        }),
        9 => {
            let (x, y) = m.markets.get(&market).map_or((1, 1), |k| (k.x, k.y));
            let (b, q) = match rng.below(6) {
                0 => (rng.amount(usual), 0),
                1 => (0, rng.amount(usual)),
                _ => {
                    // In proportion: no conversion, so the entry nets exactly.
                    let b = rng.amount(usual);
                    (b, (b as u128 * y as u128 / x.max(1) as u128) as u64)
                }
            };
            Action::EnterPool {
                market,
                base: b,
                quote: q,
                at_least: 0,
            }
        }
        10 => {
            let shares = m.ledger.balance(&Address::spot(who), share);
            Action::ExitPool {
                market,
                shares: if shares > 0 && rng.below(5) != 0 {
                    1 + rng.below(shares.min(usual * 4))
                } else {
                    rng.amount(usual)
                },
                at_least: Pair::default(),
            }
        }
        11 => Action::Two(Action2::ClaimExit { market }),
        12 => Action::Two(Action2::CancelExit { market }),
        13 => return (who, Action::Two(Action2::Poke { market })),
        14 => {
            // The operator, inside the bounds mostly; now and then outside, or somebody else.
            let mut p =
                m.s2.markets
                    .get(&market)
                    .map_or(m.s2.defaults, |k| k.params);
            match rng.below(5) {
                0 => {
                    p.speed_ppm = *rng.pick(&[0, 10_000, 30_000, 50_000, 60_000]);
                    // Rule 21's tie (run 5): the operator moves the margin with the band and
                    // ends borrowing where the band is off; one time in four it does not, and
                    // of the five bands only 1% is then taken.
                    if rng.below(4) != 0 {
                        if p.speed_ppm == 0 {
                            p.debt_limit_ppm = 0;
                        } else {
                            p.debt_limit_ppm = 500_000;
                            p.maintenance_margin_ppm = p
                                .maintenance_margin_ppm
                                .max(1_000_000 + p.speed_ppm / 10 * 22);
                        }
                    }
                }
                1 => p.slow_window = *rng.pick(&[1, 60, 600, 3600, 0]),
                2 => {
                    p.exit_rate_ppm = *rng.pick(&[0, 1_000, 50_000, 400_000, 1_000_000, 1_000_001])
                }
                3 => p.exit_gap_cap = *rng.pick(&[1, 600, 86_400]),
                _ => p.exit_day = *rng.pick(&[1, 3600, 86_400, 0]),
            }
            let to = if rng.below(5) == 0 { 0 } else { market };
            return (
                if rng.below(8) == 0 { who } else { "ex" },
                Action::Two(Action2::SetParams {
                    market: to,
                    params: p,
                }),
            );
        }
        15 => {
            let worst_price = if rng.below(4) == 0 {
                ANY[side as usize % 2]
            } else {
                near(rng, m, market)
            };
            Action::Take {
                market,
                mode: 0,
                side,
                amount: rng.amount(usual),
                worst_price,
                at_least: 0,
            }
        }
        16 => {
            let order = match m
                .orders
                .iter()
                .nth(rng.below(m.orders.len().max(1) as u64) as usize)
            {
                Some((id, o)) if rng.below(6) != 0 => {
                    return (
                        PEOPLE
                            .iter()
                            .find(|p| **p == o.owner)
                            .copied()
                            .unwrap_or(who),
                        if rng.below(2) == 0 {
                            Action::Cancel { order: *id }
                        } else {
                            Action::Claim { order: *id }
                        },
                    )
                }
                _ => 1 + rng.below(m.next_order + 1),
            };
            Action::Cancel { order }
        }
        17 => {
            return (
                if rng.below(3) == 0 { who } else { "ex" },
                Action::Two(Action2::SetOpen {
                    bits: *rng.pick(&[35, 35, 3, 39, 1023]),
                }),
            )
        }
        20 => Action::Two(Action2::Cover {
            market,
            max: *rng.pick(&[1, 1, 2, 8, 0, 9]),
        }),
        22 => {
            // A borrower takes back all the collateral its line lets go (found by asking a copy).
            let Some(((account, mk), p)) =
                m.s2.positions.iter().filter(|(_, p)| p.ds != [0, 0]).nth(
                    rng.below(m.s2.positions.len().max(1) as u64) as usize
                        % m.s2
                            .positions
                            .values()
                            .filter(|p| p.ds != [0, 0])
                            .count()
                            .max(1),
                )
            else {
                return (who, Action::Two(Action2::Poke { market }));
            };
            let owner = PEOPLE.iter().copied().find(|x| x == account).unwrap_or(who);
            let c = if p.ds[0] > 0 { 1 } else { 0 };
            let token = m.markets.get(mk).map_or(1, |k| [k.base, k.quote][c]);
            let (mut lo, mut hi) = (0u64, p.held[c]);
            while lo < hi {
                let mid = lo + (hi - lo + 1) / 2;
                if m.clone()
                    .step(
                        m.s2.markets[mk].time,
                        owner,
                        &Action::ToSpot {
                            market: *mk,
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
            return (
                owner,
                Action::ToSpot {
                    market: *mk,
                    token,
                    amount: lo,
                },
            );
        }
        21 => {
            // Rule 15: all of it or a part, at any price or near the pool's.
            let amount = if rng.below(3) == 0 {
                0
            } else {
                // (Flavour 6: in the token his collateral is in: quote where he owes base.)
                let owes_base =
                    m.s2.positions
                        .get(&(who.to_string(), market))
                        .is_some_and(|p| p.ds[0] > 0);
                sized(rng, usual * 40, owes_base, 4)
            };
            let worst_price = match rng.below(4) {
                0 => near(rng, m, market),
                n => ANY[(n % 2) as usize],
            };
            Action::Two(Action2::PayBack {
                market,
                amount,
                worst_price,
            })
        }
        18 => {
            // The next step of the set-up, by what the queue holds. While
            // many shares wait in the newest generation: an entry, in
            // proportion, of what waits less a share or three, so that 4n
            // nets it and few shares stand for many stake units. Else: the
            // account with the most shares asks to leave with half of them
            // (the first request, and then the joiner).
            let q = m.s2.markets.get(&market).map(|k| &k.queue);
            let waiting = q.map_or(0, |q| q.waiting()) as u64;
            let newest = q.and_then(|q| q.gens.get(&q.qg)).map_or(0, |g| g.qr);
            let (x, y, t) = m
                .markets
                .get(&market)
                .map_or((1, 1, 1), |k| (k.x.max(1), k.y.max(1), k.t));
            // An entry cannot mint to the share where an atom is worth many.
            let fine = 4 * (1 + t / x + t / y);
            if newest > fine && rng.below(5) != 0 {
                let want = waiting - 1 - rng.below(3);
                let b = (want as u128 * x as u128 / t.max(1) as u128) as u64;
                Action::EnterPool {
                    market,
                    base: b,
                    quote: (b as u128 * y as u128 / x as u128) as u64,
                    at_least: 0,
                }
            } else {
                let holder = PEOPLE
                    .iter()
                    .copied()
                    .max_by_key(|p| m.ledger.balance(&Address::spot(p), share))
                    .expect("people");
                let shares = m.ledger.balance(&Address::spot(holder), share);
                return (
                    holder,
                    Action::ExitPool {
                        market,
                        shares: shares / 2 + 1,
                        at_least: Pair::default(),
                    },
                );
            }
        }
        _ => {
            // The operator: how many generations may hold waiting shares,
            // and a rate under which a few waiting shares outlive a second.
            let mut p =
                m.s2.markets
                    .get(&market)
                    .map_or(m.s2.defaults, |k| k.params);
            p.exit_generations_max = *rng.pick(&[1, 1, 2, 2, 3, 8, 32, 0, 33]);
            p.exit_rate_ppm = *rng.pick(&[0, 0, 1, 20, 1000, 50_000]);
            return ("ex", Action::Two(Action2::SetParams { market, params: p }));
        }
    };
    (who, act)
}

fn name(a: &Action) -> &'static str {
    match a {
        Action::Take { mode: 0, .. } => "take",
        Action::Take { .. } => "take(margin)",
        Action::PlaceLimit(_) => "placeLimit",
        Action::Cancel { .. } => "cancel",
        Action::Claim { .. } => "claim",
        Action::EnterPool { .. } => "enterPool",
        Action::ExitPool { .. } => "exitPool",
        Action::ToMargin { .. } => "toMargin",
        Action::ToSpot { .. } => "toSpot",
        Action::WithdrawMargin { .. } => "withdrawMargin",
        Action::TokensTransfer { .. } => "tokens.transfer",
        Action::Two(a) => a.name(),
        _ => "other",
    }
}

/// What a stream did in ONE market (19 Dec, the streams and the coarse tokens): takes that
/// borrowed, by the token borrowed [base, quote]; cover steps, by the token the position owed;
/// `payBack`s that repaid, by the token repaid; the refusals `position too small`.
#[derive(Default, PartialEq, Debug, Clone, Copy)]
struct PerMarket {
    borrows: [u32; 2],
    covers: [u32; 2],
    repaid: [u32; 2],
    too_small: u32,
}

impl PerMarket {
    fn add(&mut self, o: &PerMarket) {
        for t in 0..2 {
            self.borrows[t] += o.borrows[t];
            self.covers[t] += o.covers[t];
            self.repaid[t] += o.repaid[t];
        }
        self.too_small += o.too_small;
    }
}

/// The three markets of a stream, in words, for a printed line.
fn per_market(per: &[PerMarket; 3]) -> String {
    (0..3)
        .map(|i| {
            let p = &per[i];
            format!(
                "market {}: borrows of base {}, of quote {}; cover steps of a base debt {}, of a quote debt {}; repayments of base {}, of quote {}; `position too small` {}",
                i + 1, p.borrows[0], p.borrows[1], p.covers[0], p.covers[1], p.repaid[0], p.repaid[1], p.too_small
            )
        })
        .collect::<Vec<_>>()
        .join(". ")
}

/// The market an action names (the stream's three; 0: none of them).
fn market_of(a: &Action) -> usize {
    let mk = match a {
        Action::ToMargin { market, .. }
        | Action::ToSpot { market, .. }
        | Action::WithdrawMargin { market, .. }
        | Action::Take { market, .. }
        | Action::EnterPool { market, .. }
        | Action::ExitPool { market, .. } => *market,
        Action::Two(Action2::PayBack { market, .. })
        | Action::Two(Action2::Cover { market, .. })
        | Action::Two(Action2::ClaimDue { market })
        | Action::Two(Action2::Poke { market }) => *market,
        _ => 0,
    };
    if (1..=3).contains(&mk) {
        mk as usize
    } else {
        0
    }
}

#[derive(Default, PartialEq, Debug)]
struct Seen {
    /// Markets 1 to 3, each by itself.
    per: [PerMarket; 3],
    /// Accepted `payBack`s that left their sender's own position weaker (`weakens`). Rule 15
    /// (run 5, the coordinator's word): NONE by the rule's reading, and the checker says so
    /// after every step. `weak_raw`: EVERY accepted `payBack` whose raw figures are lower (the
    /// debt before the action began). `weak_interest_only`: those of them that are lower by
    /// the interest of the action's own clock step and by nothing else (`interest_only`: the
    /// same sender's `poke` alone, then the repayment measured from there). `weak_own_cover`:
    /// those in which the action's own K1 covered the sender's own position (K3's doing, which
    /// I17 leaves to K3 to K6). The three must add up: `weak_raw = weak_interest_only +
    /// weak_own_cover`, asserted by every test that runs a stream to its end. `raw_cases`:
    /// each with its figures.
    weak: u32,
    weak_raw: u32,
    weak_interest_only: u32,
    weak_own_cover: u32,
    /// Those that are lower by what the action did before its sale began and not by the sale
    /// (`not_by_the_sale`). With it the four add up: `weak_raw = weak_interest_only +
    /// weak_own_cover + weak_before_sale`.
    weak_before_sale: u32,
    /// Of `weak_before_sale` (LEFTOVER 1, 19 Dec): the most atoms such a repayment owes more
    /// when its sale begins than after its clock step alone (`before_sale_atoms`); how many
    /// are exactly one atom; how many could not be measured (no pair of states to compare).
    before_sale_most: u64,
    before_sale_of_one: u32,
    before_sale_unmeasured: u32,
    raw_cases: Vec<String>,
    /// Rule 15's break-even at work, measured against the rule before it (the same step sent
    /// under the planted `RepayAnyPrice`): `payBack`s that repaid and sold LESS collateral than
    /// the rule before would have (the bound cut them short), and `payBack`s refused `nothing
    /// done` that the rule before would have taken (the bound left nothing to sell).
    cut_short: u32,
    nothing_sold: u32,
    /// THE LEAVER'S WAIT (R1; `check2::Leavers`): (waits that ended in the stream, the longest
    /// in seconds); (leavers still waiting at the stream's end, the longest so far).
    waits: (u32, u32),
    waiting: (u32, u32),
    /// The stream's own time, from its first block to its last, in seconds; the seconds of
    /// all its waits that ended, together.
    span: u32,
    wait_total: u64,
    /// (The trial only.) The longest a request stood past its notice's end when a press
    /// moved shares of it, with that step's own jump of the clock.
    late: (u32, u32),
    /// (The leaver's-wait trial only; all 0 under the rules.) Presses that moved shares of a
    /// request past its notice's end; presses kept (the cover steps ran out); the cover
    /// steps a leaving caused, and of them those of a position inside its own line; the
    /// shares that left by a press.
    leaver: [u64; 5],
    /// C4's bound (run 5, 22:30, B): the clock steps that charged less than was due, and the
    /// interest not charged.
    cut: u32,
    forgone: u64,
    accepted: BTreeMap<&'static str, u32>,
    refused: BTreeMap<String, u32>,
    /// Takes that ended at the band; deposits by somebody else than the
    /// row's owner; shares retired by the rate and by entries (4n);
    /// generations opened; actions in the block of the one before.
    band_stops: u32,
    /// Takes that borrowed; cover steps (K1's and rule 14's); K6's losses; `payBack`s that repaid.
    borrows: u32,
    covers: u32,
    losses: u32,
    /// I16: the largest loss K6 booked; steps after which a position of at least `DUST` atoms
    /// of collateral could not be covered in full (and the first), and of less.
    loss_most: u64,
    /// Cover steps that took the whole debt; takes whose legs ended before their first.
    whole: u32,
    ended: u32,
    /// E of 22:30: takings out accepted with nothing moved (event 18, `coversFirst`).
    waited: u32,
    broke_real: u32,
    broke_dust: u32,
    first_real: Option<String>,
    paid_back: u32,
    strangers: u32,
    by_rate: u64,
    by_entries: u64,
    generations: u32,
    same_block: u32,
    /// Exits derived from events (live-2.md 7): open generation, closed.
    derived: [u32; 2],
    /// Atoms of rounding that queue generations swept to the fee pots,
    /// against the atoms their leavers were paid (both tokens, all markets).
    swept: u128,
    paid: u128,
    /// Rule 18's promises, from the shadow: slices of generations; rows
    /// that went; generations that opened while another still held waiting
    /// shares (its bound closed it to joiners); the most that held waiting
    /// shares at once in a market; the largest shortfall of a row against
    /// its pro-rata part, in whole atoms of one token, with the times that
    /// row's earnings had been written down; the most one generation left
    /// to a fee pot, with the rows written down in it since its last slice.
    legs: u32,
    rows_done: u32,
    by_bound: u32,
    live_most: u32,
    short_most: (u64, u64),
    dust_most: (u64, u64),
}

/// What a stream knows of one EXIT row, from the outcomes alone.
#[derive(Clone, Default)]
struct Row {
    /// What the slices put aside for its stake, in 2^-160 of an atom: the
    /// sum over the slices of its generation of `pay * stake / QS`.
    ideal: [W; 2],
    paid: [u64; 2],
    /// Times its earnings were written down in whole atoms: a further
    /// request of its account, and the row going.
    writes: u64,
    /// Times another row changed the units of its generation while it waited.
    moves: u64,
    /// Parts of an atom that floors left to the generation while it had a share in them.
    gifts: u64,
}

/// The shadow of every EXIT row and, per generation, the rows written down
/// in it since its last slice.
#[derive(Default)]
struct Shadow {
    rows: BTreeMap<(String, u32), Row>,
    since: BTreeMap<(u32, u32), u64>,
}

const ATOM: u32 = 160;

impl Shadow {
    /// Rule 18's promises after one accepted action, from the model before
    /// it, the model after it and its outcome:
    /// (a) what a leaver was paid and may claim is its pro-rata part of what
    ///     the slices put aside for its generation, short by under one atom
    ///     a token for each time its earnings were written down and the one
    ///     floor of what it may claim now, and by under 2^-48 of an atom
    ///     for each time the generation's units changed;
    /// (b) what a generation leaves to a fee pot when its last row goes is
    ///     at most one atom a token for each row written down in it since
    ///     its last slice;
    /// (c) is (a) for the others: nothing the sender does takes from them,
    ///     and what it may give them is the part of an atom its own floor left.
    fn promises(
        &mut self,
        before: &Model,
        who: &str,
        act: &Action,
        after: &Model,
        out: &Outcome,
        seen: &mut Seen,
    ) -> Result<(), String> {
        let request = matches!(act, Action::ExitPool { .. });
        let leaver = request
            || matches!(
                act,
                Action::Two(Action2::ClaimExit { .. }) | Action::Two(Action2::CancelExit { .. })
            );
        // The slices, each for the rows as the action found them.
        for leg in &out.more.slices {
            for ((account, market), e) in &before.s2.exits {
                if (*market, e.g) == (leg.market, leg.generation) {
                    let row = self.rows.entry((account.clone(), *market)).or_default();
                    for t in 0..2 {
                        row.ideal[t] = row.ideal[t]
                            .add(w(leg.pay[t]).shl(ATOM).mul(w(e.stake)).div_floor(w(leg.qs)));
                    }
                }
            }
            self.since.insert((leg.market, leg.generation), 0);
            seen.legs += 1;
        }
        for (id, a2) in &after.s2.markets {
            let Some(b2) = before.s2.markets.get(id) else {
                continue;
            };
            let (mk, was) = (&after.markets[id], &before.markets[id]);
            let key = (who.to_string(), *id);
            // What the sender's claim paid.
            for x in &out.transfers {
                if x.data.w == "exit" && x.from == Address::pool(*id) && x.to == Address::spot(who)
                {
                    if let Some(t) = [mk.base, mk.quote]
                        .iter()
                        .position(|token| *token == x.token)
                    {
                        self.rows.entry(key.clone()).or_default().paid[t] += x.amount;
                    }
                }
            }
            // The sender's row: written down by a further request and when it goes.
            let (b, a) = (before.s2.exits.get(&key), after.s2.exits.get(&key));
            if let Some(b) = b {
                if a.is_none() || (request && a != Some(b)) {
                    self.rows.entry(key.clone()).or_default().writes += 1;
                    *self.since.entry((*id, b.g)).or_default() += 1;
                    for ((account, market), e) in &after.s2.exits {
                        if market == id && e.g == b.g {
                            self.rows
                                .entry((account.clone(), *market))
                                .or_default()
                                .gifts += 1;
                        }
                    }
                }
            }
            if let Some(a) = a {
                if b.is_none_or(|b| b.g != a.g) {
                    // It joined a generation: it shares in what floors left there since the last slice.
                    let gifts = self.since.get(&(*id, a.g)).copied().unwrap_or(0);
                    self.rows.entry(key.clone()).or_default().gifts += gifts;
                }
            }
            // The units of a generation changed: under 2^-48 of an atom to each other row of it.
            for (g, gen) in &a2.queue.gens {
                if b2.queue.gens.get(g).is_some_and(|b| b.qs != gen.qs) {
                    for ((account, market), e) in &after.s2.exits {
                        if market == id && e.g == *g && *account != who {
                            self.rows
                                .entry((account.clone(), *market))
                                .or_default()
                                .moves += 1;
                        }
                    }
                }
            }
            // (b) A generation went.
            for g in b2
                .queue
                .gens
                .keys()
                .filter(|g| !a2.queue.gens.contains_key(g))
            {
                let rows = self.since.remove(&(*id, *g)).unwrap_or(0);
                if !leaver {
                    return Err(format!("rule 18 (b): generation {g} of market {id} went in an action that is no leaver's"));
                }
                for (t, (pot, is)) in [(was.fx, mk.fx), (was.fy, mk.fy)].into_iter().enumerate() {
                    let taken: u64 = out
                        .more
                        .slices
                        .iter()
                        .filter(|l| l.market == *id)
                        .map(|l| mul_div_floor([l.pool.1, l.pool.3][t], l.shares, l.pool.4) as u64)
                        .sum();
                    // (Run 5, K1c: where K1 followed the action's clock step the debt also
                    // moved by a repayment or a cover, and their fee, penalty and rounding
                    // reached the pot: this sum is not asked there.)
                    if out.more.clock.0 > 0 {
                        continue;
                    }
                    // A leaver's action changes `SD` only by its clock step's interest (C4), and what
                    // of that is not the lenders' (`OWED`) went to this pot before the slice.
                    let interest =
                        (a2.debt[t].sd - b2.debt[t].sd) - (a2.debt[t].owed - b2.debt[t].owed);
                    let dust = (is + taken).checked_sub(pot + interest).ok_or(format!(
                        "rule 18 (b): the fee pot of market {id} fell when generation {g} went"
                    ))?;
                    if dust > rows {
                        return Err(format!("rule 18 (b): generation {g} of market {id} left {dust} atoms of token {t} to the fee pot; {rows} rows were written down in it since its last slice"));
                    }
                    seen.swept += dust as u128;
                    if dust > seen.dust_most.0 {
                        seen.dust_most = (dust, rows);
                    }
                }
            }
            let live = a2.queue.live().len() as u32;
            seen.live_most = seen.live_most.max(live);
            if a2.queue.qg > b2.queue.qg && live > 1 {
                seen.by_bound += 1;
            }
        }
        // (a), (c): every row, the sender's and the others'.
        let keys: Vec<(String, u32)> = self.rows.keys().cloned().collect();
        for key in keys {
            let row = self.rows[&key].clone();
            let there = after.s2.exits.contains_key(&key);
            let claimable = match after.s2.exit_figures(&key.0, key.1) {
                Some((_, c)) => c,
                None if !there => [0, 0],
                None => {
                    return Err(format!(
                        "rule 18 (a): what {} may claim in market {} does not fit",
                        key.0, key.1
                    ))
                }
            };
            // Under 2^-48 of an atom for each time the units changed, and once for each stake it held.
            let small = w(2 * (row.writes + row.moves + 1)).shl(112);
            for t in 0..2 {
                let got = w(row.paid[t] + claimable[t]).shl(ATOM);
                let floors = row.writes + there as u64;
                if row.ideal[t] > got.add(w(floors).shl(ATOM)).add(small) {
                    let short = row.ideal[t].sub(got).shr(ATOM);
                    return Err(format!(
                        "rule 18 (a): {} in market {} token {t}: paid {} and may claim {}; the slices put aside {short} atoms more for its stake, and its earnings were written down {} times",
                        key.0, key.1, row.paid[t], claimable[t], row.writes
                    ));
                }
                if got > row.ideal[t].add(w(row.gifts).shl(ATOM)).add(small) {
                    return Err(format!("rule 18 (c): {} in market {} token {t}: paid {} and may claim {}, more than the slices put aside for its stake and the {} floors of others it shares in", key.0, key.1, row.paid[t], claimable[t], row.gifts));
                }
                if row.ideal[t] > got {
                    let short = row.ideal[t].sub(got).shr(ATOM).to_u64().unwrap_or(u64::MAX);
                    if short > seen.short_most.0 {
                        seen.short_most = (short, row.writes);
                    }
                }
            }
            if !there {
                self.rows.remove(&key);
                seen.rows_done += 1;
            }
        }
        Ok(())
    }
}

/// Whether `who`'s position in `market` is WEAKER in `next` than in `m`: for a token it still
/// owes, collateral over debt is lower (`C' * D < C * D'`, exact). Collateral as I16 reads it
/// (the margin row as it stands). Two readings of `D`, the debt before:
/// - `.0`, THE RULE'S (rule 15, I17; written here apart from the checker): what the shares he
///   had before are worth at the share price AFTER the action. The action's own clock step
///   charges interest whatever he sends; that is not the repayment's doing.
/// - `.1`, THE RAW FIGURES: what he owed before the action began (less what his row held of the
///   token owed, which M2 repays first), the step's own interest counted against the repayment.
fn weakens(m: &Model, next: &Model, who: &str, market: u32) -> (bool, bool) {
    let (Some(mk), Some(p), Some(p1)) = (
        m.markets.get(&market),
        m.s2.positions.get(&(who.to_string(), market)),
        next.s2.positions.get(&(who.to_string(), market)),
    ) else {
        return (false, false);
    };
    let row = Address::margin(who, market);
    let tokens = [mk.base, mk.quote];
    let mut weak = (false, false);
    for t in 0..2 {
        if p.ds[t] == 0 || p1.ds[t] == 0 {
            continue;
        }
        let (c, c1) = (
            m.ledger.balance(&row, tokens[1 - t]) as u128,
            next.ledger.balance(&row, tokens[1 - t]) as u128,
        );
        let d1 = next
            .debt(market, t, p1.ds[t])
            .saturating_sub(next.ledger.balance(&row, tokens[t])) as u128;
        if d1 == 0 {
            continue;
        }
        let after = &next.s2.markets[&market].debt[t];
        // ceil(ds_before * SD_after / DS_after)
        let exact = w(p.ds[t])
            .mul(w(after.sd))
            .div_ceil(w(after.ds))
            .to_u128()
            .expect("a debt");
        let raw = m
            .debt(market, t, p.ds[t])
            .saturating_sub(m.ledger.balance(&row, tokens[t])) as u128;
        weak.0 |= c1 * exact < c * d1;
        weak.1 |= c1 * raw < c * d1;
    }
    weak
}

/// Whether a repayment that is weaker by the RAW figures is so by the interest of its own
/// clock step ALONE (run 5, 19 Dec, after the two such repayments of seeds 0 to 300). The same
/// sender's `poke` at the same instant, on a copy of the state before, is that clock step
/// without the repayment. It must leave his collateral and his shares as they were (nobody
/// covered him), and measured from what he owes after it the repayment must not have weakened
/// him: `C' * Dp >= C * D'`. Written apart from the checker's I17 and from `weakens`' share
/// price: it asks the engine's own clock step. The figures go in the text.
fn interest_only(m: &Model, next: &Model, who: &str, market: u32, now: u32) -> (bool, String) {
    let key = (who.to_string(), market);
    let (Some(mk), Some(p), Some(p1)) = (
        m.markets.get(&market),
        m.s2.positions.get(&key),
        next.s2.positions.get(&key),
    ) else {
        return (false, "no position".into());
    };
    let row = Address::margin(who, market);
    let tokens = [mk.base, mk.quote];
    let Ok((poked, pout)) = m.step(now, who, &Action::Two(Action2::Poke { market })) else {
        return (false, "the poke alone is refused".into());
    };
    // The clock step alone covered him: not this measure's case (`weak_own_cover` is).
    let covered = pout
        .more
        .covers
        .iter()
        .any(|c| c.account == who && c.market == market);
    let (mut only, mut text) = (true, String::new());
    for t in 0..2 {
        if p.ds[t] == 0 || p1.ds[t] == 0 {
            continue;
        }
        let held = |m: &Model| m.ledger.balance(&row, tokens[1 - t]) as u128;
        let owes = |m: &Model, ds: u128| {
            m.debt(market, t, ds)
                .saturating_sub(m.ledger.balance(&row, tokens[t])) as u128
        };
        let (c, c1) = (held(m), held(next));
        let (d, d1) = (owes(m, p.ds[t]), owes(next, p1.ds[t]));
        if d1 == 0 || c1 * d >= c * d1 {
            continue;
        }
        let (cp, dp, same) = match poked.s2.positions.get(&key) {
            Some(pp) => (held(&poked), owes(&poked, pp.ds[t]), pp.ds[t] == p.ds[t]),
            None => (0, 0, false),
        };
        // LEFTOVER 1 (19 Dec, the seven of seeds 0 to 300 that were "not traced"): the clock
        // step alone may change his SHARES without touching what he owes: a deposit of the
        // owed token found in his own margin row is counted and repaid in it (M1, M2: the
        // clock's K1 looks at him). What he owes less that deposit, and his collateral, are
        // the same before and after; so the measure no longer asks his shares to be the same,
        // only that the clock step alone did not cover him and left his collateral alone.
        let ok = !covered && cp == c && c1 * dp >= c * d1;
        only &= ok;
        text += &format!(
            "token {t}: collateral {c}, owed before the action {d}, after its clock step alone {dp} (interest {}), after the repayment collateral {c1} and owed {d1}; raw C'*D {} < C*D' {}; from the clock step C'*Dp {} against {}; his shares after the clock step alone {}: {}",
            dp.saturating_sub(d),
            c1 * d,
            c * d1,
            c1 * dp,
            c * d1,
            if same {
                "as they were"
            } else {
                "fewer (a deposit found in his own row repaid)"
            },
            if ok { "interest only" } else { "NOT interest only" }
        );
    }
    (only, text)
}

/// What a repayment that is lower "by what the action did before its sale began" owes MORE,
/// in atoms, when its sale begins (the same `payBack` at a price nothing sells at) than after
/// its clock step alone (the same sender's `poke`), his collateral being the same in both: the
/// largest over the tokens he owes. `None`: no such pair of states to compare.
fn before_sale_atoms(m: &Model, who: &str, market: u32, now: u32, act: &Action) -> Option<u64> {
    let Action::Two(Action2::PayBack { amount, .. }) = act else {
        return None;
    };
    let key = (who.to_string(), market);
    let mk = m.markets.get(&market)?;
    let row = Address::margin(who, market);
    let tokens = [mk.base, mk.quote];
    let (poked, _) = m
        .step(now, who, &Action::Two(Action2::Poke { market }))
        .ok()?;
    let pp = poked.s2.positions.get(&key)?;
    for worst_price in [
        Ratio {
            quote: u64::MAX,
            base: 1,
        },
        Ratio {
            quote: 1,
            base: u64::MAX,
        },
    ] {
        let none = Action::Two(Action2::PayBack {
            market,
            amount: *amount,
            worst_price,
        });
        let Ok((began, out)) = m.step(now, who, &none) else {
            continue;
        };
        if !matches!(&out.result, Answer::Take(r) if r.base == 0 && r.quote == 0) {
            continue;
        }
        let pb = began.s2.positions.get(&key)?;
        let mut most = 0u64;
        for t in 0..2 {
            if pb.ds[t] == 0 || pp.ds[t] == 0 {
                continue;
            }
            let held = |m: &Model| m.ledger.balance(&row, tokens[1 - t]);
            let owes = |m: &Model, ds: u128| {
                m.debt(market, t, ds)
                    .saturating_sub(m.ledger.balance(&row, tokens[t]))
            };
            if held(&began) != held(&poked) {
                return None;
            }
            most = most.max(owes(&began, pb.ds[t]).saturating_sub(owes(&poked, pp.ds[t])));
        }
        return Some(most);
    }
    None
}

/// Whether a repayment that is lower by the RAW figures, and not by its clock step's interest
/// alone, is so by what the action did BEFORE ITS SALE BEGAN and not by the sale (R1, 19 Dec,
/// after the 27 such repayments of seeds 0 to 300 under "nothing sold is accepted"). Before its
/// sale a `payBack` does C1, M1, M2 and K1: a deposit found in a margin row is repaid, his own
/// or that of the position K1 looks at, and somebody else may be covered; each repayment
/// rounds the price of a debt share against those who still owe, by an atom at most. The same
/// `payBack` at a price nothing sells at is the action up to its sale (the readings at rule
/// 15: accepted, nothing sold; `C` and `D` are taken when the sale begins). Measured from
/// there the repayment must not have weakened him: `C' * Db >= Cb * D'`.
fn not_by_the_sale(
    m: &Model,
    next: &Model,
    who: &str,
    market: u32,
    now: u32,
    act: &Action,
) -> bool {
    let Action::Two(Action2::PayBack { amount, .. }) = act else {
        return false;
    };
    let key = (who.to_string(), market);
    let (Some(mk), Some(p1)) = (m.markets.get(&market), next.s2.positions.get(&key)) else {
        return false;
    };
    let row = Address::margin(who, market);
    let tokens = [mk.base, mk.quote];
    for worst_price in [
        Ratio {
            quote: u64::MAX,
            base: 1,
        },
        Ratio {
            quote: 1,
            base: u64::MAX,
        },
    ] {
        let none = Action::Two(Action2::PayBack {
            market,
            amount: *amount,
            worst_price,
        });
        let Ok((began, out)) = m.step(now, who, &none) else {
            continue;
        };
        if !matches!(&out.result, Answer::Take(r) if r.base == 0 && r.quote == 0) {
            continue;
        }
        let Some(pb) = began.s2.positions.get(&key) else {
            continue;
        };
        return (0..2).all(|t| {
            if pb.ds[t] == 0 || p1.ds[t] == 0 {
                return true;
            }
            let held = |m: &Model| m.ledger.balance(&row, tokens[1 - t]) as u128;
            let owes = |m: &Model, ds: u128| {
                m.debt(market, t, ds)
                    .saturating_sub(m.ledger.balance(&row, tokens[t])) as u128
            };
            held(next) * owes(&began, pb.ds[t]) >= held(&began) * owes(next, p1.ds[t])
        });
    }
    false
}

/// A stream's clock: mostly the same block or the next second; now and then a long gap.
fn tick(rng: &mut Rng) -> u32 {
    match rng.below(40) {
        0..=15 => 0,
        16..=27 => 1,
        28..=32 => 2 + rng.below(30) as u32,
        33..=35 => 600,
        36..=37 => 3600,
        38 => 86_400,
        _ => {
            if rng.below(6) == 0 {
                31_536_000
            } else {
                7 * 86_400
            }
        }
    }
}

/// The state a stream reaches BEFORE its step `at` (the block's time set), the time, and the
/// step itself: the stream's own clock, actions and model, nothing checked.
fn before_step(seed: u64, flavour: usize, at: u32, faults: Faults) -> (Model, u32, String, Action) {
    let mut rng = Rng(seed ^ (flavour as u64) << 32);
    let mut m = start_as(faults, if flavour >= 5 { 47 } else { 35 }, flavour == 6);
    let mut now = 1000u32;
    for i in 0.. {
        now = now.saturating_add(tick(&mut rng)).min(4_000_000_000);
        m.at_block(now);
        let (who, act) = action(&mut rng, &m, flavour);
        if i == at {
            return (m, now, who.to_string(), act);
        }
        if let Ok((next, _)) = m.step(now, who, &act) {
            m = next;
        }
    }
    unreachable!()
}

/// Runs `steps` random actions; the first invariant that fails, with its step.
fn fuzz(seed: u64, flavour: usize, steps: u32, faults: Faults) -> Result<Seen, String> {
    stream(seed, flavour, steps, faults, false)
}

/// `shadow_only`: the invariants of the model's own `check` are not asked,
/// so that what the shadow sees by itself can be shown.
fn stream(
    seed: u64,
    flavour: usize,
    steps: u32,
    faults: Faults,
    shadow_only: bool,
) -> Result<Seen, String> {
    stream_under(seed, flavour, steps, faults, shadow_only, false)
}

/// `hold`: run 5's candidate (D) is on, and with it the checker's I16
/// ("no default" after every step, K6 books nothing).
fn stream_under(
    seed: u64,
    flavour: usize,
    steps: u32,
    faults: Faults,
    shadow_only: bool,
    before: bool,
) -> Result<Seen, String> {
    // `before`: the rules before run 5's 21:00 decisions, planted (a tenth a cover step, legs
    // that go on while somebody is outside, rule 21 without the tie).
    let faults = if before {
        faults
            .with(Fault::CoverNotToInside)
            .with(Fault::LegsPastBacklog)
            .with(Fault::TakeOutPastBacklog)
            .with(Fault::CushionNotTied)
            .with(Fault::TieBandOff)
            .with(Fault::TieInterest)
            // Points 5 and 6 of the same decisions.
            .with(Fault::LeastOff)
            .with(Fault::CoverLeavesDust)
            .with(Fault::LeastUnderFloor)
            .with(Fault::NoCoverAhead)
        // (The 22:30 decisions A, B, C stay in force in these streams: the checker
        // holds B's bound in every stream, I7, and names a stream that charges past it.)
    } else {
        faults
    };
    let mut rng = Rng(seed ^ (flavour as u64) << 32);
    // Flavours 5 and 6 have BORROW and COVER open; the others run the parts of 2a, 2b and
    // 2f alone. Flavour 6 runs on the fixture with the grown coarse rows.
    let mut m = start_as(faults, if flavour >= 5 { 47 } else { 35 }, flavour == 6);
    // (The leaver's-wait trial: `Off` unless the trial's own test or `EX_LEAVER` set it.)
    m.s2.leaver = LEAVER.with(|c| c.get());
    check_state(&m)?;
    let mut seen = Seen::default();
    let mut shadow = Shadow::default();
    let mut pictures = vec![(Picture::read(&m), Picture2::read(&m))];
    let mut now = 1000u32;
    let mut leavers = ex_model::check2::Leavers::default();
    for i in 0..steps {
        if i == steps / 2 {
            pictures.push((Picture::read(&m), Picture2::read(&m)));
        }
        let gap = tick(&mut rng);
        now = now.saturating_add(gap).min(4_000_000_000);
        if gap == 0 {
            seen.same_block += 1;
        }
        m.at_block(now);
        let (who, act) = action(&mut rng, &m, flavour);
        let before = m.clone();
        let said = |t: String| {
            format!("{t} (seed {seed}, flavour {flavour}, step {i} at {now}: {who} {act:?})")
        };
        // A TRACING AID (run 5, 19 Dec, how seed 155 was read): `EX_TRACE=a..b` prints, for the
        // steps a to b of every stream run, the action, the state before and after (pool,
        // average, debts, positions, lend levels, I16) and what the step did. It steps a copy.
        let tracing = std::env::var("EX_TRACE").ok().and_then(|t| {
            let (a, b) = t.split_once("..")?;
            Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
        });
        let dump = |m: &Model, tag: &str| {
            for (id, m2) in &m.s2.markets {
                let Some(mk) = m.markets.get(id) else {
                    continue;
                };
                let rr = m.s2.reference_reserves(*id, mk.x, mk.y);
                eprintln!(
                    "  {tag} market {id}: x {} y {} rr {:?} time {} fee {} debt0 {:?}",
                    mk.x, mk.y, rr, m2.time, mk.fee_ppm, m2.debt[0]
                );
                eprintln!("  {tag} market {id}: debt1 {:?}", m2.debt[1]);
                for ((who, market), p) in &m.s2.positions {
                    if market != id || p.ds == [0, 0] {
                        continue;
                    }
                    let row = Address::margin(who, *id);
                    eprintln!(
                        "  {tag}   {who}: ds {:?} owes [{}, {}] row [{}, {}] lend_orders {}",
                        p.ds,
                        m.debt(*id, 0, p.ds[0]),
                        m.debt(*id, 1, p.ds[1]),
                        m.ledger.balance(&row, mk.base),
                        m.ledger.balance(&row, mk.quote),
                        p.lend_orders
                    );
                }
                for (k, lg) in m.s2.lend.iter().filter(|(k, _)| k.0 .0 == *id) {
                    eprintln!("  {tag}   lend {k:?} {lg:?}");
                }
            }
            eprintln!("  {tag} I16: {:?}", ex_model::check2::no_default(m));
        };
        if tracing.is_some_and(|(a, b)| a <= i && i <= b) {
            eprintln!("STEP {i} at {now} (gap {gap}): {who} {act:?}");
            dump(&m, "before");
            match m.step(now, who, &act) {
                Ok((next, out)) => {
                    eprintln!("  -> ok {:?}; covers {:?}; losses {:?}; forgone {:?}; clock {:?}; take {:?}", out.result, out.more.covers, out.more.losses, out.more.forgone, out.more.clock, out.more.take);
                    for t in &out.transfers {
                        eprintln!("     transfer {:?}", t);
                    }
                    dump(&next, "after");
                }
                Err(t) => eprintln!("  -> refused {t}"),
            }
        }
        // Rule 15's break-even, measured (run 5): what the SAME `payBack` does under the rule
        // before (planted `RepayAnyPrice`), beside what it does under the rules.
        let sold = |r: &Result<(Model, Outcome), String>| match r {
            Ok((_, out)) => match (&act, &out.result) {
                (Action::Two(Action2::PayBack { .. }), Answer::Take(r)) => Some((r.base, r.quote)),
                _ => None,
            },
            Err(_) => None,
        };
        let stepped = m.step(now, who, &act);
        if matches!(act, Action::Two(Action2::PayBack { .. })) && faults == Faults::NONE {
            let mut twin = m.clone();
            twin.faults = Faults::one(Fault::RepayAnyPrice);
            match (sold(&stepped), sold(&twin.step(now, who, &act))) {
                (Some(a), Some(b)) if a != b && a != (0, 0) => seen.cut_short += 1,
                (Some((0, 0)), Some(b)) if b != (0, 0) => seen.nothing_sold += 1,
                (None, Some(b)) if b != (0, 0) => {
                    // The bound refuses nothing (the coordinator's readings at rule 15, 19
                    // Dec, (2): nothing sold is accepted).
                    panic!(
                        "seed {seed}, step {i}: a payBack the rule before sold for was refused: {:?}",
                        stepped.as_ref().err()
                    );
                }
                _ => {}
            }
        }
        match stepped {
            Ok((next, out)) => {
                if !shadow_only {
                    check_invariants(&m, who, &act, &next, &out).map_err(&said)?;
                }
                shadow
                    .promises(&m, who, &act, &next, &out, &mut seen)
                    .map_err(&said)?;
                *seen.accepted.entry(name(&act)).or_default() += 1;
                if out.more.take.as_ref().is_some_and(|t| t.stopped == 3) {
                    seen.band_stops += 1;
                }
                seen.borrows += out.more.take.as_ref().is_some_and(|t| t.borrowed > 0) as u32;
                // Per market: a margin buy borrows quote, a margin sale base.
                if let (Action::Take { side, .. }, Some(t)) = (&act, out.more.take.as_ref()) {
                    if t.borrowed > 0 && market_of(&act) > 0 {
                        seen.per[market_of(&act) - 1].borrows[(*side == 0) as usize] += 1;
                    }
                }
                for c in &out.more.covers {
                    if (1..=3).contains(&c.market) {
                        seen.per[c.market as usize - 1].covers[c.t] += 1;
                    }
                }
                if let (Action::Two(Action2::PayBack { market, .. }), Some(t)) =
                    (&act, out.more.take.as_ref())
                {
                    if t.repaid > 0 && market_of(&act) > 0 {
                        // What he owed when the action began.
                        let owed = m.s2.positions.get(&(who.to_string(), *market));
                        let place = owed.map_or(0, |p| (p.ds[0] == 0) as usize);
                        seen.per[market_of(&act) - 1].repaid[place] += 1;
                    }
                }
                seen.cut += !out.more.forgone.is_empty() as u32;
                seen.forgone += out.more.forgone.iter().map(|f| f.2).sum::<u64>();
                seen.covers += out.more.covers.len() as u32;
                seen.losses += out.more.losses.len() as u32;
                seen.whole += out
                    .more
                    .covers
                    .iter()
                    .filter(|c| c.target >= c.debt)
                    .count() as u32;
                seen.ended += out.more.take.as_ref().is_some_and(|t| t.stopped == 2) as u32;
                seen.waited += out
                    .more
                    .events
                    .iter()
                    .filter(|e| matches!(e, ex_model::stage2::Event2::CoversFirst { .. }))
                    .count() as u32;
                // Run 5, the 21:00 decisions' THEN: under the rules as they stand "no
                // default" (I16) and "K6 books nothing" are asserted after EVERY step of
                // EVERY stream of this file, the seed in the text. No switch.
                if faults == Faults::NONE {
                    if let Some(l) = out.more.losses.first() {
                        return Err(said(format!("K6 booked a loss: {l:?}")));
                    }
                    ex_model::check2::no_default(&next).map_err(&said)?;
                    // I16 AT THE POOL AS IT STANDS (run 5, the coordinator's word on rule
                    // 15, thing 3): asserted beside I16. It names the step that leaves a
                    // position short, not the poke after it.
                    ex_model::check2::no_default_at(&next, true).map_err(&said)?;
                }
                if let Action::Two(Action2::PayBack { market, .. }) = &act {
                    let (exact, raw) = weakens(&m, &next, who, *market);
                    seen.weak += exact as u32;
                    if raw {
                        seen.weak_raw += 1;
                        let own = out
                            .more
                            .covers
                            .iter()
                            .any(|c| c.account == who && c.market == *market);
                        let (only, figures) = interest_only(&m, &next, who, *market, now);
                        let before_sale =
                            !own && !only && not_by_the_sale(&m, &next, who, *market, now, &act);
                        if own {
                            seen.weak_own_cover += 1;
                        } else if only {
                            seen.weak_interest_only += 1;
                        }
                        let mut atoms = String::new();
                        if !own && !only && before_sale {
                            seen.weak_before_sale += 1;
                            match before_sale_atoms(&m, who, *market, now, &act) {
                                Some(a) => {
                                    seen.before_sale_most = seen.before_sale_most.max(a);
                                    seen.before_sale_of_one += (a == 1) as u32;
                                    atoms = format!("; when its sale begins he owes {a} atom(s) more than after its clock step alone");
                                }
                                None => {
                                    seen.before_sale_unmeasured += 1;
                                    atoms = "; the atoms before its sale are not measured".into();
                                }
                            }
                        }
                        seen.raw_cases.push(said(format!(
                            "{}{figures}{}{atoms}",
                            if own {
                                "his own position was covered in the same action; "
                            } else {
                                ""
                            },
                            if before_sale {
                                "; NOT BY THE SALE (the same payBack at a price nothing sells at leaves him no stronger)"
                            } else {
                                ""
                            }
                        )));
                    }
                }
                // I16 (run 5), measured: K6's losses by size, and the positions the state
                // after the step could not cover in full, by their collateral in atoms.
                for l in &out.more.losses {
                    seen.loss_most = seen.loss_most.max(l.2);
                    if std::env::var("EX_DUST").is_ok() {
                        eprintln!(
                            "LOSS {:?} covers {:?} {}",
                            l,
                            out.more.covers,
                            said(String::new())
                        );
                    }
                }
                if let Err(t) = ex_model::check2::no_default(&next) {
                    let c: u64 = t
                        .split("with collateral ")
                        .nth(1)
                        .and_then(|x| x.split(';').next())
                        .and_then(|x| x.parse().ok())
                        .expect("the collateral in I16's text");
                    if c >= DUST {
                        seen.broke_real += 1;
                        seen.first_real.get_or_insert(said(t));
                    } else {
                        seen.broke_dust += 1;
                        if std::env::var("EX_DUST").is_ok() {
                            eprintln!("DUST {}", said(t));
                        }
                    }
                }
                seen.paid_back += (matches!(act, Action::Two(Action2::PayBack { .. }))
                    && out.more.take.as_ref().is_some_and(|t| t.repaid > 0))
                    as u32;
                if let Action::TokensTransfer { to, .. } = &act {
                    if to.is_margin() && to.beneficiary != who {
                        seen.strangers += 1;
                    }
                }
                // What the queue did, from the figures before and after.
                for (id, a) in &next.s2.markets {
                    let Some(b) = m.s2.markets.get(id) else {
                        continue;
                    };
                    let burnt: u64 = out
                        .transfers
                        .iter()
                        .filter(|t| t.from == Address::queue(*id) && t.to == Address::issuer())
                        .map(|t| t.amount)
                        .sum();
                    let retired = a.queue.retired + burnt - b.queue.retired;
                    if matches!(
                        (&act, &out.result),
                        (Action::EnterPool { .. }, Answer::Enter(_))
                    ) {
                        // The clock step's slice comes first; what is left of the rise is 4n's.
                        seen.by_entries += retired;
                    } else {
                        seen.by_rate += retired;
                    }
                    seen.generations += a.queue.qg - b.queue.qg;
                    for t in 0..2 {
                        let paid: u64 = out
                            .transfers
                            .iter()
                            .filter(|x| {
                                x.data.w == "exit"
                                    && x.from == Address::pool(*id)
                                    && x.token == [next.markets[id].base, next.markets[id].quote][t]
                            })
                            .map(|x| x.amount)
                            .sum();
                        seen.paid += paid as u128;
                    }
                }
                if out.more.leaver.left > 0 {
                    for ((who, mk), ends) in &m.s2.exit_ends {
                        let shares = |m: &Model| m.s2.exit_figures(who, *mk).map_or(0, |f| f.0);
                        if *ends <= now && shares(&next) < shares(&m) && now - ends > seen.late.0 {
                            seen.late = (now - ends, gap);
                        }
                    }
                }
                m = next;
                leavers.after(&m, now);
                let l = out.more.leaver;
                seen.leaver[0] += (l.left > 0) as u64;
                seen.leaver[1] += l.kept as u64;
                seen.leaver[2] += l.covers as u64;
                seen.leaver[3] += l.covers_inside as u64;
                seen.leaver[4] += l.shares;
                for (p1, p2) in pictures.iter_mut() {
                    if shadow_only {
                        break;
                    }
                    p1.step(who, &act, &out)
                        .and_then(|_| p1.agrees(&m))
                        .map_err(|t| said(format!("live: {t}")))?;
                    p2.step(&out);
                    p2.agrees(&m).map_err(|t| said(format!("live-2: {t}")))?;
                }
            }
            Err(text) => {
                // The service's own alarms never fire on honest input.
                if text.starts_with("fault:") && !shadow_only {
                    return Err(said(text));
                }
                assert!(
                    m == before,
                    "seed {seed}, step {i}: a refused action changed the state"
                );
                if text == "position too small" && market_of(&act) > 0 {
                    seen.per[market_of(&act) - 1].too_small += 1;
                }
                *seen.refused.entry(text).or_default() += 1;
            }
        }
    }
    seen.derived = pictures[0].1.derived;
    seen.waits = (leavers.ended, leavers.worst);
    seen.waiting = leavers.still(now);
    seen.span = now - 1000;
    seen.wait_total = leavers.total;
    Ok(seen)
}

const SEEDS: [u64; 3] = [11, 12, 13];
const STEPS: u32 = 1500;

/// A position holding under this many atoms of collateral is DUST for I16's measure: one atom of
/// it is then more than a hundredth of a per cent of it, and a cover's rounding (an atom a leg
/// and the fee's) is no longer small against the cushion.
const DUST: u64 = 10_000;

/// Run 5, I16 in the streams that borrow and cover (flavour 5, seeds 11 to 22), under the
/// rules as they stand less `faults` (`before`: the rules before the 21:00 decisions, planted):
/// takes that borrowed, cover steps, K6's losses, the largest, steps that broke I16 for a
/// position that is not dust, and for dust; then cover steps that took the whole debt, takes
/// whose legs ended before their first (`stopped` 2: K1a, K1b, K2), and the refusals
/// `covers come first` and `position too small`. And the first of the fifth.
fn held_streams(before: bool, faults: Faults) -> ([u64; 10], Option<String>) {
    let (mut row, mut first) = ([0u64; 10], None);
    let (mut cut, mut forgone, mut waited) = (0u32, 0u64, 0u32);
    let mut per = [PerMarket::default(); 3];
    for seed in 11..=22u64 {
        let seen = stream_under(seed, 5, STEPS, faults, faults != Faults::NONE, before)
            .unwrap_or_else(|t| panic!("{t}"));
        tally(&mut row, &seen);
        for i in 0..3 {
            per[i].add(&seen.per[i]);
        }
        cut += seen.cut;
        forgone += seen.forgone;
        waited += seen.waited;
        first = first.or(seen.first_real);
    }
    println!("    C4's bound in these 12 streams: {cut} clock steps charged less than was due, {forgone} atoms not charged; takings out that waited for covers (event 18): {waited}");
    println!("    PER MARKET in these 12 streams: {}", per_market(&per));
    (row, first)
}

fn tally(row: &mut [u64; 10], seen: &Seen) {
    row[0] += seen.borrows as u64;
    row[1] += seen.covers as u64;
    row[2] += seen.losses as u64;
    row[3] = row[3].max(seen.loss_most);
    row[4] += seen.broke_real as u64;
    row[5] += seen.broke_dust as u64;
    row[6] += seen.whole as u64;
    row[7] += seen.ended as u64;
    for (i, text) in [(8, "covers come first"), (9, "position too small")] {
        row[i] += seen.refused.get(text).copied().unwrap_or(0) as u64;
    }
}

/// The rules of PART ONE of the 21:00 decisions (points 1 to 4): points 5 and 6 planted off.
fn part_one() -> Faults {
    Faults::one(Fault::LeastOff)
        .with(Fault::CoverLeavesDust)
        .with(Fault::LeastUnderFloor)
        .with(Fault::NoCoverAhead)
    // (With the 22:30 decisions A, B, C in force, as in every row here.)
}

/// Run 5, "no default" in the streams that borrow and cover (flavour 5, 12 seeds of 1,500
/// steps). UNDER THE RULES AS THEY STAND every stream of this file asserts it after every
/// step (`stream_under`: I16 and "K6 books nothing", the seed in the text); here the same
/// streams are counted beside the rules before the coordinator's 21:00 decisions and beside
/// part one of them (K3's least cover, K1a, the tie; no least position, no cover ahead), and
/// the dust that point 5 closes is seen to come back with the least position planted off.
#[test]
fn the_streams_hold_no_default() {
    // Before 21:00 (run 5, 22:30: the streams' amounts are of size now, and the clock's K1,
    // the interest bound and the slice's limit are in force in every row; 19 Dec: and rule
    // 15's "a repayment never weakens", which re-pinned the rows that plant something off):
    // K6 books 23 times, the most 240,303; 19 steps leave a position of 10,000 atoms of
    // collateral or more that cannot be covered in full. The first, pinned. (19 Dec, R1: the
    // clock's K1 covers the sender's own and a `payBack` that sells nothing is accepted, in
    // force in every row: every row moved, the old figures are under the test.)
    let (written, first) = held_streams(true, Faults::NONE);
    println!("streams before 21:00: {written:?}; first: {first:?}");
    // Part one: one such step (what the cover ahead closes), and K6 books 4 times, 61 atoms
    // at most.
    let (one, none) = held_streams(false, part_one());
    println!("streams under part one: {one:?}");
    // The rules as they stand: nothing breaks and nothing is booked (asserted in the stream).
    let (held, _) = held_streams(false, Faults::NONE);
    println!("streams under the rules: {held:?}");
    // The least position planted off alone (the cover ahead stays): the dust is back.
    let (dusty, _) = held_streams(
        false,
        Faults::one(Fault::LeastOff)
            .with(Fault::CoverLeavesDust)
            .with(Fault::LeastUnderFloor),
    );
    println!("streams with the least position planted off: {dusty:?}");
    // K3's least cover planted off (tenth steps): K6 books a loss that is no dust.
    let (tenth, _) = held_streams(false, Faults::one(Fault::CoverNotToInside));
    println!("streams under the rules with tenth steps: {tenth:?}");
    assert_eq!(written, WRITTEN);
    let first = first.expect("a first failure");
    assert!(
        first.contains("erin owes 1211354 of token 1 of market 2 with collateral 16132")
            && first.contains("seed 12, flavour 5, step 567"),
        "{first}"
    );
    println!("part one, the first: {none:?}");
    assert_eq!(none.is_some(), one[4] > 0);
    assert_eq!(one, PART_ONE);
    assert_eq!(held, THE_RULES);
    // Seen red: without the least position K6 books 7 times (dust, 132 atoms at most). (Until
    // rule 15's "a repayment never weakens", 19 Dec, five steps also left dust short by I16's
    // measure and K6 booked 5 times; none is left short now.)
    assert_eq!(dusty, LEAST_OFF);
    assert!(dusty[2] > 0, "{dusty:?}");
    // (Part two: with the least position and the cover ahead in force, tenth steps book
    // nothing in these streams any more; they end 22 takes before their first leg where the
    // least cover ends 1. K3's least cover is held red by its own vectors and reports.)
    assert_eq!(tenth, TENTH);
}
// 19 Dec, rule 15 (a repayment never weakens) in force in every row: the three rows that
// plant something off were [487, 1_058, 21, 240_303, 22, 454, 47, 0, 0, 0],
// [487, 576, 3, 36, 1, 0, 36, 22, 28, 0] and [493, 602, 5, 89, 0, 5, 44, 19, 21, 0]; the
// rules as they stand and the tenth steps did not move.
// 19 Dec, R1 (the clock's K1 covers the sender's own position; a `payBack` that sells nothing
// is accepted), in force in every row: the five rows were
// [486, 1_058, 20, 240_303, 19, 457, 44, 0, 0, 0], [489, 571, 6, 41, 1, 0, 39, 22, 27, 0],
// [429, 222, 0, 0, 0, 0, 22, 2, 6, 252], [490, 605, 3, 89, 0, 0, 43, 20, 22, 0] and
// [427, 298, 0, 0, 0, 0, 21, 24, 6, 253]. Under the rules: 255 cover steps where 222 (the
// clock no longer passes over the sender), nothing short, nothing booked, as before.
// 19 Dec, K1 takes turns (the coordinator's decision on K1's order), in force in every row:
// the four rows that plant something off were [490, 1_197, 21, 240_303, 18, 416, 56, 0, 0, 0],
// [465, 592, 2, 73, 1, 0, 36, 21, 0, 0], [474, 635, 7, 132, 0, 0, 47, 21, 0, 0] and
// [429, 324, 0, 0, 0, 0, 20, 22, 0, 255]: fewer cover steps in each (18, 3, 2 and 2), nothing
// more short and nothing more booked. Under the rules as they stand no figure moved.
// 19 Dec, ruling C (the slice's cut, reading (alpha), the debt limit of the reserve above its
// floor, K1c after a paying slice), shape (a) and C4b's tokens test, in force in every row:
// the four rows that plant something off were [490, 1_179, 21, 240_303, 18, 416, 56, 0, 0, 0],
// [465, 589, 2, 73, 1, 0, 36, 21, 0, 0], [474, 633, 7, 132, 0, 0, 47, 21, 0, 0] and
// [429, 322, 0, 0, 0, 0, 20, 21, 0, 255], and the first failure of the first row was erin
// owing 1,194,295 with collateral 16,005 (the same seed, flavour and step). Under the rules
// as they stand NO FIGURE MOVED: nothing short, nothing booked, as before.
const WRITTEN: [u64; 10] = [489, 1_152, 19, 240_303, 26, 377, 55, 0, 0, 0];
const PART_ONE: [u64; 10] = [466, 596, 2, 73, 1, 0, 34, 24, 0, 0];
// 19 Dec (a cover made ahead pays the pool, K1b (b)): 222 cover steps, 22 of a whole debt,
// where 223 and 23 while the sender was paid; nothing short, nothing booked, as before.
const THE_RULES: [u64; 10] = [426, 255, 0, 0, 0, 0, 28, 1, 0, 246];
const LEAST_OFF: [u64; 10] = [475, 659, 7, 132, 0, 0, 47, 23, 0, 0];
const TENTH: [u64; 10] = [428, 322, 0, 0, 0, 0, 21, 21, 0, 255];
// 19 Dec, the 22:30 decision, E (what is taken out makes K1's covers first and is accepted
// with nothing moved while somebody is still outside; `covers come first` is said by no
// action), in force in every row: the five rows were
// [479, 1_202, 23, 240_303, 19, 563, 52, 0, 0, 0], [495, 587, 4, 61, 1, 0, 35, 22, 24, 0],
// [426, 255, 0, 0, 0, 0, 28, 1, 7, 246], [487, 622, 6, 132, 0, 0, 44, 21, 22, 0] and
// [431, 321, 0, 0, 0, 0, 20, 25, 8, 253]. Under the rules nothing moved but the refusal: the
// 7 takings out that were refused now go through after their own covers, and event 18 was
// sent 0 times in these 12 streams (once under part one, twice with tenth steps): two cover
// steps an action leave nobody outside here. Its case is the vector `hold-take-out`.

/// THE LONG RUN of `the_streams_hold_no_default`, for another machine (not part of the suite):
/// `EX_SEEDS` seeds from 11 (default 1,000; about 2 s a seed) under the rules as they stand.
/// Every stream asserts "no default" and "K6 books nothing" after every step; the first
/// failure is the test's, with its seed.
/// `cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
#[test]
#[ignore]
fn the_streams_hold_no_default_long() {
    let seeds: u64 = std::env::var("EX_SEEDS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(1_000);
    // `EX_FROM`: the first seed (default 11). `EX_ALL`: every failing seed is printed with its
    // text and the run goes on; it fails at the end if any did.
    let from: u64 = std::env::var("EX_FROM")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(11);
    let all = std::env::var("EX_ALL").is_ok();
    leaver_from_env();
    let mut row = [0u64; 10];
    let mut failed = vec![];
    let mut own_time = vec![];
    let mut pressed = [0u64; 5];
    let (mut weak, mut paid) = (0u32, 0u32);
    let (mut raw, mut only, mut own, mut cases) = (0u32, 0u32, 0u32, vec![]);
    let mut before_sale = 0u32;
    let (mut atoms_most, mut of_one, mut unmeasured) = (0u64, 0u32, 0u32);
    let (mut cut_short, mut nothing_sold) = (0u32, 0u32);
    let (mut waits, mut waiting) = ((0u32, 0u32), (0u32, 0u32));
    let mut per = [PerMarket::default(); 3];
    for seed in from..from + seeds {
        match stream_under(seed, 5, STEPS, Faults::NONE, false, false) {
            Ok(seen) => {
                for i in 0..3 {
                    per[i].add(&seen.per[i]);
                }
                waits = (waits.0 + seen.waits.0, waits.1.max(seen.waits.1));
                waiting = (waiting.0 + seen.waiting.0, waiting.1.max(seen.waiting.1));
                own_time.push(seen.span);
                for i in 0..5 {
                    pressed[i] += seen.leaver[i];
                }
                cut_short += seen.cut_short;
                nothing_sold += seen.nothing_sold;
                weak += seen.weak;
                raw += seen.weak_raw;
                only += seen.weak_interest_only;
                own += seen.weak_own_cover;
                before_sale += seen.weak_before_sale;
                atoms_most = atoms_most.max(seen.before_sale_most);
                of_one += seen.before_sale_of_one;
                unmeasured += seen.before_sale_unmeasured;
                cases.extend(seen.raw_cases.iter().cloned());
                paid += seen.paid_back;
                tally(&mut row, &seen)
            }
            Err(t) if all => {
                println!("FAILED seed {seed}: {t}");
                failed.push(seed)
            }
            Err(t) => panic!("{t}"),
        }
    }
    // THE BUILT RULE'S OWN FIGURES (rule 15, run 5), one line, to be read against the other
    // machine's run of the emulation (`EX_GUARD`, commit 9af1d4964a: 56 held, 8,220 repaid, 0
    // weaker, 32,604 borrows, 17,848 cover steps, 0 losses, 0 steps short, no failing seed).
    println!(
        "RULE 15, seeds {from}..{}: failing seeds {failed:?}; in the seeds that passed: payBacks that repaid {paid}; of them the break-even bound cut short {cut_short}; payBacks it left with nothing sold (accepted, nothing sold: the readings at rule 15, 19 Dec) {nothing_sold}; left their sender weaker {weak}; weaker by the raw figures (the debt before the action began) {raw}, of which by the interest of the action's own clock step only {only}, with his own position covered in the same action {own}, and by what the action did before its sale began (a found deposit repaid, somebody else covered: an atom of rounding), not by the sale {before_sale} (of them exactly one atom more owed when the sale begins than after the clock step alone: {of_one}; THE LARGEST SUCH DIFFERENCE: {atoms_most} atom(s); not measured: {unmeasured}); borrows {}; cover steps {}; K6 losses {}; steps short {} and of dust {} (I16 at the average AND at the pool as it stands, asserted after every step: a step short is a failing seed)",
        from + seeds, row[0], row[1], row[2], row[4], row[5]
    );
    for t in &cases {
        println!("weaker by the raw figures: {t}");
    }
    let span = spans(&mut own_time);
    println!(
        "THE LEAVER'S WAIT, seeds {from}..{}: waits ended {}, the longest {} s; still waiting at a stream's end {} (the longest so far {} s); A STREAM'S OWN TIME, first block to last: the shortest {} s, the median {} s, the longest {} s",
        from + seeds, waits.0, waits.1, waiting.0, waiting.1, span.0, span.1, span.2
    );
    if pressed != [0; 5] {
        println!("THE LEAVER'S-WAIT TRIAL, seeds {from}..{}: presses that moved shares {}, presses kept {}, cover steps a leaving caused {} (of positions inside their own line {}), shares that left by a press {}", from + seeds, pressed[0], pressed[1], pressed[2], pressed[3], pressed[4]);
    }
    assert_eq!(weak, 0, "rule 15: a repayment left its sender weaker");
    assert_eq!(
        raw,
        only + own + before_sale,
        "rule 15: a repayment is weaker by the raw figures and by its own sale"
    );
    assert!(
        failed.is_empty(),
        "{} seeds failed: {failed:?}",
        failed.len()
    );
    println!("{seeds} seeds under the rules: (borrows, cover steps, K6 losses, the largest, steps short that are not dust, of dust, covers of the whole debt, takes ended before their first leg, `covers come first`, `position too small`) {row:?}");
    println!(
        "PER MARKET, seeds {from}..{}: {}",
        from + seeds,
        per_market(&per)
    );
    assert_eq!(row[2..6], [0, 0, 0, 0], "{row:?}");
}

/// R1 (19 Dec), THE RAW CASES of seeds 0 to 300, always run. THE TWO THAT SOLD SOMETHING
/// (the two of the run before "nothing sold is accepted"): lower by the raw figures (the debt
/// before the action began) by the interest of the action's own clock step and by nothing
/// else (`interest_only`: the same sender's `poke` alone charges it; measured from there the
/// repayment did not weaken him). THE READING, at I17: never weaker than the position as time
/// left it at this action. AND TWO OF THE 27 THAT SOLD NOTHING and are lower by more than that
/// interest: seed 7's step 533 (TRACED: dave's sale sells nothing; his `payBack`'s own K1 looks
/// at frank, finds 244 of the owed token in frank's margin row and repays it, M2; the
/// repayment rounds the price of a debt share and dave owes 1,829,038 where his clock step
/// alone leaves 1,829,037: one atom, measured by `before_sale_atoms`). AND TWO OF THE SEVEN
/// THAT WERE "NOT TRACED" (LEFTOVER 1, 19 Dec; all seven are of this one kind): seed 76's step
/// 909 and seed 144's step 1137: the sender's OWN margin row held a deposit of the token he
/// owes (466,568; 6) that nothing had counted yet; the clock step alone counts and repays it
/// (his shares fall, what he owes less the deposit does not move), and the `payBack` ends in
/// the very state its clock step alone leaves: lower by the raw figures by the interest (25;
/// 1) and by nothing else. The measure used to ask his shares to stand still; it now asks
/// only that the clock step alone did not cover him.
/// Figures: CONTRACT-NOTES.md, "the decided small things".
#[test]
fn the_raw_cases_are_the_clock_steps_interest() {
    for (seed, step, figures, kind) in RAW_CASES {
        let seen = stream_under(seed, 5, STEPS, Faults::NONE, false, false)
            .unwrap_or_else(|t| panic!("{t}"));
        for t in &seen.raw_cases {
            println!("weaker by the raw figures: {t}");
        }
        assert_eq!(seen.weak, 0, "seed {seed}");
        assert_eq!(
            seen.weak_raw,
            seen.weak_interest_only + seen.weak_own_cover + seen.weak_before_sale,
            "seed {seed}"
        );
        let t = seen
            .raw_cases
            .iter()
            .find(|t| t.contains(step))
            .unwrap_or_else(|| panic!("seed {seed}: no raw case at {step}"));
        assert!(t.contains(figures) && t.contains(kind), "{t}");
    }
    // SEEN RED: seed 155 on the trace's rules (planted `RepayAnyPrice`; the shadow alone, so
    // that the stream goes past the step the checker names): the repayment of step 1332 is
    // lower by the raw figures by its own sale.
    let seen = stream(155, 5, 1_333, of_the_trace(), true).unwrap_or_else(|t| panic!("{t}"));
    assert!(
        seen.weak_raw > seen.weak_interest_only + seen.weak_own_cover + seen.weak_before_sale,
        "{:?}",
        seen.raw_cases
    );
    assert!(seen
        .raw_cases
        .iter()
        .any(|t| t.contains("step 1332 ") && t.contains(": NOT interest only (seed")));
    // The same step under rule 15 as it was and nothing else planted (so that the measure of
    // the sale has its accepted, nothing-sold `payBack` to compare with): still by the sale.
    let (mut m, now, who, act) = before_step(155, 5, 1332, of_the_trace());
    m.faults = Faults::one(Fault::RepayAnyPrice);
    let (next, _) = m.step(now, &who, &act).expect("accepted");
    assert!(weakens(&m, &next, &who, 1).1);
    assert!(!not_by_the_sale(&m, &next, &who, 1, now, &act));
}

/// (seed, the step, the figures of the case as the stream words them, what it is.)
const RAW_CASES: [(u64, &str, &str, &str); 5] = [
    (
        65,
        "step 841 ",
        "collateral 2211957, owed before the action 73410710, after its clock step alone 73410752 (interest 42), after the repayment collateral 2211955 and owed 73410669",
        ": interest only (seed",
    ),
    (
        132,
        "step 456 ",
        "collateral 29607, owed before the action 2059034, after its clock step alone 2059624 (interest 590), after the repayment collateral 29604 and owed 2059323",
        ": interest only (seed",
    ),
    (
        7,
        "step 533 ",
        "collateral 63377, owed before the action 1827993, after its clock step alone 1829037 (interest 1044), after the repayment collateral 63377 and owed 1829038",
        "; when its sale begins he owes 1 atom(s) more than after its clock step alone (seed",
    ),
    (
        76,
        "step 909 ",
        "collateral 425578, owed before the action 41438546, after its clock step alone 41438571 (interest 25), after the repayment collateral 425578 and owed 41438571",
        "his shares after the clock step alone fewer (a deposit found in his own row repaid): interest only (seed",
    ),
    (
        144,
        "step 1137 ",
        "collateral 10004, owed before the action 307154, after its clock step alone 307155 (interest 1), after the repayment collateral 10004 and owed 307155",
        "his shares after the clock step alone fewer (a deposit found in his own row repaid): interest only (seed",
    ),
];

/// Run 5, 19 Dec: THE SEED THE LONG RUN FOUND (the other machine, commit ba0d0c697b): seed 155
/// of the borrowing flavour booked a loss of 196,198 in a `poke` at step 1333. Always run:
/// under the rules as they stand this stream keeps "no default" and books nothing.
#[test]
fn seed_155_books_nothing() {
    stream_under(155, 5, STEPS, Faults::NONE, false, false).unwrap_or_else(|t| panic!("{t}"));
}

/// THE RULES OF THE LONG RUN'S TRACE (commit ba0d0c697b), planted: rule 15 as it was (any
/// price), and the two rules decided since that change what a stream reaches: nothing sold
/// refused `nothing done` (the readings at rule 15, 19 Dec) and the clock's K1 passing over
/// the sender's own position (19 Dec 01:20).
fn of_the_trace() -> Faults {
    Faults::one(Fault::RepayAnyPrice)
        .with(Fault::NothingSoldRefused)
        .with(Fault::ClockPassesOwn)
}

/// The same seed under rule 15 as it was (planted `RepayAnyPrice`, on the trace's rules): the
/// checker names the repayment that left its sender weaker, at its own step, one step before
/// K6 booked.
#[test]
fn seed_155_is_red_under_any_price() {
    let t = fuzz(155, 5, STEPS, of_the_trace())
        .err()
        .expect("the rule before run 5's word on rule 15");
    println!("{t}");
    assert!(
        t.contains("rule 15: a repayment left its sender weaker") && t.contains("step 1332"),
        "{t}"
    );
}

/// RULE 15 BY HAND, FROM THE LONG RUN'S TRACE (run 5, the coordinator's word on rule 15): step
/// 1332 of seed 155, on the state the rule before reaches (the trace's own; planted
/// `RepayAnyPrice` up to the step), sent under the rule and under the rule before.
///
/// Market 1, fee 1,000 ppm. The pool holds 975,017,828 base and 103,251,715,839 quote (105.897).
/// Bob owes `D` = 85,703,630 quote against `C` = 849,488 base: break-even 100.889, with the fee
/// 100.990. He sends `payBack(65,943,103, any price)`. A bid rests at 99.125 (793 / 8).
///
/// THE RULE. The pool is over his break-even, so the pool leg is made: the band (9b) lets the
/// pool take 20,572 base, for 2,178,472 quote (105.89 a base); the fee is 21 base, so 20,593
/// leave his row. The bid at 99.125 is under his break-even with the fee
/// (99.125 * 849,488 * 1,000,000 = 84,205,498,000,000 < 85,703,630 * 1,001,000 =
/// 85,789,333,630,000) and is NOT taken; it stays as it was. `stopped` = 3. He then owes
/// 83,525,159 (85,703,630 - 2,178,472, and one atom of M2's rounding) against 828,895:
/// `C' * D` = 828,895 * 85,703,630 = 71,039,310,388,850 >= `C * D'` = 849,488 * 83,525,159 =
/// 70,953,620,268,592: not weaker. He is inside his line, and could be covered in full at the
/// pool as it stands.
///
/// THE RULE BEFORE (planted). The same pool leg, then 643,275 base to the bid at 99.125 for
/// 63,764,634 quote: 663,847 base sold, 665 of fee. He owes 19,760,525 against 184,976:
/// 184,976 * 85,703,630 = 15,853,114,662,880 < 849,488 * 19,760,525 = 16,786,328,861,200:
/// WEAKER (break-even 106.83 where it was 100.89), outside his line, and short at the pool
/// as it stands; the next step's cover then books the loss the long run found.
#[test]
fn seed_155_step_1332_by_hand() {
    use ex_model::check2::{never_weaker, no_default_at};
    use ex_model::model::TakeResult;
    use ex_model::stage2::TakeMore;
    let (mut m, now, who, act) = before_step(155, 5, 1332, of_the_trace());
    assert_eq!(who, "bob");
    assert_eq!(
        act,
        Action::Two(Action2::PayBack {
            market: 1,
            amount: 65_943_103,
            worst_price: Ratio {
                quote: 1,
                base: u64::MAX
            }
        })
    );
    let key = ("bob".to_string(), 1);
    let figures = |m: &Model| {
        let p = &m.s2.positions[&key];
        (m.debt(1, 1, p.ds[1]), p.held)
    };
    let bid = (
        1,
        ex_model::math::BID,
        ex_model::Price { m: 793, x: -3 }.rank(),
    );
    assert_eq!(
        (m.markets[&1].x, m.markets[&1].y, m.markets[&1].fee_ppm),
        (975_017_828, 103_251_715_839, 1_000)
    );
    assert_eq!(figures(&m), (85_703_630, [849_488, 0]));
    // The rule.
    m.faults = Faults::NONE;
    let (next, out) = m.step(now, &who, &act).expect("accepted");
    assert_eq!(
        out.result,
        Answer::Take(TakeResult {
            base: 20_572,
            quote: 2_178_472,
            fee: 21,
            levels: 0
        })
    );
    assert_eq!(
        out.more.take,
        Some(TakeMore {
            borrowed: 0,
            repaid: 2_178_472,
            covers: 0,
            stopped: 3
        })
    );
    assert_eq!(figures(&next), (83_525_159, [828_895, 0]));
    assert_eq!(
        out.transfers.iter().map(|t| t.amount).collect::<Vec<_>>(),
        [20_593]
    );
    assert_eq!(
        next.levels[&bid], m.levels[&bid],
        "the bid at 99.125 is not touched"
    );
    assert!(next.inside_position(1, &next.s2.positions[&key]));
    never_weaker(&m, &who, &act, &next, &out).unwrap();
    no_default_at(&next, true).unwrap();
    // BOTH BOUND THIS SALE (the coordinator's readings at rule 15, 19 Dec, (3)): the band cut
    // the pool leg, and his own break-even passed over the bid that was left. `stopped` says
    // 3, the band's (above): 4, the break-even's own code, is said only of a sale no leg of
    // which the band ended. PLANTED (EvenCodeFirst: 4 goes before 3): 4 here, the same sale.
    let mut first = m.clone();
    first.faults = Faults::one(Fault::EvenCodeFirst);
    let (same, said) = first.step(now, &who, &act).expect("accepted");
    assert_eq!(figures(&same), figures(&next));
    assert_eq!(said.more.take.as_ref().map(|t| t.stopped), Some(4));
    // The rule before, planted.
    m.faults = Faults::one(Fault::RepayAnyPrice);
    let (next, out) = m.step(now, &who, &act).expect("accepted");
    assert_eq!(
        out.result,
        Answer::Take(TakeResult {
            base: 663_847,
            quote: 65_943_106,
            fee: 665,
            levels: 1
        })
    );
    assert_eq!(figures(&next), (19_760_525, [184_976, 0]));
    assert_eq!(
        out.transfers.iter().map(|t| t.amount).collect::<Vec<_>>(),
        [63_764_634, 643_275, 21_237]
    );
    assert!(!next.inside_position(1, &next.s2.positions[&key]));
    let weaker = never_weaker(&m, &who, &act, &next, &out).unwrap_err();
    assert!(
        weaker.contains("rule 15: a repayment left its sender weaker")
            && weaker.contains("collateral 849488 -> 184976"),
        "{weaker}"
    );
    assert!(no_default_at(&next, true).is_err());
}

#[test]
fn the_streams_keep_every_invariant() {
    for flavour in 0..6 {
        let mut all = Seen::default();
        let mut own_time = vec![];
        for seed in SEEDS {
            let seen = fuzz(seed, flavour, STEPS, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
            own_time.push(seen.span);
            for (k, n) in seen.accepted {
                *all.accepted.entry(k).or_default() += n;
            }
            for (k, n) in seen.refused {
                *all.refused.entry(k).or_default() += n;
            }
            all.band_stops += seen.band_stops;
            all.borrows += seen.borrows;
            all.covers += seen.covers;
            all.losses += seen.losses;
            all.loss_most = all.loss_most.max(seen.loss_most);
            all.paid_back += seen.paid_back;
            all.strangers += seen.strangers;
            all.by_rate += seen.by_rate;
            all.by_entries += seen.by_entries;
            all.generations += seen.generations;
            all.same_block += seen.same_block;
            all.derived = [
                all.derived[0] + seen.derived[0],
                all.derived[1] + seen.derived[1],
            ];
            all.swept += seen.swept;
            all.paid += seen.paid;
            all.legs += seen.legs;
            all.rows_done += seen.rows_done;
            all.by_bound += seen.by_bound;
            all.live_most = all.live_most.max(seen.live_most);
            all.short_most = all.short_most.max(seen.short_most);
            all.dust_most = all.dust_most.max(seen.dust_most);
            all.waits = (all.waits.0 + seen.waits.0, all.waits.1.max(seen.waits.1));
            all.waiting = (
                all.waiting.0 + seen.waiting.0,
                all.waiting.1.max(seen.waiting.1),
            );
        }
        let own = spans(&mut own_time);
        println!(
            "THE LEAVER'S WAIT, streams of flavour {flavour} (seeds {SEEDS:?}, {STEPS} steps each): waits ended {}, the longest {} s; still waiting at a stream's end {} (the longest so far {} s); a stream's own time, first block to last: the shortest {} s, the median {} s, the longest {} s",
            all.waits.0, all.waits.1, all.waiting.0, all.waiting.1, own.0, own.1, own.2
        );
        println!("flavour {flavour}: accepted {:?}", all.accepted);
        println!("flavour {flavour}: refused {:?}", all.refused);
        println!(
            "flavour {flavour}: takes ended at the band {}, strangers' deposits {}, shares retired by the rate {} and by entries {}, queue generations {}, actions sharing a block {}, exits derived {:?}, leavers paid {} atoms, swept to the pots {}",
            all.band_stops, all.strangers, all.by_rate, all.by_entries, all.generations, all.same_block, all.derived, all.paid, all.swept
        );
        println!(
            "flavour {flavour}: rule 18: {} slices of generations, {} rows went, {} generations opened beside one that still waited, at most {} waiting at once; the largest shortfall of a row was {} whole atoms (its earnings written down {} times); the most a generation left to a pot {} atoms ({} rows written down in it)",
            all.legs, all.rows_done, all.by_bound, all.live_most, all.short_most.0, all.short_most.1, all.dust_most.0, all.dust_most.1
        );
        // Not a stream of refusals: what the flavour is for was ACCEPTED.
        let least: &[(&str, u32)] = match flavour {
            0 => &[
                ("toMargin", 100),
                ("toSpot", 40),
                ("withdrawMargin", 30),
                ("take(margin)", 60),
                ("credit", 100),
                ("tokens.transfer", 50),
                ("exitPool", 100),
                ("claimExit", 30),
                ("cancelExit", 20),
                ("enterPool", 150),
                ("poke", 150),
                ("setParams", 30),
            ],
            1 => &[
                ("toMargin", 300),
                ("toSpot", 150),
                ("withdrawMargin", 100),
                ("credit", 300),
                ("tokens.transfer", 200),
                ("openMargin", 100),
                ("take(margin)", 100),
            ],
            2 => &[
                ("take", 600),
                ("take(margin)", 150),
                ("setParams", 100),
                ("poke", 250),
            ],
            3 => &[
                ("exitPool", 500),
                ("enterPool", 600),
                ("claimExit", 150),
                ("cancelExit", 100),
                ("poke", 250),
            ],
            5 => &[
                ("toMargin", 300),
                ("toSpot", 150),
                ("take(margin)", 200),
                // (Run 5, 22:30: the flavour draws amounts of size, at or over the least
                // position nine times in ten: 32 `payBack`s are accepted in these seeds,
                // the floor is back at 20.)
                ("payBack", 20),
                // (Run 5: K1 before every take and, since 22:30, after every clock step's
                // interest covers to inside and leaves rule 14 little; since 19 Dec 01:20
                // the clock's K1 covers the sender's own position too: 3 of the `cover`s
                // sent find something. The cover steps are counted below.)
                // (22:30, E: `toSpot`, `withdrawMargin` and a lend order's `cancel` make
                // cover steps too: 2 of the `cover`s sent still find something.)
                ("cover", 2),
                ("poke", 200),
            ],
            _ => &[
                ("exitPool", 500),
                ("enterPool", 300),
                ("claimExit", 150),
                ("cancelExit", 100),
                ("poke", 250),
                ("setParams", 60),
            ],
        };
        for (action, n) in least {
            assert!(
                all.accepted.get(action).copied().unwrap_or(0) >= *n,
                "flavour {flavour}: {action} accepted {:?} times",
                all.accepted.get(action)
            );
        }
        match flavour {
            1 => assert!(
                all.strangers >= 150,
                "strangers' deposits {}",
                all.strangers
            ),
            2 => assert!(
                all.band_stops >= 200,
                "takes ended at the band {}",
                all.band_stops
            ),
            5 => {
                println!("flavour 5: takes that borrowed {}, cover steps {}, K6 losses {} (the largest {}), payBacks that repaid {}", all.borrows, all.covers, all.losses, all.loss_most, all.paid_back);
                // (Run 5: K6 is not asked to be worked any more: under the rules it books
                // nothing but dust, pinned in `the_streams_hold_no_default`, and its accounting
                // is held by the vectors made by hand.)
                assert!(
                    // (Run 5, 22:30, amounts of size: 113 borrows, 61 cover steps, 32
                    // repayments seen. The floors: 50, 40, 20. A cover step now takes
                    // the least that leaves the position inside, one step where a tenth
                    // of the debt took several: 80 steps are not there to be made.)
                    all.borrows >= 50 && all.covers >= 40 && all.paid_back >= 20,
                    "2c and 2d were not worked: {} borrows, {} covers, {} losses, {} payBacks",
                    all.borrows,
                    all.covers,
                    all.losses,
                    all.paid_back
                );
                assert_eq!(all.losses, 0, "K6 booked {}", all.loss_most);
            }
            3 => assert!(
                all.by_rate > 0
                    && all.by_entries > 0
                    && all.generations >= 20
                    && all.derived[0] > 1000
                    && all.derived[1] > 0,
                "the queue was not worked"
            ),
            4 => {
                // The set-up was done: generations were closed by their bound, several waited at once, and the queue was busy.
                assert!(
                    all.by_bound >= 10
                        && all.live_most >= 2
                        && all.rows_done >= 100
                        && all.legs >= 1000,
                    "rule 18's bound was not reached"
                );
                assert!(
                    all.refused.get("exit queue busy").copied().unwrap_or(0) >= 5,
                    "`exit queue busy` was not reached"
                );
            }
            _ => assert!(all.same_block >= 1000),
        }
        for alarm in [
            "fault: margin",
            "fault: exit",
            "fault: paid",
            "fault: due",
            "fault: spot",
            "fault: row",
            "fault: pool due",
        ] {
            assert!(
                !all.refused.contains_key(alarm),
                "`{alarm}` on honest input"
            );
        }
    }
}

/// Two runs of a seed are equal; another seed and another flavour differ.
#[test]
fn the_streams_are_deterministic() {
    let a = fuzz(7, 0, 300, Faults::NONE).unwrap();
    assert!(a == fuzz(7, 0, 300, Faults::NONE).unwrap());
    assert!(a != fuzz(8, 0, 300, Faults::NONE).unwrap());
    assert!(a != fuzz(7, 3, 300, Faults::NONE).unwrap());
}

/// The shadow alone (the model's own `check` is not asked, and its alarms
/// count as refusals) sees the fault that was reported against rule 18's
/// first text, and a row paid twice: it is not the model checking itself.
#[test]
fn the_shadow_alone_sees_a_leaver_paid_short() {
    for (fault, promise) in [
        (Fault::ExitAccNarrow, "rule 18 (a)"),
        (Fault::ClaimPaysAgain, "rule 18 (c)"),
    ] {
        let found = SEEDS
            .iter()
            .find_map(|seed| stream(*seed, 4, STEPS, Faults::one(fault), true).err());
        let text = found.unwrap_or_else(|| panic!("{fault:?}: the shadow saw nothing"));
        println!("{fault:?}: {}", &text[..text.len().min(200)]);
        assert!(
            text.starts_with(promise),
            "{fault:?}: expected {promise}, got {text}"
        );
    }
}

/// No vanity: with a fault planted in the model the SAME streams report
/// the invariant that fault breaks. Two faults of the band are not here
/// because they break no invariant a stream can see (a level beyond the
/// band left unfilled; a pool beyond its band refusing the trade back):
/// `BandOnLevelLegs` and `BandFarPoolFrozen` are held by the `band`
/// vectors alone. One of the queue is not here either: `SliceLeftoverToOne`
/// shows only when three generations hold waiting shares and a slice
/// leaves two shares over; the streams never hold more than two (a small
/// old generation is the first a slice empties), so the vector
/// `exit-queue-three-generations` holds it.
///
/// Of borrowing and covering the streams find the faults that break the
/// books (a row not counted, a reward from the wrong row, SD lowered by
/// the wrong figure, the average not moved, a leg past the band). They
/// do NOT find the faults that put one allowed-looking figure in the
/// place of another: `SharesAfterDebt`, `InterestAfterStep`,
/// `PayBackPenalty`, `CreationAtReference`, `ToSpotByCreation`,
/// `LossFromOwed` (retired since: 22:30, H), `CoverOldestFirst`, `K1Unbounded`, `K1CoversOwn`
/// (27,000 actions each, 2026-12-18, no invariant failed; `K1CoversOwn`
/// is the rule since run 4, and its opposite `K1PassesOwn` was not put
/// through these streams). Those are
/// held by their vector families and by `tests/k2.rs`, not here.
#[test]
fn the_streams_find_each_planted_fault() {
    let cases: &[(&[Fault], &[&str])] = &[
        (&[Fault::MarginOtherTerms], &["rule 22"]),
        (&[Fault::MarginBeneficiaryTerms], &["rule 22"]),
        (&[Fault::HeldByAmountNamed], &["I9"]),
        (&[Fault::MoveKeepsHeld], &["I9"]),
        (&[Fault::WithdrawToSpot], &["I10"]),
        (&[Fault::MoveAnyToken], &["I9", "I10"]),
        (&[Fault::MarginDeliveryToSpot], &["I10"]),
        (&[Fault::SpotTakeFromMargin], &["I10", "S2"]),
        (&[Fault::MakerMarginDebit], &["fault: margin"]),
        (&[Fault::MakerMarginDebit, Fault::GuardS2Removed], &["S2"]),
        (&[Fault::RefFromPool], &["I14"]),
        (&[Fault::AverageAfterTrade], &["C2"]),
        (&[Fault::ClockIgnoresGap], &["C2"]),
        (&[Fault::ParamsBeforeClock], &["C2", "I12", "18s"]),
        (&[Fault::CushionNotTied], &["rule 21"]),
        (&[Fault::KeptBitCleared], &["rule 20"]),
        (&[Fault::OpenAnySender], &["rule 20"]),
        (&[Fault::ParamsAnySender], &["rule 21"]),
        (&[Fault::ExitNoCarry], &["18s"]),
        (&[Fault::CarryKeptAcrossParams], &["I12"]),
        (&[Fault::SliceIgnoresGapCap], &["I12"]),
        (&[Fault::SliceIgnoresFloor], &["I6"]),
        (&[Fault::UnitsNotProRata], &["rule 18"]),
        (&[Fault::EntrantMintedTwice], &["I5"]),
        (&[Fault::BurnAtSlice], &["I13", "I5'"]),
        (&[Fault::ClaimPaysAgain], &["I12", "fault: exit"]),
        (&[Fault::CancelKeepsStake], &["I5'", "rule 18"]),
        (&[Fault::ExitDustKept], &["I12"]),
        (&[Fault::ExitDustToReserve], &["I12"]),
        (&[Fault::SlicePaysLeavers], &["I13"]),
        (&[Fault::ExitAccNarrow], &["I12", "18s"]),
        (&[Fault::ExitRemainderDropped], &["I12", "18s"]),
        (&[Fault::ExitCapIgnored], &["rule 18"]),
        (&[Fault::ExitBusyIgnored], &["rule 18"]),
        (&[Fault::SliceOldestOnly], &["18s"]),
        (&[Fault::SliceLeftoverNewest], &["18s"]),
        (&[Fault::ExitMoveDoubles], &["I5'", "rule 18"]),
        (&[Fault::QueueEventDifference], &["live-2: queue"]),
        (&[Fault::PositionEventMissing], &["live-2: position"]),
        (&[Fault::ClockEventOnlyOnMove], &["live-2: clock"]),
        (&[Fault::RepayLowersByAmount], &["I1"]),
        (&[Fault::CoverFromSpot], &["fault: spot"]),
        (&[Fault::RewardFromPool], &["I10"]),
        (&[Fault::CoverWithoutCount], &["I9"]),
        // (Run 5: with K1a an entry's conversion is not made while somebody is outside; covers
        // made after it change the pool under an entry already worked out, and I1 sees that
        // before I14 sees a band.)
        (&[Fault::CoversAfterLegs], &["I14", "I1"]),
        (&[Fault::AverageNotCarried], &["C2"]),
    ];
    for (faults, expected) in cases {
        let set = faults.iter().fold(Faults::NONE, |s, f| s.with(*f));
        // The faults of rule 18's bound and of several generations show in flavour 4, those of borrowing and
        // covering in flavour 5: it is asked first for them.
        let first = if faults.iter().any(|f| {
            matches!(
                f,
                Fault::ExitCapIgnored
                    | Fault::ExitBusyIgnored
                    | Fault::SliceOldestOnly
                    | Fault::SliceLeftoverNewest
                    | Fault::ExitMoveDoubles
            )
        }) {
            4
        } else if faults.iter().any(|f| {
            matches!(
                f,
                Fault::RepayLowersByAmount
                    | Fault::CoverFromSpot
                    | Fault::RewardFromPool
                    | Fault::CoverWithoutCount
                    | Fault::CoversAfterLegs
                    | Fault::AverageNotCarried
            )
        }) {
            5
        } else {
            0
        };
        let search = |seeds: &[u64]| {
            (0..6).map(|i| (first + i) % 6).find_map(|flavour| {
                seeds
                    .iter()
                    .find_map(|seed| fuzz(*seed, flavour, STEPS, set).err())
            })
        };
        // (Run 5: rule 21's tie refuses some of the operator's settings, and a fault whose
        // state three seeds no longer reach is looked for in six more.)
        let found = search(&SEEDS).or_else(|| search(&[14, 15, 16, 17, 18, 19]));
        let text =
            found.unwrap_or_else(|| panic!("{faults:?}: 81,000 actions and no invariant failed"));
        println!("{faults:?}: {}", &text[..text.len().min(130)]);
        assert!(
            expected.iter().any(|e| text.starts_with(e)),
            "{faults:?}: expected one of {expected:?}, got {text}"
        );
    }
}

/// THE COARSE MARKETS (19 Dec; flavour 6, seeds 11 to 22, 1,500 steps each, on the fixture
/// with the grown coarse rows). What the streams did there: the ten figures of `tally`, each
/// market by itself, and rule 15's line (repayments that left their sender weaker; weaker by
/// the raw figures and not explained).
fn coarse_streams(
    faults: Faults,
    seeds: std::ops::Range<u64>,
) -> ([u64; 10], [PerMarket; 3], [u32; 2]) {
    let (mut row, mut per, mut rule15) = ([0u64; 10], [PerMarket::default(); 3], [0u32; 2]);
    for seed in seeds {
        let seen = stream_under(seed, 6, STEPS, faults, faults != Faults::NONE, false)
            .unwrap_or_else(|t| panic!("{t}"));
        tally(&mut row, &seen);
        for i in 0..3 {
            per[i].add(&seen.per[i]);
        }
        rule15[0] += seen.weak;
        rule15[1] +=
            seen.weak_raw - (seen.weak_interest_only + seen.weak_own_cover + seen.weak_before_sale);
    }
    (row, per, rule15)
}

/// The floors of a coarse market: it borrowed, covered and repaid, and the COARSE token
/// itself (`coarse`: its place, 0 base, 1 quote) was borrowed and covered.
fn worked(p: &PerMarket, coarse: usize) -> bool {
    let sum = |a: [u32; 2]| a[0] + a[1];
    sum(p.borrows) >= 40
        && sum(p.covers) >= 10
        && sum(p.repaid) >= 5
        && p.borrows[coarse] >= 10
        && p.covers[coarse] >= 3
}

/// 19 Dec, THE STREAMS AND THE COARSE TOKENS. The least position is counted in atoms
/// (10,000; its floor 8,355 is what keeps a cover from being short by rounding), so in the
/// fixture of flavours 0 to 5 nobody can borrow the coarse token of markets 2 and 3 (the
/// figures are at `start_as`), and "no loss in 1,000 streams" said little about coarse
/// tokens. Flavour 6 runs the borrowing mix on rows where the least position is an
/// ordinary size, mostly in those two markets, with borrowing draws of one to a few least
/// positions. ALWAYS RUN, 12 seeds: every step keeps every invariant, "no default" (I16,
/// at the average and at the pool as it stands) and "K6 books nothing" (asserted in the
/// stream, the seed in the text), rule 15's line holds, and each coarse market WORKED:
/// borrows, cover steps and repayments over their floors, the coarse token borrowed and
/// covered. SEEN RED: with the least position counted on the wrong row (planted
/// `LeastWrongSide`) no position can be opened and the floors fail.
#[test]
fn the_coarse_markets_borrow_cover_and_repay() {
    let (row, per, rule15) = coarse_streams(Faults::NONE, 11..23);
    println!("coarse streams under the rules: (borrows, cover steps, K6 losses, the largest, steps short that are not dust, of dust, covers of the whole debt, takes ended before their first leg, `covers come first`, `position too small`) {row:?}");
    println!(
        "PER MARKET in these 12 coarse streams: {}",
        per_market(&per)
    );
    assert_eq!(row[2..6], [0, 0, 0, 0], "{row:?}");
    assert_eq!(rule15, [0, 0], "rule 15 in the coarse streams");
    // Market 2's coarse token is its base (precision 0), market 3's its quote.
    assert!(worked(&per[1], 0), "market 2 was not worked: {:?}", per[1]);
    assert!(worked(&per[2], 1), "market 3 was not worked: {:?}", per[2]);
    let (_, off, _) = coarse_streams(Faults::one(Fault::LeastWrongSide), 11..23);
    println!(
        "PER MARKET with the least position on the wrong row: {}",
        per_market(&off)
    );
    assert!(!worked(&off[1], 0) && !worked(&off[2], 1), "{off:?}");
}

/// THE LONG RUN of the coarse streams, for another machine (not part of the suite):
/// `EX_SEEDS` seeds (default 1,000) from `EX_FROM` (default 11) of flavour 6, about 2 s a
/// seed. Every stream asserts "no default" and "K6 books nothing" after every step; the
/// first failure is the test's, with its seed.
/// `cargo test --test fuzz2 the_coarse_streams_hold_no_default_long -- --ignored --nocapture`
#[test]
#[ignore]
fn the_coarse_streams_hold_no_default_long() {
    let env = |name: &str, or: u64| {
        std::env::var(name)
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(or)
    };
    let (seeds, from) = (env("EX_SEEDS", 1_000), env("EX_FROM", 11));
    let (row, per, rule15) = coarse_streams(Faults::NONE, from..from + seeds);
    println!("{seeds} coarse seeds under the rules: (borrows, cover steps, K6 losses, the largest, steps short that are not dust, of dust, covers of the whole debt, takes ended before their first leg, `covers come first`, `position too small`) {row:?}");
    println!(
        "PER MARKET, coarse seeds {from}..{}: {}",
        from + seeds,
        per_market(&per)
    );
    println!("RULE 15, coarse seeds: repayments that left their sender weaker {}; weaker by the raw figures and not explained {}", rule15[0], rule15[1]);
    assert_eq!(row[2..6], [0, 0, 0, 0], "{row:?}");
    assert_eq!(rule15, [0, 0]);
}

/// THE LEAVER'S-WAIT TRIAL IN THE STREAMS (run 5, 19 Dec): MEASURED, NOT A RULE; printed,
/// nothing promised. `EX_SEEDS` seeds (default 3) from `EX_FROM` (default 11) of each of the
/// seven flavours, 1,500 steps each, under the rules (A) and under each of the trial's shapes
/// (`s2.leaver`): the same two figures of the leaver's wait, a stream's own time, what a
/// leaving's covers did, and whether every check held (a stream that fails one stops there:
/// its seed and the text are a RESULT of the trial).
#[test]
#[ignore]
fn the_leavers_wait_trial_in_the_streams() {
    use ex_model::stage2::LeaverTrial;
    let env = |name: &str, or: u64| {
        std::env::var(name)
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(or)
    };
    let (seeds, from) = (env("EX_SEEDS", 3), env("EX_FROM", 11));
    // `EX_FLAVOURS=5,6`: only these flavours (default: all seven).
    let flavours: Vec<usize> = std::env::var("EX_FLAVOURS").map_or((0..7).collect(), |t| {
        t.split(',').filter_map(|f| f.trim().parse().ok()).collect()
    });
    for (name, shape) in [
        ("A  as built", LeaverTrial::Off),
        ("B0 within the limit", LeaverTrial::WithinLimit),
        ("B1 a lender's notice", LeaverTrial::Notice),
        ("B2 to the debt limit", LeaverTrial::ToLimit),
    ] {
        LEAVER.with(|c| c.set(shape));
        let (mut waits, mut waiting) = ((0u32, 0u32), (0u32, 0u32));
        let (mut own_time, mut pressed, mut failed) = (vec![], [0u64; 5], vec![]);
        let (mut covers, mut borrows, mut losses, mut broke) = (0u32, 0u32, 0u32, 0u32);
        let mut by_flavour = vec![];
        let (mut total, mut late) = (0u64, (0u32, 0u32));
        for &flavour in &flavours {
            let (mut w, mut still) = ((0u32, 0u32), (0u32, 0u32));
            for seed in from..from + seeds {
                match stream_under(seed, flavour, STEPS, Faults::NONE, false, false) {
                    Ok(seen) => {
                        w = (w.0 + seen.waits.0, w.1.max(seen.waits.1));
                        still = (still.0 + seen.waiting.0, still.1.max(seen.waiting.1));
                        own_time.push(seen.span);
                        total += seen.wait_total;
                        late = late.max(seen.late);
                        for i in 0..5 {
                            pressed[i] += seen.leaver[i];
                        }
                        covers += seen.covers;
                        borrows += seen.borrows;
                        losses += seen.losses;
                        broke += seen.broke_real + seen.broke_dust;
                    }
                    Err(t) => failed.push(format!("flavour {flavour} seed {seed}: {t}")),
                }
            }
            waits = (waits.0 + w.0, waits.1.max(w.1));
            waiting = (waiting.0 + still.0, waiting.1.max(still.1));
            by_flavour.push(format!(
                "{flavour}: {} / {} s; {} / {} s",
                w.0, w.1, still.0, still.1
            ));
        }
        LEAVER.with(|c| c.set(LeaverTrial::Off));
        let own = spans(&mut own_time);
        println!(
            "THE LEAVER'S-WAIT TRIAL, streams, {name} (seeds {from}..{} of flavours {flavours:?}, {STEPS} steps each): waits ended {}, the longest {} s, their mean {} s; still waiting at a stream's end {} (the longest so far {} s). A stream's own time: the shortest {} s, the median {} s, the longest {} s. Presses that moved shares {} (the longest a request had stood past its notice's end at such a press: {} s, in a step whose own jump of the clock was {} s), presses kept {}, cover steps a leaving caused {} (of positions inside their own line {}), shares that left by a press {}. All cover steps {}, takes that borrowed {}, K6's losses {}, steps short of no default {}. Streams that failed a check: {}{}",
            from + seeds, waits.0, waits.1, total / waits.0.max(1) as u64, waiting.0, waiting.1, own.0, own.1, own.2,
            pressed[0], late.0, late.1, pressed[1], pressed[2], pressed[3], pressed[4],
            covers, borrows, losses, broke,
            failed.len(),
            failed.first().map_or(String::new(), |t| format!("; the first: {}", t.chars().take(600).collect::<String>()))
        );
        println!(
            "    by flavour (ended / longest; still waiting / longest so far): {}",
            by_flavour.join(" | ")
        );
        for t in failed.iter().skip(1) {
            println!(
                "    also failed: {}",
                t.chars().take(300).collect::<String>()
            );
        }
    }
}

/// THE STREAMS' ALARM AT A ROW THAT CANNOT PAY (19 Dec, the coordinator's audit of what can
/// make a cover step fail: "no action of a stream is ever refused in the ledger's words for a
/// transfer `ex` itself makes that is not the sender's own payment"). The model answers such
/// a refusal `fault: row` (model.rs `send`), and every stream fails on a refusal that begins
/// `fault:`. IT FOUND A REAL THING: a margin take's borrow was sent without asking the row
/// (rule 9m; `pool is lent out` since). Seed 17 of flavour 5 reaches it at step 348 (carol's
/// margin sale of 20,000,000,000 in market 3, whose row of base cannot lend it).
/// PLANTED (BorrowRowUnasked, the test of the row taken out): the stream is red, `fault: row`.
/// THE ALARM'S OWN PLANT (RowAlarmOff, the ledger's words let through): the same stream with
/// the same fault runs to its end, the take one more `insufficient funds` among its refusals:
/// the run that goes green and should be red.
#[test]
fn the_streams_alarm_at_a_row_that_cannot_pay() {
    let honest = fuzz(17, 5, STEPS, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
    assert_eq!(honest.refused.get("pool is lent out"), Some(&1));
    let unasked = Faults::one(Fault::BorrowRowUnasked);
    let red = fuzz(17, 5, STEPS, unasked).err().expect("the alarm");
    assert!(
        red.starts_with("fault: row (seed 17, flavour 5, step 348 "),
        "{red}"
    );
    let blind =
        fuzz(17, 5, STEPS, unasked.with(Fault::RowAlarmOff)).unwrap_or_else(|t| panic!("{t}"));
    assert_eq!(blind.refused.get("pool is lent out"), None);
    assert_eq!(
        blind
            .refused
            .get("insufficient funds")
            .copied()
            .unwrap_or(0),
        honest
            .refused
            .get("insufficient funds")
            .copied()
            .unwrap_or(0)
            + 1
    );
    // (The due figure itself: no stream of these seeds holds one, so none sends `claimDue`.)
    assert_eq!(honest.accepted.get("claimDue"), None);
}
