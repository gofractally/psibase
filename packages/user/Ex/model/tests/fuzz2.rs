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
//! the operator moving `exit_generations_max`.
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

fn start(faults: Faults, bits: u32) -> Model {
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
    for (base, quote, x, y, fee) in [
        (1u32, 2u32, 1_000_000_000u64, 100_000_000_000u64, 1000u32),
        (3, 2, 50_000, 7_000_000, 3000),
        (4, 1, 4_000_000_000, 90_000, 0),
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
const WEIGHTS: [[u64; 23]; 6] = [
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
];

fn action(rng: &mut Rng, m: &Model, flavour: usize) -> (&'static str, Action) {
    let market = if rng.below(40) == 0 {
        9
    } else {
        1 + rng.below(3) as u32
    };
    let (base, quote, share) = m
        .markets
        .get(&market)
        .map_or((1, 2, 0), |k| (k.base, k.quote, k.share_token));
    let usual = match market {
        1 => 2_000_000,
        2 => 300,
        _ => 20_000_000,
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
    let sized = |rng: &mut Rng, usual: u64| {
        if flavour == 5 && rng.below(10) != 0 {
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
            amount: sized(rng, usual),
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
                amount: sized(rng, usual),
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
                sized(rng, usual * 40)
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

#[derive(Default, PartialEq, Debug)]
struct Seen {
    /// A MEASURE (run 5, seed 155): steps that first left a position short AT THE POOL AS IT
    /// STANDS while I16 (at the average) held, by the action's name; and the first.
    short_now: BTreeMap<&'static str, u32>,
    first_now: Option<String>,
    /// A MEASURE: accepted `payBack`s that left their sender's own position weaker (`weakens`).
    weak: u32,
    /// `EX_GUARD` (a measuring aid): `payBack`s not sent because they would weaken their sender.
    guarded: u32,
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

thread_local! {
    /// The measuring aid `EX_GUARD` for one test's own streams (a test runs on its own thread).
    static GUARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether `who`'s position in `market` is WEAKER in `next` than in `m`: for a token it still
/// owes, collateral over debt is lower (`C' * D < C * D'`, exact). Debt and collateral as I16
/// reads them (M1 first: the row's own balance of the owed token repays).
fn weakens(m: &Model, next: &Model, who: &str, market: u32) -> bool {
    let read = |m: &Model, t: usize| -> Option<(u128, u128)> {
        let mk = m.markets.get(&market)?;
        let p = m.s2.positions.get(&(who.to_string(), market))?;
        if p.ds[t] == 0 {
            return None;
        }
        let row = Address::margin(who, market);
        let tokens = [mk.base, mk.quote];
        let d = m
            .debt(market, t, p.ds[t])
            .saturating_sub(m.ledger.balance(&row, tokens[t]));
        Some((m.ledger.balance(&row, tokens[1 - t]) as u128, d as u128))
    };
    (0..2).any(|t| match (read(m, t), read(next, t)) {
        (Some((c, d)), Some((c1, d1))) => d1 > 0 && c1 * d < c * d1,
        _ => false,
    })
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
    // Flavour 5 has BORROW and COVER open; the others run the parts of 2a, 2b and 2f alone.
    let mut m = start(faults, if flavour == 5 { 47 } else { 35 });
    check_state(&m)?;
    let mut seen = Seen::default();
    let mut shadow = Shadow::default();
    let mut pictures = vec![(Picture::read(&m), Picture2::read(&m))];
    let mut now = 1000u32;
    let guard = GUARD.with(|g| g.get()) || std::env::var("EX_GUARD").is_ok();
    let mut short_before = false;
    for i in 0..steps {
        if i == steps / 2 {
            pictures.push((Picture::read(&m), Picture2::read(&m)));
        }
        // The clock: mostly the same block or the next second; now and then a long gap.
        let gap = match rng.below(40) {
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
        };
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
        // MEASURING AID (run 5, 19 Dec, seed 155; no rule is built): with `EX_GUARD` set, a
        // `payBack` that would leave its sender's own position WEAKER (collateral over debt
        // lower than before) is not sent, as if rule 15 refused it. For the measure of what
        // the candidate mend of rule 15 closes and what it stops.
        if guard {
            if let Action::Two(Action2::PayBack { market, .. }) = &act {
                if let Ok((next, _)) = m.step(now, who, &act) {
                    if weakens(&m, &next, who, *market) {
                        seen.guarded += 1;
                        continue;
                    }
                }
            }
        }
        match m.step(now, who, &act) {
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
                // Run 5, the 21:00 decisions' THEN: under the rules as they stand "no
                // default" (I16) and "K6 books nothing" are asserted after EVERY step of
                // EVERY stream of this file, the seed in the text. No switch.
                if faults == Faults::NONE {
                    if let Some(l) = out.more.losses.first() {
                        return Err(said(format!("K6 booked a loss: {l:?}")));
                    }
                    ex_model::check2::no_default(&next).map_err(&said)?;
                    let short = ex_model::check2::no_default_at(&next, true);
                    if let (Err(t), false) = (&short, short_before) {
                        *seen.short_now.entry(name(&act)).or_default() += 1;
                        if std::env::var("EX_NOW").is_ok() {
                            eprintln!("SHORT-NOW {}", said(t.clone()));
                        }
                        seen.first_now.get_or_insert(said(t.clone()));
                    }
                    short_before = short.is_err();
                }
                if let Action::Two(Action2::PayBack { market, .. }) = &act {
                    seen.weak += weakens(&m, &next, who, *market) as u32;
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
                m = next;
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
                *seen.refused.entry(text).or_default() += 1;
            }
        }
    }
    seen.derived = pictures[0].1.derived;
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
    let (mut cut, mut forgone) = (0u32, 0u64);
    for seed in 11..=22u64 {
        let seen = stream_under(seed, 5, STEPS, faults, faults != Faults::NONE, before)
            .unwrap_or_else(|t| panic!("{t}"));
        tally(&mut row, &seen);
        cut += seen.cut;
        forgone += seen.forgone;
        first = first.or(seen.first_real);
    }
    println!("    C4's bound in these 12 streams: {cut} clock steps charged less than was due, {forgone} atoms not charged");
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
    // the interest bound and the slice's limit are in force in every row): K6 books 21
    // times, the most 240,303; 22 steps leave a position of 10,000 atoms of collateral or
    // more that cannot be covered in full. The first, pinned.
    let (written, first) = held_streams(true, Faults::NONE);
    println!("streams before 21:00: {written:?}; first: {first:?}");
    // Part one: one such step (what the cover ahead closes), and K6 books 3 times, 36 atoms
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
        first.contains("erin owes 1195312 of token 1 of market 2 with collateral 16010")
            && first.contains("seed 12, flavour 5, step 567"),
        "{first}"
    );
    println!("part one, the first: {none:?}");
    assert_eq!(none.is_some(), one[4] > 0);
    assert_eq!(one, PART_ONE);
    assert_eq!(held, THE_RULES);
    // Seen red: without the least position five steps leave dust short and K6 books 5 times.
    assert_eq!(dusty, LEAST_OFF);
    assert!(dusty[5] > 0 && dusty[2] > 0, "{dusty:?}");
    // (Part two: with the least position and the cover ahead in force, tenth steps book
    // nothing in these streams any more; they end 24 takes before their first leg where the
    // least cover ends 2. K3's least cover is held red by its own vectors and reports.)
    assert_eq!(tenth, TENTH);
}
const WRITTEN: [u64; 10] = [487, 1_058, 21, 240_303, 22, 454, 47, 0, 0, 0];
const PART_ONE: [u64; 10] = [487, 576, 3, 36, 1, 0, 36, 22, 28, 0];
// 19 Dec (a cover made ahead pays the pool, K1b (b)): 222 cover steps, 22 of a whole debt,
// where 223 and 23 while the sender was paid; nothing short, nothing booked, as before.
const THE_RULES: [u64; 10] = [429, 222, 0, 0, 0, 0, 22, 2, 6, 252];
const LEAST_OFF: [u64; 10] = [493, 602, 5, 89, 0, 5, 44, 19, 21, 0];
const TENTH: [u64; 10] = [427, 298, 0, 0, 0, 0, 21, 24, 6, 253];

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
    let mut row = [0u64; 10];
    let (mut failed, mut guarded) = (vec![], 0u32);
    let (mut weak, mut paid, mut short) = (0u32, 0u32, BTreeMap::<&'static str, u32>::new());
    for seed in from..from + seeds {
        match stream_under(seed, 5, STEPS, Faults::NONE, false, false) {
            Ok(seen) => {
                guarded += seen.guarded;
                weak += seen.weak;
                paid += seen.paid_back;
                for (k, v) in &seen.short_now {
                    *short.entry(*k).or_default() += v;
                }
                if let Some(t) = seen.first_now.as_ref().filter(|_| all) {
                    println!("SHORT AT THE POOL seed {seed}: {t}");
                }
                tally(&mut row, &seen)
            }
            Err(t) if all => {
                println!("FAILED seed {seed}: {t}");
                failed.push(seed)
            }
            Err(t) => panic!("{t}"),
        }
    }
    println!(
        "failing seeds of {from}..{}: {failed:?}; payBacks the guard held: {guarded}",
        from + seeds
    );
    println!("in the seeds that passed: payBacks that repaid {paid}, of them left their sender weaker {weak}; steps that first left a position short at the pool as it stands (I16 at the average holding), by action: {short:?}");
    assert!(
        failed.is_empty(),
        "{} seeds failed: {failed:?}",
        failed.len()
    );
    println!("{seeds} seeds under the rules: (borrows, cover steps, K6 losses, the largest, steps short that are not dust, of dust, covers of the whole debt, takes ended before their first leg, `covers come first`, `position too small`) {row:?}");
    assert_eq!(row[2..6], [0, 0, 0, 0], "{row:?}");
}

/// Run 5, 19 Dec: THE SEED THE LONG RUN FOUND (the other machine, commit ba0d0c697b): seed 155
/// of the borrowing flavour booked a loss of 196,198 in a `poke` at step 1333. Always run:
/// under the rules as they stand this stream keeps "no default" and books nothing.
#[test]
fn seed_155_books_nothing() {
    stream_under(155, 5, STEPS, Faults::NONE, false, false).unwrap_or_else(|t| panic!("{t}"));
}

/// THE SAME SEED WITH THE CANDIDATE MEND OF RULE 15 EMULATED IN THE TEST (no rule is built; the
/// mend waits for the coordinator): a `payBack` that would leave its sender's own position
/// weaker (collateral over debt lower than before) is not sent. The stream then runs its 1,500
/// steps with "no default" kept and nothing booked. A MEASURE of what the candidate closes
/// and stops, not a test of a rule: when rule 15 is mended this test goes and
/// `seed_155_books_nothing` is green by the rule itself.
#[test]
fn seed_155_holds_when_no_repayment_weakens() {
    GUARD.with(|g| g.set(true));
    let seen = stream_under(155, 5, STEPS, Faults::NONE, false, false);
    GUARD.with(|g| g.set(false));
    let seen = seen.unwrap_or_else(|t| panic!("{t}"));
    println!(
        "seed 155 with no weakening repayment sent: {} held, {} repaid, {} left weaker, short at the pool {:?}",
        seen.guarded, seen.paid_back, seen.weak, seen.short_now
    );
    assert_eq!((seen.guarded, seen.weak), HELD_155);
    assert!(seen.short_now.is_empty(), "{:?}", seen.first_now);
}
// One repayment is held (step 1332's); none of the five that repay leaves its sender weaker.
const HELD_155: (u32, u32) = (1, 0);

#[test]
fn the_streams_keep_every_invariant() {
    for flavour in 0..6 {
        let mut all = Seen::default();
        for seed in SEEDS {
            let seen = fuzz(seed, flavour, STEPS, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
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
        }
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
                // interest covers to inside and leaves rule 14 little: 5 of the 202 `cover`s
                // sent find something. The cover steps are counted below.)
                ("cover", 5),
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
/// `LossFromOwed`, `CoverOldestFirst`, `K1Unbounded`, `K1CoversOwn`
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
