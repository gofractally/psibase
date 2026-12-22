//! A deterministic stream of random actions over three markets and seven
//! accounts, the invariants checked after every one. No clock, no outside
//! randomness: the seed is the whole input.

#[path = "common/picture.rs"]
mod picture;
use ex_model::check::{check_invariants, check_state};
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::math::{cmp_price_ratio, Price};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::{Address, Ledger, Model, Pair, Ratio, Token};
use picture::Picture;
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
    /// Small amounts mostly, now and then a large one, a tiny one or zero.
    fn amount(&mut self, usual: u64) -> u64 {
        match self.below(20) {
            0 => 0,
            1 => 1,
            2 => usual * 1000,
            3..=6 => 1 + self.below(40),
            _ => 1 + self.below(usual),
        }
    }
}

const PEOPLE: [&str; 6] = ["alice", "bob", "carol", "dave", "erin", "frank"];
const RICH: u64 = 1 << 50;

/// The three markets of a stream: base, quote, the two amounts, the fee.
type Pools = [(u32, u32, u64, u64, u32); 3];

const USUAL: Pools = [
    (1, 2, 1_000_000_000, 100_000_000_000, 1000),
    (3, 2, 50_000, 7_000_000, 3000),
    (4, 1, 4_000_000_000, 90_000, 0),
];

/// N6: pools of a few atoms, the least there is among them.
const LEAST: Pools = [(1, 2, 1, 1, 1000), (3, 2, 3, 700, 3000), (4, 1, 40, 2, 0)];

/// Frank's funds in the streams over the least pools: enough of a token to
/// take a pool of a few atoms under the lowest price of the grid.
const WHALE: u64 = 1 << 62;

fn start(faults: Faults, pools: &Pools) -> Model {
    let least = *pools == LEAST;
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
        }
        if least {
            ledger.fund(&Address::spot("frank"), id, WHALE, terms::SPOT);
        }
    }
    // Poor has a spot row of token 2 only, and little in it.
    ledger.fund(&Address::spot("poor"), 2, 5_000, terms::SPOT);
    let mut m = Model::new(ledger);
    m.faults = faults;
    // The stream takes amounts of any size, down to one atom: it plays with
    // no least take (the vectors `take-least-*` and `tests/hand.rs` hold it).
    m.min_take = 1;
    for (base, quote, x, y, fee) in *pools {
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
    m
}

/// A limit within about 3% of the pool's price, on either side of it.
fn near(rng: &mut Rng, m: &Model, market: u32, least: bool) -> Ratio {
    match m.markets.get(&market) {
        // A pool of a few atoms: its own ratio, where the product fits.
        Some(mk) if least && mk.x < 1 << 50 && mk.y < 1 << 50 => Ratio {
            quote: mk.y * (970 + rng.below(61)),
            base: mk.x * 1000,
        },
        Some(mk) => Ratio {
            quote: (mk.y / 1000).max(1) * (970 + rng.below(61)),
            base: (mk.x / 1000).max(1) * 1000,
        },
        None => Ratio { quote: 1, base: 1 },
    }
}

