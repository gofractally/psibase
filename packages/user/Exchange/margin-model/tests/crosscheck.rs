//! Cross-check with model P (the independent Python model in
//! agents/c++/exchange-check, its REPORT.md): which of P's findings
//! reproduce in this model at its defaults. One test per item of the
//! request; each writes findings/crosscheck-*.txt. Nothing here repairs
//! the design or the model: the tests report what happens.
//!
//!     scripts/cargo-host.sh test --test crosscheck -- --nocapture
//!
//! The searches are time-boxed: CROSSCHECK_SECS (default 20) seconds each,
//! CROSSCHECK_THREADS (default 4) threads.
use exchange_margin_model::check::*;
use exchange_margin_model::gen::*;
use exchange_margin_model::model::*;
use exchange_margin_model::params::*;
use exchange_margin_model::settings::setting;
use exchange_margin_model::wide::muldiv_ceil;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const DAY: u64 = 86_400;
const YEAR_S: u64 = 365 * DAY;

fn dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("findings");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn save(name: &str, text: &str) {
    let (name, text) = if redeem() { (name.to_string(), text.to_string()) } else { (name.replace(".txt", "--no-redemptions.txt"), format!("RUN WITHOUT REDEMPTIONS (CROSSCHECK_REDEEM=0): the random runs drop every `redeem` action, so no redemption ever takes effect.\n{text}")) };
    println!("{text}");
    std::fs::write(dir().join(name), text).unwrap();
}
/// CROSSCHECK_REDEEM=0 drops every request to redeem from the random runs
/// (a redemption's payout moves the relay's price in this model; see the
/// report). Scripted sequences are not touched.
fn redeem() -> bool {
    std::env::var("CROSSCHECK_REDEEM").map_or(true, |v| v != "0")
}
fn secs() -> u64 {
    std::env::var("CROSSCHECK_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(20)
}
fn threads() -> u64 {
    std::env::var("CROSSCHECK_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4)
}

/// The smallest tick on `stride` whose price is at least `ratio`. A double
/// chooses; the model verifies.
fn tick_ge(m: &Market, ratio: f64, stride: i32) -> i32 {
    let mut t = -(m.p.ticks / stride) * stride;
    while t < m.p.ticks && (m.price(t) as f64) / (PRICE_ONE as f64) < ratio {
        t += stride;
    }
    t
}
/// The largest tick whose price is at most `ratio`.
fn tick_le(m: &Market, ratio: f64) -> i32 {
    let mut t = m.p.ticks;
    while t > -m.p.ticks && (m.price(t) as f64) / (PRICE_ONE as f64) > ratio {
        t -= 1;
    }
    t
}
fn ratio_of(m: &Market, tick: i32) -> f64 {
    m.price(tick) as f64 / PRICE_ONE as f64
}

/// Everything an account has, per token: wallet, resting orders, unpaid
/// interest, collateral less debt.
fn worth(m: &Market, a: Acct) -> [i128; 2] {
    let mut w = [m.wallet[a][0] as i128, m.wallet[a][1] as i128];
    for h in 0..2 {
        for (t, _) in &m.book[h] {
            w[h] += m.order_size(a, h, *t).unwrap_or(0) as i128;
        }
        w[h] += (m.claims[a][h] >> FP) as i128;
        if let Some(p) = m.debt[h].pos[a] {
            w[1 - h] += m.locked_for(p.units, p.level) as i128;
            w[h] -= ceil_atoms(muldiv_ceil(p.units, m.debt[h].sd, m.debt[h].shares)) as i128;
        }
    }
    w
}
/// The value of a per-token pair in quote at a spot given as reserves.
fn at_spot(w: [i128; 2], spot: [u64; 2]) -> f64 {
    w[1] as f64 + w[0] as f64 * spot[1] as f64 / spot[0] as f64
}
fn diff(a: [i128; 2], b: [i128; 2]) -> [i128; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// What the batches of the last action lost: (short beyond the stated
/// rounding dust, short within it, debt written off).
#[derive(Default, Clone, Copy, Debug)]
struct Lost {
    beyond: u64,
    dust: u64,
    written_off: u64,
    covered: u64,
    batches: u64,
}
fn lost(m: &Market) -> Lost {
    let mut l = Lost::default();
    for e in &m.events {
        if let Event::Batch(b) = e {
            let s: u64 = b.levels.iter().map(|x| x.shortfall).sum();
            if s > b.dust_allowance {
                l.beyond += s;
            } else {
                l.dust += s;
            }
            l.written_off += b.written_off;
            l.covered += b.bought + b.written_off;
            l.batches += 1;
        }
    }
    l
}
fn batches(m: &Market) -> Vec<Batch> {
    m.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.clone()) } else { None }).collect()
}
fn describe_batches(m: &Market) -> String {
    let mut s = String::new();
    for b in batches(m) {
        let short: u64 = b.levels.iter().map(|l| l.shortfall).sum();
        write!(s, " [{} cover of {} {}: sold {} {} (relay {}, orders {}, crossed {}), levels charged {}, displacer paid {}, short {} (dust allowance {}), written off {}]", b.cause, b.bought, tok(b.side), b.sold, tok(1 - b.side), b.from_relay, b.from_orders, b.crossed, b.charged, b.displacer_paid, short, b.dust_allowance, b.written_off).unwrap();
    }
    s
}

fn run(m: &mut Market, a: Action) {
    m.apply(&a).unwrap_or_else(|e| panic!("{a} refused: {}", e.0));
    invariants(m).unwrap_or_else(|e| panic!("after {a}: {e}"));
}
/// Borrow at the lowest ratio level the model admits for this amount.
fn borrow_lowest(m: &mut Market, acct: Acct, debt: usize, amount: u64) -> i32 {
    let mut level = m.min_creation_level(debt).unwrap();
    while m.clone().apply(&Action::Borrow { acct, debt, amount, level }).is_err() {
        level += m.p.ratio_stride;
        assert!(level < m.p.ticks, "no level admits the borrow");
    }
    run(m, Action::Borrow { acct, debt, amount, level });
    level
}

// ------------------------------------------------------------ parallel search

#[derive(Default)]
struct Search {
    runs: u64,
    actions: u64,
    applied: u64,
    counts: BTreeMap<String, u64>,
    /// name -> (seed, index, detail, the run's actions up to it)
    first: BTreeMap<String, (u64, usize, String, Vec<Action>)>,
    virtual_liq: u64,
    /// time steps that ran a virtual-time cover and then a crossed batch
    crossed_after_virtual: u64,
    crossed: u64,
    /// applied actions after which some side's debt is more than 10 times its relay reserve
    tiny_relay_steps: u64,
    tiny_relay_runs: u64,
    max_debt_over_relay: f64,
    max_seed: u64,
}
impl Search {
    fn merge(&mut self, o: Search) {
        self.runs += o.runs;
        self.actions += o.actions;
        self.applied += o.applied;
        for (k, v) in o.counts {
            *self.counts.entry(k).or_insert(0) += v;
        }
        for (k, v) in o.first {
            let keep = self.first.get(&k).map_or(true, |f| v.3.len() < f.3.len());
            if keep {
                self.first.insert(k, v);
            }
        }
        self.virtual_liq += o.virtual_liq;
        self.crossed_after_virtual += o.crossed_after_virtual;
        self.crossed += o.crossed;
        self.tiny_relay_steps += o.tiny_relay_steps;
        self.tiny_relay_runs += o.tiny_relay_runs;
        if o.max_debt_over_relay > self.max_debt_over_relay {
            self.max_debt_over_relay = o.max_debt_over_relay;
            self.max_seed = o.max_seed;
        }
    }
    fn serious(&self) -> Vec<&String> {
        self.counts.keys().filter(|n| n.starts_with("S2-") || n.starts_with("S3-") || n.as_str() == "S4-equity-not-redeemable" || n.starts_with("HARD")).collect()
    }
    fn line(&self) -> String {
        let mut s = format!("{} runs, {} actions ({} applied, every one with S1-S4 checked); {} virtual-time liquidations, {} crossed batches ({} of them in a time step after a virtual-time cover)", self.runs, self.actions, self.applied, self.virtual_liq, self.crossed, self.crossed_after_virtual);
        if self.counts.is_empty() {
            s.push_str("; nothing found");
        }
        for (n, c) in &self.counts {
            let f = &self.first[n];
            write!(s, "\n    {n}: {c} times; first (seed {}, action {}): {}", f.0, f.1, f.2).unwrap();
        }
        s
    }
}

fn one_run(p: &Params, seed: u64, len: usize, mix: Mix) -> Search {
    let mut s = Search { runs: 1, ..Search::default() };
    let mut m = start(p.clone(), seed);
    let mut r = Rng::new(seed);
    let mut actions: Vec<Action> = vec![];
    let mut tiny = false;
    'run: while actions.len() < len {
        for a in next_actions_in(&m, &mut r, mix) {
            if !redeem() && matches!(a, Action::RequestRedeem { .. }) {
                continue;
            }
            let i = actions.len();
            let f = apply_checked(&mut m, &a, Depth::Solvency);
            actions.push(a);
            s.actions += 1;
            if f.refused.is_none() {
                s.applied += 1;
                let mut virt = false;
                for e in &m.events {
                    match e {
                        Event::VirtualLiquidation { .. } => {
                            s.virtual_liq += 1;
                            virt = true;
                        }
                        Event::Batch(b) if b.crossed > 0 && b.side == 0 => {
                            s.crossed += 1;
                            if virt {
                                s.crossed_after_virtual += 1;
                            }
                        }
                        _ => {}
                    }
                }
                for d in 0..2 {
                    if m.debt[d].shares > 0 {
                        let x = ceil_atoms(m.debt[d].sd) as f64 / m.res[d] as f64;
                        if x > 10.0 {
                            s.tiny_relay_steps += 1;
                            tiny = true;
                        }
                        if x > s.max_debt_over_relay {
                            s.max_debt_over_relay = x;
                            s.max_seed = seed;
                        }
                    }
                }
            }
            let mut note = |name: String, detail: String| {
                *s.counts.entry(name.clone()).or_insert(0) += 1;
                s.first.entry(name).or_insert_with(|| (seed, i, detail, actions.clone()));
            };
            for (n, d) in f.soft {
                note(n.to_string(), d);
            }
            if let Some(h) = f.hard {
                note(format!("HARD {}", h.split(':').next().unwrap()), h);
                break 'run;
            }
        }
    }
    s.tiny_relay_runs = u64::from(tiny);
    s
}

