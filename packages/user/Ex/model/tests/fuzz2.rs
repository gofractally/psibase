//! Stage 2 (2a, 2b, 2f): deterministic streams of random actions over three
//! markets, six accounts and a stranger, with the clock moving in gaps of
//! none (the same block) to a year. After EVERY accepted action: every
//! invariant (I1' to I15 as far as this build has them), and the two
//! pictures of live.md and live-2.md against a fresh read. The seed and the
//! flavour are the whole input.
//!
//! Flavours (what the stream does most): 0 everything; 1 deposits by the
//! owner and by strangers and moves either way; 2 takes to the band's
//! edge, with the operator changing the parameters; 3 exits racing entries.

#[path = "common/picture.rs"]
mod picture;
#[path = "common/picture2.rs"]
mod picture2;
use ex_model::check::{check_invariants, check_state};
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::stage2::Action2;
use ex_model::{Address, Ledger, Model, Pair, Ratio, Token};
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
const ANY: [Ratio; 2] = [Ratio { quote: u64::MAX, base: 1 }, Ratio { quote: 1, base: u64::MAX }];

fn start(faults: Faults) -> Model {
    let mut ledger = Ledger::default();
    for (id, precision) in [(1, 4), (2, 4), (3, 0), (4, 8)] {
        ledger.tokens.insert(id, Token { precision, flags: flags::LISTABLE, may_proxy: 0, issuer: "issuer".into(), supply: 0, denies_ex: false });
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
    for (base, quote, x, y, fee) in [(1u32, 2u32, 1_000_000_000u64, 100_000_000_000u64, 1000u32), (3, 2, 50_000, 7_000_000, 3000), (4, 1, 4_000_000_000, 90_000, 0)] {
        m.apply(1, "alice", &Action::CreateMarket { base, quote, base_amount: x, quote_amount: y, fee_ppm: fee }).expect("the markets");
    }
    // Every part this build has.
    m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 35 })).expect("the parts");
    m
}

fn near(rng: &mut Rng, m: &Model, market: u32) -> Ratio {
    match m.markets.get(&market) {
        Some(mk) => Ratio { quote: (mk.y / 1000).max(1) * (970 + rng.below(61)), base: (mk.x / 1000).max(1) * 1000 },
        None => Ratio { quote: 1, base: 1 },
    }
}

/// The weights of the kinds of action, per flavour.
const WEIGHTS: [[u64; 18]; 4] = [
    [6, 3, 4, 8, 6, 4, 10, 5, 8, 8, 8, 6, 4, 5, 2, 8, 4, 1],
    [16, 4, 8, 14, 12, 8, 10, 2, 3, 3, 2, 1, 1, 4, 1, 6, 2, 1],
    [3, 2, 2, 6, 3, 2, 14, 22, 10, 3, 2, 1, 1, 8, 5, 12, 3, 1],
    [2, 1, 1, 3, 2, 1, 4, 4, 4, 22, 20, 12, 10, 8, 3, 4, 2, 1],
];