fn action(rng: &mut Rng, m: &Model, least: bool) -> (&'static str, Action) {
    let market = match rng.below(40) {
        0 => 9,
        n => 1 + (n % 3) as u32,
    };
    let usual = match market {
        _ if least => 40,
        1 => 2_000_000,
        2 => 300,
        _ => 20_000_000,
    };
    let who = if rng.below(50) == 0 {
        "poor"
    } else {
        *rng.pick(&PEOPLE)
    };
    // Mostly an order that exists, sent by its owner; now and then not.
    let mut who = who;
    let mut order = 1 + rng.below(m.next_order + 1);
    if !m.orders.is_empty() && rng.below(5) != 0 {
        let (id, o) = m
            .orders
            .iter()
            .nth(rng.below(m.orders.len() as u64) as usize)
            .unwrap();
        order = *id;
        if rng.below(8) != 0 {
            who = PEOPLE
                .iter()
                .find(|p| **p == o.owner)
                .copied()
                .unwrap_or(who);
        }
    }
    let side = if rng.below(60) == 0 {
        2
    } else {
        rng.below(2) as u8
    };
    let act = match rng.below(100) {
        0..=29 => {
            let worst_price = if rng.below(4) == 0 {
                [
                    Ratio {
                        quote: u64::MAX,
                        base: 1,
                    },
                    Ratio {
                        quote: 1,
                        base: u64::MAX,
                    },
                ][side as usize % 2]
            } else {
                near(rng, m, market, least)
            };
            let mut amount = rng.amount(usual);
            if least && rng.below(25) == 0 {
                // All there is, with whatever worst price was drawn.
                amount = WHALE >> rng.below(12);
                who = "frank";
            }
            let at_least = if rng.below(5) == 0 { amount / 2 } else { 0 };
            Action::Take {
                market,
                mode: (rng.below(80) == 0) as u8,
                side,
                amount,
                worst_price,
                at_least,
            }
        }
        30..=59 => Action::PlaceLimit(OrderInput {
            market,
            mode: 0,
            side,
            amount: rng.amount(usual),
            limit: near(rng, m, market, least),
            kind: if rng.below(50) == 0 {
                2
            } else {
                rng.below(2) as u8
            },
        }),
        60..=69 => Action::Claim { order },
        70..=79 => Action::Cancel { order },
        80..=82 => Action::CancelAll { market },
        83..=90 => {
            let (base, quote) = match rng.below(3) {
                0 => (rng.amount(usual), 0),
                1 => (0, rng.amount(usual)),
                _ => (rng.amount(usual), rng.amount(usual)),
            };
            Action::EnterPool {
                market,
                base,
                quote,
                at_least: if rng.below(6) == 0 { u64::MAX / 2 } else { 0 },
            }
        }
        91..=96 => {
            let held = m.markets.get(&market).map_or(0, |mk| {
                m.ledger.balance(&Address::spot(who), mk.share_token)
            });
            Action::ExitPool {
                market,
                shares: if held > 0 && rng.below(4) != 0 {
                    1 + rng.below(held)
                } else {
                    rng.amount(usual)
                },
                at_least: Pair::default(),
            }
        }
        97 => Action::SetMaxLevels {
            n: 1 + rng.below(6) as u32,
        },
        98 => Action::Open {
            token: 1 + rng.below(8) as u32,
        },
        _ => Action::TokensTransfer {
            token: 2,
            from: Address::spot(rng.pick(&PEOPLE)),
            to: Address::wallet(who),
            amount: 1 + rng.below(100),
        },
    };
    let who = if matches!(act, Action::SetMaxLevels { .. }) && rng.below(3) != 0 {
        "ex"
    } else {
        who
    };
    (who, act)
}

fn name(a: &Action) -> &'static str {
    match a {
        Action::Take { .. } => "take",
        Action::PlaceLimit(_) => "placeLimit",
        Action::Claim { .. } => "claim",
        Action::Cancel { .. } => "cancel",
        Action::CancelAll { .. } => "cancelAll",
        Action::EnterPool { .. } => "enterPool",
        Action::ExitPool { .. } => "exitPool",
        Action::SetMaxLevels { .. } => "setMaxLevels",
        Action::Open { .. } => "open",
        _ => "other",
    }
}

struct Seen {
    accepted: BTreeMap<&'static str, u32>,
    refused: BTreeMap<String, u32>,
    level_legs: u32,
    rests: u32,
    /// Maker orders whose derived figures were compared, and how many of
    /// them were in a closed generation at the time.
    orders_checked: u32,
    closed_held: u32,
    /// The smallest reserve of the base and of the quote there was.
    least: (u64, u64),
    /// Steps after which a pool's price was under every price of the grid.
    under_the_grid: u32,
    /// Entries whose shares were then valued, and the most atoms of a token
    /// an entry paid in over what leaving at once pays.
    entries: u32,
    entry_lost: u64,
}

/// What `who` would lose of a token by leaving at once with the shares an
/// entry just minted, of what was paid in for them: the most of the two
/// tokens.
fn lost_by_leaving(
    m: &Model,
    time: u32,
    who: &str,
    market: u32,
    shares: u64,
    paid_in: Pair,
) -> Result<u64, String> {
    let mk = &m.markets[&market];
    let me = Address::spot(who);
    let had = (
        m.ledger.balance(&me, mk.base),
        m.ledger.balance(&me, mk.quote),
    );
    let mut after = m.clone();
    let exit = Action::ExitPool {
        market,
        shares,
        at_least: Pair::default(),
    };
    after
        .apply(time, who, &exit)
        .map_err(|t| format!("leaving is refused `{t}`"))?;
    let got = (
        after.ledger.balance(&me, mk.base) - had.0,
        after.ledger.balance(&me, mk.quote) - had.1,
    );
    Ok(paid_in
        .base
        .saturating_sub(got.0)
        .max(paid_in.quote.saturating_sub(got.1)))
}