/// Runs of `len` actions from consecutive seeds on several threads until
/// `secs` have passed or `max_seeds` are done.
fn search(p: &Params, mix: Mix, seed0: u64, len: usize, secs: u64, max_seeds: u64) -> Search {
    let next = AtomicU64::new(seed0);
    let total = Mutex::new(Search::default());
    let deadline = Instant::now() + Duration::from_secs(secs);
    std::thread::scope(|sc| {
        for _ in 0..threads() {
            sc.spawn(|| {
                let mut mine = Search::default();
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= seed0 + max_seeds || Instant::now() > deadline {
                        break;
                    }
                    mine.merge(one_run(p, seed, len, mix));
                }
                total.lock().unwrap().merge(mine);
            });
        }
    });
    total.into_inner().unwrap()
}

/// Shrink and write the serious findings of a search, replayable.
fn write_witnesses(label: &str, setting_name: &str, p: &Params, s: &Search, out: &mut String) {
    for n in s.serious() {
        let (seed, i, detail, actions) = &s.first[n];
        let prefix = n.trim_start_matches("HARD ");
        let small = shrink(p, *seed, &actions[..=*i], prefix, false);
        let file = format!("crosscheck--{label}{}--{setting_name}--{}.txt", if redeem() { "" } else { "-no-redemptions" }, n.replace(' ', "-"));
        std::fs::write(dir().join(&file), format!("# setting: {setting_name}\n{}", witness(p, *seed, n, detail, &small))).unwrap();
        writeln!(out, "    {n}: smallest sequence {} actions, findings/{file}", small.len()).unwrap();
    }
}

// ------------------------------------------------------------ P's scripts

/// One of P's random markets: its grids as ratios, its opening state.
struct PMarket {
    r: [u64; 2],
    /// quote per base, bids low to high then asks low to high
    pl: Vec<f64>,
    /// per debt side: collateral per unit of debt
    rl: [Vec<f64>; 2],
    free: [[u64; 2]; 6],
}
fn p_market(r: [u64; 2], step: f64, rs: f64, nrl: usize, free: [[u64; 2]; 6]) -> PMarket {
    let spot = r[1] as f64 / r[0] as f64;
    let mut pl: Vec<f64> = (1..=6).rev().map(|k| spot / step.powi(k)).collect();
    pl.extend((1..=6).map(|k| spot * step.powi(k)));
    let rl = [(1..=nrl as i32).map(|j| spot * rs.powi(j)).collect(), (1..=nrl as i32).map(|j| rs.powi(j) / spot).collect()];
    PMarket { r, pl, rl, free }
}
#[derive(Clone, Copy, Debug)]
enum PA {
    Trade(Acct, usize, u64),
    Place(Acct, usize, usize, u64),
    Borrow(Acct, usize, usize, u64),
    Redeem(Acct, u64),
    Addliq(Acct, u64),
    Time(u64),
}
/// Run one of P's scripts on this model: the same reserves and balances,
/// P's levels moved to the nearest grid level that holds at least as much
/// collateral (ratio levels) or is no nearer the price (orders), P's shares
/// (of 10^9) scaled to this model's. Returns a line per action.
fn p_run(pm: &PMarket, name: &str, script: &[PA], out: &mut String) -> (Market, Lost, Vec<String>) {
    let p = setting(name).unwrap_or_else(|| panic!("no setting {name}"));
    let mut wallets = pm.free.to_vec();
    wallets[0][0] += pm.r[0];
    wallets[0][1] += pm.r[1];
    let mut m = Market::genesis(p, &NAMES, &wallets, 0, pm.r[0], pm.r[1]);
    let scale = |n: u64| (n as u128 * pm.r[0] as u128 / 1_000_000_000) as u64;
    let mut total = Lost::default();
    let mut found = vec![];
    writeln!(out, "  setting {name}").unwrap();
    for pa in script {
        let st = m.p.ratio_stride;
        let acts: Vec<Action> = match *pa {
            PA::Trade(acct, sell, amount) => vec![Action::Trade { acct, sell, amount, min_out: 0 }],
            PA::Place(acct, hold, i, amount) => {
                let tick = if hold == QUOTE { tick_le(&m, pm.pl[i]) } else { tick_ge(&m, pm.pl[i], 1) };
                vec![Action::Post { acct, hold, tick, amount }]
            }
            PA::Borrow(acct, debt, j, amount) => vec![Action::Borrow { acct, debt, amount, level: tick_ge(&m, pm.rl[debt][j], st) }],
            PA::Redeem(acct, n) => vec![Action::RequestRedeem { acct, shares: scale(n).min(m.eq[acct]) }],
            PA::Addliq(acct, n) => vec![Action::AddEquity { acct, shares: scale(n) }],
            PA::Time(dt) => vec![Action::NewBlock { dt }, Action::Poke { acct: 0 }],
        };
        for a in acts {
            let before = [m.res, [ceil_atoms(m.debt[0].sd), ceil_atoms(m.debt[1].sd)]];
            let f = apply_checked(&mut m, &a, Depth::Solvency);
            if matches!(a, Action::NewBlock { .. }) {
                continue;
            }
            let l = lost(&m);
            total.beyond += l.beyond;
            total.dust += l.dust;
            total.written_off += l.written_off;
            total.covered += l.covered;
            total.batches += l.batches;
            let res = match f.refused {
                Some(r) => format!("REFUSED ({r})"),
                None => format!("ok; relay {} / {}, debt {} / {}{}", m.res[0], m.res[1], ceil_atoms(m.debt[0].sd), ceil_atoms(m.debt[1].sd), describe_batches(&m)),
            };
            writeln!(out, "    {:<52} P: {:<40} {res}", a.to_string(), format!("{pa:?}")).unwrap();
            let _ = before;
            for (n, d) in f.soft {
                if !n.starts_with("cancel-refused") {
                    writeln!(out, "        FOUND {n}: {d}").unwrap();
                    found.push(n.to_string());
                }
            }
            if let Some(h) = f.hard {
                writeln!(out, "        MUST HOLD, FAILED: {h}").unwrap();
                found.push(format!("HARD {h}"));
            }
        }
    }
    writeln!(out, "    total: {} batches covering {}, short beyond rounding dust {}, within dust {}, written off {}", total.batches, total.covered, total.beyond, total.dust, total.written_off).unwrap();
    (m, total, found)
}

fn p_seed_2466() -> (PMarket, Vec<PA>) {
    let free = [[46360001193, 218052610109], [23389841694, 215166272527], [26551061649, 21392793791], [15083641811, 87326120879], [41559048588, 104363196137], [9274318606, 63399371735]];
    let pm = p_market([37866391270, 110554020142], 1.25, 1.05, 30, free);
    use PA::*;
    let s = vec![
        Redeem(0, 1000000000), Addliq(1, 333333333), Redeem(1, 33333333), Redeem(1, 150000000), Place(1, 0, 6, 1881999197), Redeem(1, 135000000), Place(2, 1, 4, 1280438954), Place(5, 1, 5, 144044199),
        Borrow(5, 0, 7, 84271725), Redeem(1, 7500000), Redeem(1, 6750000), Borrow(1, 1, 11, 125742362), Borrow(4, 1, 19, 114066138), Redeem(1, 675000), Time(86400), Redeem(1, 67500), Time(86400), Time(86400),
        Trade(3, 1, 222485), Time(2592000),
    ];
    (pm, s)
}
fn p_seed_11197() -> (PMarket, Vec<PA>) {
    let free = [[5649010683, 106120106934], [14819027685, 73345892580], [14029843567, 61337059841], [43065268862, 71650971779], [33918316091, 62286594767], [17583893330, 46532840263]];
    let pm = p_market([23938518500, 64975696495], 1.05, 1.1, 16, free);
    use PA::*;
    (pm, vec![Borrow(5, 1, 0, 1624392412), Borrow(2, 1, 1, 64975915), Borrow(4, 0, 0, 239384376), Time(94608000)])
}
fn p_seed_29() -> (PMarket, Vec<PA>) {
    let free = [[38539420982, 159288741289], [3357064301, 161318008538], [16581634687, 16843375719], [54410860432, 157118334001], [92223826243, 28172982599], [535646928, 173664199150]];
    let pm = p_market([113430923025, 106287107080], 1.05, 1.05, 30, free);
    use PA::*;
    (pm, vec![Redeem(0, 500000000), Borrow(0, 0, 22, 19323984931), Trade(3, 1, 36394809719), Time(315360000), Trade(1, 1, 32831514584), Borrow(4, 1, 5, 9511309657), Borrow(3, 1, 0, 38042054392), Time(94608000), Time(315360000)])
}