fn action(rng: &mut Rng, m: &Model, flavour: usize) -> (&'static str, Action) {
    let market = if rng.below(40) == 0 { 9 } else { 1 + rng.below(3) as u32 };
    let (base, quote, share) = m.markets.get(&market).map_or((1, 2, 0), |k| (k.base, k.quote, k.share_token));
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
    let side = if rng.below(60) == 0 { 2 } else { rng.below(2) as u8 };
    let out_amount = |rng: &mut Rng| match rng.below(6) {
        0 | 1 => held,
        2 => held.saturating_add(1),
        _ if held > 0 => 1 + rng.below(held),
        _ => rng.amount(usual),
    };
    let act = match rng.weighted(&WEIGHTS[flavour]) {
        0 => {
            // A deposit `ex` does not make: the owner's own, or a stranger's.
            let from = match rng.below(3) {
                0 => who,
                1 => "mallory",
                _ => *rng.pick(&PEOPLE),
            };
            return (from, Action::TokensTransfer { token, from: Address::wallet(from), to: Address::margin(who, market), amount: 1 + rng.below(usual) });
        }
        1 => Action::Two(Action2::OpenMargin { market, token }),
        2 => Action::Two(Action2::Credit { market }),
        3 => Action::ToMargin { market, token, amount: rng.amount(usual) },
        4 => Action::ToSpot { market, token, amount: out_amount(rng) },
        5 => Action::WithdrawMargin { market, token, amount: out_amount(rng) },
        6 => {
            let worst_price = if rng.below(3) == 0 { ANY[side as usize % 2] } else { near(rng, m, market) };
            Action::Take { market, mode: 1, side, amount: rng.amount(usual), worst_price, at_least: 0 }
        }
        7 => {
            // To the band's edge: more than the band lets through, at any
            // price; in margin mode, all the account holds of what it pays.
            let side = (rng.below(2)) as u8;
            if rng.below(3) == 0 {
                let (x, y) = m.markets.get(&market).map_or((1, 1), |k| (k.x, k.y));
                let pays = m.ledger.balance(&Address::margin(who, market), if side == 0 { quote } else { base });
                let amount = if side == 0 { (pays as u128 * x as u128 / (y as u128 * 11 / 10).max(1)) as u64 } else { pays };
                Action::Take { market, mode: 1, side, amount, worst_price: ANY[side as usize], at_least: 0 }
            } else {
                let amount = m.markets.get(&market).map_or(1, |k| k.x / (1 + rng.below(12)));
                Action::Take { market, mode: 0, side, amount, worst_price: ANY[side as usize], at_least: 0 }
            }
        }
        8 => Action::PlaceLimit(OrderInput { market, mode: (rng.below(20) == 0) as u8, side, amount: rng.amount(usual), limit: near(rng, m, market), kind: if rng.below(50) == 0 { 2 } else { rng.below(2) as u8 } }),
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
            Action::EnterPool { market, base: b, quote: q, at_least: 0 }
        }
        10 => {
            let shares = m.ledger.balance(&Address::spot(who), share);
            Action::ExitPool { market, shares: if shares > 0 && rng.below(5) != 0 { 1 + rng.below(shares.min(usual * 4)) } else { rng.amount(usual) }, at_least: Pair::default() }
        }
        11 => Action::Two(Action2::ClaimExit { market }),
        12 => Action::Two(Action2::CancelExit { market }),
        13 => return (who, Action::Two(Action2::Poke { market })),
        14 => {
            // The operator, inside the bounds mostly; now and then outside, or somebody else.
            let mut p = m.s2.markets.get(&market).map_or(m.s2.defaults, |k| k.params);
            match rng.below(5) {
                0 => p.speed_ppm = *rng.pick(&[0, 10_000, 30_000, 50_000, 60_000]),
                1 => p.slow_window = *rng.pick(&[1, 60, 600, 3600, 0]),
                2 => p.exit_rate_ppm = *rng.pick(&[0, 1_000, 50_000, 400_000, 1_000_000, 1_000_001]),
                3 => p.exit_gap_cap = *rng.pick(&[1, 600, 86_400]),
                _ => p.exit_day = *rng.pick(&[1, 3600, 86_400, 0]),
            }
            let to = if rng.below(5) == 0 { 0 } else { market };
            return (if rng.below(8) == 0 { who } else { "ex" }, Action::Two(Action2::SetParams { market: to, params: p }));
        }
        15 => {
            let worst_price = if rng.below(4) == 0 { ANY[side as usize % 2] } else { near(rng, m, market) };
            Action::Take { market, mode: 0, side, amount: rng.amount(usual), worst_price, at_least: 0 }
        }
        16 => {
            let order = match m.orders.iter().nth(rng.below(m.orders.len().max(1) as u64) as usize) {
                Some((id, o)) if rng.below(6) != 0 => return (PEOPLE.iter().find(|p| **p == o.owner).copied().unwrap_or(who), if rng.below(2) == 0 { Action::Cancel { order: *id } } else { Action::Claim { order: *id } }),
                _ => 1 + rng.below(m.next_order + 1),
            };
            Action::Cancel { order }
        }
        _ => return (if rng.below(3) == 0 { who } else { "ex" }, Action::Two(Action2::SetOpen { bits: *rng.pick(&[35, 35, 3, 39, 1023]) })),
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
    accepted: BTreeMap<&'static str, u32>,
    refused: BTreeMap<String, u32>,
    /// Takes that ended at the band; deposits by somebody else than the
    /// row's owner; shares retired by the rate and by entries (4n);
    /// generations opened; actions in the block of the one before.
    band_stops: u32,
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
}