/// Runs `steps` random actions; the first invariant that fails, with its step.
fn fuzz(seed: u64, steps: u32, faults: Faults) -> Result<Seen, String> {
    stream(seed, steps, faults, &USUAL)
}

fn stream(seed: u64, steps: u32, faults: Faults, pools: &Pools) -> Result<Seen, String> {
    let least = *pools == LEAST;
    let mut rng = Rng(seed);
    let mut m = start(faults, pools);
    check_state(&m)?;
    let mut seen = Seen {
        accepted: BTreeMap::new(),
        refused: BTreeMap::new(),
        level_legs: 0,
        rests: 0,
        orders_checked: 0,
        closed_held: 0,
        least: (u64::MAX, u64::MAX),
        under_the_grid: 0,
        entries: 0,
        entry_lost: 0,
    };
    // live.md: one picture from a read at the start and one from a read in
    // the middle, each kept by events only from then on.
    let mut pictures = vec![Picture::read(&m)];
    for i in 0..steps {
        if i == steps / 2 {
            pictures.push(Picture::read(&m));
        }
        // Three actions a block, so trades share blocks (`seq`).
        m.at_block(1 + i / 3);
        let (who, act) = action(&mut rng, &m, least);
        let before = m.clone();
        match m.step(1000 + i, who, &act) {
            Ok((next, out)) => {
                check_invariants(&m, who, &act, &next, &out)
                    .map_err(|t| format!("{t} (seed {seed}, step {i}: {who} {act:?})"))?;
                *seen.accepted.entry(name(&act)).or_default() += 1;
                seen.level_legs += out
                    .transfers
                    .iter()
                    .filter(|t| t.data.w == "fill" && t.from.kind == 19)
                    .count() as u32;
                seen.rests += out.transfers.iter().filter(|t| t.data.w == "place").count() as u32;
                m = next;
                // N6: how small the pools were, and whether one stood under the grid.
                let mut under = false;
                for mk in m.markets.values() {
                    seen.least = (seen.least.0.min(mk.x), seen.least.1.min(mk.y));
                    let ratio = Ratio {
                        quote: mk.y,
                        base: mk.x,
                    };
                    under |= cmp_price_ratio(Price::at(0), ratio, Faults::NONE).is_gt();
                }
                seen.under_the_grid += under as u32;
                // Rule 4: an entrant pays for the shares minted and no more:
                // leaving at once gives back what was paid in for them, less
                // the rounding of an entry and an exit, two atoms a token.
                if let (Action::EnterPool { market, .. }, Answer::Enter(r)) = (&act, &out.result) {
                    let lost = lost_by_leaving(&m, 1000 + i, who, *market, r.shares, r.paid_in);
                    match lost {
                        Ok(lost) if lost <= 2 => {
                            seen.entries += 1;
                            seen.entry_lost = seen.entry_lost.max(lost);
                        }
                        Ok(lost) => {
                            return Err(format!(
                                "rule 4: {:?} was paid in for {} shares and leaving at once pays {lost} atoms less of a token (seed {seed}, step {i}: {who} {act:?})",
                                r.paid_in, r.shares
                            ))
                        }
                        Err(text) => {
                            return Err(format!(
                                "rule 4: {} shares were minted and {text} (seed {seed}, step {i}: {who} {act:?})",
                                r.shares
                            ))
                        }
                    }
                }
                for p in pictures.iter_mut() {
                    p.step(who, &act, &out)
                        .and_then(|_| p.agrees(&m))
                        .map_err(|t| format!("live: {t} (seed {seed}, step {i}: {who} {act:?})"))?;
                }
                seen.orders_checked += m.orders.len() as u32;
                seen.closed_held += m
                    .orders
                    .values()
                    .filter(|o| !m.levels[&(o.market, o.side, o.price.rank())].gens[&o.g].open)
                    .count() as u32;
            }
            Err(text) => {
                // The service's own alarms (E4, rule 8, S1) never fire on honest input.
                if text.starts_with("fault:") {
                    return Err(format!("{text} (seed {seed}, step {i}: {who} {act:?})"));
                }
                // A refusal changes nothing.
                assert!(
                    m == before,
                    "seed {seed}, step {i}: a refused action changed the state"
                );
                *seen.refused.entry(text).or_default() += 1;
            }
        }
    }
    Ok(seen)
}

