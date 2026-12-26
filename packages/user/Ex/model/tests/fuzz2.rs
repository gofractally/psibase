//! Stage 2 (2b, 2f): deterministic streams of random actions over three
//! markets and six accounts, with the clock moving in gaps of none (the same
//! block) to a year. After EVERY accepted action: every invariant (I1' to
//! I14 as far as this build has them), and the two pictures of live.md and
//! live-2.md against a fresh read. The seed and the flavour are the whole
//! input.
//!
//! Flavours (what the stream does most): 0 everything; 1 takes to the
//! band's edge, with the operator changing the parameters; 2 exits racing
//! entries; 3 the set-up package A2 reported against rule 18's first text: a
//! request to leave, an entry of what waits less a share (4n nets it),
//! joiners, and the operator moving `exit_generations_max`; 4 MARGIN (bit 1
//! open): funds moved into and out of the margin rows, margin takes that
//! borrow and that pay back, margin orders, blocks passing with interest. A
//! margin stream that comes to a state where a forced cover is due ENDS
//! THERE BY NAME (`a cover is due and part 3 is not built`): until part 3
//! exists nothing is said of what follows.
//!
//! Beside the invariants, every stream keeps a SHADOW of each EXIT row from
//! the outcomes alone (the slices an action ran, the transfers it sent):
//! what the slices put aside for the row's stake, what it was paid. Rule
//! 18's three promises are checked on it after every step (`promises`).
//!
//! 20 Dec: the streams of the old stage 2 margin (deposits into margin rows,
//! borrowing, covers, repayments, the leaver's-wait trial) left with it;
//! they are readable at 46ddd102b8. Flavour 4 is the tested shape's (part 2).

#[path = "common/per_borrower.rs"]
mod per_borrower;
#[path = "common/picture.rs"]
mod picture;
#[path = "common/picture2.rs"]
mod picture2;
use ex_model::check::{check_invariants, check_state};
use ex_model::cover::CoverEvent;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::margin;
use ex_model::math::mul_div_floor;
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::{Action2, Event2};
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

/// THE FIXTURE: three markets of very different sizes and precisions, six
/// rich accounts, and every part this build has open.
fn start(faults: Faults) -> Model {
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
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .expect("the markets");
    }
    m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 34 }))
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
/// (Kinds 15 to 18 are margin's, sized by what the sender's margin rows
/// hold; they weigh nothing in the flavours before 4, whose streams are so
/// the same actions as they were.)
/// (Flavour 5 is flavour 4 with no 1.25: positions open at their line, and forced
/// covers are made.)
const WEIGHTS: [[u64; 19]; 6] = [
    [8, 4, 8, 8, 8, 6, 4, 5, 2, 4, 1, 2, 1, 4, 1, 0, 0, 0, 0],
    [12, 22, 10, 3, 2, 1, 1, 8, 5, 3, 1, 0, 0, 2, 0, 0, 0, 0, 0],
    [4, 4, 4, 22, 20, 12, 10, 8, 3, 2, 1, 2, 1, 6, 0, 0, 0, 0, 0],
    [2, 1, 1, 5, 14, 9, 7, 10, 1, 1, 0, 18, 3, 1, 0, 0, 0, 0, 0],
    [5, 2, 4, 2, 1, 1, 0, 5, 0, 6, 0, 0, 0, 1, 2, 9, 18, 8, 4],
    [5, 2, 4, 2, 1, 1, 0, 5, 0, 6, 0, 0, 0, 1, 2, 9, 18, 8, 4],
];

/// What `who` holds in its margin rows of a market (base, quote), and the
/// atoms it owes with the token owed.
fn margin_of(m: &Model, who: &str, market: u32) -> ([u64; 2], Option<(u32, u64)>) {
    let Some(k) = m.markets.get(&market) else {
        return ([0, 0], None);
    };
    let row = Address::margin(who, market);
    let held = [
        m.ledger.balance(&row, k.base),
        m.ledger.balance(&row, k.quote),
    ];
    let owes =
        m.s2.margin
            .positions
            .get(&(who.to_string(), market))
            .map(|p| {
                let d = &m.s2.margin.debts[&(market, p.token)];
                (p.token, margin::owed(p.units, d.sd, d.shares))
            });
    (held, owes)
}