// ------------------------------------------------------------ gaps

/// A random market with debt, nothing under notice, the time step done
/// (the same construction as tests/solvency.rs).
fn settled(p: &Params, seed: u64, mix: Mix) -> Option<Market> {
    let mut m = start(p.clone(), seed);
    let mut r = Rng::new(seed);
    for _ in 0..300 {
        for a in next_actions_in(&m, &mut r, mix) {
            if !redeem() && matches!(a, Action::RequestRedeem { .. }) {
                continue;
            }
            let _ = m.apply(&a);
        }
    }
    m.pending.clear();
    let back: u64 = m.eq_total - m.eq.iter().sum::<u64>() - m.eq_locked;
    m.eq[0] += back;
    let _ = m.apply(&Action::Poke { acct: 0 });
    if m.debt[0].shares + m.debt[1].shares == 0 || !m.maintenance_ok() {
        return None;
    }
    Some(m)
}
/// The gap test of tests/solvency.rs for any parameters: (line, gaps with a
/// shortfall beyond rounding dust).
fn gap_test(p: &Params, mix: Mix, seeds: u64) -> (String, u64) {
    let (mut runs, mut with_short, mut worst, mut worst_rel, mut covered, mut dusty, mut most_loops, mut both) = (0, 0u64, 0u64, 0f64, 0, 0, 0, 0);
    let mut worst_at = String::new();
    let mut s1 = 0;
    let mut r = Rng::new(99);
    for seed in 0..seeds {
        let gap = match seed % 4 {
            0 => 3600 * (1 + r.n(48)),
            1 => DAY * (1 + r.n(365)),
            2 => YEAR_S * (1 + r.n(20)),
            _ => YEAR_S * 1000,
        };
        let Some(mut m) = settled(p, seed, mix) else { continue };
        both += u64::from(m.debt[0].shares > 0 && m.debt[1].shares > 0);
        m.apply(&Action::NewBlock { dt: gap }).unwrap();
        m.apply(&Action::Poke { acct: 0 }).unwrap();
        if invariants(&m).is_err() {
            s1 += 1;
        }
        let l = lost(&m);
        runs += 1;
        covered += u64::from(l.covered > 0);
        dusty += u64::from(l.dust > 0);
        most_loops = most_loops.max(m.events.iter().filter(|e| matches!(e, Event::VirtualLiquidation { .. })).count());
        let short = l.beyond + l.written_off;
        if short > 0 {
            with_short += 1;
            if short as f64 / l.covered as f64 > worst_rel {
                worst_rel = short as f64 / l.covered as f64;
                worst = short;
                worst_at = format!(" (seed {seed}, gap {gap} s)");
            }
        }
    }
    (
        format!("{runs} gaps (an hour to 1000 years; {both} with debt on both sides): {covered} with covers, {with_short} with a shortfall beyond rounding dust (worst {worst} atoms, {:.4}% of the debt covered{worst_at}), {dusty} with rounding dust only; most virtual-time liquidations in one catch-up: {most_loops}{}", worst_rel * 100.0, if s1 > 0 { format!("; S1 VIOLATED in {s1}") } else { String::new() }),
        with_short,
    )
}

// ============================================================ item 1

/// P 1.2: a relay made tiny by redemption while debt lives on the band.
/// Scripted: does this model allow it, is a level short after a long
/// step, and what does a spot that is cheap to move let an attacker do.
#[test]
fn item1_relay_made_tiny_by_redemption_scripted() {
    let mut out = String::new();
    const LP: Acct = 0;
    const MALLORY: Acct = 1; // the borrower
    const CAROL: Acct = 2; // the maker whose bid is the band
    const M2: Acct = 3; // mallory's second account, which moves the spot
    let build = |carol_base: u64| -> (Market, i32) {
        let mut w = [[1_000_000_000u64; 2]; 4];
        w[CAROL][0] = carol_base;
        let mut m = Market::genesis(Params::default(), &["lp", "mallory", "carol", "mallory2"], &w, LP, 100_000_000, 100_000_000);
        run(&mut m, Action::Post { acct: CAROL, hold: QUOTE, tick: -12, amount: 60_000_000 });
        let level = borrow_lowest(&mut m, MALLORY, QUOTE, 40_000_000);
        let all = m.eq[LP];
        run(&mut m, Action::RequestRedeem { acct: LP, shares: all });
        run(&mut m, Action::NewBlock { dt: DAY });
        run(&mut m, Action::Poke { acct: LP });
        (m, level)
    };
    let (m, level) = build(1_000_000_000);
    let redeemed = m.events.iter().find_map(|e| if let Event::Redeemed { shares, paid, fallback } = e { Some((*shares, *paid, *fallback)) } else { None }).expect("the redemption took effect");
    writeln!(out, "ITEM 1, scripted. Relay 100,000,000 / 100,000,000, default switches. carol rests a bid of 60,000,000 quote at tick -12 ({:.4} quote per base). mallory borrows 40,000,000 quote at the lowest admitted level, tick {level} (ratio {:.4} base per quote; creation is against the relay alone, so the relay must be deep when the debt is opened). The LP gives notice for all its shares ({} of {}; 1000 are locked for good) and 24 h pass.", ratio_of(&m, -12), ratio_of(&m, level), redeemed.0, 100_000_000).unwrap();
    writeln!(out, "  at effect: paid {:?} (fallback to post-cover reserves: {}), covers at effect:{}", redeemed.1, redeemed.2, if batches(&m).is_empty() { " none".to_string() } else { describe_batches(&m) }).unwrap();
    let debt = ceil_atoms(m.debt[QUOTE].sd);
    writeln!(out, "  AFTER: relay {} base / {} quote, K {}; quote debt {} (= {:.0} times the relay's quote reserve), band {} quote; mallory's position is alive: maintenance is relay plus band. utilisation for the rate is capped at 10x, so the rate climbs to its ceiling.", m.res[0], m.res[1], m.k, debt, debt as f64 / m.res[1] as f64, m.band(QUOTE).0).unwrap();
    assert!(m.debt[QUOTE].pos[MALLORY].is_some(), "the position survives the redemption");
    assert!(debt > 1000 * m.res[1]);
    let tiny = m.clone();

    // (a) long steps from here
    for (label, gaps) in [("one step of 30 days", vec![30 * DAY]), ("30 days, then a year, then ten years", vec![30 * DAY, YEAR_S, 10 * YEAR_S]), ("365 daily steps", vec![DAY; 365])] {
        let mut c = tiny.clone();
        let mut l = Lost::default();
        let mut found = vec![];
        let mut text = String::new();
        for g in gaps {
            c.apply(&Action::NewBlock { dt: g }).unwrap();
            let f = apply_checked(&mut c, &Action::Poke { acct: LP }, Depth::Solvency);
            assert!(f.hard.is_none(), "{:?}", f.hard);
            let x = lost(&c);
            l.beyond += x.beyond;
            l.dust += x.dust;
            l.written_off += x.written_off;
            l.covered += x.covered;
            if x.batches > 0 {
                text.push_str(&describe_batches(&c));
            }
            found.extend(f.soft.into_iter().filter(|(n, _)| !n.starts_with("cancel-refused")).map(|(n, d)| format!("{n}: {d}")));
        }
        writeln!(out, "  (a) {label}: covered {} of debt, short beyond rounding dust {}, within dust {}, written off {}; position {}; simulations found: {}{}", l.covered, l.beyond, l.dust, l.written_off, if c.debt[QUOTE].pos[MALLORY].is_some() { "alive" } else { "covered" }, if found.is_empty() { "nothing".to_string() } else { found.join(" | ") }, text).unwrap();
    }

    // (b) the spot is cheap to move; what that does to a displacement
    let spot0 = tiny.res;
    let w0 = [worth(&tiny, MALLORY), worth(&tiny, M2), worth(&tiny, CAROL)];
    let cancel = Action::Cancel { acct: CAROL, hold: QUOTE, tick: -12 };
    {
        let mut c = tiny.clone();
        run(&mut c, cancel.clone());
        let b = &batches(&c)[0];
        let dc = diff(worth(&c, CAROL), w0[2]);
        let dm = diff(worth(&c, MALLORY), w0[0]);
        writeln!(out, "  (b0) no attack: carol cancels her bid (60,000,000). mallory's level is covered first against the book that still holds the bid:{} The displacement carol pays is {:.1}% of her order, but the cover filled her bid at her own price and that is what she pays it from: carol {:?} per token = {:+.0} quote at the spot before (she leaves in base at spot, less the fee, where she had bid 11% under spot); mallory {:?} = {:+.0}.", describe_batches(&c), b.displacer_paid as f64 * 100.0 / 60_000_000.0, dc, at_spot(dc, spot0), dm, at_spot(dm, spot0)).unwrap();
    }
    for push in [9_000u64, 99_000, 999_000] {
        let mut c = tiny.clone();
        run(&mut c, Action::Trade { acct: M2, sell: QUOTE, amount: push, min_out: 0 });
        let spot1 = c.res;
        let d2 = diff(worth(&c, M2), w0[1]);
        assert!(c.debt[QUOTE].pos[MALLORY].is_some());
        let mut line = format!("  (b) mallory2 sells {push} quote into the relay: spot goes from {:.4} to {:.2} quote per base (relay {} / {}); it cost her {:?} per token = {:+.0} quote at the spot before. No cover is caused. ", spot0[1] as f64 / spot0[0] as f64, spot1[1] as f64 / spot1[0] as f64, spot1[0], spot1[1], d2, at_spot(d2, spot0));
        run(&mut c, cancel.clone());
        let b = &batches(&c)[0];
        let dc = diff(worth(&c, CAROL), w0[2]);
        let dm = [diff(worth(&c, MALLORY), w0[0]), diff(worth(&c, M2), w0[1])];
        let both = [dm[0][0] + dm[1][0], dm[0][1] + dm[1][1]];
        write!(line, "Then carol's cancel (or any cancel a block later):{} mallory is charged the moved spot, {} base for {} quote of debt, and keeps the quote; carol pays the rest. carol {:?} = {:+.0} quote at the spot before the push; mallory and her second account {:?} = {:+.0}.", describe_batches(&c), b.charged, b.bought, dc, at_spot(dc, spot0), both, at_spot(both, spot0)).unwrap();
        writeln!(out, "{line}").unwrap();
        if push == 9_000 {
            assert!(at_spot(both, spot0) > 30_000_000.0, "the attack pays in this model");
        }
    }
    {
        // carol with little base of her own
        let (mut c, _) = build(1_000_000);
        let w = worth(&c, CAROL);
        let s0 = c.res;
        run(&mut c, Action::Trade { acct: M2, sell: QUOTE, amount: 9_000, min_out: 0 });
        let r = c.apply(&cancel);
        let dc = diff(worth(&c, CAROL), w);
        writeln!(out, "  (c) the same push with carol holding only 1,000,000 base of her own: her cancel is {}; carol {:?} = {:+.0}. Here the refusal rule does not protect her: the cover fills her own bid first and the base it pays her is what the displacement is taken from.", match r { Err(e) => format!("REFUSED ({})", e.0), Ok(()) => "accepted".into() }, dc, at_spot(dc, s0)).unwrap();
    }
    {
        // the control: the same push against the deep relay
        let mut w = [[1_000_000_000u64; 2]; 4];
        w[M2][1] = 20_000_000_000;
        let mut c = Market::genesis(Params::default(), &["lp", "mallory", "carol", "mallory2"], &w, LP, 100_000_000, 100_000_000);
        let w2 = worth(&c, M2);
        let s0 = c.res;
        run(&mut c, Action::Trade { acct: M2, sell: QUOTE, amount: 216_000_000, min_out: 0 });
        let d2 = diff(worth(&c, M2), w2);
        writeln!(out, "  control: on the deep relay a tenfold move of spot ({:.2} quote per base) takes 216,000,000 quote and costs {:+.0} quote at the spot before, against 9,000 quote (cost about 8,100) on the tiny relay.", c.res[1] as f64 / c.res[0] as f64, at_spot(d2, s0)).unwrap();
    }
    save("crosscheck-1-tiny-relay-scripted.txt", &out);
}