/// Runs `steps` random actions; the first invariant that fails, with its step.
fn fuzz(seed: u64, flavour: usize, steps: u32, faults: Faults) -> Result<Seen, String> {
    let mut rng = Rng(seed ^ (flavour as u64) << 32);
    let mut m = start(faults);
    check_state(&m)?;
    let mut seen = Seen::default();
    let mut pictures = vec![(Picture::read(&m), Picture2::read(&m))];
    let mut now = 1000u32;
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
        let said = |t: String| format!("{t} (seed {seed}, flavour {flavour}, step {i} at {now}: {who} {act:?})");
        match m.step(now, who, &act) {
            Ok((next, out)) => {
                check_invariants(&m, who, &act, &next, &out).map_err(&said)?;
                *seen.accepted.entry(name(&act)).or_default() += 1;
                if out.more.take.as_ref().is_some_and(|t| t.stopped == 3) {
                    seen.band_stops += 1;
                }
                if let Action::TokensTransfer { to, .. } = &act {
                    if to.is_margin() && to.beneficiary != who {
                        seen.strangers += 1;
                    }
                }
                // What the queue did, from the figures before and after.
                for (id, a) in &next.s2.markets {
                    let Some(b) = m.s2.markets.get(id) else { continue };
                    let burnt: u64 = out.transfers.iter().filter(|t| t.from == Address::queue(*id) && t.to == Address::issuer()).map(|t| t.amount).sum();
                    let retired = a.queue.retired + burnt - b.queue.retired;
                    if matches!((&act, &out.result), (Action::EnterPool { .. }, Answer::Enter(_))) {
                        // The clock step's slice comes first; what is left of the rise is 4n's.
                        seen.by_entries += retired;
                    } else {
                        seen.by_rate += retired;
                    }
                    seen.generations += a.queue.qg - b.queue.qg;
                    for t in 0..2 {
                        let pot = [(next.markets[id].fx, m.markets[id].fx), (next.markets[id].fy, m.markets[id].fy)][t];
                        let paid: u64 = out.transfers.iter().filter(|x| x.data.w == "exit" && x.from == Address::pool(*id) && x.token == [next.markets[id].base, next.markets[id].quote][t]).map(|x| x.amount).sum();
                        seen.paid += paid as u128;
                        if matches!(act, Action::Two(Action2::ClaimExit { .. }) | Action::Two(Action2::CancelExit { .. })) && pot.0 > pot.1 {
                            seen.swept += (pot.0 - pot.1) as u128;
                        }
                    }
                }
                m = next;
                for (p1, p2) in pictures.iter_mut() {
                    p1.step(who, &act, &out).and_then(|_| p1.agrees(&m)).map_err(|t| said(format!("live: {t}")))?;
                    p2.step(&out);
                    p2.agrees(&m).map_err(|t| said(format!("live-2: {t}")))?;
                }
            }
            Err(text) => {
                // The service's own alarms never fire on honest input.
                if text.starts_with("fault:") {
                    return Err(said(text));
                }
                assert!(m == before, "seed {seed}, step {i}: a refused action changed the state");
                *seen.refused.entry(text).or_default() += 1;
            }
        }
    }
    seen.derived = pictures[0].1.derived;
    Ok(seen)
}

const SEEDS: [u64; 3] = [11, 12, 13];
const STEPS: u32 = 1500;