/// The next action of the stream, and who sends it. The third: THE WAY TO THE WALLET'S
/// SECOND STEP, his own transfer of the atoms a move out of his margin row brought his spot
/// row, sent where that move is accepted (`ex` has no single action for the two).
fn action(rng: &mut Rng, m: &Model, flavour: usize) -> (&'static str, Action, Option<Action>) {
    let mut then = None;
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
    let side = if rng.below(60) == 0 {
        2
    } else {
        rng.below(2) as u8
    };
    let act = match rng.weighted(&WEIGHTS[flavour]) {
        0 => {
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
        1 => {
            // To the band's edge: more than the band lets through, at any price.
            // (In the margin flavour three in four are purchases: the price trends
            // up over the blocks, and those who owe base come to their line.)
            let side = if flavour >= 4 && rng.below(4) != 0 {
                0
            } else {
                (rng.below(2)) as u8
            };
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
        2 => Action::PlaceLimit(OrderInput {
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
        3 => {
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
        4 => {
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
        5 => Action::Two(Action2::ClaimExit { market }),
        6 => Action::Two(Action2::CancelExit { market }),
        7 => return (who, Action::Two(Action2::Poke { market }), None),
        8 => {
            // The operator, inside the bounds mostly; now and then outside, or somebody else.
            let mut p =
                m.s2.markets
                    .get(&market)
                    .map_or(m.s2.defaults, |k| k.params);
            match rng.below(5) {
                0 => p.speed_ppm = *rng.pick(&[0, 10_000, 30_000, 50_000, 60_000]),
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
                None,
            );
        }
        9 => {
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
                        None,
                    )
                }
                _ => 1 + rng.below(m.next_order + 1),
            };
            Action::Cancel { order }
        }
        10 => {
            return (
                if rng.below(3) == 0 { who } else { "ex" },
                Action::Two(Action2::SetOpen {
                    bits: *rng.pick(&[34, 34, 2, 32, 35, 1023]),
                }),
                None,
            )
        }
        11 => {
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
                    None,
                );
            }
        }
        12 => {
            // The operator: how many generations may hold waiting shares,
            // and a rate under which a few waiting shares outlive a second.
            let mut p =
                m.s2.markets
                    .get(&market)
                    .map_or(m.s2.defaults, |k| k.params);
            p.exit_generations_max = *rng.pick(&[1, 1, 2, 2, 3, 8, 32, 0, 33]);
            p.exit_rate_ppm = *rng.pick(&[0, 0, 1, 20, 1000, 50_000]);
            return (
                "ex",
                Action::Two(Action2::SetParams { market, params: p }),
                None,
            );
        }
        13 => Action::EnterInProportion {
            market,
            token,
            amount: rng.amount(usual),
            // No bound mostly; now and then what a read answers, or one atom.
            at_most: match rng.below(4) {
                0 => m.in_proportion(market, token, 1).unwrap_or(1),
                _ => u64::MAX,
            },
        },
        15 => {
            // Into the margin row: enough to back a loan of the usual size.
            let (x, y) = m.markets.get(&market).map_or((1, 1), |k| (k.x, k.y));
            let of_base = usual * (1 + rng.below(30));
            Action::ToMargin {
                market,
                token,
                amount: if token == quote {
                    ((of_base as u128 * y as u128 / x.max(1) as u128) as u64).max(1)
                } else {
                    of_base
                },
            }
        }
        16 | 17 => {
            // A margin take or order, sized by what the margin rows hold: up to
            // three and a half times the collateral (the opening test refuses
            // near three), or, of one who owes, part or all of the debt back.
            let kind = rng.below(19);
            let (x, y) = m.markets.get(&market).map_or((1, 1), |k| (k.x, k.y));
            let (held, owes) = margin_of(m, who, market);
            let in_base = |q: u64| (q as u128 * x as u128 / y.max(1) as u128) as u64;
            let eighths = 1 + rng.below(28);
            let part = |v: u64| (v as u128 * eighths as u128 / 8) as u64;
            let (side, amount) = match owes {
                // Pay back: the opposite trade, of an eighth to ten eighths of the debt.
                Some((owed_token, owed)) if rng.below(2) == 0 => {
                    let tenth = 1 + rng.below(10);
                    let of = if owed_token == base {
                        owed
                    } else {
                        in_base(owed)
                    };
                    (
                        (owed_token != base) as u8,
                        ((of as u128 * tenth as u128 / 8) as u64).max(1),
                    )
                }
                // Sell base short against the quote held; buy with borrowed quote against the base held.
                _ if side == 1 => (1, held[0] + part(in_base(held[1]))),
                _ => (0, in_base(held[1]) + part(held[0])),
            };
            let amount = if amount == 0 {
                rng.amount(usual)
            } else {
                amount
            };
            if kind < 13 {
                Action::Take {
                    market,
                    mode: 1,
                    side,
                    amount,
                    worst_price: ANY[side as usize % 2],
                    at_least: 0,
                }
            } else {
                Action::PlaceLimit(OrderInput {
                    market,
                    mode: 1,
                    side,
                    amount: (amount / 4).max(1),
                    limit: near(rng, m, market),
                    kind: rng.below(2) as u8,
                })
            }
        }
        18 => {
            // Out of the margin row: a sixteenth to a half of what it holds.
            let (held, _) = margin_of(m, who, market);
            let has = if token == quote { held[1] } else { held[0] };
            let amount = ((has as u128 * (1 + rng.below(8)) as u128 / 16) as u64).max(1);
            // To his spot row; or, every second time, on to his wallet.
            if rng.below(2) != 0 {
                then = Some(Action::TokensTransfer {
                    token,
                    from: Address::spot(who),
                    to: Address::wallet(who),
                    amount,
                });
            }
            Action::ToSpot {
                market,
                token,
                amount,
            }
        }
        _ => {
            // Everything of margin answers stage 1's `margin not open`.
            let amount = rng.amount(usual);
            match rng.below(3) {
                0 => Action::ToMargin {
                    market,
                    token,
                    amount,
                },
                _ => Action::ToSpot {
                    market,
                    token,
                    amount,
                },
            }
        }
    };
    (who, act, then)
}

/// What an action accepted as a collection only is counted as (`Answer::Collected`).
const COLLECTED: &str = "collected, not done";

fn name(a: &Action) -> &'static str {
    match a {
        Action::Take { .. } => "take",
        Action::PlaceLimit(_) => "placeLimit",
        Action::Cancel { .. } => "cancel",
        Action::Claim { .. } => "claim",
        Action::EnterPool { .. } => "enterPool",
        Action::EnterInProportion { .. } => "enterInProportion",
        Action::ExitPool { .. } => "exitPool",
        Action::ToMargin { .. } => "toMargin",
        Action::ToSpot { .. } => "toSpot",
        Action::TokensTransfer { .. } => "tokens.transfer",
        Action::Two(a) => a.name(),
        _ => "other",
    }
}

