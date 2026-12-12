//! Writes the recorded runs the page shows: runs/<scenario>.json.
//!   scripts/cargo-host.sh run --release --bin record
//! then scripts/inline-runs.py puts them into page/market.html.
use exchange_margin_model::gen;
use exchange_margin_model::model::*;
use exchange_margin_model::params::{DirFee, FeeMode, Params};
use exchange_margin_model::sim;
use exchange_margin_model::record::Recorder;

const LP: Acct = 0;
const ALICE: Acct = 1;
const BOB: Acct = 2;
const CAROL: Acct = 3;
const DAVE: Acct = 4;
const MALLORY: Acct = 5;

fn market(p: Params) -> Recorder {
    Recorder::new(Market::genesis(p, &["lp", "alice", "bob", "carol", "dave", "mallory"], &[[100_000_000; 2]; 6], LP, 1_000_000, 1_000_000))
}
/// Borrow at the lowest ratio level the creation bound admits, plus `extra` grid steps.
fn borrow(r: &mut Recorder, acct: Acct, debt: usize, amount: u64, extra: i32) -> i32 {
    let st = r.m.p.ratio_stride;
    let mut level = r.m.min_creation_level(debt).unwrap();
    while r.m.clone().apply(&Action::Borrow { acct, debt, amount, level }).is_err() {
        level += st;
    }
    level += extra * st;
    assert!(r.act(Action::Borrow { acct, debt, amount, level }));
    level
}
/// Several borrowers on one side, none displacing another: the lowest
/// ratio level at which ALL the debt meets the creation bound is found
/// first; each then borrows at that level plus its own number of grid
/// steps, the safest first.
fn borrowers(r: &mut Recorder, debt: usize, who: &[(Acct, u64, i32)]) {
    let st = r.m.p.ratio_stride;
    let mut level = r.m.min_creation_level(debt).unwrap();
    loop {
        let mut t = r.m.clone();
        let ok = who.iter().all(|(a, amount, _)| t.apply(&Action::Borrow { acct: *a, debt, amount: *amount, level }).is_ok() && !t.events.iter().any(|e| matches!(e, Event::Batch(_))));
        if ok {
            break;
        }
        level += st;
    }
    let mut order = who.to_vec();
    order.sort_by_key(|w| -w.2);
    for (acct, amount, extra) in order {
        assert!(r.act(Action::Borrow { acct, debt, amount, level: level + extra * st }));
    }
}
fn bid(r: &mut Recorder, acct: Acct, below: i32, amount: u64) -> i32 {
    let tick = r.m.spot_tick() - below;
    assert!(r.act(Action::Post { acct, hold: QUOTE, tick, amount }));
    tick
}
fn ask(r: &mut Recorder, acct: Acct, above: i32, amount: u64) -> i32 {
    let tick = r.m.spot_tick() + above;
    assert!(r.act(Action::Post { acct, hold: BASE, tick, amount }));
    tick
}
fn quiet(r: &mut Recorder, blocks: u64, dt: u64) {
    for _ in 0..blocks {
        r.block(dt);
        r.act(Action::Poke { acct: LP });
    }
}