#[test]
fn six_thousand_random_actions_keep_every_invariant() {
    let mut texts = BTreeMap::new();
    let mut accepted = BTreeMap::new();
    let (mut legs, mut rests, mut derived, mut closed) = (0, 0, 0, 0);
    for seed in [1, 2, 3] {
        let seen = fuzz(seed, 2000, Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
        for (k, n) in seen.refused {
            *texts.entry(k).or_insert(0) += n;
        }
        for (k, n) in seen.accepted {
            *accepted.entry(k).or_insert(0) += n;
        }
        legs += seen.level_legs;
        rests += seen.rests;
        derived += seen.orders_checked;
        closed += seen.closed_held;
    }
    println!("accepted {accepted:?}\nrefused {texts:?}\nlevel legs {legs}, orders rested {rests}");
    // The stream is not a stream of refusals: each action is ACCEPTED often,
    // levels trade, and the model's internal alarms never fire.
    for (action, least) in [
        ("take", 600),
        ("placeLimit", 600),
        ("claim", 80),
        ("cancel", 300),
        ("cancelAll", 30),
        ("enterPool", 150),
        ("exitPool", 60),
        ("setMaxLevels", 10),
    ] {
        assert!(
            accepted.get(action).copied().unwrap_or(0) >= least,
            "{action}: accepted {:?} times",
            accepted.get(action)
        );
    }
    assert!(
        legs >= 300 && rests >= 500,
        "level legs {legs}, rests {rests}"
    );
    // live.md section 3 was really put to the test: after every step every
    // resting order's remaining and claimable were derived from levelChanged
    // alone and were the model's; many of them in closed generations.
    println!(
        "maker figures derived and compared: {derived}, of them in a closed generation: {closed}"
    );
    assert!(
        derived >= 35_000 && closed >= 500,
        "derived {derived}, closed {closed}"
    );
    for alarm in ["fault: paid", "fault: due", "fault: spot", "fault: row"] {
        assert!(!texts.contains_key(alarm), "`{alarm}` on honest input");
    }
}

/// N6: no reserve is ever empty, and that is the whole rule. The stream over
/// pools of a few atoms, one account now and then trading all there is of a
/// token: every invariant holds, no pool is sold past its last quote atom
/// (so none of these is pushed under the lowest price of the grid), and an
/// entrant never pays in over 2 atoms of a token more than leaving at once
/// pays.
#[test]
fn pools_of_a_few_atoms_keep_every_invariant() {
    let mut texts = BTreeMap::new();
    let mut accepted = BTreeMap::new();
    let (mut least, mut under, mut entries, mut lost) = ((u64::MAX, u64::MAX), 0, 0, 0);
    for seed in 1..=6 {
        let seen = stream(seed, 2000, Faults::NONE, &LEAST).unwrap_or_else(|t| panic!("{t}"));
        for (k, n) in seen.refused {
            *texts.entry(k).or_insert(0) += n;
        }
        for (k, n) in seen.accepted {
            *accepted.entry(k).or_insert(0) += n;
        }
        least = (least.0.min(seen.least.0), least.1.min(seen.least.1));
        under += seen.under_the_grid;
        entries += seen.entries;
        lost = lost.max(seen.entry_lost);
    }
    println!("accepted {accepted:?}\nrefused {texts:?}");
    println!(
        "least reserves {least:?}; steps with a pool under the grid {under}; entries valued {entries}, most atoms lost {lost}"
    );
    for alarm in ["fault: paid", "fault: due", "fault: spot"] {
        assert!(!texts.contains_key(alarm), "`{alarm}` on honest input");
    }
    // The stream was at the least there is, on both sides; and it is not a
    // stream of refusals. A sell's pool leg ends where the pool is down to
    // its last quote atom, so the base reserve is never over the kept
    // product and no pool of a few atoms stands under the grid (there were
    // 248 such steps while a sell took all the base offered).
    assert_eq!(least, (1, 1));
    assert_eq!(under, 0, "{under} steps with a pool under the grid");
    // And with that planted back (a sell hands the pool all the base
    // offered) the same stream leaves pools under the grid again, with no
    // invariant to say so: the count above is what holds it.
    let past = Faults::NONE.with(Fault::SellPastLastAtom);
    let planted: u32 = (1..=6)
        .map(|seed| {
            stream(seed, 2000, past, &LEAST)
                .unwrap_or_else(|t| panic!("{t}"))
                .under_the_grid
        })
        .sum();
    assert!(
        planted >= 100,
        "{planted} steps under the grid when planted"
    );
    for (action, at_least) in [
        ("take", 600),
        ("placeLimit", 600),
        ("claim", 80),
        ("cancel", 300),
        ("enterPool", 150),
        ("exitPool", 150),
    ] {
        assert!(
            accepted.get(action).copied().unwrap_or(0) >= at_least,
            "{action}: accepted {:?} times",
            accepted.get(action)
        );
    }
    assert!(entries >= 150, "{entries} entries valued");
}

/// The same stream, deterministic: two runs of a seed are equal, and
/// different seeds differ.
#[test]
fn the_stream_is_deterministic() {
    let a = fuzz(7, 300, Faults::NONE).unwrap();
    let b = fuzz(7, 300, Faults::NONE).unwrap();
    let c = fuzz(8, 300, Faults::NONE).unwrap();
    assert!(a.accepted == b.accepted && a.refused == b.refused);
    assert!(a.accepted != c.accepted || a.refused != c.refused);
}

/// No vanity: with a fault planted in the model the SAME stream reports the
/// invariant that fault breaks. One fault per invariant at least.
#[test]
fn the_stream_finds_each_planted_fault() {
    let cases: [(&[Fault], &[&str]); 19] = [
        (&[Fault::LastClaimLeavesDue], &["fault: due"]),
        (&[Fault::FeeNotInPot], &["I1"]),
        // (19 Dec: the first sign is the alarm `fault: row` since the model answers it where
        // the ledger refuses a transfer that is not the sender's own payment: the second order
        // a `cancelAll` takes off the level is sent out of a row the first left short. Before,
        // that was one more refusal in the ledger's words and I2 named a later step.)
        (&[Fault::CancelKeepsR], &["I2", "fault: row"]),
        (&[Fault::DustKept], &["E5"]),
        (&[Fault::DueNotGrown], &["I3"]),
        (&[Fault::DueNotReduced], &["I3"]),
        (&[Fault::ClaimKeepsAcc0], &["I3"]),
        (&[Fault::MintExtra], &["I4", "I5"]),
        (&[Fault::BurnSkipped], &["I5"]),
        (&[Fault::MinPoolIgnored], &["share value", "I6"]),
        (&[Fault::ExitMinIgnored], &["I6"]),
        (&[Fault::PoolSellRoundsUp], &["I6", "share value"]),
        (&[Fault::ExitRoundsUp], &["share value", "I1", "I6"]),
        (&[Fault::EnterRoundsDown], &["share value"]),
        (&[Fault::PotLeftOut], &["rule 4"]),
        (&[Fault::MakerSpotDebit, Fault::GuardS1Removed], &["S1"]),
        (
            &[Fault::ClosedLevelEventMissing],
            &["live: order", "live: generation"],
        ),
        (&[Fault::EnterNoTraded], &["live: the tape"]),
        // SHOWN = PAID: a claim that moves what an open generation is due
        // and does not say so leaves a view showing what was paid already.
        (&[Fault::LevelDueQuiet], &["live: generation"]),
    ];
    for (faults, expected) in cases {
        let set = faults.iter().fold(Faults::NONE, |s, f| s.with(*f));
        // N6 is met where pools are a few atoms: the last atom of a reserve,
        // the last share of a pool.
        let least = [Fault::MinPoolIgnored, Fault::ExitMinIgnored].contains(&faults[0]);
        let pools = if least { &LEAST } else { &USUAL };
        let found = (1..=3).find_map(|seed| stream(seed, 2000, set, pools).err());
        let text =
            found.unwrap_or_else(|| panic!("{faults:?}: 6,000 actions and no invariant failed"));
        println!("{faults:?}: {}", &text[..text.len().min(110)]);
        assert!(
            expected.iter().any(|e| text.starts_with(e)),
            "{faults:?}: expected one of {expected:?}, got {text}"
        );
    }
}