#[derive(Default, PartialEq, Debug)]
struct Seen {
    accepted: BTreeMap<&'static str, u32>,
    refused: BTreeMap<String, u32>,
    /// Takes that ended at the band; shares retired by the rate and by
    /// entries (4n); generations opened; actions in the block of the one
    /// before.
    band_stops: u32,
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
    /// Margin (flavour 4): takes and orders that borrowed; actions that paid
    /// debt back; margin orders that came to rest; accepted actions that
    /// found interest charged since the one before; the most positions open
    /// at once; and the step at which the stream ended because a forced
    /// cover was due (part 3 is not built).
    borrowed: [u32; 2],
    repaid: u32,
    rested: u32,
    interest: u32,
    positions_most: u32,
    /// Forced covers made (events 13): in part, whole; by cause 0, 1, 2. Positions
    /// covered (events 15).
    covers: [u32; 2],
    causes: [u32; 3],
    covered: u32,
    /// Hand-overs: events 15.
    handed: u32,
    /// What the member-by-member reference saw (`common/per_borrower.rs`): every
    /// hand-over of a margin stream is held to it.
    kept: per_borrower::Seen,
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
                    let dust = (is + taken).checked_sub(pot).ok_or(format!(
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

/// A margin stream's clock: the same block, the next second, minutes, an
/// hour, now and then a day (interest by the second, and the rate's periods).
fn margin_tick(rng: &mut Rng) -> u32 {
    match rng.below(40) {
        0..=11 => 0,
        12..=25 => 1,
        26..=33 => 2 + rng.below(120) as u32,
        34..=37 => 600,
        38 => 3600,
        _ => 86_400,
    }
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
    let mut rng = Rng(seed ^ (flavour as u64) << 32);
    let mut m = start(faults);
    if flavour >= 4 {
        // Margin opens (bit 1, beside the protections and the exit queue).
        m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 35 }))
            .expect("margin opens");
    }
    if flavour == 5 {
        // No 1.25: a loan is held to the line alone, and stands at it.
        let markets: Vec<u32> = m.s2.markets.keys().copied().collect();
        for market in markets {
            let mut params = m.s2.markets[&market].params;
            params.pos.open_margin_ppm = 1_000_000;
            m.apply(1, "ex", &Action::Two(Action2::SetParams { market, params }))
                .expect("the params");
        }
    }
    check_state(&m)?;
    let mut seen = Seen::default();
    let mut shadow = Shadow::default();
    let mut pictures = vec![(Picture::read(&m), Picture2::read(&m))];
    // The member-by-member way beside the model, market by market (margin alone).
    let mut refs: Vec<per_borrower::Reference> = vec![];
    let mut now = 1000u32;
    // The second step of a way to the wallet, to come right after the move it follows: in
    // the same step of the stream and at its time, with no draw of its own.
    let mut then: Option<(&'static str, Action)> = None;
    let mut i = 0;
    while i < steps {
        let (who, act) = match then.take() {
            Some(second) => second,
            None => {
                if i == steps / 2 {
                    pictures.push((Picture::read(&m), Picture2::read(&m)));
                }
                let gap = if flavour >= 4 {
                    margin_tick(&mut rng)
                } else {
                    tick(&mut rng)
                };
                now = now.saturating_add(gap).min(4_000_000_000);
                if gap == 0 {
                    seen.same_block += 1;
                }
                m.at_block(now);
                let (who, act, second) = action(&mut rng, &m, flavour);
                then = second.map(|second| (who, second));
                (who, act)
            }
        };
        let said = |t: String| {
            format!("{t} (seed {seed}, flavour {flavour}, step {i} at {now}: {who} {act:?})")
        };
        match m.step(now, who, &act) {
            Ok((next, out)) => {
                if !shadow_only {
                    check_invariants(&m, who, &act, &next, &out).map_err(&said)?;
                    if flavour >= 4 {
                        for mk in m.s2.markets.keys() {
                            if !refs.iter().any(|r| r.market == *mk) {
                                refs.push(per_borrower::Reference::read(&m, *mk));
                            }
                        }
                        for r in refs.iter_mut() {
                            r.follow(&m, &next, who, &out).map_err(&said)?;
                        }
                    }
                }
                shadow
                    .promises(&m, who, &act, &next, &out, &mut seen)
                    .map_err(&said)?;
                // (Accepted as a collection only is not the action done: counted apart.)
                let kind = match out.result {
                    Answer::Collected(_) => COLLECTED,
                    _ => name(&act),
                };
                *seen.accepted.entry(kind).or_default() += 1;
                if out.more.take.as_ref().is_some_and(|t| t.stopped == 3) {
                    seen.band_stops += 1;
                }
                // Margin: what the action borrowed, paid back, left resting, and
                // whether it found interest charged.
                if let Some(lent) = out.more.lent {
                    let order = matches!(act, Action::PlaceLimit(_));
                    seen.borrowed[order as usize] += (lent.borrowed > 0) as u32;
                    seen.repaid += (lent.repaid > 0) as u32;
                    if let (true, Answer::Place(p)) = (order, &out.result) {
                        seen.rested += (p.rested > 0) as u32;
                    }
                }
                for e in &out.more.events {
                    match e {
                        Event2::Cover(CoverEvent::CoverMade {
                            cause,
                            part_ppm,
                            accounts,
                            ..
                        }) => {
                            seen.covers[(*part_ppm == 0) as usize] += 1;
                            seen.causes[*cause as usize] += 1;
                            // The positions the cover took of: nothing is written or
                            // sent for them until each is handed over.
                            seen.covered += accounts;
                        }
                        Event2::Cover(CoverEvent::Covered { .. }) => seen.handed += 1,
                        _ => {}
                    }
                }
                let charged =
                    |k: &Model| -> u128 { k.s2.margin.debts.values().map(|d| d.earned).sum() };
                seen.interest += (charged(&next) > charged(&m)) as u32;
                seen.positions_most = seen
                    .positions_most
                    .max(next.s2.margin.positions.len() as u32);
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
                        (
                            Action::EnterPool { .. } | Action::EnterInProportion { .. },
                            Answer::Enter(_)
                        )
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
                *seen.refused.entry(text).or_default() += 1;
                // (A move that was refused brought his spot row nothing to send on.)
                then = None;
            }
        }
        if then.is_none() {
            i += 1;
        }
    }
    seen.derived = pictures[0].1.derived;
    // EVERYBODY IS HANDED OVER FOR AT THE END (margin): pokes collect until nobody is
    // behind, each held to the reference and to every invariant.
    for r in refs.iter_mut() {
        let act = Action::Two(Action2::Poke { market: r.market });
        let said = |t: String| format!("{t} (seed {seed}, flavour {flavour}, at the end)");
        for _ in 0..1_000 {
            if m.s2.margin.late(r.market, Faults::NONE).is_none() {
                break;
            }
            let (next, out) = m.step(now, PEOPLE[0], &act).map_err(&said)?;
            check_invariants(&m, PEOPLE[0], &act, &next, &out).map_err(&said)?;
            r.follow(&m, &next, PEOPLE[0], &out).map_err(&said)?;
            m = next;
        }
        if !r.settled() {
            return Err(said("the pokes ended and somebody is behind".into()));
        }
        seen.kept.add(&r.seen);
    }
    Ok(seen)
}

const SEEDS: [u64; 3] = [11, 12, 13];
const STEPS: u32 = 1500;

#[test]
fn the_streams_keep_every_invariant() {
    for flavour in 0..4 {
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
            "flavour {flavour}: band stops {}, retired by the rate {}, by entries {}, generations {}, same block {}, exits derived {:?}, swept {} of {} paid, slices {}, rows done {}, closed by the bound {}, most live {}, largest shortfall {:?}, most dust {:?}",
            all.band_stops, all.by_rate, all.by_entries, all.generations, all.same_block, all.derived, all.swept, all.paid, all.legs, all.rows_done, all.by_bound, all.live_most, all.short_most, all.dust_most
        );
        // Not streams of refusals: what each flavour is for was worked.
        match flavour {
            1 => assert!(all.band_stops >= BAND_STOPS, "the band was not reached"),
            2 => assert!(
                all.by_rate > 0
                    && all.by_entries > 0
                    && all.generations >= 20
                    && all.derived[0] > 1000
                    && all.derived[1] > 0,
                "the queue was not worked"
            ),
            3 => {
                // The set-up was done: generations were closed by their bound, several waited at once, and the queue was busy.
                assert!(
                    all.by_bound >= 10
                        && all.live_most >= 2
                        && all.rows_done >= 100
                        && all.legs >= 1000,
                    "rule 18's bound was not reached"
                );
                assert!(
                    all.refused.get("exit queue busy").copied().unwrap_or(0) >= 1,
                    "`exit queue busy` was not reached"
                );
            }
            _ => assert!(all.same_block >= 1000),
        }
    }
}