#[test]
fn eighteen_thousand_random_actions_keep_every_invariant() {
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
            all.strangers += seen.strangers;
            all.by_rate += seen.by_rate;
            all.by_entries += seen.by_entries;
            all.generations += seen.generations;
            all.same_block += seen.same_block;
            all.derived = [all.derived[0] + seen.derived[0], all.derived[1] + seen.derived[1]];
            all.swept += seen.swept;
            all.paid += seen.paid;
        }
        println!("flavour {flavour}: accepted {:?}", all.accepted);
        println!("flavour {flavour}: refused {:?}", all.refused);
        println!(
            "flavour {flavour}: takes ended at the band {}, strangers' deposits {}, shares retired by the rate {} and by entries {}, queue generations {}, actions sharing a block {}, exits derived {:?}, leavers paid {} atoms, swept to the pots at a claim {}",
            all.band_stops, all.strangers, all.by_rate, all.by_entries, all.generations, all.same_block, all.derived, all.paid, all.swept
        );
        // Not a stream of refusals: what the flavour is for was ACCEPTED.
        let least: &[(&str, u32)] = match flavour {
            0 => &[("toMargin", 100), ("toSpot", 40), ("withdrawMargin", 30), ("take(margin)", 60), ("credit", 100), ("tokens.transfer", 50), ("exitPool", 100), ("claimExit", 30), ("cancelExit", 20), ("enterPool", 150), ("poke", 150), ("setParams", 30)],
            1 => &[("toMargin", 300), ("toSpot", 150), ("withdrawMargin", 100), ("credit", 300), ("tokens.transfer", 200), ("openMargin", 100), ("take(margin)", 100)],
            2 => &[("take", 600), ("take(margin)", 150), ("setParams", 100), ("poke", 250)],
            _ => &[("exitPool", 500), ("enterPool", 600), ("claimExit", 150), ("cancelExit", 100), ("poke", 250)],
        };
        for (action, n) in least {
            assert!(all.accepted.get(action).copied().unwrap_or(0) >= *n, "flavour {flavour}: {action} accepted {:?} times", all.accepted.get(action));
        }
        match flavour {
            1 => assert!(all.strangers >= 150, "strangers' deposits {}", all.strangers),
            2 => assert!(all.band_stops >= 200, "takes ended at the band {}", all.band_stops),
            3 => assert!(all.by_rate > 0 && all.by_entries > 0 && all.generations >= 20 && all.derived[0] > 1000 && all.derived[1] > 0, "the queue was not worked"),
            _ => assert!(all.same_block >= 1000),
        }
        for alarm in ["fault: margin", "fault: exit", "fault: paid", "fault: due", "fault: spot"] {
            assert!(!all.refused.contains_key(alarm), "`{alarm}` on honest input");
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

/// No vanity: with a fault planted in the model the SAME streams report
/// the invariant that fault breaks. Two faults of the band are not here
/// because they break no invariant a stream can see (a level beyond the
/// band left unfilled; a pool beyond its band refusing the trade back):
/// `BandOnLevelLegs` and `BandFarPoolFrozen` are held by the `band`
/// vectors alone.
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
        (&[Fault::ParamsBeforeClock], &["C2", "I12"]),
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
        (&[Fault::CancelKeepsStake], &["I5'"]),
        (&[Fault::ExitDustKept], &["I12"]),
        (&[Fault::SlicePaysLeavers], &["I13"]),
        (&[Fault::QueueEventDifference], &["live-2: queue"]),
        (&[Fault::PositionEventMissing], &["live-2: position"]),
        (&[Fault::ClockEventOnlyOnMove], &["live-2: clock"]),
    ];
    for (faults, expected) in cases {
        let set = faults.iter().fold(Faults::NONE, |s, f| s.with(*f));
        let found = (0..4).find_map(|flavour| SEEDS.iter().find_map(|seed| fuzz(*seed, flavour, STEPS, set).err()));
        let text = found.unwrap_or_else(|| panic!("{faults:?}: 18,000 actions and no invariant failed"));
        println!("{faults:?}: {}", &text[..text.len().min(130)]);
        assert!(expected.iter().any(|e| text.starts_with(e)), "{faults:?}: expected one of {expected:?}, got {text}");
    }
}