/// What each borrower has at the end, in quote at the closing relay price:
/// wallets against the start, plus collateral less debt.
fn kept(r: &Recorder) -> String {
    let m = &r.m;
    let (x, y) = (m.res[0] as f64, m.res[1] as f64);
    let mut out = vec![];
    for a in [ALICE, BOB, CAROL, DAVE] {
        let mut v = (m.wallet[a][0] as f64 - 1e8) * y / x + (m.wallet[a][1] as f64 - 1e8);
        let mut owes = 0.0;
        if let Some(p) = m.debt[QUOTE].pos[a] {
            owes = m.debt[QUOTE].sd as f64 / 4294967296.0 * p.units as f64 / m.debt[QUOTE].shares as f64;
            v += m.locked_for(p.units, p.level) as f64 * y / x - owes;
        }
        out.push(format!("{} {:+.0} (still owes {:.0})", m.names[a], v, owes));
    }
    out.join(", ")
}
fn drift(p: Params, id: &str, kept_out: &mut String) -> String {
    let mut r = market(p);
    borrowers(&mut r, QUOTE, &[(ALICE, 40_000, 0), (BOB, 40_000, 3), (CAROL, 40_000, 8)]);
    bid(&mut r, DAVE, 3, 30_000);
    bid(&mut r, DAVE, 9, 30_000);
    bid(&mut r, DAVE, 16, 30_000);
    ask(&mut r, DAVE, 5, 30_000);
    for _ in 0..90 {
        r.block(600);
        // Each sale states a limit (any price), so it may cross a level and pay for it.
        r.act(Action::Trade { acct: MALLORY, sell: BASE, amount: 2_500, min_out: 1 });
    }
    kept_out.push_str(&format!("{id}: {}\n", kept(&r)));
    r.finish(id, if id == "drift" { "A slow drift down" } else { "A slow drift down, partial liquidation ON" }, "Watch the relay price sink towards the longs' maintenance line: each ratio level is covered, alone, by the sale that reaches it; the covered are charged the spot price at that moment and the seller pays what the cover cost above it; the line then steps away because debt left.")
}
fn crash(p: Params, id: &str, kept_out: &mut String) -> String {
    let part = p.partial_cover;
    let mut r = market(p);
    borrowers(&mut r, QUOTE, &[(ALICE, 30_000, 0), (BOB, 30_000, 2), (CAROL, 30_000, 4), (DAVE, 30_000, 12)]);
    bid(&mut r, LP, 4, 40_000);
    bid(&mut r, LP, 12, 40_000);
    quiet(&mut r, 6, 600);
    r.block(600);
    // No limit: the order has priced no crossing in and stops at the first level.
    r.act(Action::Trade { acct: MALLORY, sell: BASE, amount: 160_000, min_out: 0 });
    quiet(&mut r, 3, 600);
    r.block(600);
    // The same sale with a limit that covers the crossings.
    r.act(Action::Trade { acct: MALLORY, sell: BASE, amount: 160_000, min_out: 1 });
    quiet(&mut r, 6, 600);
    r.block(600);
    r.act(Action::Trade { acct: MALLORY, sell: BASE, amount: 250_000, min_out: 1 });
    quiet(&mut r, 6, 600);
    kept_out.push_str(&format!("{id}: {}\n", kept(&r)));
    if part {
        return r.finish(id, "The same crash with partial liquidation ON (not decided)", "The same sales as in the crash scenario, with minimum cover: the sale with a limit covers only the part of each level that keeps the maintenance line true at the price the sale ends at; what is left of a level keeps its collateral and moves to a higher ratio level (the dots step down in price), and the batches table shows partial covers on the taker's side and, where the cover's own price impact calls for more, a cascade batch at the borrowers' own cost.");
    }
    r.finish(id, "A crash through several ratio levels", "The first large sale gives no limit and STOPS at the first liquidation level (most of it does not trade); the same sale with a limit crosses the levels one after another, each level covered as the sale reaches it at that moment's price, the seller paying each cover's cost above spot.")
}
fn band() -> String {
    let mut r = market(Params::default());
    borrow(&mut r, ALICE, QUOTE, 80_000, 0);
    quiet(&mut r, 3, 600);
    r.block(600);
    let tick = bid(&mut r, DAVE, 1, 200_000);
    quiet(&mut r, 2, 600);
    r.block(600);
    borrow(&mut r, BOB, QUOTE, 90_000, 14);
    quiet(&mut r, 5, 600);
    r.block(600);
    r.act(Action::Cancel { acct: DAVE, hold: QUOTE, tick });
    quiet(&mut r, 4, 600);
    r.finish("band", "A large band order posted, then cancelled", "After dave's bid enters the band the maintenance line drops below the creation line; bob's borrow then leaves alice alive only by that bid; when dave cancels, alice is covered FIRST and the cover fills part of dave's own order at its own price, so he leaves partly in base; alice is charged only spot and dave pays the rest (had he not been able to, his cancel would have been refused).")
}
fn redemption() -> String {
    let mut r = market(Params::default());
    borrowers(&mut r, QUOTE, &[(ALICE, 60_000, 1), (BOB, 60_000, 9)]);
    borrow(&mut r, CAROL, BASE, 30_000, 4);
    bid(&mut r, DAVE, 6, 50_000);
    quiet(&mut r, 2, 1800);
    r.block(1800);
    let half = r.m.eq[LP] / 2;
    r.act(Action::RequestRedeem { acct: LP, shares: half });
    quiet(&mut r, 20, 6 * 3600);
    r.block(3600);
    // New equity on the sixth day: it first takes over waiting shares.
    r.act(Action::AddEquity { acct: MALLORY, shares: 120_000 });
    quiet(&mut r, 12, 6 * 3600);
    r.act(Action::ClaimRedeemed { acct: LP });
    r.finish("redemption", "An equity redemption, rate limited to 5% a day", "The lp asks for half the relay. Nothing leaves until the daily moment; then 5% of the pool's shares leave, the rest of the request carries over, and the same happens every day (the panel at the bottom right shows the queue, today's 5%, what the next moment will pay and what carries over). On the sixth day mallory adds equity: her deposit first takes over 120,000 waiting shares, the lp is paid for them at once and the reserves do not change. Positions are covered when the thinner relay's bound reaches them, before that day's shares are paid.")
}
/// A run on the pool, everyone staying: all three LPs ask for everything.
fn run_on_pool() -> String {
    let p = Params::default();
    let mut r = Recorder::new(Market::genesis(p, &["lp", "lp-b", "alice", "bob", "carol", "dave", "maker"], &[[100_000_000; 2]; 7], 0, 1_000_000, 1_000_000));
    let (lpb, alice, bob, carol, dave, maker) = (1, 2, 3, 4, 5, 6);
    r.act(Action::TransferShares { acct: LP, to: lpb, shares: 400_000 });
    borrowers(&mut r, QUOTE, &[(alice, 80_000, 0), (bob, 80_000, 6), (carol, 80_000, 20)]);
    borrow(&mut r, dave, BASE, 60_000, 4);
    bid(&mut r, maker, 3, 100_000);
    bid(&mut r, maker, 10, 100_000);
    ask(&mut r, maker, 4, 100_000);
    r.block(3600);
    let all = r.m.eq[LP];
    r.act(Action::RequestRedeem { acct: LP, shares: all });
    r.act(Action::RequestRedeem { acct: lpb, shares: 400_000 });
    for _ in 0..70 {
        r.block(86_400);
        r.act(Action::Poke { acct: maker });
    }
    r.act(Action::ClaimRedeemed { acct: LP });
    r.act(Action::ClaimRedeemed { acct: lpb });
    r.finish("run-on-pool", "A run on the pool: every LP asks for everything, 5% a day", "Both holders of relay equity ask for all their shares at once; borrowers and the maker do nothing. Each step is one day: 5% of the pool leaves, pro rata, and the queue in the bottom right panel shrinks. The relay thins, utilisation rises, the rate climbs to its ceiling within five days, and the borrowers are covered one after another, some by interest and some at a daily moment when the smaller relay's bound reaches them (each cover comes before that day's shares are paid). Everyone in the queue is paid alike; shares still waiting go on taking what covers leave in the relay.")
}
/// The cross-check's tiny-relay attack attempted under the 5% limit, on the tenth day.
fn attack_tiny_relay() -> String {
    let p = Params::default();
    let mut r = Recorder::new(Market::genesis(p, &["lp", "mallory", "carol", "mallory2"], &[[1_000_000_000; 2]; 4], 0, 1_000_000, 1_000_000));
    let (mallory, carol, m2) = (1, 2, 3);
    r.act(Action::Post { acct: carol, hold: QUOTE, tick: -12, amount: 600_000 });
    borrow(&mut r, mallory, QUOTE, 400_000, 0);
    let all = r.m.eq[LP];
    r.act(Action::RequestRedeem { acct: LP, shares: all });
    for _ in 0..10 {
        r.block(86_400);
        r.act(Action::Poke { acct: LP });
    }
    r.block(60);
    r.act(Action::Trade { acct: m2, sell: QUOTE, amount: 199_500, min_out: 0 });
    r.block(3);
    r.act(Action::Cancel { acct: carol, hold: QUOTE, tick: -12 });
    r.finish("attack-tiny-relay", "Attack: the tiny-relay attack tried under the 5% limit (cross-check item 1)", "Under 24 hours' notice the lp's whole request left in a day, the relay stood at 1,000 / 1,000 beside 400,000 of debt, and 90 quote moved the price a hundredfold. Here 5% leaves a day. After ten days the relay is still 60% of what it was, and the attack ALREADY pays: mallory's second account sells 199,500 quote (spot 1.0 to 1.78), carol cancels her bid, mallory is displaced and charged the moved spot, and carol pays the rest: about 141,000 to the attacker on 400,000 of debt, against 399,000 with the tiny relay. The limit scales the attack down by how far the relay has shrunk under the debt; it does not close it. Meanwhile the rate has climbed to its ceiling and mallory pays it.")
}
fn quiet_market() -> String {
    let mut r = market(Params::default());
    borrowers(&mut r, QUOTE, &[(ALICE, 90_000, 6), (BOB, 70_000, 12)]);
    borrow(&mut r, CAROL, BASE, 40_000, 8);
    bid(&mut r, DAVE, 4, 60_000);
    bid(&mut r, MALLORY, 70, 60_000);
    ask(&mut r, DAVE, 6, 30_000);
    quiet(&mut r, 240, 3600);
    r.act(Action::ClaimInterest { acct: DAVE, token: QUOTE });
    r.finish("quiet", "A quiet market: interest only", "Nothing trades for ten days: quote debt sits above its target so its rate climbs 5% an hour until it stands at the ceiling (nobody here reacts), base debt sits below and its rate falls to the floor; dave's orders inside the band are paid interest, mallory's far bid lends but earns nothing, and relay equity takes its quarter and the relay's own lending.")
}
fn random(seed: u64) -> String {
    let m = gen::start(Params::default(), seed);
    let mut rng = gen::Rng::new(seed);
    let mut r = Recorder::new(m);
    let mut n = 0;
    while n < 260 {
        for a in gen::next_actions(&r.m, &mut rng) {
            r.act(a);
            n += 1;
        }
    }
    r.finish(&format!("random-{seed}"), &format!("Random actions, seed {seed}"), "Six accounts act at random, one of them adversarially; refused actions are shown struck through and change nothing.")
}
fn attack(id: &str, pays_trades: bool) -> String {
    let p = Params { displacer_pays_trades: pays_trades, ..Params::default() };
    let mut r = market(p);
    match id {
        "attack-2d" => {
            borrow(&mut r, ALICE, QUOTE, 100_000, 1);
            r.block(60);
            r.act(Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: 60 });
            r.act(Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
            r.act(Action::Repay { acct: MALLORY, debt: QUOTE, ppm: 1_000_000 });
            r.finish(id, "Attack: a heavy borrow displaces the weakest (first review 2d)", "Mallory's borrow raises the bound and alice is covered, but alice is charged only spot and mallory pays what the cover cost above it: trading back returns her exactly what she paid.")
        }
        "attack-b1" => {
            r.act(Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 26 });
            r.block(60);
            r.act(Action::Post { acct: MALLORY, hold: QUOTE, tick: -25, amount: 100_000 });
            r.act(Action::Borrow { acct: MALLORY, debt: QUOTE, amount: 100_000, level: 60 });
            r.block(60);
            r.act(Action::Cancel { acct: MALLORY, hold: QUOTE, tick: -25 });
            r.act(Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
            r.act(Action::Repay { acct: MALLORY, debt: QUOTE, ppm: 1_000_000 });
            r.finish(id, "Attack: borrow, then cancel one's own band order (review r3 B1)", "Mallory's own bid keeps alice alive through mallory's borrow; pulling it covers alice, at spot for alice and at mallory's cost for the rest.")
        }
        _ => {
            r.act(Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: 160 });
            r.block(60);
            let q0 = r.m.wallet[MALLORY][QUOTE];
            r.act(Action::Trade { acct: MALLORY, sell: BASE, amount: 850_000, min_out: 1 });
            let got = r.m.wallet[MALLORY][QUOTE] - q0;
            r.act(Action::Trade { acct: MALLORY, sell: QUOTE, amount: got, min_out: 0 });
            r.act(Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
            r.finish(id, "Attack: push the price and trade back (review r3 C3)", "Alice holds five times her debt. Mallory's huge sale (with a limit) reaches her level far below the opening price; alice is charged the spot price AT THAT MOMENT, which mallory's own sale has made, and mallory buys the base back cheaply: under this default (the author's proposal, not confirmed) the push pays mallory 229,000 on alice's 100,000 of debt; charged at the price before the trade began it pays nothing.")
        }
    }
}