/// MEASUREMENTS of the margin streams, in words: what the member-by-member reference saw
/// at the hand-overs, and the open point (how often the pool's row could not pay the
/// orders a cover bought from at once, and the refusals at the most one action may
/// collect for its payment).
fn kept_said(all: &Seen) -> String {
    let k = &all.kept;
    format!(
        "covers of a group in part {}, whole {}; hand-overs {}, the most covers one answered \
         for {}, the most members of a covered group {}; against the member-by-member way: \
         units fewer in {} hand-overs, at most {}; collateral atoms fewer in {}, at most {}; \
         that way would have handed back {} times, at most {} atoms; principal or cost lower \
         by at most {}. THE OPEN POINT: the pool's row could not pay the orders at once in {} \
         of {} actions with a cover, {} atoms in all, at most {} in one; actions at the most \
         one action may collect: {} accepted as a collection only, {} refused with nobody \
         to hand over for",
        k.parts,
        k.wholes,
        k.hand_overs,
        k.covers_most,
        k.members_most,
        k.units_times,
        k.units_most,
        k.atoms_times,
        k.atoms_most,
        k.back_times,
        k.back_most,
        k.cost_most,
        k.short_times,
        k.covering,
        k.short_atoms,
        k.short_most,
        all.accepted.get(COLLECTED).copied().unwrap_or(0),
        [
            ex_model::cover::text::TOO_LARGE,
            ex_model::cover::text::COLLECTING
        ]
        .iter()
        .map(|t| all.refused.get(*t).copied().unwrap_or(0))
        .sum::<u32>()
    )
}