/// P's own sequence for 1.2 (seed 2466), translated.
#[test]
fn item1_p_seed_2466_translated() {
    let mut out = String::from("ITEM 1, P's seed 2466 (redeem mode, fee 0, 20 actions) on this model. P: relay 254,015 / 927,029 against debt 84M / 240M, the 30-day step leaves a level 2,144 short on 363,510,449.\n");
    let (pm, mut script) = p_seed_2466();
    // Not in P's script: this model's rate climbs more slowly (5% a period
    // against P's 12.5%), so the 30-day step covers nothing here. More
    // steps, the rate at its ceiling in the second pair of settings, until
    // the levels are covered.
    script.extend([PA::Time(2592000), PA::Time(2592000), PA::Time(31536000), PA::Time(315360000)]);
    out.push_str("The last four steps (30 days, 30 days, a year, ten years) are added here; P's script ends at the first 30-day step.\n");
    for name in ["default+fee=0", "catch-up-worst-with-below-maintenance+fee=0", "default+fee=0+rate-at-ceiling", "catch-up-worst-with-below-maintenance+fee=0+rate-at-ceiling"] {
        let (m, l, found) = p_run(&pm, name, &script, &mut out);
        writeln!(out, "    end: relay {} / {}, debt {} / {}; findings: {:?}", m.res[0], m.res[1], ceil_atoms(m.debt[0].sd), ceil_atoms(m.debt[1].sd), found).unwrap();
        if name.starts_with("default") {
            assert_eq!(l.beyond + l.written_off, 0, "default: no shortfall beyond dust on P's sequence");
        }
    }
    save("crosscheck-1-p-seed-2466.txt", &out);
}

/// The directed random search for 1.2.
#[test]
fn item1_directed_search_redemptions_band_orders_long_gaps() {
    let mut out = String::from("ITEM 1, directed random search: runs of 300 actions biased to large band orders, debt opened against a deep relay, redemption of most of the relay, long gaps (gen::Mix::Redeem). \"tiny-relay\" = applied actions after which a side's debt is more than 10 times its relay reserve.\n");
    let only = std::env::var("CROSSCHECK_ONLY").ok();
    for name in ["default", "default+rate-at-ceiling", "default+fee=0", "redemption-paid-after-covers", "redemption-paid-after-covers+rate-at-ceiling"] {
        if only.as_ref().map_or(false, |o| o != name) {
            continue;
        }
        let p = setting(name).unwrap();
        let s = search(&p, Mix::Redeem, 0, 300, secs(), u64::MAX / 2);
        writeln!(out, "  {name}: {}\n    tiny-relay actions: {} in {} of the runs; largest debt / relay reserve seen: {:.0} (seed {})", s.line(), s.tiny_relay_steps, s.tiny_relay_runs, s.max_debt_over_relay, s.max_seed).unwrap();
        write_witnesses("1-redeem", name, &p, &s, &mut out);
    }
    save("crosscheck-1-tiny-relay-search.txt", &out);
}

// ============================================================ item 2

