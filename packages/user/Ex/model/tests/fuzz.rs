//! A deterministic stream of random actions over three markets and seven
//! accounts, the invariants checked after every one. No clock, no outside
//! randomness: the seed is the whole input.

#[path = "common/picture.rs"]
mod picture;
use ex_model::check::{check_invariants, check_state};
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::model::{Action, OrderInput};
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
        }
    }
    // Poor has a spot row of token 2 only, and little in it.
    ledger.fund(&Address::spot("poor"), 2, 5_000, terms::SPOT);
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
    m
}

/// A limit within about 3% of the pool's price, on either side of it.
fn near(rng: &mut Rng, m: &Model, market: u32) -> Ratio {
    match m.markets.get(&market) {
        Some(mk) => Ratio {
            quote: (mk.y / 1000).max(1) * (970 + rng.below(61)),
            base: (mk.x / 1000).max(1) * 1000,
        },
        None => Ratio { quote: 1, base: 1 },
    }
}

fn action(rng: &mut Rng, m: &Model) -> (&'static str, Action) {
    let market = match rng.below(40) {
        0 => 9,
        n => 1 + (n % 3) as u32,
    };
    let usual = match market {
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
                near(rng, m, market)
            };
            let amount = rng.amount(usual);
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
            limit: near(rng, m, market),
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
        98 => {
            let token = 1 + rng.below(8) as u32;
            if rng.below(2) == 0 {
                Action::Open { token }
            } else {
                Action::Report { token }
            }
        }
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
        Action::Report { .. } => "report",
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
}

/// Runs `steps` random actions; the first invariant that fails, with its step.
fn fuzz(seed: u64, steps: u32, faults: Faults) -> Result<Seen, String> {
    let mut rng = Rng(seed);
    let mut m = start(faults);
    check_state(&m)?;
    let mut seen = Seen {
        accepted: BTreeMap::new(),
        refused: BTreeMap::new(),
        level_legs: 0,
        rests: 0,
        orders_checked: 0,
        closed_held: 0,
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
        let (who, act) = action(&mut rng, &m);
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
                for p in pictures.iter_mut() {
                    p.step(who, &act, &out)
                        .and_then(|_| p.agrees(&m))
                        .map_err(|t| format!("live: {t} (seed {seed}, step {i}: {who} {act:?})"))?;
                }
                // The plugin appends `report` to a deposit or a withdrawal.
                if let Action::TokensTransfer { token, .. } = &act {
                    let (next, out) = m
                        .step(1000 + i, who, &Action::Report { token: *token })
                        .expect("report");
                    m = next;
                    for p in pictures.iter_mut() {
                        p.step(who, &Action::Report { token: *token }, &out)
                            .and_then(|_| p.agrees(&m))
                            .map_err(|t| format!("live: {t} (seed {seed}, step {i}: report)"))?;
                    }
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
        derived >= 40_000 && closed >= 500,
        "derived {derived}, closed {closed}"
    );
    for alarm in ["fault: paid", "fault: due", "fault: spot"] {
        assert!(!texts.contains_key(alarm), "`{alarm}` on honest input");
    }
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
    let cases: [(&[Fault], &[&str]); 17] = [
        (&[Fault::FeeNotInPot], &["I1"]),
        (&[Fault::CancelKeepsR], &["I2"]),
        (&[Fault::DustKept], &["E5"]),
        (&[Fault::DueNotGrown], &["I3"]),
        (&[Fault::DueNotReduced], &["I3"]),
        (&[Fault::UnclaimedNotLoweredAtE5], &["fault: paid", "I3"]),
        (&[Fault::MintExtra], &["I4", "I5"]),
        (&[Fault::BurnSkipped], &["I5"]),
        (&[Fault::MinPoolIgnored], &["I6"]),
        (&[Fault::ExitMinIgnored], &["I6"]),
        (&[Fault::PoolSellRoundsUp], &["I6", "share value"]),
        (&[Fault::ExitRoundsUp], &["share value", "I1", "I6"]),
        (&[Fault::EnterRoundsDown], &["share value"]),
        (&[Fault::MakerSpotDebit, Fault::GuardS1Removed], &["S1"]),
        (
            &[Fault::ClosedLevelEventMissing],
            &["live: order", "live: generation"],
        ),
        (&[Fault::BalanceEventDifference], &["live: balance"]),
        (&[Fault::EnterNoTraded], &["live: the tape"]),
    ];
    for (faults, expected) in cases {
        let set = faults.iter().fold(Faults::NONE, |s, f| s.with(*f));
        let found = (1..=3).find_map(|seed| fuzz(seed, 2000, set).err());
        let text =
            found.unwrap_or_else(|| panic!("{faults:?}: 6,000 actions and no invariant failed"));
        println!("{faults:?}: {}", &text[..text.len().min(110)]);
        assert!(
            expected.iter().any(|e| text.starts_with(e)),
            "{faults:?}: expected one of {expected:?}, got {text}"
        );
    }
}