const MARGIN_SEEDS: [u64; 6] = [21, 22, 23, 24, 25, 26];
/// One more seed for the cover streams (flavour 5): its stream meets a cover that interest
/// made due INSIDE a gap where an invariant sees the gap ignored (rule 4c). One of the six
/// did until a trade back began to pay (no chase): every take after a cover moved, and with
/// them where each stream goes. (Of the seeds 21 to 59, 44 meets it by rule 4c and five
/// more by rule 18 (b); the fault is held as well by its named check in `tests/margin.rs`,
/// by the judge and by the cover stream files.)
const GAP_SEED: u64 = 44;

/// FLAVOUR 4, margin open: every invariant of the step check and both
/// pictures after every accepted action, as in the other flavours, up to the
/// step where a forced cover is due. There the stream ENDS BY NAME: part 3
/// is not built, and nothing after that state is claimed. (Whether a seed
/// comes to one moves with every change of the trade's arithmetic; that the
/// name is given where a cover is due is held by `tests/margin.rs`,
/// `a_cover_that_is_due_fails_the_stream`, with its planted fault.)
#[test]
fn the_margin_streams_keep_every_invariant_through_forced_covers() {
    let mut all = Seen::default();
    for seed in MARGIN_SEEDS {
        let seen = fuzz(seed, 4, STEPS, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
        for i in 0..2 {
            all.covers[i] += seen.covers[i];
        }
        for i in 0..3 {
            all.causes[i] += seen.causes[i];
        }
        all.covered += seen.covered;
        all.kept.add(&seen.kept);
        for (k, n) in seen.accepted {
            *all.accepted.entry(k).or_default() += n;
        }
        for (k, n) in seen.refused {
            *all.refused.entry(k).or_default() += n;
        }
        all.borrowed = [
            all.borrowed[0] + seen.borrowed[0],
            all.borrowed[1] + seen.borrowed[1],
        ];
        all.repaid += seen.repaid;
        all.rested += seen.rested;
        all.interest += seen.interest;
        all.same_block += seen.same_block;
        all.positions_most = all.positions_most.max(seen.positions_most);
    }
    println!("flavour 4: accepted {:?}", all.accepted);
    println!("flavour 4: refused {:?}", all.refused);
    println!("flavour 4: {}", kept_said(&all));
    println!(
        "flavour 4: takes that borrowed {}, orders that borrowed {}, actions that paid back {}, margin orders resting {}, actions that found interest charged {}, most positions at once {}, same block {}; forced covers in part {}, whole {}; by interest inside a gap {}, at the clock step {}, before the sender's action {}; positions covered {}",
        all.borrowed[0], all.borrowed[1], all.repaid, all.rested, all.interest, all.positions_most, all.same_block,
        all.covers[0], all.covers[1], all.causes[0], all.causes[1], all.causes[2], all.covered
    );
    // Not streams of refusals: margin was worked before any stream ended.
    let moved = |name: &str| all.accepted.get(name).copied().unwrap_or(0);
    assert!(
        all.borrowed[0] >= 200
            && all.borrowed[1] >= 50
            && all.repaid >= 200
            && all.rested >= 200
            && all.interest >= 1000
            && all.positions_most >= 6
            && moved("toMargin") >= 500
            && moved("toSpot") >= 200,
        "margin was not worked"
    );
}

/// The same streams with no 1.25 (flavour 5): positions open at their line, and
/// the price's drift and interest bring them past it. Every invariant of the
/// step check is held through the covers; among them that no group is left
/// past its line and NO DEFAULT (`cover::check_state`).
#[test]
fn the_cover_streams_keep_every_invariant() {
    let mut all = Seen::default();
    for seed in MARGIN_SEEDS.into_iter().chain([GAP_SEED]) {
        let seen = fuzz(seed, 5, STEPS, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
        for i in 0..2 {
            all.covers[i] += seen.covers[i];
        }
        for i in 0..3 {
            all.causes[i] += seen.causes[i];
        }
        all.covered += seen.covered;
        all.handed += seen.handed;
        all.kept.add(&seen.kept);
        for (k, n) in seen.refused {
            *all.refused.entry(k).or_default() += n;
        }
    }
    println!("flavour 5: refused {:?}", all.refused);
    println!("flavour 5: {}", kept_said(&all));
    println!(
        "flavour 5: forced covers in part {}, whole {}; inside a gap {}, at the clock step {}, before the sender's action {}; positions covered {}; hand-overs {}",
        all.covers[0], all.covers[1], all.causes[0], all.causes[1], all.causes[2], all.covered, all.handed
    );
    assert!(
        all.covers[0] >= 20
            && all.causes[0] >= 10
            && all.causes[2] >= 1
            && all.covered >= 20
            && all.handed >= 5,
        "the streams made no covers to speak of"
    );
}

/// No vanity, margin: with a fault planted in the model the margin streams
/// report the invariant it breaks. Seven other faults of part 2 break
/// nothing a stream's invariants see in these seeds (a loan's or a payment's
/// units rounded the other way, a take that borrows all it hands over, a
/// claim paid to the spot row, what a position cost, collateral leaving
/// untested, an order's loan not taken at posting): each is held by its
/// named check in `tests/margin.rs`.
#[test]
fn the_margin_streams_find_each_planted_fault() {
    let cases: &[(Fault, &str)] = &[
        (Fault::MgInterestNotBooked, "I1"),
        (Fault::MgCollateralPooled, "I1"),
        (Fault::MgResidualDropped, "margin: debt"),
        (Fault::MgRestCounted, "margin: custody"),
        (Fault::MgFiledAbove, "margin: custody"),
        (Fault::MgStepNotLeft, "margin: a step"),
        // (Two debts of one account: the books' own alarm, or the debt's units, whichever a stream meets first.)
        (Fault::MgOwesBoth, "fault: margin books|margin: debt"),
        (Fault::MgEarnedNotCounted, "4c"),
        (Fault::MgDebtEventLate, "live-2: debt"),
        (Fault::MgPositionEventSkipsMoves, "live-2: position"),
    ];
    for (fault, expected) in cases {
        let found = MARGIN_SEEDS
            .iter()
            .find_map(|seed| fuzz(*seed, 4, STEPS, Faults::one(*fault)).err());
        let text =
            found.unwrap_or_else(|| panic!("{fault:?}: 9,000 actions and no invariant failed"));
        println!("{fault:?}: {}", &text[..text.len().min(130)]);
        assert!(
            expected.split('|').any(|e| text.starts_with(e)),
            "{fault:?}: expected {expected}, got {text}"
        );
    }
}

/// No vanity, covers: with a fault planted in the model's covers the cover
/// streams report what it breaks. (A cover that is whole where a part would
/// do, a charge of another size, a ratio written without its hair, and the
/// filing under a written ratio break nothing a stream's invariants see in
/// these seeds: each is held by its named check in `tests/margin.rs`.)
#[test]
fn the_cover_streams_find_each_planted_fault() {
    let cases: &[(Fault, &str)] = &[
        (Fault::CvDueSkipped, "cover: market"),
        (Fault::CvAtPoolPrice, "I1"),
        (Fault::CvCollateralStays, "I1"),
        (Fault::CvAverageStays, "C2"),
        (Fault::CvAfterAction, "I14"),
        // (Rule 4c's check plays the entry again by the plain rules.)
        (Fault::CvGapIgnored, "4c"),
        // Covers by the group's record: the hand-over against the member-by-member
        // reference, and the group's record against its members.
        (
            Fault::CaUnitsRoundDown,
            "[his units are the member-by-member way's, rounded once]",
        ),
        // (The member has handed over too much: his group is left with less than its
        // written ratio says, and a cover of it would fall short.)
        (Fault::CaCountedAtLadder, "no default"),
        (
            Fault::CaPartsNotKept,
            "[his part of what the covers bought and charged]",
        ),
        // (The model's own alarm: a member's units no longer fit in his group's.)
        (Fault::CaKeptNotCut, "fault: margin books"),
    ];
    for (fault, expected) in cases {
        let found = MARGIN_SEEDS
            .iter()
            .chain([&GAP_SEED])
            .find_map(|seed| fuzz(*seed, 5, STEPS, Faults::one(*fault)).err());
        let text =
            found.unwrap_or_else(|| panic!("{fault:?}: 10,500 actions and no invariant failed"));
        println!("{fault:?}: {}", &text[..text.len().min(130)]);
        assert!(
            text.starts_with(expected),
            "{fault:?}: expected {expected}, got {text}"
        );
    }
}

/// The least takes that end at the band in flavour 1's streams.
const BAND_STOPS: u32 = 400;

/// Two runs of a seed are equal; another seed and another flavour differ.
#[test]
fn the_streams_are_deterministic() {
    let a = fuzz(7, 0, 300, Faults::NONE).unwrap();
    assert!(a == fuzz(7, 0, 300, Faults::NONE).unwrap());
    assert!(a != fuzz(8, 0, 300, Faults::NONE).unwrap());
    assert!(a != fuzz(7, 2, 300, Faults::NONE).unwrap());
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
            .find_map(|seed| stream(*seed, 3, STEPS, Faults::one(fault), true).err());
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
/// band left unfilled; `stopped` not said): `BandOnLevelLegs` and
/// `StoppedNotSaid` are held by the `band` vectors alone. Two of the queue
/// are not here either: `SliceLeftoverToOne` shows only when three
/// generations hold waiting shares and a slice leaves two shares over (the
/// vector `exit-queue-three-generations` holds it), and `SliceIgnoresFloor`
/// only where a slice would take a reserve to its last atom (the vector
/// `exit-queue-floors` holds it; 18,000 actions of these streams did not
/// reach it, 20 Dec).
#[test]
fn the_streams_find_each_planted_fault() {
    let cases: &[(Fault, &[&str])] = &[
        (Fault::RefFromPool, &["I14"]),
        (Fault::AverageAfterTrade, &["C2"]),
        (Fault::ClockIgnoresGap, &["C2"]),
        (Fault::ParamsBeforeClock, &["C2", "I12", "18s"]),
        (Fault::KeptBitCleared, &["rule 20"]),
        (Fault::OpenAnySender, &["rule 20"]),
        (Fault::ParamsAnySender, &["rule 21"]),
        (Fault::ExitNoCarry, &["18s"]),
        (Fault::CarryKeptAcrossParams, &["I12"]),
        (Fault::SliceIgnoresGapCap, &["I12"]),
        (Fault::UnitsNotProRata, &["rule 18"]),
        (Fault::EntrantMintedTwice, &["I5"]),
        (Fault::BurnAtSlice, &["I13", "I5'"]),
        (Fault::ClaimPaysAgain, &["I12", "fault: exit"]),
        (Fault::CancelKeepsStake, &["I5'", "rule 18"]),
        (Fault::ExitDustKept, &["I12"]),
        (Fault::ExitDustToReserve, &["I12"]),
        (Fault::SlicePaysLeavers, &["I13"]),
        (Fault::ExitAccNarrow, &["I12", "18s"]),
        (Fault::ExitRemainderDropped, &["I12", "18s"]),
        (Fault::ExitCapIgnored, &["rule 18"]),
        (Fault::ExitBusyIgnored, &["rule 18"]),
        (Fault::SliceOldestOnly, &["18s"]),
        (Fault::SliceLeftoverNewest, &["18s"]),
        (Fault::ExitMoveDoubles, &["I5'", "rule 18"]),
        (Fault::QueueEventDifference, &["live-2: queue"]),
    ];
    for (fault, expected) in cases {
        // The faults of rule 18's bound and of several generations show in flavour 3: it is asked first for them.
        let first = if matches!(
            fault,
            Fault::ExitCapIgnored
                | Fault::ExitBusyIgnored
                | Fault::SliceOldestOnly
                | Fault::SliceLeftoverNewest
                | Fault::ExitMoveDoubles
        ) {
            3
        } else {
            0
        };
        let found = (0..4).map(|i| (first + i) % 4).find_map(|flavour| {
            SEEDS
                .iter()
                .find_map(|seed| fuzz(*seed, flavour, STEPS, Faults::one(*fault)).err())
        });
        let text =
            found.unwrap_or_else(|| panic!("{fault:?}: 18,000 actions and no invariant failed"));
        println!("{fault:?}: {}", &text[..text.len().min(130)]);
        assert!(
            expected.iter().any(|e| text.starts_with(e)),
            "{fault:?}: expected one of {expected:?}, got {text}"
        );
    }
}