/// P's T1: the weakest position wants to be displaced.
#[test]
fn item2_t1_the_weakest_position_wants_to_be_displaced() {
    const LP: Acct = 0;
    const VICTOR: Acct = 1;
    const MALLORY: Acct = 2;
    let mut out = String::from("ITEM 2, P's T1. Relay 1,000,000 / 1,000,000. mallory borrows 100,000 quote at the lowest admitted level; victor borrows 6,000 quote at ratio 5; mallory is displaced, charged the spot before victor's action, and sells the 100,000 quote back. Results per token [base, quote] and valued at the opening spot (1 quote per base). P: mallory +11,112 / victor -11,112 at fee 0; +10,811 / -11,446 at fee 0.3%.\n");
    for fee in [0u64, 1_000, 3_000] {
        let p = Params { taker_fee_ppm: fee, ..Params::default() };
        let m0 = Market::genesis(p, &["lp", "victor", "mallory"], &[[100_000_000; 2]; 3], LP, 1_000_000, 1_000_000);
        let w0 = [worth(&m0, LP), worth(&m0, VICTOR), worth(&m0, MALLORY)];
        let spot = m0.res;
        let mut m = m0.clone();
        let level = borrow_lowest(&mut m, MALLORY, QUOTE, 100_000);
        let v_level = tick_ge(&m, 5.0, m.p.ratio_stride);
        let before_victor = m.clone();
        run(&mut m, Action::Borrow { acct: VICTOR, debt: QUOTE, amount: 6_000, level: v_level });
        let b = batches(&m);
        assert_eq!(b.len(), 1, "victor's borrow displaces mallory");
        assert_eq!(b[0].displacer, Some(VICTOR));
        let text = describe_batches(&m);
        let after_victor = m.clone();
        run(&mut m, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
        let (dv, dm) = (diff(worth(&m, VICTOR), w0[1]), diff(worth(&m, MALLORY), w0[2]));
        let eq = [(m.fees[0] >> FP) as i128 + m.res[0] as i128 - spot[0] as i128, (m.fees[1] >> FP) as i128 + m.res[1] as i128 - spot[1] as i128];
        writeln!(out, "  fee {fee} ppm: mallory at tick {level} (ratio {:.4}; creation bound with the fee {:.4}), victor at tick {v_level} (ratio {:.3}).{text}", ratio_of(&m, level), 1.0 / 0.81 * (1.0 + fee as f64 / 1e6), ratio_of(&m, v_level)).unwrap();
        writeln!(out, "    mallory sells back: mallory {:?} = {:+.0}; victor {:?} = {:+.0}; relay and fees {:?} = {:+.0}", dm, at_spot(dm, spot), dv, at_spot(dv, spot), eq, at_spot(eq, spot)).unwrap();
        assert!(at_spot(dm, spot) > 10_000.0 && at_spot(dv, spot) < -10_000.0, "T1 reproduces");
        if fee == 0 {
            assert_eq!((dm, dv), ([11_112, 0], [-11_112, 0]));
        }
        // Victor closes the gap himself in the same transaction.
        let mut c = after_victor.clone();
        run(&mut c, Action::Trade { acct: VICTOR, sell: QUOTE, amount: 100_000, min_out: 0 });
        run(&mut c, Action::Trade { acct: MALLORY, sell: QUOTE, amount: 100_000, min_out: 0 });
        let (dv, dm) = (diff(worth(&c, VICTOR), w0[1]), diff(worth(&c, MALLORY), w0[2]));
        writeln!(out, "    if victor sells 100,000 quote of his own right after his borrow (before mallory can): victor {:?} = {:+.0}; mallory, selling after him, {:?} = {:+.0}. The gain goes to whoever trades back first; victor needs 100,000 spare quote and the same transaction.", dv, at_spot(dv, spot), dm, at_spot(dm, spot)).unwrap();
        // Victor with no base to spare: blocked.
        let mut c = before_victor.clone();
        let need = c.locked_for(6_000 * SHARE_UNIT, v_level);
        c.wallet[VICTOR][0] = need + b[0].displacer_paid - 1;
        let r = c.apply(&Action::Borrow { acct: VICTOR, debt: QUOTE, amount: 6_000, level: v_level });
        writeln!(out, "    victor holding one atom less than his collateral ({need}) plus the displacement ({}): his borrow is {}. A position parked at the bound blocks a borrower who cannot pay about {:.1} times what he borrows on top of his own collateral.", b[0].displacer_paid, match r { Err(e) => format!("REFUSED ({})", e.0), Ok(()) => "accepted".into() }, b[0].displacer_paid as f64 / 6_000.0).unwrap();
    }
    save("crosscheck-2-t1.txt", &out);
}

// ============================================================ item 3

/// P's T2: what a 1,000 bid's cancel costs after an unrelated borrow.
#[test]
fn item3_t2_a_small_bids_cancel_after_an_unrelated_borrow() {
    const LP: Acct = 0;
    const ALICE: Acct = 1;
    const BOB: Acct = 2;
    const SMALL: Acct = 3;
    const BIG: Acct = 4;
    let mut out = String::from("ITEM 3, P's T2. Relay 1,000,000 / 1,000,000. alice owes 100,000 quote at ratio 1.3; bids of 100,000 (big) and 1,000 (small) rest at 0.80; bob borrows at ratio 5 as much as leaves alice alive (P: 123,900; here the largest amount this model's grid and fee admit without displacing her); then small cancels its 1,000. P: the cancel costs its owner 11,112 at fee 0 and 11,446 at fee 0.3%, or is refused if it holds no free base.\n");
    for fee in [0u64, 1_000, 3_000] {
        let p = Params { taker_fee_ppm: fee, ..Params::default() };
        let mut m = Market::genesis(p, &["lp", "alice", "bob", "small", "big"], &[[100_000_000; 2]; 5], LP, 1_000_000, 1_000_000);
        let a_level = tick_ge(&m, 1.3, m.p.ratio_stride);
        let tick = tick_le(&m, 0.80);
        run(&mut m, Action::Borrow { acct: ALICE, debt: QUOTE, amount: 100_000, level: a_level });
        run(&mut m, Action::Post { acct: BIG, hold: QUOTE, tick, amount: 100_000 });
        run(&mut m, Action::Post { acct: SMALL, hold: QUOTE, tick, amount: 1_000 });
        let b_level = tick_ge(&m, 5.0, m.p.ratio_stride);
        let quiet = |amount: u64| {
            let mut c = m.clone();
            c.apply(&Action::Borrow { acct: BOB, debt: QUOTE, amount, level: b_level }).is_ok() && batches(&c).is_empty()
        };
        let (mut lo, mut hi) = (100u64, 400_000u64);
        assert!(quiet(lo) && !quiet(hi));
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if quiet(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        run(&mut m, Action::Borrow { acct: BOB, debt: QUOTE, amount: lo, level: b_level });
        assert!(batches(&m).is_empty() && m.debt[QUOTE].pos[ALICE].is_some());
        let spot = m.res;
        let w0 = [worth(&m, SMALL), worth(&m, ALICE), worth(&m, BIG)];
        let cancel = Action::Cancel { acct: SMALL, hold: QUOTE, tick };
        let mut c = m.clone();
        run(&mut c, cancel.clone());
        let b = batches(&c);
        assert_eq!(b.len(), 1, "the cancel displaces alice");
        let (ds, da) = (diff(worth(&c, SMALL), w0[0]), diff(worth(&c, ALICE), w0[1]));
        writeln!(out, "  fee {fee} ppm: alice at tick {a_level} (ratio {:.4}), bids at tick {tick} ({:.4}), bob borrows {lo} at tick {b_level} and displaces nobody. small cancels with base to spare:{} small {:?} = {:+.0} at spot, which is {:.2} times its order; alice {:?} = {:+.0}.", ratio_of(&m, a_level), ratio_of(&m, tick), describe_batches(&c), ds, at_spot(ds, spot), -at_spot(ds, spot) / 1000.0, da, at_spot(da, spot)).unwrap();
        assert!(-at_spot(ds, spot) > 10_000.0, "T2 reproduces: the cancel costs more than ten times the order");
        let paid = b[0].displacer_paid;
        for have in [paid, paid - 1, 0] {
            let mut c = m.clone();
            c.wallet[SMALL][0] = have;
            let r = c.apply(&cancel);
            writeln!(out, "    small holding {have} free base: its cancel is {}", match &r { Err(e) => format!("REFUSED ({})", e.0), Ok(()) => "accepted".into() }).unwrap();
            assert_eq!(r.is_ok(), have >= paid);
        }
        let mut c = m.clone();
        let r = c.apply(&Action::Cancel { acct: BIG, hold: QUOTE, tick });
        let db = diff(worth(&c, BIG), w0[2]);
        writeln!(out, "    big's cancel (100,000) from the same state: {}", match r { Err(e) => format!("REFUSED ({})", e.0), Ok(()) => format!("accepted:{} big {:?} = {:+.0}, {:.3} times its order", describe_batches(&c), db, at_spot(db, spot), -at_spot(db, spot) / 100_000.0) }).unwrap();
    }
    save("crosscheck-3-t2.txt", &out);
}

#[derive(Default)]
struct CancelStats {
    actions: u64,
    samples: u64,
    free: u64,
    /// cost / size, for cancels that go through and cost something
    paid: Vec<f64>,
    /// the displacement payment alone / size, for the same cancels
    payment: Vec<f64>,
    /// cost / size if the maker could pay, for cancels that are refused
    refused: Vec<f64>,
    refused_other: u64,
    /// (seconds, actions, order size, ended how, seed)
    locks: Vec<(u64, u64, u64, &'static str, u64)>,
    orders_seen: u64,
    orders_ever_locked: u64,
}
fn cancel_run(p: &Params, seed: u64, len: usize, mix: Mix, lean: bool) -> CancelStats {
    let mut s = CancelStats::default();
    let mut m = start(p.clone(), seed);
    if lean {
        // The same relay; every account holds half the relay's reserve of
        // each token instead of 1,000,000,000 (20 to 1000 times the relay).
        let (x, y) = (m.res[0], m.res[1]);
        let mut w = [[x / 2, y / 2]; 6];
        w[0] = [x + x / 2, y + y / 2];
        m = Market::genesis(p.clone(), &NAMES, &w, 0, x, y);
    }
    let mut r = Rng::new(seed);
    let mut n = 0u64;
    // order -> (time and action index at which it became locked in, size then)
    let mut locked: BTreeMap<(usize, i32, Acct), (u64, u64, u64)> = BTreeMap::new();
    let mut seen: std::collections::BTreeSet<(usize, i32, Acct)> = Default::default();
    let mut ever: std::collections::BTreeSet<(usize, i32, Acct)> = Default::default();
    while (n as usize) < len {
        for a in next_actions_in(&m, &mut r, mix) {
            let _ = m.apply(&a);
            n += 1;
            if m.step_due {
                continue;
            }
            let orders: Vec<(usize, i32, Acct)> = (0..2).flat_map(|h| m.book[h].iter().flat_map(move |(t, l)| l.makers.keys().map(move |a| (h, *t, *a)))).collect();
            let gone: Vec<_> = locked.keys().filter(|k| !orders.contains(k)).copied().collect();
            for k in gone {
                let (t0, n0, size) = locked.remove(&k).unwrap();
                s.locks.push((m.now - t0, n - n0, size, "filled by a taker or a cover", seed));
            }
            for k in orders {
                let (h, tick, acct) = k;
                seen.insert(k);
                let size = m.order_size(acct, h, tick).unwrap();
                let c = 1 - h;
                // The displacement payment, in the order's token at the spot before the cancel.
                let payment_of = |x: &Market| -> f64 {
                    let paid: u64 = x.events.iter().map(|e| if let Event::Batch(b) = e { if b.displacer == Some(acct) { b.displacer_paid } else { 0 } } else { 0 }).sum();
                    paid as f64 * m.res[h] as f64 / m.res[c] as f64 / size.max(1) as f64
                };
                // P's measure: what the maker's whole worth falls by, at the
                // spot before the cancel (a part of the order filled at its
                // own price by the cover is worth more than spot, and offsets
                // the payment).
                let before = worth(&m, acct);
                let cost_of = |x: &Market, gift: i128| -> f64 {
                    let mut d = diff(worth(x, acct), before);
                    d[c] -= gift;
                    let v = if h == QUOTE { at_spot(d, m.res) } else { d[0] as f64 + d[1] as f64 * m.res[0] as f64 / m.res[1] as f64 };
                    (-v).max(0.0) / size.max(1) as f64
                };
                s.samples += 1;
                let mut x = m.clone();
                match x.apply(&Action::Cancel { acct, hold: h, tick }) {
                    Ok(()) => {
                        let pay = payment_of(&x);
                        if pay > 0.0 {
                            s.paid.push(cost_of(&x, 0));
                            s.payment.push(pay);
                        } else {
                            s.free += 1;
                        }
                        if let Some((t0, n0, size)) = locked.remove(&k) {
                            s.locks.push((m.now - t0, n - n0, size, "could pay again", seed));
                        }
                    }
                    Err(Refusal("displacer cannot pay for the covers its action causes")) => {
                        ever.insert(k);
                        locked.entry(k).or_insert((m.now, n, size));
                        let mut rich = m.clone();
                        let gift = (MAX - rich.wallet[acct][c]) as i128;
                        rich.wallet[acct][c] = MAX;
                        if rich.apply(&Action::Cancel { acct, hold: h, tick }).is_ok() {
                            s.refused.push(cost_of(&rich, gift));
                        }
                    }
                    Err(_) => s.refused_other += 1,
                }
            }
        }
    }
    for (_, (t0, n0, size)) in locked {
        s.locks.push((m.now - t0, n - n0, size, "still locked in at the end of the run", seed));
    }
    s.actions = n;
    s.orders_seen = seen.len() as u64;
    s.orders_ever_locked = ever.len() as u64;
    s
}
fn pct(v: &mut Vec<f64>, q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// From this model's random runs: for every resting order after every
/// action, what its cancel would cost its maker, and whether it is refused.
#[test]
fn item3_cancel_cost_distribution_in_random_runs() {
    let mut out = String::from("ITEM 3, the cost of a cancel in this model's random runs (default switches). After every action, for every resting order: cancel it on a copy. \"loss of worth\" is P's measure: what everything the maker has falls by, valued at the spot before the cancel (the part of the order a cover fills at the order's own price offsets the payment). \"payment\" is the displacement charge alone at that spot. Both over the order's size. P: up to 20,462 times the order in its random runs.\n");
    out.push_str("\"rich\" = this model's own random market: every account holds 1,000,000,000 of each token against a relay of 1 to 50 million. \"lean\" = the same relay, every account holding half the relay's reserve of each token.\n");
    for (label, mix, seeds, len, lean) in [
        ("usual mix, rich accounts", Mix::Usual, 100u64, 4000usize, false),
        ("usual mix, lean accounts", Mix::Usual, 100, 4000, true),
        ("cancel storms, rich accounts", Mix::CancelStorms, 48, 4000, false),
        ("cancel storms, lean accounts", Mix::CancelStorms, 48, 4000, true),
        ("redemptions, band orders, long gaps, rich accounts", Mix::Redeem, 100, 600, false),
        ("redemptions, band orders, long gaps, lean accounts", Mix::Redeem, 100, 600, true),
    ] {
        let p = Params::default();
        let next = AtomicU64::new(0);
        let all = Mutex::new(vec![]);
        std::thread::scope(|sc| {
            for _ in 0..threads() {
                sc.spawn(|| loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= seeds {
                        break;
                    }
                    let s = cancel_run(&p, seed, len, mix, lean);
                    all.lock().unwrap().push(s);
                });
            }
        });
        let all = all.into_inner().unwrap();
        let mut t = CancelStats::default();
        for s in all {
            t.actions += s.actions;
            t.samples += s.samples;
            t.free += s.free;
            t.paid.extend(s.paid);
            t.payment.extend(s.payment);
            t.refused.extend(s.refused);
            t.refused_other += s.refused_other;
            t.locks.extend(s.locks);
            t.orders_seen += s.orders_seen;
            t.orders_ever_locked += s.orders_ever_locked;
        }
        writeln!(out, "  {label}: {seeds} runs of {len} actions; {} (order, state) samples from {} distinct orders.", t.samples, t.orders_seen).unwrap();
        writeln!(out, "    cancel free of any displacement: {} ({:.2}%); goes through at a cost: {} ({:.3}%); REFUSED, the maker cannot pay: {} ({:.3}%); refused for another reason: {}", t.free, t.free as f64 * 100.0 / t.samples as f64, t.paid.len(), t.paid.len() as f64 * 100.0 / t.samples as f64, t.refused.len(), t.refused.len() as f64 * 100.0 / t.samples as f64, t.refused_other).unwrap();
        let (n1, n2) = (t.paid.len(), t.refused.len());
        writeln!(out, "    loss of worth / order size where the cancel goes through at a cost ({n1}): median {:.4}, 99th percentile {:.3}, worst {:.2}", pct(&mut t.paid, 0.5), pct(&mut t.paid, 0.99), pct(&mut t.paid, 1.0)).unwrap();
        writeln!(out, "    the displacement payment alone / order size for the same cancels: median {:.4}, 99th percentile {:.3}, worst {:.2}", pct(&mut t.payment, 0.5), pct(&mut t.payment, 0.99), pct(&mut t.payment, 1.0)).unwrap();
        writeln!(out, "    loss of worth / order size where it is refused, had the maker held the funds ({n2}): median {:.4}, 99th percentile {:.3}, worst {:.2}", pct(&mut t.refused, 0.5), pct(&mut t.refused, 0.99), pct(&mut t.refused, 1.0)).unwrap();
        let mut both: Vec<f64> = t.paid.iter().chain(t.refused.iter()).copied().collect();
        writeln!(out, "    both together ({}): median {:.4}, 99th percentile {:.3}, worst {:.2}", both.len(), pct(&mut both, 0.5), pct(&mut both, 0.99), pct(&mut both, 1.0)).unwrap();
        t.locks.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        let by_actions = t.locks.iter().max_by_key(|l| l.1).copied();
        writeln!(out, "    locked in (cancel refused): {} of {} distinct orders at some time; {} lock-in spells.", t.orders_ever_locked, t.orders_seen, t.locks.len()).unwrap();
        if let (Some(w), Some(a)) = (t.locks.first(), by_actions) {
            let mut secs: Vec<f64> = t.locks.iter().map(|l| l.0 as f64).collect();
            writeln!(out, "    longest spell by clock: {} s ({:.1} days) over {} actions, order of {}, seed {}, ended: {}. Longest by actions: {} actions ({} s), seed {}, ended: {}. Median spell {:.0} s.", w.0, w.0 as f64 / 86_400.0, w.1, w.2, w.4, w.3, a.1, a.0, a.4, a.3, pct(&mut secs, 0.5)).unwrap();
        }
    }
    save("crosscheck-3-cancel-cost.txt", &out);
}

// ============================================================ item 4

/// P's fault D: which spot two crossed covers of a time step use.
#[test]
fn item4_crossing_spot_in_a_time_step_with_virtual_time_covers() {
    let mut out = String::from("ITEM 4, P's fault D. This model crosses at the relay's reserves read at the top of Market::settle (src/model.rs, `let spot = self.res`): the spot WHEN THAT BATCH RUNS. A virtual-time cover (cause \"interest\") is one side only, so it is never crossed; the step's closing batch (cause \"time\" or \"redemption\") runs after catch_up_gap, so it is crossed at the spot the virtual-time covers left. That is P's repaired rule (cross_spot = 'batch'), not note 5a's words. The switch cross-at-step-start (added on this branch) gives the note's words.\n");
    writeln!(out, "P's seed 11197 (ratio-sweep, gaps, fee 1%, rate at the ceiling; P: short 296,955 then shrunk 225,397 against 714,730,247):").unwrap();
    let (pm, script) = p_seed_11197();
    for name in ["default+rate-at-ceiling+fee=10000", "cross-at-step-start+rate-at-ceiling+fee=10000", "catch-up-worst-with-below-maintenance+rate-at-ceiling+fee=10000", "catch-up-worst-with-below-maintenance-cross-at-step-start+rate-at-ceiling+fee=10000"] {
        let (_, l, _) = p_run(&pm, name, &script, &mut out);
        if name.starts_with("default") {
            assert_eq!(l.beyond + l.written_off, 0);
        }
    }
    writeln!(out, "Directed random search: runs of 200 actions, long gaps with debt on both sides near the lowest admitted level (gen::Mix::TwoSidedGaps), the rate at its ceiling:").unwrap();
    for name in ["default+rate-at-ceiling", "cross-at-step-start+rate-at-ceiling", "catch-up-worst-with-below-maintenance-cross-at-step-start+rate-at-ceiling", "catch-up-worst-with-below-maintenance+rate-at-ceiling"] {
        let p = setting(name).unwrap();
        let s = search(&p, Mix::TwoSidedGaps, 0, 200, secs(), u64::MAX / 2);
        writeln!(out, "  {name}: {}", s.line()).unwrap();
        write_witnesses("4-two-sided-gaps", name, &p, &s, &mut out);
    }
    save("crosscheck-4-crossing-spot.txt", &out);
}

// ============================================================ item 5

/// P 1.5: can a cover always pay the taker fee out of the collateral that
/// maintenance leaves. High fees, low utilisation.
#[test]
fn item5_the_taker_fee_of_a_cover_at_high_fees_and_low_utilisation() {
    let mut out = String::from("ITEM 5, P 1.5: a cover cannot always pay the taker fee (P: needs about fee < d/(1-d); P caps the fee at the collateral). This model has the fee inside both bounds (ratio * z^2 >= K * (1 + fee)); the fee is charged in full, on top, never capped.\n");
    for base in ["default", "fee-outside-bounds"] {
        writeln!(out, "{base}:").unwrap();
        for fee in [1_000u64, 10_000, 50_000, 100_000] {
            let name = format!("{base}+fee={fee}");
            let p = setting(&name).unwrap();
            // one borrower at the lowest admitted level, at three utilisations
            let mut line = format!("  fee {:>4.1}%:", fee as f64 / 1e4);
            for amount in [100u64, 10_000, 100_000, 400_000] {
                let mut m = Market::genesis(p.clone(), &["lp", "alice", "bob"], &[[100_000_000; 2]; 3], 0, 1_000_000, 1_000_000);
                let level = borrow_lowest(&mut m, 1, QUOTE, amount);
                // (i) covered as it stands
                let (_, bad) = s2_liquidate_all(&m);
                let mut all = m.clone();
                all.force_cover_all();
                let now = lost(&all);
                // (ii) after a quiet gap
                let mut g = m.clone();
                g.apply(&Action::NewBlock { dt: 50 * YEAR_S }).unwrap();
                g.apply(&Action::Poke { acct: 0 }).unwrap();
                let gap = lost(&g);
                // (iii) displaced by a second borrower
                let mut c = m.clone();
                let mut dis = Lost::default();
                let mut big = 500_000u64;
                while big >= 1000 {
                    let mut t = c.clone();
                    if t.apply(&Action::Borrow { acct: 2, debt: QUOTE, amount: big, level: tick_ge(&m, 30.0, m.p.ratio_stride) }).is_ok() && !batches(&t).is_empty() {
                        dis = lost(&t);
                        c = t;
                        break;
                    }
                    big /= 2;
                }
                write!(line, " d={:.2}% tick {level} (ratio {:.4}): cover now short {}{}, after 50 quiet years short {} (dust {}), displaced short {};", amount as f64 / 1e4, ratio_of(&m, level), now.beyond + now.dust, if bad.is_some() { " S2" } else { "" }, gap.beyond, gap.dust, dis.beyond + dis.dust).unwrap();
                if base == "default" {
                    assert_eq!(now.beyond + gap.beyond + dis.beyond, 0, "{name}: the fee is payable");
                }
            }
            writeln!(out, "{line}").unwrap();
            let (g, _) = gap_test(&p, Mix::Usual, 240);
            writeln!(out, "    gap test: {g}").unwrap();
            let s = search(&p, Mix::LongGaps, 0, 400, secs() / 2 + 1, 400);
            writeln!(out, "    random runs with long gaps: {}", s.line()).unwrap();
            write_witnesses("5-fee", &name, &p, &s, &mut out);
        }
    }
    save("crosscheck-5-cover-fee.txt", &out);
}

// ============================================================ item 6

/// The catch-up rules side by side on P's smallest failing sequences.
#[test]
fn item6_p_failing_sequences_for_separate_covers() {
    let rules = ["default", "catch-up-maintenance-with-below-maintenance", "catch-up-at-break-even", "catch-up-joined-cover", "catch-up-market-cap-separate", "catch-up-worst-with-below-maintenance"];
    let mut out = String::from("ITEM 6, P's failing sequences under each catch-up rule of this model. default = trigger at maintenance, each virtual-time liquidation its own cover. catch-up-market-cap-separate = P's `ratio` (P's fault B: unsound). catch-up-worst-with-below-maintenance = P's `repaired`. catch-up-joined-cover = this model's negative test.\n");
    // P's 4-action script (fault A under `literal`: short 94 on 469 against 375; fault B under `ratio`: short 31 on 406 against 375).
    writeln!(out, "P's smallest script: relay 1000/1000, fee 0.3%, rate at the ceiling: trade a sells 400 base; a borrows 250 base at ratio 1.5; b borrows 250 base at 1.25 (the lowest level); 30 days.").unwrap();
    for name in rules {
        let p = setting(&format!("{name}+rate-at-ceiling+fee=3000+tiny")).unwrap();
        let mut m = Market::genesis(p, &["lp", "a", "b"], &[[100_000; 2]; 3], 0, 1000, 1000);
        run(&mut m, Action::Trade { acct: 1, sell: BASE, amount: 400, min_out: 0 });
        let l1 = tick_ge(&m, 1.5, m.p.ratio_stride);
        run(&mut m, Action::Borrow { acct: 1, debt: BASE, amount: 250, level: l1 });
        let l2 = borrow_lowest(&mut m, 2, BASE, 250);
        let mut line = format!("  {name:<44} levels {l1} ({:.3}) and {l2} ({:.3});", ratio_of(&m, l1), ratio_of(&m, l2));
        for gap in [30 * DAY, YEAR_S, 10 * YEAR_S] {
            let mut c = m.clone();
            c.apply(&Action::NewBlock { dt: gap }).unwrap();
            let f = apply_checked(&mut c, &Action::Poke { acct: 0 }, Depth::Solvency);
            let l = lost(&c);
            let virt = c.events.iter().filter(|e| matches!(e, Event::VirtualLiquidation { .. })).count();
            write!(line, " {} days: {} virtual-time liquidations, covered {}, short beyond dust {}, dust {}{};", gap / DAY, virt, l.covered, l.beyond, l.dust, if f.soft.iter().any(|(n, _)| n.starts_with("S2")) { " S2" } else { "" }).unwrap();
            if name == "default" {
                assert_eq!(l.beyond, 0);
            }
        }
        writeln!(out, "{line}").unwrap();
    }
    // P's C5b: 395 owed at ratio 5 and 5 owed at 2.8, one quiet year at the ceiling.
    writeln!(out, "P's C5b: relay 1000/1000, rate at the ceiling: 395 quote owed at ratio 5 and 5 owed at the lowest level (P: 2.8), one quiet year (P, the note's cap: short 307 on 2282 against 1975).").unwrap();
    for name in rules {
        let p = setting(&format!("{name}+rate-at-ceiling+fee=3000+tiny")).unwrap();
        let mut m = Market::genesis(p, &["lp", "a", "b"], &[[100_000; 2]; 3], 0, 1000, 1000);
        let hi = tick_ge(&m, 5.0, m.p.ratio_stride);
        run(&mut m, Action::Borrow { acct: 2, debt: QUOTE, amount: 395, level: hi });
        let lo = borrow_lowest(&mut m, 1, QUOTE, 5);
        m.apply(&Action::NewBlock { dt: YEAR_S }).unwrap();
        let f = apply_checked(&mut m, &Action::Poke { acct: 0 }, Depth::Solvency);
        let l = lost(&m);
        writeln!(out, "  {name:<44} levels {hi} and {lo} ({:.3}): covered {}, short beyond dust {}, dust {}{}{}", ratio_of(&m, lo), l.covered, l.beyond, l.dust, if f.soft.iter().any(|(n, _)| n.starts_with("S2")) { " S2" } else { "" }, describe_batches(&m)).unwrap();
        if name == "default" {
            assert_eq!(l.beyond, 0);
        }
    }
    // P's random witness for fault B.
    writeln!(out, "P's seed 29 (variant `ratio`, gaps, fee 0.3%, rate at the ceiling; P: collateral 13,468,078,348 short of a charge of 32,875,579,316):").unwrap();
    let (pm, script) = p_seed_29();
    for name in rules {
        let (_, l, _) = p_run(&pm, &format!("{name}+rate-at-ceiling+fee=3000"), &script, &mut out);
        if name == "default" {
            assert_eq!(l.beyond + l.written_off, 0);
        }
    }
    save("crosscheck-6-p-sequences.txt", &out);
}

/// The gap test and the stress search under each catch-up rule.
#[test]
fn item6_gap_test_and_stress_under_each_catch_up_rule() {
    let rules = ["default", "catch-up-maintenance-with-below-maintenance", "catch-up-joined-cover", "catch-up-market-cap-separate", "catch-up-worst-with-below-maintenance"];
    let mut out = String::from("ITEM 6, this model's gap test (tests/solvency.rs: a settled random market, one gap of an hour to 1000 years, one action) and stress search under each catch-up rule.\n");
    for extra in ["", "+rate-at-ceiling", "+fee=0"] {
        for name in rules {
            let full = format!("{name}{extra}");
            let p = setting(&full).unwrap();
            let (g, _) = gap_test(&p, Mix::Usual, 400);
            writeln!(out, "gap test, {full:<60} {g}").unwrap();
        }
    }
    for name in rules {
        let full = format!("{name}+rate-at-ceiling");
        let p = setting(&full).unwrap();
        let (g, _) = gap_test(&p, Mix::TwoSidedGaps, 400);
        writeln!(out, "gap test, two-sided markets, {full:<43} {g}").unwrap();
    }
    for (label, mix, len) in [("long gaps", Mix::LongGaps, 400usize), ("long gaps, both sides near the lowest level", Mix::TwoSidedGaps, 200)] {
        for name in rules {
            let full = format!("{name}+rate-at-ceiling");
            let p = setting(&full).unwrap();
            let s = search(&p, mix, 0, len, secs(), u64::MAX / 2);
            writeln!(out, "stress, {label}, {full}: {}", s.line()).unwrap();
            write_witnesses(&format!("6-{}", if mix == Mix::LongGaps { "long-gaps" } else { "two-sided-gaps" }), &full, &p, &s, &mut out);
        }
    }
    save("crosscheck-6-gaps-and-stress.txt", &out);
}

// ============================================================ beside the six items

/// Found while reproducing item 4: every serious finding of the directed
/// searches at the default switches follows a redemption taking effect.
/// A redemption is paid a share of the reserves as they stood BEFORE the
/// covers of the same step (note 4a's working-out, `RedemptionPay::
/// OpeningReserves`), taken from the reserves as they stand AFTER them. The
/// two have different proportions, so the relay that remains is left at a
/// price that is neither, and can lie across resting orders.
#[test]
fn extra_redemption_paid_from_opening_reserves_moves_the_relay_price() {
    const LP: Acct = 0;
    const ALICE: Acct = 1;
    const ARB: Acct = 2;
    const MAKER: Acct = 3;
    let mut out = String::from("BESIDE THE SIX ITEMS: a redemption paid from the opening reserves moves the relay's price. Relay 1,000,000 / 1,000,000, default switches. maker rests a bid of 50,000 quote at 0.78; alice owes 100,000 quote at the lowest admitted level; the LP gives notice for a part of its shares; 24 h pass. At effect alice is below the bound of the smaller relay and is covered first, against the whole relay; then the redemption is paid.\n");
    for (label, pay) in [("default (a share of the opening reserves)", RedemptionPay::OpeningReserves), ("redemption-paid-after-covers", RedemptionPay::AfterCovers)] {
        for pct in [50u64, 80] {
            let p = Params { redemption_pay: pay, ..Params::default() };
            let mut m = Market::genesis(p, &["lp", "alice", "arb", "maker"], &[[100_000_000; 2]; 4], LP, 1_000_000, 1_000_000);
            let tick = tick_le(&m, 0.78);
            run(&mut m, Action::Post { acct: MAKER, hold: QUOTE, tick, amount: 50_000 });
            borrow_lowest(&mut m, ALICE, QUOTE, 100_000);
            let shares = m.eq[LP] * pct / 100;
            run(&mut m, Action::RequestRedeem { acct: LP, shares });
            run(&mut m, Action::NewBlock { dt: DAY });
            let f = apply_checked(&mut m, &Action::Poke { acct: LP }, Depth::Solvency);
            assert!(f.hard.is_none(), "{:?}", f.hard);
            let b = batches(&m);
            let after_cover = b.first().map(|b| [1_000_000 + b.sold - b.fee, 1_000_000 - b.from_relay]);
            let paid = m.events.iter().find_map(|e| if let Event::Redeemed { paid, fallback, .. } = e { Some((*paid, *fallback)) } else { None }).unwrap();
            let spot = m.res[1] as f64 / m.res[0] as f64;
            let mut line = format!("  {label}, {pct}% of the LP's shares:{} relay after the cover {:?} (spot {:.4}); redemption paid {:?}{}; relay left {:?}, spot {:.4} quote per base. The bid at {:.4} is now {} the relay's price.", describe_batches(&m), after_cover.unwrap_or(m.res), after_cover.map_or(0.0, |r| r[1] as f64 / r[0] as f64), paid.0, if paid.1 { " (fallback)" } else { "" }, m.res, spot, ratio_of(&m, tick), if ratio_of(&m, tick) > spot { "ABOVE (the book is crossed by the relay)" } else { "below" });
            // Anyone may now trade the relay back to the price of the market (1.0 before the step).
            let w0 = worth(&m, ARB);
            let k = m.k;
            let target = exchange_margin_model::wide::isqrt(k) as u64;
            if target > m.res[1] {
                let amount = target - m.res[1];
                // the resting bid is not in the way of a buyer of base
                run(&mut m, Action::Trade { acct: ARB, sell: QUOTE, amount: amount + amount / 1000 + 1, min_out: 0 });
                let d = diff(worth(&m, ARB), w0);
                write!(line, " An outsider buys base from the relay until it is back at 1.0: {:?} = {:+} at 1 quote per base; the {}% of shares that remain then hold {:?} = {} against {} had nothing happened.", d, d[0] + d[1], 100 - pct, m.res, m.res[0] + m.res[1], 2 * (1_000_000 - (1_000_000 - 1000) * pct / 100)).unwrap();
            }
            let found: Vec<String> = f.soft.iter().filter(|(n, _)| !n.starts_with("cancel-refused")).map(|(n, d)| format!("{n}: {d}")).collect();
            if !found.is_empty() {
                write!(line, " Simulations on the state after the step: {}", found.join(" | ")).unwrap();
            }
            writeln!(out, "{line}").unwrap();
        }
    }
    save("crosscheck-extra-redemption-moves-the-price.txt", &out);
}

// ------------------------------------------------------------ exhaustive (as tests/solvency.rs)

fn tiny_moves(m: &Market) -> Vec<Action> {
    let mut v = vec![Action::NewBlock { dt: 60 }, Action::NewBlock { dt: DAY * 30 }, Action::NewBlock { dt: YEAR_S * 5 }, Action::Poke { acct: 0 }];
    if redeem() {
        v.push(Action::RequestRedeem { acct: 0, shares: m.eq[0] / 2 });
        v.push(Action::CancelRedeem { acct: 0 });
    }
    let spot = m.spot_tick();
    let st = m.p.ratio_stride;
    for acct in 1..3 {
        for sell in 0..2 {
            for amount in [30, 300] {
                v.push(Action::Trade { acct, sell, amount, min_out: 0 });
            }
        }
        for off in [1, 12] {
            v.push(Action::Post { acct, hold: QUOTE, tick: spot - off, amount: 100 });
            v.push(Action::Post { acct, hold: BASE, tick: spot + 1 + off, amount: 100 });
        }
        for h in 0..2 {
            for (t, l) in &m.book[h] {
                if l.makers.contains_key(&acct) {
                    v.push(Action::Cancel { acct, hold: h, tick: *t });
                }
            }
        }
        for d in 0..2 {
            if let Some(base) = m.min_creation_level(d) {
                for up in [0, 2, 10] {
                    for amount in [40, 120] {
                        v.push(Action::Borrow { acct, debt: d, amount, level: base + up * st });
                    }
                }
            }
            if let Some(p) = m.debt[d].pos[acct] {
                v.push(Action::Repay { acct, debt: d, ppm: 1_000_000 });
                v.push(Action::SetLevel { acct, debt: d, level: p.level - st });
                v.push(Action::SetLevel { acct, debt: d, level: p.level + st });
            }
        }
    }
    v
}

/// Breadth first over every sequence of `tiny_moves` on a 1000/1000 relay,
/// deduplicated by state, S1-S4 after every action; the same search as
/// tests/solvency.rs (without the claim-interest moves).
fn exhaustive(name: &str, budget: u64) -> String {
    use std::collections::{HashSet, VecDeque};
    let p = setting(&format!("{name}+tiny")).unwrap();
    let m0 = Market::genesis(p, &["lp", "a", "b"], &[[100_000; 2]; 3], 0, 1000, 1000);
    let mut seen: HashSet<u128> = HashSet::new();
    seen.insert(m0.state_key());
    let mut frontier: VecDeque<(Market, Vec<Action>)> = VecDeque::new();
    frontier.push_back((m0, vec![]));
    let mut found: BTreeMap<String, (u64, Vec<Action>, String)> = BTreeMap::new();
    let (mut tried, mut depth_done, mut cur_depth) = (0u64, 0usize, 0usize);
    'search: while let Some((m, path)) = frontier.pop_front() {
        if path.len() > cur_depth {
            depth_done = cur_depth;
            cur_depth = path.len();
        }
        for a in tiny_moves(&m) {
            if tried >= budget {
                break 'search;
            }
            tried += 1;
            let mut next = m.clone();
            let f = apply_checked(&mut next, &a, Depth::Solvency);
            if f.refused.is_some() {
                continue;
            }
            let mut full = path.clone();
            full.push(a);
            let mut names: Vec<(String, String)> = f.soft.into_iter().map(|(n, d)| (n.to_string(), d)).collect();
            if let Some(h) = &f.hard {
                names.push((format!("HARD {}", h.split(':').next().unwrap()), h.clone()));
            }
            for (n, detail) in names {
                found.entry(n).or_insert_with(|| (0, full.clone(), detail)).0 += 1;
            }
            if f.hard.is_some() {
                continue;
            }
            next.events.clear();
            if seen.insert(next.state_key()) {
                frontier.push_back((next, full));
            }
        }
    }
    if frontier.is_empty() {
        depth_done = cur_depth;
    }
    let mut out = format!("  {name}: {} distinct states, {tried} actions tried, every sequence up to depth {depth_done} complete (depth {cur_depth} in part)\n", seen.len());
    for (n, (count, path, detail)) in &found {
        if n.starts_with("cancel-refused") {
            continue;
        }
        writeln!(out, "    {n}: {count} times; shortest {} actions: {detail}", path.len()).unwrap();
        if n.starts_with("S2") || n.starts_with("S3") || n.starts_with("HARD") || n == "S4-equity-not-redeemable" {
            writeln!(out, "      {}", path.iter().map(|a| a.to_string()).collect::<Vec<_>>().join("; ")).unwrap();
        }
    }
    out
}

/// The bounded exhaustive search of tests/solvency.rs under each catch-up rule.
#[test]
fn item6_exhaustive_search_under_each_catch_up_rule() {
    let budget: u64 = std::env::var("CROSSCHECK_BUDGET").ok().and_then(|s| s.parse().ok()).unwrap_or(150_000);
    let names = ["default", "catch-up-worst-with-below-maintenance", "catch-up-market-cap-separate", "catch-up-joined-cover", "default+rate-at-ceiling", "catch-up-worst-with-below-maintenance+rate-at-ceiling", "catch-up-market-cap-separate+rate-at-ceiling", "catch-up-joined-cover+rate-at-ceiling"];
    let results = Mutex::new(BTreeMap::new());
    let next = AtomicU64::new(0);
    std::thread::scope(|sc| {
        for _ in 0..threads() {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed) as usize;
                if i >= names.len() {
                    break;
                }
                let r = exhaustive(names[i], budget);
                results.lock().unwrap().insert(i, r);
            });
        }
    });
    let mut out = format!("ITEM 6, bounded exhaustive search (relay 1000/1000, 3 accounts, gaps of 60 s, 30 days and 5 years; budget {budget} actions per rule):\n");
    for (_, r) in results.into_inner().unwrap() {
        out.push_str(&r);
    }
    save("crosscheck-6-exhaustive.txt", &out);
}