/// The same outside price path and the same takers under each fee
/// setting: a jump of 10% that reverts. Blocks of 30 seconds.
fn fee_jump(mode: FeeMode, id: &str) -> String {
    const ARB: Acct = 1;
    const TAKER: Acct = 2;
    let p = Params { dir: DirFee { mode, ..DirFee::default() }, ..Params::default() };
    let mut r = Recorder::new(Market::genesis(p, &["lp", "arbitrageur", "taker"], &[[1 << 39; 2]; 3], LP, 100_000_000, 100_000_000));
    let n = 300u64;
    let path = sim::Path::JumpRevert { size: 10, hold: 100 };
    let offs = path.offsets(n);
    let open = ((r.m.res[1] as u128) << 32) / r.m.res[0] as u128;
    let mut rng = gen::Rng::new(11);
    for t in 0..n {
        let pq = sim::price_q32(open, offs[t as usize]);
        r.outside = Some(pq as f64 / 4294967296.0);
        r.block(30);
        let mut acted = false;
        if let Some((sell, amount, _, _)) = sim::best_arbitrage(&r.m, ARB, pq, 0) {
            acted |= r.act(Action::Trade { acct: ARB, sell, amount, min_out: 1 });
        }
        if rng.chance(50) {
            let sell = rng.n(2) as usize;
            let amount = (r.m.res[sell] as u128 * (100 + rng.n(901)) as u128 / 1_000_000) as u64;
            acted |= r.act(Action::Trade { acct: TAKER, sell, amount, min_out: 0 });
        }
        if !acted {
            r.act(Action::Poke { acct: LP });
        }
    }
    let (eq, _, fees, sur) = sim::equity(&r.m, open);
    let held = sim::value(100_000_000, 100_000_000, open);
    let line = format!("relay equity ends {:+} against holding (fees {}, of which surcharge {})", eq - held, fees + sur, sur);
    println!("{id}: {line}");
    let (title, look) = match mode {
        FeeMode::Flat => ("The fee as a spread: a 10% jump that reverts, FLAT fee (today's)", format!("The outside price (thin black line) jumps 10% at step 100 or so and comes back 50 minutes later. With the flat fee the band from bid to ask is 0.1% each side of the relay price and never changes; the arbitrageur brings the relay price to the outside price in the block of the jump, and again on the way back, paying 0.1% each time. Compare the next two scenarios: the same path and the same takers. Here {line}.")),
        FeeMode::A => ("The fee as a spread: the same jump, setting A (free towards the slow average, surcharged away)", format!("The band is one-sided: the side that moves the price towards the slow average (dashed) is free, the other pays 0.2% and more. At the jump the ask is 3% above the relay price (the cap), so the relay price stops 3% short of the outside price and stays there until the next 300-second sample makes the jump itself one deviation; then the ask falls back and the arbitrageur closes the gap. On the way back the fall is towards the average and free. Here {line}.")),
        FeeMode::B => ("The fee as a spread: the same jump, setting B (the trend's side surcharged, decaying)", format!("In the block of the jump nothing is different from the flat fee: the averages have not moved yet. Over the next blocks the fast average (dashed, grey) runs ahead of the slow one and the ask widens, whatever the relay price does; it narrows again as the slow average catches up, and the same happens to the bid after the fall. The surcharge is paid by the takers who buy in those minutes, not by the arbitrageur who took the jump. Here {line}.")),
    };
    r.finish(id, title, &look)
}

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("runs");
    std::fs::create_dir_all(&dir).unwrap();
    let mut kept_out = String::from("What each borrower has at the end of the scripted scenarios, in quote at the closing relay price (wallets against the start, plus collateral less debt). Whole liquidation (default) against partial liquidation by minimum cover.\n");
    let part = Params { partial_cover: true, ..Params::default() };
    let runs = [
        ("drift", drift(Params::default(), "drift", &mut kept_out)),
        ("crash", crash(Params::default(), "crash", &mut kept_out)),
        ("partial-crash", crash(part.clone(), "partial-crash", &mut kept_out)),
        ("partial-drift", drift(part, "partial-drift", &mut kept_out)),
        ("band", band()),
        ("redemption", redemption()),
        ("run-on-pool", run_on_pool()),
        ("attack-tiny-relay", attack_tiny_relay()),
        ("quiet", quiet_market()),
        ("random-3", random(3)),
        ("random-11", random(11)),
        ("attack-2d", attack("attack-2d", false)),
        ("attack-b1", attack("attack-b1", false)),
        ("attack-c3", attack("attack-c3", false)),
        ("fee-1-flat", fee_jump(FeeMode::Flat, "fee-1-flat")),
        ("fee-2-a", fee_jump(FeeMode::A, "fee-2-a")),
        ("fee-3-b", fee_jump(FeeMode::B, "fee-3-b")),
    ];
    let fdir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&fdir).unwrap();
    std::fs::write(fdir.join("partial-scenarios.txt"), &kept_out).unwrap();
    print!("{kept_out}");
    for (id, json) in runs {
        let path = dir.join(format!("{id}.json"));
        std::fs::write(&path, &json).unwrap();
        println!("{} ({} bytes)", path.display(), json.len());
    }
}
