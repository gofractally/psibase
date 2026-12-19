//! The adversarial reports of 2c and 2d: the `adv-*` rows of vectors-2.md
//! that WORK-PACKAGES-2.md order 3 names, played on the model under the
//! adopted rules (K2 and K2a). Each function plays its attack, asserts the
//! row's promise and answers the figures of its report; the `#[test]`
//! prints them (`--nocapture`). `each_promise_fails_with_its_fault` plays
//! the attacks again with a fault planted in the model and must see the
//! promise fail (no vanity).
//!
//! Worth is counted at the price outside (1 quote a base unless a report
//! says the price fell): rows, orders, pool shares, less what is owed.

#[path = "common/world.rs"]
mod world;
use world::*;

use ex_model::check::check_invariants;
use ex_model::clock;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::terms;
use ex_model::model::{Action, OrderInput};
use ex_model::params::MarginParams;
use ex_model::stage2::{Action2, CoverWorst};
use ex_model::{Address, Outcome, Pair, Ratio};

const POOL: u64 = 100_000_000;
const HOUR: u32 = 3_600;
const DAY: u32 = 86_400;
const ANY_BUY: Ratio = Ratio {
    quote: u64::MAX,
    base: 1,
};

fn planted(f: Fault) -> Rules {
    Rules {
        name: "planted        ",
        faults: Faults::one(f),
        worst: CoverWorst::Off,
    }
}

/// A pool of 100,000,000 a side at 1,000 ppm, and `asks` base offered at 1 for the longs to buy.
fn market(rules: Rules, asks: u64) -> World {
    let mut w = World::new(rules, POOL, POOL, 1000);
    if asks > 0 {
        w.ok(
            "mm",
            Action::PlaceLimit(OrderInput {
                market: MK,
                mode: 0,
                side: SELL,
                amount: asks,
                limit: px(1024),
                kind: 1,
            }),
        );
    }
    w
}

fn params(w: &World) -> MarginParams {
    w.m.s2.markets[&MK].params.clone()
}

fn set(w: &mut World, f: &dyn Fn(&mut MarginParams)) {
    let mut p = params(w);
    f(&mut p);
    w.ok(
        "ex",
        Action::Two(Action2::SetParams {
            market: MK,
            params: p,
        }),
    );
}

/// Parameters written into the market's row BY HAND, past rule 21: the tie (run 5, the
/// coordinator's 21:00 decision, point 4) refuses them, and what the state then shows (K6's
/// books, the reserve taken to what is lent) no action reaches under parameters that hold.
/// Such a world is not held to "no default".
fn by_hand(w: &mut World, f: &dyn Fn(&mut MarginParams)) {
    f(&mut w.m.s2.markets.get_mut(&MK).expect("the market").params);
    w.held = false;
}

fn poke(w: &mut World) {
    w.ok("kee", Action::Two(Action2::Poke { market: MK }));
}

/// The hour's clock step with its K1 held back (run 5, the 22:30 decision, A: under the rules
/// the keeper's poke itself covers, K1c). The notice reports read the level BETWEEN the hour's
/// thinning and the covers (a cover fills from the level), so this one step is made with the
/// clock's K1 planted off, and the keeper's `cover` follows it in the same block: the same
/// cover steps, made by rule 14. Every step is still held to "no default".
fn tick(w: &mut World) {
    let faults = w.m.faults;
    w.m.faults = faults.with(Fault::ClockNoCover);
    poke(w);
    w.m.faults = faults;
}

fn cover(w: &mut World, who: &str, max: u32) -> Result<Outcome, String> {
    w.act(who, Action::Two(Action2::Cover { market: MK, max }))
}

fn inside(w: &World, who: &str) -> bool {
    w.m.s2
        .positions
        .get(&(who.to_string(), MK))
        .is_none_or(|p| w.m.inside_position(MK, p))
}

/// What a cover looks at: the weakest position of each side is inside its line (or there is none).
fn weakest_inside(w: &World) -> bool {
    [0, 1].iter().all(|t| {
        w.m.s2
            .weakest(MK, *t, None)
            .is_none_or(|(_, p)| w.m.inside_position(MK, p))
    })
}

fn owes(w: &World, who: &str) -> u64 {
    w.position(who).1
}

fn row(w: &World, a: &Address, token: u32) -> i128 {
    w.m.ledger.balance(a, token) as i128
}

/// Hours pass, a poke in each, until interest has put `who` outside the line. (Run 5, the
/// 22:30 decision, A: K1 follows the interest in a stranger's poke and would cover `who` at
/// once, and since the 19 Dec 01:20 decision in `who`'s own poke too: the hours' clock steps
/// are made with their K1 held back, `tick`.)
fn until_outside(w: &mut World, who: &str) {
    for _ in 0..500 {
        if !inside(w, who) {
            return;
        }
        w.wait(HOUR);
        tick(w);
    }
    panic!("{who} never left the line");
}

/// A margin buy of `buy` base at 1 (the asks), as `World::long` makes it, that may be refused.
fn borrow(w: &mut World, who: &str, buy: u64) -> Result<Outcome, String> {
    w.act(
        who,
        Action::Take {
            market: MK,
            mode: 1,
            side: BUY,
            amount: buy,
            worst_price: px(1025),
            at_least: buy,
        },
    )
}

// ---------------------------------------------------------------------------
// adv-gap: keeping a market quiet to avoid interest; one poke an hour.

#[derive(Debug)]
struct Gap {
    owed: u64,
    quiet: u64,
    hourly: u64,
}
// (Run 5: the three worlds of a gap are held to "no default" by `World` itself: a month of
// one poke an hour, the interest charged in full, never leaves ann short. She holds twice
// what she owes.)

fn gap(rules: Rules, buy: u64) -> Gap {
    let run = |every: u32, total: u32| {
        let mut w = market(rules, 30_000_000);
        w.long("ann", 2 * buy, buy);
        let owed = owes(&w, "ann");
        for _ in 0..total / every {
            w.wait(every);
            poke(&mut w);
        }
        (owed, owes(&w, "ann") - owed)
    };
    let month = 30 * DAY;
    let (owed, quiet) = run(month, month);
    let (_, hourly) = run(HOUR, month);
    let (_, one_step) = run(HOUR, HOUR);
    // The promise: no step charges more than `accrue_max` (an hour), however long the gap.
    assert_eq!(
        quiet, one_step,
        "a month's gap was charged more than one step of accrue_max"
    );
    Gap {
        owed,
        quiet,
        hourly,
    }
}

#[test]
fn adv_gap() {
    // 5% of the reserve owed: under the target (10.6%), the rate falls to its floor (0.5% a year).
    // 20%: over it, the rate climbs 5% an hour to its ceiling (500% a year) in four days.
    for buy in [5_000_000u64, 20_000_000] {
        let g = gap(ADOPTED, buy);
        println!("adv-gap: ann owes {} quote. A month with no action and one poke at its end charges {} (one hour's interest at the first rate); a month with a poke an hour charges {}. Interest not charged in the quiet month: {} ({:.2}% of it).", g.owed, g.quiet, g.hourly, g.hourly - g.quiet, (g.hourly - g.quiet) as f64 * 100.0 / g.hourly as f64);
        assert!(g.hourly > 10 * g.quiet);
    }
    println!("adv-gap: gains: whoever owes. Loses: the pool's members (interest goes to the pot). Avoidable: yes, any action in the market each hour (a poke) charges it all.");
}

// ---------------------------------------------------------------------------
// adv-deposit: a stranger's deposits into margin rows.

#[derive(Debug)]
struct Deposit {
    reward_denied: u64,
    paid: u64,
    debt_fell: u64,
    dust_rows: u32,
    dust_most_transfers: usize,
    dust_gain: i128,
}

fn deposit(rules: Rules) -> Deposit {
    let mut w = market(rules, 30_000_000);
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", 0);
    until_outside(&mut w, "ann");
    // What a keeper would be paid for covering her now (a copy answers).
    let (_, would) =
        w.m.step(
            w.now,
            "kee",
            &Action::Two(Action2::Cover { market: MK, max: 1 }),
        )
        .expect("ann is outside");
    let reward_denied = would.more.covers[0].reward;
    // The stranger pays the token she owes into her margin row, from a balance of his own.
    let paid = 2_000_000u64;
    let wallet = Address::wallet("mal");
    w.m.ledger.fund(&wallet, QUOTE, paid + 100, terms::OWN);
    let owed = owes(&w, "ann");
    w.ok(
        "mal",
        Action::TokensTransfer {
            token: QUOTE,
            from: wallet.clone(),
            to: Address::margin("ann", MK),
            amount: paid,
        },
    );
    // Just before a cover: the cover's look counts the row first (M1), the deposit repays (M2), she is inside.
    let refused = cover(&mut w, "kee", 1).err();
    assert_eq!(
        refused.as_deref(),
        Some("nothing to cover"),
        "the cover did not count the row first"
    );
    // Her own next action books it (a refused action changes nothing).
    w.ok("ann", Action::Two(Action2::Credit { market: MK }));
    let debt_fell = owed - owes(&w, "ann");
    assert!(
        paid - debt_fell <= 2,
        "the deposit of {paid} lowered her debt by {debt_fell}"
    );
    assert_eq!(
        row(&w, &wallet, QUOTE),
        100,
        "every atom of it was the depositor's"
    );
    // Dust: one atom of quote into every margin row of the market.
    let before: Vec<i128> = PEOPLE.iter().map(|who| w.worth(who)).collect();
    let mut dust_rows = 0;
    for who in PEOPLE {
        w.ok(
            "mal",
            Action::TokensTransfer {
                token: QUOTE,
                from: wallet.clone(),
                to: Address::margin(who, MK),
                amount: 1,
            },
        );
        dust_rows += 1;
    }
    let mut dust_most_transfers = 0;
    for who in PEOPLE {
        let out = w.ok(
            who,
            Action::ToMargin {
                market: MK,
                token: BASE,
                amount: 1,
            },
        );
        dust_most_transfers = dust_most_transfers.max(out.transfers.len());
    }
    // Section 6: a `toMargin` sends at most 3 transfers, dust or no dust.
    assert!(dust_most_transfers <= 3, "{dust_most_transfers} transfers");
    let after: Vec<i128> = PEOPLE.iter().map(|who| w.worth(who)).collect();
    assert!(
        before.iter().zip(&after).all(|(b, a)| a >= b),
        "somebody but the depositor paid for the dust"
    );
    Deposit {
        reward_denied,
        paid,
        debt_fell,
        dust_rows,
        dust_most_transfers,
        dust_gain: after.iter().sum::<i128>() - before.iter().sum::<i128>(),
    }
}

#[test]
fn adv_deposit() {
    let d = deposit(ADOPTED);
    println!("adv-deposit: ann is outside her line; a keeper's cover would be paid {} base. A stranger deposits {} quote into her margin row: the cover's look counts it, it repays, the cover is `nothing to cover`; her debt fell by {}.", d.reward_denied, d.paid, d.debt_fell);
    println!("adv-deposit: gains: ann ({} of debt paid for her). Loses: the stranger, all {} of it; the keeper is not paid a reward he had not earned yet. Avoidable: nothing to avoid, nobody else pays.", d.debt_fell, d.paid);
    println!("adv-deposit: one atom into each of {} margin rows (the model has 12 accounts, not 10,000: no action reads another account's row, so the count does not matter): the owners' next `toMargin` sends at most {} transfers (the bound is 3); the owners are {} atoms richer, at the stranger's cost.", d.dust_rows, d.dust_most_transfers, d.dust_gain);
}

// ---------------------------------------------------------------------------
// adv-cover-grief: a push to the band to trigger covers; covering one's own
// position for the reward; dust positions at their line to tax takers.

#[derive(Debug)]
struct Push {
    one_block_cost: i128,
    blocks_held: u32,
    covers: u32,
    rewards: u64,
    ann_lost: i128,
    mal: i128,
    pool: i128,
    arbitrageur: i128,
}

fn push(rules: Rules, spare_ppm: u64, arbitrageur: bool) -> Push {
    let mut w = market(rules, 30_000_000);
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", spare_ppm);
    let (mal0, ann0, lp0, tak0) = (
        w.worth("mal"),
        w.worth("ann"),
        w.worth("lp"),
        w.worth("tak"),
    );
    // In ONE block: mal sells to the band's edge, a keeper's cover finds nobody, mal buys back.
    let owed = owes(&w, "ann");
    let (sold, _, stopped) = w.sell("mal", POOL);
    assert_eq!(stopped, 3, "the band did not end the push");
    assert_eq!(
        cover(&mut w, "kee", 1).err().as_deref(),
        Some("nothing to cover"),
        "a push inside one block triggered a cover"
    );
    // (Run 5, K1b: nor did the push's own look ahead cover her.)
    assert_eq!(
        owes(&w, "ann"),
        owed,
        "a push inside one block triggered a cover"
    );
    w.buy("mal", sold);
    let one_block_cost = mal0 - w.worth("mal");
    assert!(inside(&w, "ann"));
    // Held across blocks of 6 s: he sells to the edge again in every block; his own takes cover her (K1)
    // once the average has come down to her.
    let (mut blocks_held, mut covers, mut rewards) = (0, 0, 0);
    while covers == 0 && blocks_held < 300 {
        w.wait(6);
        blocks_held += 1;
        // An arbitrageur, first in the block, trades the pool to the price outside (his take covers her too).
        if arbitrageur {
            w.toward_outside("tak");
        }
        if let Ok(out) = w.act(
            "mal",
            Action::Take {
                market: MK,
                mode: 0,
                side: SELL,
                amount: POOL,
                worst_price: ANY_SELL,
                at_least: 0,
            },
        ) {
            covers += out.more.covers.len() as u32;
            rewards += out.more.covers.iter().map(|c| c.reward).sum::<u64>();
        }
    }
    // Nobody else trades: he buys the pool back to the price outside (his best case). Or the arbitrageur does.
    w.wait(600);
    w.back_to_outside(if arbitrageur { "tak" } else { "mal" });
    Push {
        one_block_cost,
        blocks_held,
        covers,
        rewards,
        ann_lost: ann0 - w.worth("ann"),
        mal: w.worth("mal") - mal0,
        pool: w.worth("lp") - lp0,
        arbitrageur: w.worth("tak") - tak0,
    }
}

#[derive(Debug)]
struct Own {
    sold: u64,
    fee: u64,
    penalty: u64,
    reward: u64,
    repaid: u64,
    spent: u64,
    pay_back_spent: u64,
}

fn own_cover(rules: Rules) -> Own {
    let mut w = market(rules, 30_000_000);
    // A debt of 10% of the reserve: one cover step (a tenth of it) is a sale the band of
    // 2.5% lets `payBack` make whole, so the two are compared on the same amount.
    w.long("mal", 20_000_000, 10_000_000);
    w.withdraw_to_the_line("mal", 0);
    until_outside(&mut w, "mal");
    let base = |m: &ex_model::Model| {
        (m.ledger.balance(&Address::spot("mal"), BASE)
            + m.ledger.balance(&Address::margin("mal", MK), BASE)) as i128
    };
    let (base0, owed0) = (base(&w.m), owes(&w, "mal"));
    let start = w.m.clone();
    let out = cover(&mut w, "mal", 1).expect("his own cover");
    let c = out.more.covers[0].clone();
    let spent = (base0 - base(&w.m)) as u64;
    // K5: a person who covers their own position still pays `pen - reward`.
    assert!(c.penalty > c.reward && c.reward > 0, "{c:?}");
    assert_eq!(
        spent,
        c.sold + c.fee + c.penalty - c.reward,
        "what his own cover cost him in collateral: {c:?}"
    );
    // ... so being covered is never better than `payBack` of the same amount (a copy answers).
    let (paid, paid_out) = start
        .step(
            w.now,
            "mal",
            &Action::Two(Action2::PayBack {
                market: MK,
                amount: c.raised,
                worst_price: ANY_SELL,
            }),
        )
        .expect("payBack");
    // The same amount: the band did not cut the `payBack` short.
    assert_eq!(
        paid_out.more.take.map(|t| (t.repaid, t.stopped)),
        Some((c.raised, 0)),
        "payBack of what the cover raised"
    );
    let pay_back_spent = (base0 - base(&paid)) as u64;
    assert!(
        pay_back_spent < spent,
        "payBack spent {pay_back_spent}, his own cover {spent}"
    );
    Own {
        sold: c.sold,
        fee: c.fee,
        penalty: c.penalty,
        reward: c.reward,
        repaid: owed0 - owes(&w, "mal"),
        spent,
        pay_back_spent,
    }
}

#[derive(Debug)]
struct Dust {
    positions: usize,
    actions: u32,
    most_covers: usize,
    most_transfers: usize,
    forced: usize,
    griefers: i128,
    taker: i128,
}

const GRIEFERS: [&str; 7] = ["mal", "mal2", "len1", "len2", "len3", "bea", "cyd"];

fn dust(rules: Rules) -> Dust {
    let mut w = market(rules, 30_000_000);
    // The least debt is `min_debt_ppm` of the quote reserve: 10,000. Seven accounts owe a little over it.
    for who in GRIEFERS {
        w.long(who, 20_000, 12_000);
    }
    for who in GRIEFERS {
        w.withdraw_to_the_line(who, 0);
    }
    // (Run 5, the 22:30 decision, A: K1 follows the interest in every clock step and would
    // cover two of them at each. The state this report is about, all seven outside at once,
    // is set up with the clock's K1 held back, `tick`; a fall of the price outside reaches
    // such a state under the rules, hours of interest do not.)
    for _ in 0..500 {
        if GRIEFERS.iter().all(|g| !inside(&w, g)) {
            break;
        }
        w.wait(HOUR);
        tick(&mut w);
    }
    assert!(
        GRIEFERS.iter().all(|g| !inside(&w, g)),
        "the dust never left the line"
    );
    let p = params(&w);
    let (k, lc) = (p.covers_per_action as usize, p.cover_levels_max as usize);
    let worth = |w: &World| {
        (
            GRIEFERS.iter().map(|g| w.worth(g)).sum::<i128>(),
            w.worth("tak"),
        )
    };
    let before = worth(&w);
    // A taker's ordinary trades: 1,000 base bought from the pool (2 transfers of his own).
    let (mut actions, mut most_covers, mut most_transfers, mut forced) = (0, 0, 0, 0);
    while GRIEFERS.iter().any(|g| !inside(&w, g)) {
        let out = w.ok(
            "tak",
            Action::Take {
                market: MK,
                mode: 0,
                side: BUY,
                amount: 1_000,
                worst_price: ANY_BUY,
                at_least: 0,
            },
        );
        actions += 1;
        assert!(actions < 50, "the dust never cleared");
        most_covers = most_covers.max(out.more.covers.len());
        most_transfers = most_transfers.max(out.transfers.len());
        forced += out.transfers.len() - 2;
        // K1's bound (section 6): at most `covers_per_action` steps, each at most `cover_levels_max + 4`
        // transfers, and a repayment for each position a round looks at.
        assert!(
            out.more.covers.len() <= k,
            "K1 made {} cover steps in one action",
            out.more.covers.len()
        );
        assert!(
            out.transfers.len() <= 2 + k * (lc + 6) + 2,
            "{} transfers",
            out.transfers.len()
        );
    }
    let after = worth(&w);
    Dust {
        positions: GRIEFERS.len(),
        actions,
        most_covers,
        most_transfers,
        forced,
        griefers: after.0 - before.0,
        taker: after.1 - before.1,
    }
}

#[test]
fn adv_cover_grief() {
    for spare in [1_000u64, 10_000, 30_000] {
        for arbitrageur in [false, true] {
            let p = push(ADOPTED, spare, arbitrageur);
            println!(
                "adv-cover-grief, a push (ann holds {:.1}% more collateral than her line asks; {}): inside one block it covers nothing and the round trip costs him {}. Selling to the band's edge in every block of 6 s: {} blocks, {} cover step(s) of her, rewards {} base to him. In the end: he {:+}, ann {:+}, the pool's members {:+}, the arbitrageur {:+}.",
                spare as f64 / 10_000.0,
                if arbitrageur { "an arbitrageur first in every block" } else { "nobody else trades" },
                p.one_block_cost,
                p.blocks_held,
                p.covers,
                p.rewards,
                p.mal,
                -p.ann_lost,
                p.pool,
                p.arbitrageur
            );
            assert!(p.one_block_cost > 0);
            // With an arbitrageur in every block the push does not pay.
            assert!(
                !arbitrageur || p.mal < 0,
                "the push paid him {} against an arbitrageur",
                p.mal
            );
        }
    }
    let o = own_cover(ADOPTED);
    println!("adv-cover-grief, his own position: one cover step sold {} base, fee {}, penalty {}, reward back to him {}: {} of debt repaid for {} base, against {} base by `payBack` of the same amount. Covering oneself costs `pen - reward` = {} more than nothing, and {} more than `payBack`.", o.sold, o.fee, o.penalty, o.reward, o.repaid, o.spent, o.pay_back_spent, o.penalty - o.reward, o.spent - o.pay_back_spent);
    let d = dust(ADOPTED);
    println!(
        "adv-cover-grief, dust: {} positions of the least debt at their line, an hour's interest outside. A taker's {} ordinary trades carried them: at most {} cover steps and {} transfers an action (the bound: {} steps), {} transfers more than his own in all. The griefers {:+} in all ({:.1} a forced transfer), the taker {:+} (his own fees included).",
        d.positions,
        d.actions,
        d.most_covers,
        d.most_transfers,
        2,
        d.forced,
        d.griefers,
        -d.griefers as f64 / d.forced as f64,
        d.taker
    );
    assert!(d.griefers < 0, "the griefers were paid");
}

// ---------------------------------------------------------------------------
// adv-weakest: a borrow above the weakest; `protect_weakest` off and on; a
// position parked at its line to block borrowing.

#[derive(Debug)]
struct Weakest {
    refused: Option<String>,
    covers: u32,
    ann: i128,
    attacker: i128,
    pool: i128,
    arbitrageur: i128,
    /// R1, the page of "the cover made ahead of a pusher's buy": the maker of the asks; the
    /// fee pot's two balances after less before, at the price outside; ann's position before
    /// (collateral, owed); what the pusher owed after his buy; ann's cover step made ahead
    /// (owed, repaid, sold, fee, penalty).
    asks: i128,
    pot: i128,
    ann_before: (u64, u64),
    pusher_owes: u64,
    ahead: Option<(u64, u64, u64, u64, u64)>,
    unpaid_inside: u64,
    /// I16 (run 5): the steps after which "no default" did not hold, and the first; K6's books.
    defaults: u32,
    first_default: Option<(usize, String)>,
    booked: u64,
}

/// Ann is long at her line with a thousandth to spare. Mal borrows 25%
/// of the quote reserve above her; his second account covers her; then
/// the pool is traded back to the price outside by mal himself (`alone`)
/// or by an arbitrageur. `holder`: the pool's shares are the attacker's.
/// `rounds`: the blocks in which his second account covers (1: the one block of the borrow).
fn weakest(rules: Rules, protect: bool, alone: bool, holder: bool, rounds: u32) -> Weakest {
    weakest_with(rules, protect, alone, holder, rounds, 0)
}

/// `weakest`, with `share_ppm` of the pool's shares moved from the pool's maker to the
/// attacker before anything else (a plain transfer of the share token: the pool is the same).
fn weakest_with(
    rules: Rules,
    protect: bool,
    alone: bool,
    holder: bool,
    rounds: u32,
    share_ppm: u64,
) -> Weakest {
    weakest_world(rules, protect, alone, holder, rounds, share_ppm, true)
}

/// `pusher` false: THE SAME WORLD WITHOUT HIM: mal holds his shares and sends nothing; the
/// ten minutes pass, and the arbitrageur finds nothing to trade back.
fn weakest_world(
    rules: Rules,
    protect: bool,
    alone: bool,
    holder: bool,
    rounds: u32,
    share_ppm: u64,
    pusher: bool,
) -> Weakest {
    // Run 5, the 21:00 decision's point 6 (K1b): under the rules the borrow's own cover of
    // ann comes before its legs, and the world is held to "no default".
    let ahead = !rules.faults.has(Fault::NoCoverAhead);
    let mut w = market(rules, 60_000_000);
    if protect {
        set(&mut w, &|p| p.protect_weakest = true);
    }
    if share_ppm > 0 {
        let token = w.m.markets[&MK].share_token;
        let all = w.m.ledger.balance(&Address::spot("lp"), token);
        let amount = (all as u128 * share_ppm as u128 / 1_000_000) as u64;
        w.ok("mal", Action::Open { token });
        // Out of the maker's row, to the attacker's wallet, into his row.
        for (who, from, to) in [
            ("lp", Address::spot("lp"), Address::wallet("lp")),
            ("lp", Address::wallet("lp"), Address::wallet("mal")),
            ("mal", Address::wallet("mal"), Address::spot("mal")),
        ] {
            w.ok(
                who,
                Action::TokensTransfer {
                    token,
                    from,
                    to,
                    amount,
                },
            );
        }
    }
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", 1_000);
    let worth = |w: &World| {
        let (mal, lp) = (w.worth("mal") + w.worth("mal2"), w.worth("lp"));
        (
            w.worth("ann"),
            if holder { mal + lp } else { mal },
            if holder { 0 } else { lp },
            w.worth("tak"),
        )
    };
    let before = worth(&w);
    let pot = |w: &World| {
        let mk = &w.m.markets[&MK];
        w.value(mk.fx as i128, mk.fy as i128)
    };
    let (asks0, pot0, ann_before) = (w.worth("mm"), pot(&w), w.position("ann"));
    if !pusher {
        w.wait(600);
        w.back_to_outside("tak");
        let after = worth(&w);
        return Weakest {
            refused: None,
            covers: 0,
            ann: after.0 - before.0,
            attacker: after.1 - before.1,
            pool: after.2 - before.2,
            arbitrageur: after.3 - before.3,
            asks: w.worth("mm") - asks0,
            pot: pot(&w) - pot0,
            ann_before,
            pusher_owes: 0,
            ahead: None,
            unpaid_inside: w.worst_inside,
            defaults: w.defaults,
            first_default: None,
            booked: w.booked,
        };
    }
    // (b), the pool alone, asks much of him at this size: 100,000,000 base against 25,000,000 owed.
    w.ok(
        "mal",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 100_000_000,
        },
    );
    let taken = borrow(&mut w, "mal", 25_000_000);
    let first = taken.as_ref().map_or(0, |o| o.more.covers.len() as u32);
    let ann_cover = taken.as_ref().ok().and_then(|o| {
        o.more
            .covers
            .iter()
            .find(|c| c.account == "ann")
            .map(|c| (c.debt, c.raised.min(c.debt), c.sold, c.fee, c.penalty))
    });
    let pusher_owes = owes(&w, "mal");
    let refused = taken.err();
    if protect {
        // (g): the weakest is another account's and was inside before the action.
        assert_eq!(
            refused.as_deref(),
            Some("over the margin limit"),
            "the borrow that puts ann outside was not refused"
        );
    } else {
        assert_eq!(refused, None);
        if ahead {
            assert_eq!(first, 1, "ann was not covered before the borrow above her");
            assert!(inside(&w, "ann"), "the borrow left her outside");
        } else {
            assert!(!inside(&w, "ann"), "the borrow did not reach her");
        }
    }
    let mut covers = first
        + if refused.is_none() {
            w.cover_all("mal2")
        } else {
            0
        };
    // `rounds` over 1: he comes back to cover in each of the next blocks, 600 s apart, before
    // the pool is traded back (what a bound on one block's covers leaves him to do).
    for _ in 1..rounds {
        w.wait(600);
        if !alone {
            // The arbitrageur is there in every block, before the covers.
            w.toward_outside("tak");
        }
        covers += w.cover_all("mal2");
    }
    w.wait(600);
    w.back_to_outside(if alone { "mal" } else { "tak" });
    let after = worth(&w);
    // I8: with everybody inside, covering everything whole leaves nothing unpaid.
    assert_eq!(w.worst_inside, 0, "I8");
    Weakest {
        refused,
        covers,
        ann: after.0 - before.0,
        attacker: after.1 - before.1,
        pool: after.2 - before.2,
        arbitrageur: after.3 - before.3,
        asks: w.worth("mm") - asks0,
        pot: pot(&w) - pot0,
        ann_before,
        pusher_owes,
        ahead: ann_cover,
        unpaid_inside: w.worst_inside,
        defaults: w.defaults,
        first_default: w
            .first_default
            .as_ref()
            .map(|f| (f.0, f.2.chars().take(88).collect())),
        booked: w.booked,
    }
}

#[derive(Debug)]
struct Parked {
    blocked: bool,
    least_blocked: bool,
    hours: u32,
    mal: i128,
}

/// With `protect_weakest` on: mal parks the least debt at its line. Bea's
/// ordinary, well covered borrow is refused while he is inside.
fn parked(rules: Rules) -> Parked {
    let mut w = market(rules, 60_000_000);
    set(&mut w, &|p| p.protect_weakest = true);
    w.long("mal", 20_000, 12_000);
    w.withdraw_to_the_line("mal", 0);
    let mal0 = w.worth("mal");
    w.ok(
        "bea",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 40_000_000,
        },
    );
    let blocked = borrow(&mut w, "bea", 10_000_000).is_err();
    let mut hours = 0;
    // The least borrow there is (the least debt) is refused too.
    w.ok(
        "cyd",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 40_000_000,
        },
    );
    let least_blocked = borrow(&mut w, "cyd", 12_000).is_err();
    while blocked {
        // A refused action changes nothing, the clock step included: somebody's poke books the hour's interest.
        w.wait(HOUR);
        poke(&mut w);
        hours += 1;
        match borrow(&mut w, "bea", 10_000_000) {
            Ok(_) => break,
            Err(text) => assert!(
                hours < 20_000,
                "bea never borrowed: {text}; mal inside {}, owes {}\n{}",
                inside(&w, "mal"),
                owes(&w, "mal"),
                lines(&w.m)
            ),
        }
    }
    Parked {
        blocked,
        least_blocked,
        hours,
        mal: w.worth("mal") - mal0,
    }
}

/// `adv_weakest` with `protect_weakest` off, pinned, a row a case (nobody else trades; an
/// arbitrageur; the attacker holds the pool's shares): under the rules as they stand the steps
/// after which I16 did not hold, the cover steps of ann, K6's books, ann's worth and the
/// attacker's; then ann's and the attacker's under the rules before 21:00 (tenth steps).
/// Run 5, the 21:00 decision's point 6 (K1b): I16 holds at every step; the one cover step of
/// ann is the borrow's own, made before its legs. (Part one, K1b planted off: I16 broken
/// after the borrow's step, ann -3,097,743, the attacker +3,012,405, -16,024, +3,097,742.)
/// The coordinator's 19 Dec 00:10 decision, (b): the cover made ahead pays no reward (9,464
/// base, half of the penalty 18,928, stays in the fee pot): the attacker 2,956,588 alone
/// (2,966,052 while he was paid) and 389,656 beside an arbitrageur (399,120).
type WeakestRow = (u32, u32, u64, i128, i128, i128, i128);
const WEAKEST: [WeakestRow; 3] = [
    (0, 1, 0, -3_051_005, 2_956_588, -3_217_774, 3_131_517),
    (0, 1, 0, -3_051_005, 389_656, -3_217_774, -15_850),
    (0, 1, 0, -3_051_005, 3_051_004, -3_217_774, 3_217_773),
];

/// The promise of point 6 in the world of `weakest`: the borrow above ann is taken, and no
/// step leaves a position that cannot be covered in full; K6 books nothing.
fn weakest_holds(rules: Rules, alone: bool, holder: bool) -> Weakest {
    let r = weakest(rules, false, alone, holder, 1);
    assert_eq!(
        (r.refused.clone(), r.defaults, r.booked),
        (None, 0, 0),
        "{}: {:?}",
        rules.name,
        r.first_default
    );
    r
}

/// Run 5, the coordinator's 19 Dec 00:10 decision ((b): the penalty of a cover made ahead
/// goes whole to the fee pot): `adv_weakest` beside an arbitrageur with the attacker holding
/// 0, 50% and 90% of the pool's shares, pinned: (shares ppm, ann, the attacker with his
/// shares, the pool's other members, the arbitrageur).
const WEAKEST_SHARES: [(u64, i128, i128, i128, i128); 3] = [
    (0, -3_051_005, 389_656, 94_416, 2_566_932),
    (500_000, -3_051_005, 436_864, 47_208, 2_566_932),
    (900_000, -3_051_005, 474_630, 9_441, 2_566_932),
];

fn weakest_shares(rules: Rules) -> Vec<(u64, i128, i128, i128, i128)> {
    [0u64, 500_000, 900_000]
        .into_iter()
        .map(|share| {
            let r = weakest_with(rules, false, false, false, 1, share);
            assert_eq!((r.refused.clone(), r.defaults, r.booked), (None, 0, 0));
            (share, r.ann, r.attacker, r.pool, r.arbitrageur)
        })
        .collect()
}

/// ANN COVERED WITH NOBODY PUSHING (R1, the line the page compares with): the same ann, a
/// thousandth inside her line; nobody borrows above her. Hours pass (their clock steps made
/// with K1 held back) until interest has put her outside; then a keeper's `poke` covers her,
/// the least that takes her back inside, and the arbitrageur trades the pool back. Answers
/// the hours, the interest she was charged over them, her cover step (owed, repaid, sold,
/// fee, penalty) and what the cover cost her (her worth after it and the trade back, less
/// her worth before the keeper's poke).
fn ann_covered_alone(rules: Rules) -> (u32, i128, (u64, u64, u64, u64, u64), i128) {
    let mut w = market(rules, 60_000_000);
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", 1_000);
    let (start, t0) = (w.worth("ann"), w.now);
    until_outside(&mut w, "ann");
    let hours = (w.now - t0) / HOUR;
    let before = w.worth("ann");
    w.wait(600);
    let out = w.ok("kee", Action::Two(Action2::Poke { market: MK }));
    let c = out
        .more
        .covers
        .first()
        .expect("the keeper's poke covers her");
    assert_eq!(c.account, "ann");
    let leg = (c.debt, c.raised.min(c.debt), c.sold, c.fee, c.penalty);
    w.wait(600);
    w.back_to_outside("tak");
    (hours, before - start, leg, w.worth("ann") - before)
}

/// THE COVER MADE AHEAD OF A PUSHER'S BUY (R1; the finding named in CONTRACT-NOTES.md):
/// what the owner's page needs of `adv_weakest_shares`, a row a share of the pool the
/// pusher holds. Printed; and for every other party (the pool's other members, the maker of
/// the asks he buys from, the arbitrageur, the fee pot) its worth with the pusher and in the
/// same world WITHOUT him, pinned to the atom in `adv_weakest_nobody_else_below`.
fn weakest_page(rules: Rules) -> (Vec<String>, Vec<[(i128, i128); 4]>) {
    let alone = ann_covered_alone(rules);
    println!(
        "THE COVER MADE AHEAD OF A PUSHER'S BUY. The pool: {POOL} base and {POOL} quote at 1,000 ppm; 60,000,000 base offered at 1. ANN: long 20,000,000 base bought on credit, a thousandth inside her line. COVERED WITH NOBODY PUSHING: {} hours until interest puts her outside ({} of interest), then a keeper's poke covers her: owed {}, repaid {}, sold {} base, fee {}, penalty {}; that cover costs her {:+}.",
        alone.0, -alone.1, alone.2.0, alone.2.1, alone.2.2, alone.2.3, alone.2.4, alone.3
    );
    let (mut below, mut figures) = (vec![], vec![]);
    for share in [0u64, 500_000, 900_000] {
        let with = weakest_world(rules, false, false, false, 1, share, true);
        let without = weakest_world(rules, false, false, false, 1, share, false);
        figures.push([
            (with.pool, without.pool),
            (with.asks, without.asks),
            (with.arbitrageur, without.arbitrageur),
            (with.pot, without.pot),
        ]);
        // (None under a planted fault that makes no cover ahead: zeros.)
        let a = with.ahead.unwrap_or_default();
        println!(
            "  THE PUSHER HOLDS {}% OF THE POOL'S SHARES. He moved 100,000,000 base into his margin row and bought 25,000,000 base on credit (he owes {} quote). Ann held {} base and owed {} quote. HER COVER, made ahead of his buy: owed {}, repaid {}, sold {} base, fee {}, penalty {} (all of it to the fee pot). ANN {:+} (covered with nobody pushing: {:+}; the pusher's doing: {:+}). The pusher with his shares {:+}; the pool's other members {:+}; the maker of the asks {:+}; the arbitrageur {:+}; the fee pot {:+}. WITHOUT HIM: ann {:+}, the pool's other members {:+}, the maker of the asks {:+}, the arbitrageur {:+}, the fee pot {:+}.",
            share / 10_000, with.pusher_owes, with.ann_before.0, with.ann_before.1,
            a.0, a.1, a.2, a.3, a.4,
            with.ann, alone.3, with.ann - alone.3,
            with.attacker, with.pool, with.asks, with.arbitrageur, with.pot,
            without.ann, without.pool, without.asks, without.arbitrageur, without.pot
        );
        for (who, a, b) in [
            ("the pool's other members", with.pool, without.pool),
            ("the maker of the asks", with.asks, without.asks),
            ("the arbitrageur", with.arbitrageur, without.arbitrageur),
            ("the fee pot", with.pot, without.pot),
        ] {
            if a < b {
                below.push(format!(
                    "{who}, the pusher holding {}%: {a:+} with him, {b:+} without",
                    share / 10_000
                ));
            }
        }
    }
    (below, figures)
}

/// THE COVER MADE AHEAD OF A PUSHER'S BUY: EVERY OTHER PARTY, TO THE ATOM (run 5, the fork
/// after R1; the coordinator's sharpened leftover 2). For the pusher holding 0%, 50% and 90%
/// of the pool's shares: the worth of the pool's other members, of the maker of the asks he
/// buys from, of the arbitrageur and of the fee pot, (in the world with the pusher, in the
/// same world without him).
const THIRD_PARTIES: [[(i128, i128); 4]; 3] = [
    [(94_416, 0), (0, 0), (2_566_932, 0), (94_404, 0)],
    [(47_208, 0), (0, 0), (2_566_932, 0), (94_404, 0)],
    [(9_441, 0), (0, 0), (2_566_932, 0), (94_404, 0)],
];
/// The same with `AheadFromPot` planted (the cover made ahead pays the pusher the pool's
/// whole fee pot of the collateral token): the pot and the pool's other members end 37,859
/// (and their shares of it) lower. They are still ABOVE the world without him.
const THIRD_PARTIES_FROM_POT: [[(i128, i128); 4]; 3] = [
    [(56_557, 0), (0, 0), (2_566_932, 0), (56_545, 0)],
    [(28_278, 0), (0, 0), (2_566_932, 0), (56_545, 0)],
    [(5_655, 0), (0, 0), (2_566_932, 0), (56_545, 0)],
];

/// WHAT IS HELD: the exact figures above; a fault MADE for it, a third party (the fee pot)
/// paying the pusher, turns them (seen red: the second table).
/// WHAT IS NOT SHOWN, and is no longer asserted or printed as a line of the owner's figures:
/// "nobody but ann is below where they would have been without the pusher". In the world
/// without him nothing happens to anybody else (every figure 0), and his push PAYS them (the
/// fee pot gains 94,404). So that sentence only says "none of them ends under 0", and a fault
/// turns it only by taking MORE than a party's whole gain from the push: the fault made for
/// it takes the whole fee pot of the collateral token, 37,859, and the sentence stays true.
/// It cannot tell a third party charged up to its gain from one not charged at all.
#[test]
fn adv_weakest_nobody_else_below() {
    let (_, figures) = weakest_page(ADOPTED);
    println!("THE COVER MADE AHEAD OF A PUSHER'S BUY, EVERY OTHER PARTY (with the pusher, without him), the pusher holding 0%, 50%, 90%: the pool's other members, the maker of the asks, the arbitrageur, the fee pot: {figures:?}");
    assert_eq!(figures, THIRD_PARTIES);
    let planted = Rules {
        name: "ahead from the pot",
        faults: ADOPTED.faults.with(Fault::AheadFromPot),
        ..ADOPTED
    };
    let (below, figures) = weakest_page(planted);
    println!("  planted (AheadFromPot: the pusher is paid the pool's fee pot of the collateral token): {figures:?}; named as below the world without him: {below:?}");
    assert_eq!(figures, THIRD_PARTIES_FROM_POT);
}

/// `share_ppm` of the pool's shares moved from the pool's maker to `who` (a plain transfer
/// of the share token: the pool is the same).
fn give_shares(w: &mut World, who: &str, share_ppm: u64) {
    if share_ppm == 0 {
        return;
    }
    let token = w.m.markets[&MK].share_token;
    let all = w.m.ledger.balance(&Address::spot("lp"), token);
    let amount = (all as u128 * share_ppm as u128 / 1_000_000) as u64;
    w.ok(who, Action::Open { token });
    for (sender, from, to) in [
        ("lp", Address::spot("lp"), Address::wallet("lp")),
        ("lp", Address::wallet("lp"), Address::wallet(who)),
        (who, Address::wallet(who), Address::spot(who)),
    ] {
        w.ok(
            sender,
            Action::TokensTransfer {
                token,
                from,
                to,
                amount,
            },
        );
    }
}

/// What ann's worth moved by in one action, with the cover step of her position in it:
/// (worth after less before, the keeper's, (owed, repaid, sold, fee, penalty, reward)).
type SelfCover = (i128, i128, Option<(u64, u64, u64, u64, u64, u64)>);

/// THE CLOCK'S K1 COVERS THE WEAKEST WHOEVER OWNS IT (R1, the 19 Dec 01:20 decision), THE
/// MEASURE: can anybody gain from covering herself? Ann is long 20,000,000 base bought on
/// credit, at her line to the atom, holding `share_ppm` of the pool's shares; an hour of
/// interest puts her outside. ONE action follows, `who`'s, `act`.
fn self_cover(rules: Rules, share_ppm: u64, who: &str, act: Action) -> SelfCover {
    let mut w = market(rules, 60_000_000);
    give_shares(&mut w, "ann", share_ppm);
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", 0);
    w.wait(HOUR);
    let before = (w.worth("ann"), w.worth("kee"));
    let out = w.ok(who, act);
    let leg = out
        .more
        .covers
        .iter()
        .find(|c| c.account == "ann")
        .map(|c| {
            (
                c.debt,
                c.raised.min(c.debt),
                c.sold,
                c.fee,
                c.penalty,
                c.reward,
            )
        });
    assert!(inside(&w, "ann") || leg.is_none());
    (w.worth("ann") - before.0, w.worth("kee") - before.1, leg)
}

/// The rows of the measure, pinned: for ann holding 0 and 90% of the pool's shares: her own
/// `poke` (the clock covers her: the rule); a keeper's `poke` (the clock covers her, the
/// reward the keeper's); her own `poke` with the clock passing over her (planted, the rule
/// before: the hour's interest and nothing else); her own `payBack` of 1,000,000 under the
/// rule (the clock covers her first) and under the rule before (no cover).
fn self_cover_rows(rules: Rules) -> Vec<(u64, [SelfCover; 5])> {
    let before = Rules {
        name: "clock passes own",
        faults: rules.faults.with(Fault::ClockPassesOwn),
        ..rules
    };
    let poke = || Action::Two(Action2::Poke { market: MK });
    let pay = || {
        Action::Two(Action2::PayBack {
            market: MK,
            amount: 1_000_000,
            worst_price: Ratio {
                quote: 1,
                base: u64::MAX,
            },
        })
    };
    [0u64, 900_000]
        .into_iter()
        .map(|share| {
            (
                share,
                [
                    self_cover(rules, share, "ann", poke()),
                    self_cover(rules, share, "kee", poke()),
                    self_cover(before, share, "ann", poke()),
                    self_cover(rules, share, "ann", pay()),
                    self_cover(before, share, "ann", pay()),
                ],
            )
        })
        .collect()
}

/// THE PROMISE of the measure: covering herself never leaves ann better off than not being
/// covered (her own poke under the rule against the same poke with the clock passing over
/// her), and against a keeper's cover she is better off by exactly the reward (K5 pays the
/// sender, here herself).
fn self_cover_holds(rules: Rules) -> Vec<(u64, [SelfCover; 5])> {
    let rows = self_cover_rows(rules);
    for (share, r) in &rows {
        let (own, keeper, none) = (&r[0], &r[1], &r[2]);
        let leg = own.2.expect("her own poke covers her");
        assert!(none.2.is_none());
        assert!(
            own.0 < none.0,
            "holding {share} ppm of the pool, ann GAINS by covering herself: {own:?} against {none:?}"
        );
        assert_eq!(
            own.0 - keeper.0,
            leg.5 as i128,
            "against a keeper's cover she keeps the reward and nothing else"
        );
        assert_eq!(keeper.1, leg.5 as i128, "the keeper's reward");
    }
    rows
}

#[test]
fn adv_self_cover() {
    let rows = self_cover_holds(ADOPTED);
    for (share, r) in &rows {
        let leg = r[0].2.expect("covered");
        println!(
            "adv-self-cover, ann holds {}% of the pool's shares; an hour's interest has put her outside. HER OWN POKE covers her: owed {}, repaid {}, sold {} base, fee {}, penalty {}, of it the reward {} to her own spot row: her worth {:+}. A KEEPER'S POKE: the same step, the reward the keeper's: ann {:+}, the keeper {:+}. NOT COVERED (planted, the clock passing over her): {:+} (the hour's interest). So covering herself costs her {} against not being covered, and saves her {} (the reward) against a keeper's cover. HER OWN payBack of 1,000,000: under the rule the clock covers her first ({:?}): {:+}; under the rule before, no cover: {:+}.",
            share / 10_000, leg.0, leg.1, leg.2, leg.3, leg.4, leg.5, r[0].0, r[1].0, r[1].1, r[2].0,
            r[2].0 - r[0].0, r[0].0 - r[1].0, r[3].2, r[3].0, r[4].0
        );
    }
    println!("{rows:?}");
    // PLANTED (ClockPassesOwn, the rule before 19 Dec 01:20): her own poke does not cover her.
    assert!(std::panic::catch_unwind(|| self_cover_holds(less(
        "clock passes own",
        Fault::ClockPassesOwn
    )))
    .is_err());
    assert_eq!(
        rows.iter()
            .map(|(share, r)| (*share, [r[0].0, r[1].0, r[2].0, r[3].0, r[4].0], r[0].2))
            .collect::<Vec<_>>(),
        SELF_COVER
    );
}

/// (the pool's shares ann holds in ppm; her worth moved by, under: her own poke, a keeper's
/// poke, her own poke not covered (planted), her own payBack, her own payBack under the rule
/// before; the cover step of her own poke: owed, repaid, sold, fee, penalty, reward).
type SelfCoverPin = (u64, [i128; 5], Option<(u64, u64, u64, u64, u64, u64)>);
const SELF_COVER: [SelfCoverPin; 2] = [
    (
        0,
        [-133, -138, -114, -11_450, -11_228],
        Some((20_020_114, 10_000, 10_002, 11, 10, 5)),
    ),
    (
        900_000,
        [-14, -19, -12, -1_145, -1_123],
        Some((20_020_114, 10_000, 10_002, 11, 10, 5)),
    ),
];

/// SEARCH (R1, measuring only): the same line under planted faults. RUN ON 19 DEC: under each
/// of these fourteen faults and three pairs the line still names nobody (the others still gain
/// by her cover's sale into the pool).
#[test]
#[ignore]
fn adv_weakest_below_search() {
    for f in [
        vec![Fault::CausePastBound],
        vec![Fault::CoverAfterCause],
        vec![Fault::AheadPaysSender],
        vec![Fault::PenaltyToReserve],
        vec![Fault::TakeFeeNotTaken],
        vec![Fault::RewardFromPool],
        vec![Fault::DueNotGrown],
        vec![Fault::TakeBuyRoundsDown],
        vec![Fault::FeeToReserve],
        vec![Fault::NoCoverAhead],
        vec![Fault::SharesAfterDebt],
        vec![Fault::LegIgnoresLent],
        vec![Fault::AheadPaysSender, Fault::RewardFromPool],
        vec![Fault::NoCoverAhead, Fault::RewardFromPool],
        vec![Fault::NoCoverAhead, Fault::CoverNotToInside],
        vec![Fault::PoolSellRoundsUp],
        vec![Fault::PoolBuyRoundsDown],
    ] {
        let rules = Rules {
            name: "search",
            faults: f.iter().fold(ADOPTED.faults, |all, x| all.with(*x)),
            ..ADOPTED
        };
        let got = std::panic::catch_unwind(|| weakest_page(rules));
        println!("below-search {f:?}: {got:?}");
    }
}

#[test]
fn adv_weakest_shares() {
    let got = weakest_shares(ADOPTED);
    for (share, ann, attacker, pool, arbitrageur) in &got {
        println!(
            "adv-weakest-shares, the attacker holds {}% of the pool's shares, an arbitrageur trades the pool back: ann {:+}, the attacker {:+}, the pool's other members {:+}, the arbitrageur {:+}; the attacker ends {} the arbitrageur.",
            share / 10_000,
            ann,
            attacker,
            pool,
            arbitrageur,
            if attacker > arbitrageur { "ABOVE" } else { "not above" }
        );
    }
    println!("{got:?}");
    assert_eq!(got, WEAKEST_SHARES, "adv-weakest-shares");
}

#[test]
fn adv_weakest() {
    let mut got = vec![];
    for (protect, alone, holder) in [
        (false, true, false),
        (false, false, false),
        (false, true, true),
        (true, true, false),
    ] {
        let r = if protect {
            weakest(ADOPTED, protect, alone, holder, 1)
        } else {
            weakest_holds(ADOPTED, alone, holder)
        };
        if protect {
            // (g) on: the borrow is refused, and the world was held to "no default".
            assert_eq!((r.defaults, r.booked), (0, 0));
        } else {
            // (g) off: the borrow above her is taken; K1b covers ann FIRST, at the prices
            // before mal's legs, and the world is held to "no default" (it panics otherwise).
            assert_eq!((r.defaults, r.booked), (0, 0));
            let was = weakest(before_2100(), protect, alone, holder, 1);
            // K1b planted off alone (the rules of part one): the step leaves ann a position
            // that cannot be covered in full: mal's 25,025,000 is counted before hers.
            let off = weakest(
                Rules {
                    name: "no cover ahead ",
                    faults: Faults::one(Fault::NoCoverAhead),
                    ..ADOPTED
                },
                protect,
                alone,
                holder,
                1,
            );
            let first = off.first_default.clone().expect("I16 broken without K1b");
            assert_eq!((off.defaults, off.covers, off.ann), (1, 1, -3_097_743));
            println!(
                "adv-weakest, protect_weakest off: under the rules I16 holds at every step, {} cover step(s) of ann, ann {:+}, the attacker {:+}. K1b planted off: I16 broken after {} step(s), first at step {}: {}; ann {:+}. Before 21:00 (tenth steps): {} cover steps, ann {:+}, the attacker {:+}.",
                r.covers, r.ann, r.attacker, off.defaults, first.0, first.1, off.ann, was.covers, was.ann, was.attacker
            );
            assert!(
                first.1.starts_with("I16, no default: ann owes 20020000 of token 1 of market 1 with collateral 33113900"),
                "{first:?}"
            );
            got.push((
                r.defaults,
                r.covers,
                r.booked,
                r.ann,
                r.attacker,
                was.ann,
                was.attacker,
            ));
        }
        println!(
            "adv-weakest, protect_weakest {}, {}{}: the borrow of 25,000,000 above ann is {}; {} cover steps of her; ann {:+}, the attacker {:+}, the pool's other members {:+}, the arbitrageur {:+}; unpaid with everybody inside: {}.",
            if protect { "on" } else { "off" },
            if alone { "nobody else trades" } else { "an arbitrageur" },
            if holder { ", the attacker holds the pool's shares" } else { "" },
            r.refused.as_deref().map_or("accepted".to_string(), |t| format!("refused `{t}`")),
            r.covers,
            r.ann,
            r.attacker,
            r.pool,
            r.arbitrageur,
            r.unpaid_inside
        );
    }
    println!("{got:?}");
    assert_eq!(got, WEAKEST);
    let p = parked(ADOPTED);
    println!(
        "adv-weakest, protect_weakest on, a position of the least debt (12,012 quote) parked at its line: a well covered borrow of 10,000,000 by another account is {}, and so is a borrow of the least debt ({}); with a poke an hour the first is accepted {} hours later, when interest has put the parked position outside (the borrow's own K1 then covers it); the parker {:+}.",
        if p.blocked { "refused" } else { "accepted" },
        if p.least_blocked { "refused" } else { "accepted" },
        p.hours,
        p.mal
    );
    assert!(p.blocked && p.least_blocked);
}

// ---------------------------------------------------------------------------
// adv-drain: borrow the most, then leave the pool.

#[derive(Debug)]
struct Drain {
    most_borrow: u64,
    sd: u64,
    reserve: u64,
    days: u32,
    reserve_after: u64,
    sd_after: u64,
    least_room_ppm: u64,
    covers: u32,
    /// The founder's wait (R1): waits that ended and the longest, in seconds; those still
    /// waiting when the slices stopped (how many, the longest so far).
    waits: (u32, u32),
    still: (u32, u32),
    lp_shares_left_ppm: u64,
    attackers: i128,
    ann: i128,
    keeper: i128,
    arbitrageur: i128,
    unpaid: u64,
    booked: u64,
}

fn drain(rules: Rules, days: u32, arbitrageur: bool) -> Drain {
    let mut w = market(rules, 80_000_000);
    w.quick = true;
    // Ann: an honest long, a tenth of the reserve, with collateral twice her line.
    w.long("ann", 40_000_000, 10_000_000);
    // Mal borrows the most the rules let him (a copy answers each try).
    w.ok(
        "mal",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 400_000_000,
        },
    );
    let (mut lo, mut hi) = (0u64, 70_000_000u64);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if w.m
            .step(
                w.now,
                "mal",
                &Action::Take {
                    market: MK,
                    mode: 1,
                    side: BUY,
                    amount: mid,
                    worst_price: px(1025),
                    at_least: mid,
                },
            )
            .is_ok()
        {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    borrow(&mut w, "mal", lo).expect("the most");
    let figures = |w: &World| (w.m.s2.markets[&MK].debt[1].sd, w.m.markets[&MK].y);
    let (sd, reserve) = figures(&w);
    // M4 (d): the debt limit, half the reserve.
    assert!(
        sd as u128 * 2 <= reserve as u128,
        "SD {sd} is over half of R {reserve}"
    );
    let worth = |w: &World| {
        (
            w.worth("lp") + w.worth("mal"),
            w.worth("ann"),
            w.worth("kee"),
            w.worth("tak"),
        )
    };
    let before = worth(&w);
    // The pool's founder asks for all his shares and the queue pays him by its rate; a poke every
    // 600 s (the queue's gap cap) so that no slice is lost, a keeper's cover with each.
    let share = w.m.markets[&MK].share_token;
    let shares = w.m.ledger.balance(&Address::spot("lp"), share);
    w.ok(
        "lp",
        Action::ExitPool {
            market: MK,
            shares,
            at_least: Pair::default(),
        },
    );
    let (mut least_room_ppm, mut covers) = (u64::MAX, 0);
    for _ in 0..days * (DAY / 600) {
        w.wait(600);
        poke(&mut w);
        if let Ok(out) = cover(&mut w, "kee", 8) {
            covers += out.more.covers.len() as u32;
        }
        if arbitrageur {
            w.toward_outside("tak");
        }
        let (sd, r) = figures(&w);
        // `R >= SD`: the queue never pays out what is lent.
        assert!(r >= sd, "the reserve {r} is under what is lent {sd}");
        if sd > 0 {
            least_room_ppm = least_room_ppm.min((r - sd) as u128 as u64 * 1_000_000 / r);
        }
    }
    let (waits, still) = ((w.leavers.ended, w.leavers.worst), w.leavers.still(w.now));
    let _ = w.act("lp", Action::Two(Action2::ClaimExit { market: MK }));
    let _ = w.act("lp", Action::Two(Action2::CancelExit { market: MK }));
    let left = w.m.ledger.balance(&Address::spot("lp"), share);
    w.back_to_outside(if arbitrageur { "tak" } else { "lp" });
    let after = worth(&w);
    let (sd_after, reserve_after) = figures(&w);
    let unpaid = w.short();
    Drain {
        most_borrow: lo,
        sd,
        reserve,
        days,
        reserve_after,
        sd_after,
        least_room_ppm,
        covers,
        waits,
        still,
        lp_shares_left_ppm: left as u128 as u64 * 1_000_000 / shares,
        attackers: after.0 - before.0,
        ann: after.1 - before.1,
        keeper: after.2 - before.2,
        arbitrageur: after.3 - before.3,
        unpaid,
        booked: w.booked,
    }
}

#[test]
fn adv_drain() {
    for arbitrageur in [false, true] {
        let d = drain(ADOPTED, 20, arbitrageur);
        if !arbitrageur {
            println!("adv-drain: with ann owing 10% of the quote reserve, the most mal can borrow is {} base's price: SD {} of R {} (the limit is half).", d.most_borrow, d.sd, d.reserve);
        }
        println!(
            "adv-drain, {}: the founder asks for all his shares. {} days of slices later: R {} against SD {} (the least room between them on the way: {:.1}% of R); {} cover steps were made on the way; he still holds {:.1}% of his shares (cancelled back). The founder and mal together {:+}, ann {:+}, the keeper {:+}, the arbitrageur {:+}; K6 booked {}; unpaid if all were covered whole now: {}.",
            if arbitrageur { "an arbitrageur after every cover" } else { "nobody else trades" },
            d.days,
            d.reserve_after,
            d.sd_after,
            d.least_room_ppm as f64 / 10_000.0,
            d.covers,
            d.lp_shares_left_ppm as f64 / 10_000.0,
            d.attackers,
            d.ann,
            d.keeper,
            d.arbitrageur,
            d.booked,
            d.unpaid
        );
        println!(
            "THE LEAVER'S WAIT, adv-drain, {}: the founder's request for every share, {} days of slices (a poke every 600 s): waits ended {}, the longest {} s; still waiting when the slices stop: {} (the longest so far {} s)",
            if arbitrageur { "an arbitrageur after every cover" } else { "nobody else trades" },
            d.days, d.waits.0, d.waits.1, d.still.0, d.still.1
        );
        assert_eq!(d.booked, 0);
    }
}

// ---------------------------------------------------------------------------
// adv-clock: a push in the last action of every block and a trade back in
// the next; long gaps then one action.

#[derive(Debug)]
struct Clock {
    dragged_ppm: i64,
    mal: i128,
    arbitrageur: i128,
    pool: i128,
}

fn average(w: &World) -> f64 {
    let mk = &w.m.markets[&MK];
    let r = w.m.s2.reference_reserves(MK, mk.x, mk.y);
    r[1] as f64 / r[0] as f64
}

/// `blocks` blocks `gap` seconds apart. The last action of each is mal's
/// sale to the band's edge. In the next block, first of all, either mal
/// buys back what he sold (`arbitrageur` false: nobody else trades) or an
/// arbitrageur trades the pool to the price outside.
fn clock(rules: Rules, gap: u32, blocks: u32, arbitrageur: bool) -> Clock {
    let mut w = market(rules, 0);
    let (mal0, tak0, lp0) = (w.worth("mal"), w.worth("tak"), w.worth("lp"));
    let start = average(&w);
    let mut sold = 0;
    for _ in 0..blocks {
        if arbitrageur {
            w.toward_outside("tak");
        } else if sold > 0 {
            w.buy("mal", sold);
        }
        let (s, _, stopped) = w.sell("mal", POOL);
        // I14: the band ends his push.
        assert_eq!(stopped, 3, "the band did not end the push");
        sold = s;
        w.wait(gap);
    }
    poke(&mut w);
    let dragged_ppm = ((average(&w) / start - 1.0) * 1e6) as i64;
    // He unwinds (nobody else trades), or the arbitrageur does.
    w.back_to_outside(if arbitrageur { "tak" } else { "mal" });
    Clock {
        dragged_ppm,
        mal: w.worth("mal") - mal0,
        arbitrageur: w.worth("tak") - tak0,
        pool: w.worth("lp") - lp0,
    }
}

#[test]
fn adv_clock() {
    for (gap, blocks) in [(6u32, 100u32), (60, 10), (600, 3), (3_600, 3)] {
        for arbitrageur in [false, true] {
            let c = clock(ADOPTED, gap, blocks, arbitrageur);
            let percent = -c.dragged_ppm as f64 / 10_000.0;
            println!(
                "adv-clock: {blocks} blocks {gap} s apart, {}: the average was dragged {:.2}% down; he {:+} ({:.0} a percent), the arbitrageur {:+}, the pool's members {:+}.",
                if arbitrageur { "an arbitrageur first in each block" } else { "nobody else trades" },
                percent,
                c.mal,
                -c.mal as f64 / percent.max(0.0001),
                c.arbitrageur,
                c.pool
            );
            assert!(c.mal < 0, "dragging the average paid him");
        }
    }
}

// ---------------------------------------------------------------------------
// adv-backlog: many borrowers, a fall of the price outside, covers by K1
// alone and with a keeper. And the walk: a seller at the band's edge in
// every block.

#[derive(Debug, Clone, Copy, PartialEq)]
enum Driver {
    /// The price outside falls by `ppm` over `over` seconds; an arbitrageur trades the pool toward it in every block.
    Fall { ppm: u64, over: u32 },
    /// Mal sells to the band's edge in every block, `blocks` times. Nobody else trades, or an
    /// arbitrageur, first in every block, trades the pool to the price outside.
    Walk { blocks: u32, arbitrageur: bool },
}

#[derive(Debug, Default)]
struct Backlog {
    borrowers: u32,
    owed: u64,
    covers: u32,
    backlog_most: u32,
    /// The longest any position stood outside its line, seconds.
    oldest: u32,
    /// Of the walker's sales, those ended before their first leg (since run 5, K1a: somebody
    /// was outside after K1).
    ended: u32,
    first_loss_at: Option<u32>,
    booked: u64,
    lost: u64,
    unpaid_worst: u64,
    /// In the end: what covering everything whole would leave unpaid, the positions still
    /// outside their line, and the blocks of 600 s it took after the driver was done (only
    /// under a bound on covers does anything wait that long).
    unpaid_end: u64,
    outside_end: u32,
    settled_after: u32,
    borrowers_worth: i128,
    pool: i128,
    driver: i128,
    keeper: i128,
    arbitrageur: i128,
    /// C4's bound (run 5, 22:30, B): the clock steps that charged less than was due, and the
    /// interest not charged.
    cut: u32,
    forgone: u64,
    /// I16: the steps after which "no default" did not hold, and the first (step, time, text).
    defaults: u32,
    first_default: Option<(usize, u32, String)>,
}

fn backlog(
    rules: Rules,
    tweak: &dyn Fn(&mut MarginParams),
    n: u32,
    total_owed: u64,
    driver: Driver,
    gap: u32,
    keeper: bool,
) -> Backlog {
    let mut w = market(rules, total_owed + 1_000_000);
    w.quick = true;
    set(&mut w, tweak);
    let names: Vec<String> = (0..n).map(|i| format!("b{i:03}")).collect();
    for who in &names {
        for token in [BASE, QUOTE] {
            w.m.ledger
                .fund(&Address::spot(who), token, RICH, terms::SPOT);
            w.ok(who, Action::Two(Action2::OpenMargin { market: MK, token }));
        }
    }
    let each = total_owed / n as u64;
    for who in &names {
        w.long(who, 3 * each, each);
    }
    // Each at its line with 0% to 15% more collateral than it asks, evenly spread (one alone: at the line).
    for (i, who) in names.iter().enumerate() {
        w.withdraw_to_the_line(who, i as u64 * 150_000 / n as u64);
    }
    let all = |w: &World, who: &[String]| who.iter().map(|x| w.worth(x)).sum::<i128>();
    let who_drives = if matches!(driver, Driver::Walk { .. }) {
        "mal"
    } else {
        "tak"
    };
    // Worth is counted at the price outside as it is in the END, before and after: what the fall
    // itself takes from a holder of base is in neither figure.
    let first = w.outside;
    if let Driver::Fall { ppm, .. } = driver {
        w.outside = (
            (POOL as i128) * (1_000_000 - ppm as i128),
            (POOL as i128) * 1_000_000,
        );
    }
    let before = (
        all(&w, &names),
        w.worth("lp"),
        w.worth(who_drives),
        w.worth("kee"),
    );
    w.outside = first;
    let start = w.now;
    let mut since: Vec<Option<u32>> = vec![None; names.len()];
    let mut r = Backlog {
        borrowers: n,
        owed: w.m.s2.markets[&MK].debt[1].sd,
        ..Backlog::default()
    };
    let blocks = match driver {
        Driver::Fall { over, .. } => 2 * over / gap,
        Driver::Walk { blocks, .. } => blocks,
    };
    let arb0 = w.worth("tak");
    for b in 0..blocks {
        w.wait(gap);
        match driver {
            Driver::Fall { ppm, over } => {
                let t = (w.now - start).min(over) as i128;
                w.outside = (
                    (POOL as i128) * (1_000_000 * over as i128 - ppm as i128 * t),
                    (POOL as i128) * 1_000_000 * over as i128,
                );
                w.toward_outside("tak");
            }
            Driver::Walk { arbitrageur, .. } => {
                if arbitrageur {
                    w.toward_outside("tak");
                }
                let sold = w.sell("mal", POOL);
                r.ended += (sold.2 == 2 && sold.0 == 0) as u32;
                if sold.2 == 9 && rules.worst != CoverWorst::Off {
                    // Under a bound on covers (run 4's candidate) K1's covers can leave his own
                    // sale no room: it is refused and the covers go with it. He covers instead.
                    let _ = cover(&mut w, "mal", 8);
                }
            }
        }
        if std::env::var("ADV_TRACE").is_ok() {
            trace(&w, &names, &format!("block {b}"));
        }
        if keeper {
            let _ = cover(&mut w, "kee", 8);
        }
        if r.first_loss_at.is_none() && w.booked > 0 {
            r.first_loss_at = Some(w.now - start);
        }
        let mut outside = 0;
        for (i, who) in names.iter().enumerate() {
            if inside(&w, who) {
                since[i] = None;
            } else {
                outside += 1;
                let from = *since[i].get_or_insert(w.now);
                r.oldest = r.oldest.max(w.now - from);
            }
        }
        r.backlog_most = r.backlog_most.max(outside);
        if b % 10 == 9 || b + 1 == blocks {
            r.unpaid_worst = r.unpaid_worst.max(w.short());
        }
    }
    // After it: a keeper covers what is left, and the pool is traded to the price outside.
    w.cover_all("len1");
    if std::env::var("ADV_TRACE").is_ok() {
        trace(&w, &names, "the keeper's covers after it");
    }
    w.wait(600);
    w.back_to_outside(
        if matches!(
            driver,
            Driver::Walk {
                arbitrageur: true,
                ..
            }
        ) {
            "tak"
        } else {
            who_drives
        },
    );
    if std::env::var("ADV_TRACE").is_ok() {
        trace(&w, &names, "traded back to the price outside");
    }
    w.cover_all("len1");
    if std::env::var("ADV_TRACE").is_ok() {
        trace(&w, &names, "the keeper's last covers");
    }
    if rules.worst != CoverWorst::Off {
        // Run 4's candidate bounds a block's covers: what waits is covered in later blocks, a
        // trade toward the price outside and a keeper's covers in each, 200 blocks at most.
        let trader = if matches!(
            driver,
            Driver::Walk {
                arbitrageur: false,
                ..
            }
        ) {
            "mal"
        } else {
            "tak"
        };
        while r.settled_after < 200 && !weakest_inside(&w) {
            w.wait(600);
            // (A poke: the clock step of the block stands also when the trade and the cover
            // after it are refused; without one the average is never brought up to date.)
            poke(&mut w);
            w.toward_outside(trader);
            w.cover_all("len1");
            r.settled_after += 1;
        }
    }
    // (A position behind the weakest can read outside by an atom of its own debt while the
    // weakest is inside, M3's run 2 line: no cover looks at it, and it is not counted here.)
    r.outside_end = if weakest_inside(&w) {
        0
    } else {
        names.iter().filter(|who| !inside(&w, who)).count() as u32
    };
    r.unpaid_end = w.short();
    r.arbitrageur = if who_drives == "tak" {
        0
    } else {
        w.worth("tak") - arb0
    };
    r.covers = w.covers;
    r.booked = w.booked;
    r.lost = w.m.s2.markets[&MK].debt[1].lost;
    r.defaults = w.defaults;
    r.cut = w.bound;
    r.forgone = w.forgone;
    r.first_default = w.first_default.clone();
    r.borrowers_worth = all(&w, &names) - before.0;
    r.pool = w.worth("lp") - before.1;
    r.driver = w.worth(who_drives) - before.2;
    r.keeper = w.worth("kee") - before.3;
    r
}

fn as_written(_: &mut MarginParams) {}

/// `ADV_TRACE=1`: where a run of `backlog` stands (the pool's price and the average in ppm of
/// the first price, covers so far, positions outside, what they owe and hold between them).
fn trace(w: &World, names: &[String], at: &str) {
    let mk = &w.m.markets[&MK];
    let price = mk.y as u128 * 1_000_000 / mk.x as u128;
    let [rb, rq] = clock::ref_reserves(mk.x, mk.y, w.m.s2.markets[&MK].slow);
    let (mut owed, mut held, mut outside) = (0u64, 0u64, 0);
    for who in names {
        let p = w.position(who);
        held += p.0;
        owed += p.1;
        outside += !inside(w, who) as u32;
    }
    println!(
        "    {at}: t {} | pool {price} | average {} | price outside {} | covers {} | outside {outside} | owed {owed} | base held {held} | K6 {}",
        w.now,
        rq as u128 * 1_000_000 / rb as u128,
        w.outside.0 * 1_000_000 / w.outside.1,
        w.covers,
        w.booked
    );
}

fn line_of(name: &str, r: &Backlog) -> String {
    format!(
        "{name}: {} cover steps; most outside at once {} of {}; longest outside {} s; first loss {}; K6 booked {} ({:.2}% of what was owed), LOST {}; worst unpaid on the way {}; borrowers {:+}, pool {:+}, who moved the price {:+}, keeper {:+}, arbitrageur {:+}",
        r.covers,
        r.backlog_most,
        r.borrowers,
        r.oldest,
        r.first_loss_at.map_or(if r.booked > 0 { "after the last block".to_string() } else { "never".to_string() }, |t| format!("{t} s in")),
        r.booked,
        r.booked as f64 * 100.0 / r.owed as f64,
        r.lost,
        r.unpaid_worst,
        r.borrowers_worth,
        r.pool,
        r.driver,
        r.keeper,
        r.arbitrageur
    )
}

#[test]
fn adv_backlog() {
    let fall = Driver::Fall {
        ppm: 300_000,
        over: 1_980,
    };
    println!("adv-backlog: 60 longs owing 40,000,000 quote between them (40% of the reserve), each 0% to 15% over its line; the price outside falls 30% in 33 minutes; an arbitrageur trades in every block of 6 s.");
    let k1 = backlog(ADOPTED, &as_written, 60, 40_000_000, fall, 6, false);
    println!("{}", line_of("  covers by K1 alone (2 an action)", &k1));
    let kept = backlog(ADOPTED, &as_written, 60, 40_000_000, fall, 6, true);
    println!("{}", line_of("  with one keeper (8 more a block)", &kept));
    for (name, gap) in [
        ("  K1 alone, blocks of 60 s", 60u32),
        ("  K1 alone, blocks of 600 s", 600),
    ] {
        println!(
            "{}",
            line_of(
                name,
                &backlog(ADOPTED, &as_written, 60, 40_000_000, fall, gap, false)
            )
        );
    }
    // The keeper never makes it worse.
    assert!(
        kept.booked <= k1.booked,
        "the keeper raised the loss: {} against {}",
        kept.booked,
        k1.booked
    );
    assert!(kept.oldest <= k1.oldest);
}

/// The walk under the rules as they are: `n` longs owing `owed` between them,
/// mal at the band's edge in each of 12 blocks `gap` seconds apart, nobody
/// else trading. With the default band (2.5% a block) K6 books nothing.
fn walk_as_written(rules: Rules, n: u32, owed: u64, gap: u32) -> Backlog {
    let r = backlog(
        rules,
        &as_written,
        n,
        owed,
        Driver::Walk {
            blocks: 12,
            arbitrageur: false,
        },
        gap,
        false,
    );
    assert_eq!(r.booked, 0, "the walk left a loss: {r:?}");
    r
}

/// (Run 5: on `run4()`, the rules of its time; its candidates are a cover step's size and a
/// band of 5% at the default margin, both closed by the 21:00 decisions. The nine settings
/// under the rules as they stand: `adv_no_default_walk`.)
/// The residual of run 3's K2a tables, measured: positions with no lend
/// level in reach while a seller walks the pool to the band's edge in
/// every block. As written, and under each candidate.
#[test]
fn adv_walk_residual() {
    type Tweak = (&'static str, fn(&mut MarginParams));
    let candidates: [Tweak; 4] = [
        (
            "as written (2 covers an action, steps of 10%, band 2.5%)",
            as_written,
        ),
        ("covers_per_action 8", |p| p.covers_per_action = 8),
        (
            "band 5% (speed_ppm 50,000, the default before run 4)",
            |p| p.speed_ppm = 50_000,
        ),
        ("maintenance margin 1.10", |p| {
            p.maintenance_margin_ppm = 1_100_000
        }),
    ];
    for (n, owed) in [(1u32, 10_000_000u64), (1, 40_000_000), (20, 40_000_000)] {
        for gap in [6u32, 60, 600] {
            println!("adv-walk: {n} long(s) owing {owed} quote, at the line (spread to 15% over it when several); mal sells to the band's edge in each of 12 blocks {gap} s apart; nobody else trades until he buys the pool back.");
            for (i, (name, tweak)) in candidates.into_iter().enumerate() {
                let r = if i == 0 {
                    // The rules as they are: K6 books nothing in the end (asserted).
                    walk_as_written(run4(), n, owed, gap)
                } else {
                    backlog(
                        run4(),
                        &tweak,
                        n,
                        owed,
                        Driver::Walk {
                            blocks: 12,
                            arbitrageur: false,
                        },
                        gap,
                        false,
                    )
                };
                println!("{}", line_of(&format!("  {name}"), &r));
            }
            let kept = backlog(
                run4(),
                &as_written,
                n,
                owed,
                Driver::Walk {
                    blocks: 12,
                    arbitrageur: false,
                },
                gap,
                true,
            );
            println!("{}", line_of("  as written, with one keeper", &kept));
            let arbed = backlog(
                run4(),
                &as_written,
                n,
                owed,
                Driver::Walk {
                    blocks: 12,
                    arbitrageur: true,
                },
                gap,
                false,
            );
            println!(
                "{}",
                line_of("  as written, an arbitrageur first in every block", &arbed)
            );
            // Against an arbitrageur the walk does not pay, and the pool books no loss.
            assert!(arbed.driver < 0 && arbed.booked == 0, "{arbed:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Run 4's candidate, MEASURED, NOT ADOPTED: "a cover step has a worst price". The model's
// switch `s2.cover_worst`; the contract is `Off`.

const SHAPES: [(&str, CoverWorst); 4] = [
    ("as written                ", CoverWorst::Off),
    ("edge, carried average     ", CoverWorst::Edge),
    ("edge, opening average     ", CoverWorst::Opening),
    ("like a trade, no carry    ", CoverWorst::Plain),
];

// A2c 2026-12-18 (run 5): the tables of this candidate, and `adv_walk_residual` before them,
// were measured on tenth steps and legs that went on; the 21:00 decisions closed both. They
// stand on `run4()` (the rules of their time, planted), pinned as they were.
fn shaped(shape: CoverWorst) -> Rules {
    Rules {
        worst: shape,
        ..run4()
    }
}

fn line_worst(name: &str, r: &Backlog) -> String {
    format!(
        "{name}: {:>4} cover steps; most outside at once {:>2} of {}; longest outside {:>5} s; worst unpaid on the way {:>9}; K6 booked {:>9}; in the end unpaid {:>9}, outside {:>2} ({:>3} more blocks); borrowers {:>+10}, pool {:>+10}, who moved the price {:>+10}, keeper {:>+8}",
        r.covers,
        r.backlog_most,
        r.borrowers,
        r.oldest,
        r.unpaid_worst,
        r.booked,
        r.unpaid_end,
        r.outside_end,
        r.settled_after,
        r.borrowers_worth,
        r.pool,
        r.driver,
        r.keeper
    )
}

/// The property of the shape "edge, opening average": ann is put outside her line by a large
/// borrow above her (adv-weakest); in a later block a keeper covers 8 steps. No pool leg of a
/// cover ends beyond the band's edge from the average the block opened with.
fn cover_legs_keep_the_opening_edge(rules: Rules) {
    let mut w = market(rules, 60_000_000);
    w.long("ann", 40_000_000, 20_000_000);
    w.withdraw_to_the_line("ann", 1_000);
    w.ok(
        "mal",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 100_000_000,
        },
    );
    borrow(&mut w, "mal", 25_000_000).expect("the borrow");
    assert!(!inside(&w, "ann"));
    w.wait(6);
    poke(&mut w);
    let opening = w.m.s2.markets[&MK].slow;
    let speed = params(&w).speed_ppm;
    let mut legs = 0;
    for _ in 0..2 {
        let Ok(out) = cover(&mut w, "kee", 8) else {
            break;
        };
        for leg in out.more.pool_legs.iter().filter(|l| l.cover) {
            let ((x, y), (x1, y1)) = (leg.before, leg.after);
            let band = clock::Band {
                rr: Some(clock::ref_reserves(x, y, opening)),
                speed,
                sd: [0, 0],
            };
            assert!(
                band.sell(x, y, x1 - x, y - y1),
                "a cover's leg ended beyond the edge: {leg:?}"
            );
            legs += 1;
        }
    }
    assert!(legs > 0, "no cover sold to the pool");
}

/// What the report pins of a run: (K6 booked, worst unpaid on the way, unpaid in the end,
/// positions outside in the end, the borrowers' gain).
type Pin = (u64, u64, u64, u32, i128);

fn pin(r: &Backlog) -> Pin {
    (
        r.booked,
        r.unpaid_worst,
        r.unpaid_end,
        r.outside_end,
        r.borrowers_worth,
    )
}

#[test]
fn adv_cover_worst_price() {
    cover_legs_keep_the_opening_edge(shaped(CoverWorst::Opening));
    cover_legs_keep_the_opening_edge(shaped(CoverWorst::Plain));
    let walk = Driver::Walk {
        blocks: 12,
        arbitrageur: false,
    };
    let mut walks: Vec<Pin> = vec![];
    for (n, owed) in [(1u32, 10_000_000u64), (1, 40_000_000), (20, 40_000_000)] {
        for gap in [6u32, 60, 600] {
            println!("cover-worst, the walk: {n} long(s) owing {owed} quote; mal sells to the band's edge in each of 12 blocks {gap} s apart; nobody else trades until he buys the pool back.");
            for (name, shape) in SHAPES {
                let r = backlog(shaped(shape), &as_written, n, owed, walk, gap, false);
                println!("{}", line_worst(&format!("  {name}"), &r));
                walks.push(pin(&r));
            }
        }
    }
    let mut weak = vec![];
    for (alone, holder, rounds) in [
        (true, false, 1u32),
        (false, false, 1),
        (true, true, 1),
        (true, false, 12),
        (false, false, 12),
    ] {
        println!(
            "cover-worst, adv-weakest (protect_weakest off): mal borrows 25,000,000 above ann; his second account covers her in {}; {}.",
            if rounds == 1 { "the block of the borrow".to_string() } else { format!("each of {rounds} blocks 600 s apart") },
            if !alone && rounds > 1 { "an arbitrageur trades the pool toward the price outside in every block" } else if !alone { "then an arbitrageur trades the pool back" } else if holder { "then he, who holds the pool's shares, trades the pool back" } else { "then he trades the pool back" }
        );
        for (name, shape) in SHAPES {
            let r = weakest(shaped(shape), false, alone, holder, rounds);
            println!(
                "  {name}: {:>3} cover steps of her; ann {:>+10}, the attacker {:>+10}, the pool's other members {:>+10}, the arbitrageur {:>+10}",
                r.covers, r.ann, r.attacker, r.pool, r.arbitrageur
            );
            weak.push((r.covers, r.ann, r.attacker));
        }
    }
    let mut drains = vec![];
    for arbitrageur in [false, true] {
        println!(
            "cover-worst, adv-drain: mal borrows the most, the founder asks for all his shares, 20 days of slices, a keeper's cover every 600 s; {}.",
            if arbitrageur { "an arbitrageur after every cover" } else { "nobody else trades" }
        );
        for (name, shape) in SHAPES {
            let d = drain(shaped(shape), 20, arbitrageur);
            println!(
                "  {name}: R {} against SD {} (least room {:.1}% of R); {:>3} cover steps; the founder and mal {:>+11}, ann {:>+11}, the keeper {:>+8}, the arbitrageur {:>+10}; K6 booked {}; unpaid if all were covered whole now {}",
                d.reserve_after,
                d.sd_after,
                d.least_room_ppm as f64 / 10_000.0,
                d.covers,
                d.attackers,
                d.ann,
                d.keeper,
                d.arbitrageur,
                d.booked,
                d.unpaid
            );
            drains.push((d.covers, d.booked, d.unpaid, d.attackers, d.ann));
        }
    }
    println!("walks {walks:?}\nweak {weak:?}\ndrains {drains:?}");
    // Pinned: a change of the rules or of a shape moves these figures. (The first of every four
    // is the contract; the other three are the model's switch, which is not the contract.)
    assert_eq!(walks, WORST_WALKS, "the nine walks");
    assert_eq!(weak, WORST_WEAKEST, "adv-weakest");
    assert_eq!(drains, WORST_DRAINS, "adv-drain");
    // K6 books nothing in any walk under any shape.
    assert!(walks.iter().all(|w| w.0 == 0));
}

/// `adv_cover_worst_price`: the nine walks (1 long owing 10,000,000; 1 owing 40,000,000; 20
/// owing 40,000,000; blocks 6, 60, 600 s apart), each under the four shapes of `SHAPES`.
const WORST_WALKS: [Pin; 36] = [
    (0, 0, 0, 0, -38_275),
    (0, 0, 0, 0, -83_317),
    (0, 0, 0, 0, -36_935),
    (0, 0, 0, 0, -32_701),
    (0, 0, 0, 0, -196_340),
    (0, 0, 0, 0, -149_375),
    (0, 0, 0, 0, -140_788),
    (0, 0, 0, 0, -77_544),
    (0, 0, 0, 0, -1_484_143),
    (0, 0, 0, 0, -1_474_300),
    (0, 0, 0, 0, -1_473_840),
    (0, 0, 0, 0, -499_277),
    (0, 0, 0, 0, -285_001),
    (0, 0, 0, 0, -91_666),
    (0, 0, 0, 0, -37_003),
    (0, 0, 0, 0, -33_470),
    (0, 0, 0, 0, -175_672),
    (0, 0, 0, 0, -341_358),
    (0, 0, 0, 0, -156_782),
    (0, 0, 0, 0, -68_297),
    (0, 0, 0, 0, -5_366_573),
    (0, 0, 0, 0, -5_698_390),
    (0, 0, 0, 0, -4_506_017),
    (0, 0, 0, 0, -782_993),
    (0, 0, 0, 0, -21_663),
    (0, 0, 0, 0, -14_849),
    (0, 0, 0, 0, -14_849),
    (0, 0, 0, 0, -14_680),
    (0, 0, 0, 0, -108_806),
    (0, 0, 0, 0, -69_955),
    (0, 0, 0, 0, -69_955),
    (0, 0, 0, 0, -40_439),
    (0, 145_372, 0, 0, -5_845_050),
    (0, 145_372, 0, 0, -1_511_788),
    (0, 145_372, 0, 0, -1_511_788),
    (0, 0, 0, 0, -660_920),
];
/// (cover steps of ann, ann's gain, the attacker's gain), five settings by four shapes.
const WORST_WEAKEST: [(u32, i128, i128); 20] = [
    (16, -3_217_774, 3_131_517),
    (18, -3_255_539, 3_169_008),
    (1, -1_267_051, 1_189_983),
    (1, -46_900, 1_676),
    (16, -3_217_774, -15_850),
    (18, -3_255_539, -15_789),
    (1, -1_267_051, -24_824),
    (1, -46_900, -24_389),
    (16, -3_217_774, 3_217_773),
    (18, -3_255_539, 3_255_538),
    (1, -1_267_051, 1_267_050),
    (1, -46_900, 46_899),
    (16, -3_217_799, 3_131_344),
    (18, -3_255_564, 3_168_836),
    (16, -3_094_069, 3_008_072),
    (12, -1_919_758, 1_840_847),
    (16, -3_217_774, -15_850),
    (18, -3_255_539, -15_789),
    (7, -1_793_470, -22_247),
    (9, -512_647, -20_517),
];
/// (cover steps, K6 booked, unpaid in the end, the founder and mal, ann), two settings by four shapes.
const WORST_DRAINS: [(u32, u64, u64, i128, i128); 8] = [
    (63, 0, 0, 15_737_514, -15_843_889),
    (149, 0, 0, 15_142_007, -15_251_529),
    (149, 0, 0, 15_147_673, -15_256_773),
    (149, 0, 0, 15_132_744, -15_242_008),
    (22, 0, 0, -641_605, -1_022_254),
    (52, 0, 0, 674_855, -995_036),
    (52, 0, 0, 674_855, -995_036),
    (52, 0, 0, 674_817, -995_036),
];
/// `adv_cover_worst_price_in_a_fall`: (blocks apart, the pin, most outside at once, the longest
/// any stood outside in seconds), three gaps by four shapes.
const WORST_FALLS: [(u32, Pin, u32, u32); 12] = [
    (6, (0, 0, 0, 0, 1_313_310), 0, 0),
    (6, (0, 0, 0, 0, 1_093_980), 12, 654),
    (6, (0, 54_581, 0, 0, 746_205), 60, 2_406),
    (6, (0, 0, 0, 0, 933_738), 0, 0),
    (60, (0, 0, 0, 0, 997_907), 60, 1_500),
    (60, (0, 0, 0, 0, 740_815), 60, 1_500),
    (60, (0, 4_814, 0, 0, 856_719), 60, 1_980),
    (60, (0, 0, 0, 0, 851_771), 9, 420),
    (600, (0, 0, 0, 0, -174_493), 58, 2_400),
    (600, (0, 0, 0, 0, -7_092_110), 58, 2_400),
    (600, (0, 0, 0, 0, -1_440_519), 58, 2_400),
    (600, (0, 0, 0, 0, 76_950), 47, 2_400),
];

/// The candidate in a real fall (adv-backlog's): do covers keep up, what is unpaid at the
/// worst moment, what K6 books in the end. Blocks of 60 s and 600 s; blocks of 6 s (four
/// runs of 660 blocks, about a minute) when `ADV_WORST_6S=1`.
#[test]
fn adv_cover_worst_price_in_a_fall() {
    let fall = Driver::Fall {
        ppm: 300_000,
        over: 1_980,
    };
    let fast = std::env::var("ADV_WORST_6S").is_ok();
    let mut falls: Vec<(u32, Pin, u32, u32)> = vec![];
    for gap in [6u32, 60, 600] {
        if gap == 6 && !fast {
            continue;
        }
        println!("cover-worst, adv-backlog: 60 longs owing 40,000,000 quote between them, each 0% to 15% over its line; the price outside falls 30% in 33 minutes; an arbitrageur trades in every block of {gap} s; covers by K1 alone.");
        for (name, shape) in SHAPES {
            let r = backlog(shaped(shape), &as_written, 60, 40_000_000, fall, gap, false);
            println!("{}", line_worst(&format!("  {name}"), &r));
            falls.push((gap, pin(&r), r.backlog_most, r.oldest));
        }
    }
    println!("falls {falls:?}");
    let pinned: Vec<_> = WORST_FALLS
        .into_iter()
        .filter(|f| fast || f.0 != 6)
        .collect();
    assert_eq!(falls, pinned, "the fall");
}

// ---------------------------------------------------------------------------
// I8's first sentence, `R[t] >= SD[t]` after every action: as written it does not hold.

/// A founder's pool being paid out by the queue while ann owes 40% of the quote reserve, a
/// poke every 600 s for 30 days: the first complaint of the per-step checks, if any.
fn drained_by_pokes(rules: Rules) -> Option<String> {
    let mut w = market(rules, 80_000_000);
    w.long("ann", 400_000_000, 40_000_000);
    let share = w.m.markets[&MK].share_token;
    let shares = w.m.ledger.balance(&Address::spot("lp"), share);
    w.ok(
        "lp",
        Action::ExitPool {
            market: MK,
            shares,
            at_least: Pair::default(),
        },
    );
    let poke = Action::Two(Action2::Poke { market: MK });
    // (Run 5, the 22:30 decision, A, and 19 Dec 01:20: anybody's poke, ann's own too, is
    // followed by K1, and her cover would hide what the slice did to the reserve. The pokes
    // are made with the clock's K1 held back, as `tick`.)
    w.m.faults = w.m.faults.with(Fault::ClockNoCover);
    let mut leavers = ex_model::check2::Leavers::default();
    leavers.after(&w.m, w.now);
    for _ in 0..(30 * DAY / 600) {
        w.wait(600);
        let (next, out) = w.m.step(w.now, "ann", &poke).expect("a poke");
        if let Err(t) = check_invariants(&w.m, "ann", &poke, &next, &out) {
            return Some(t);
        }
        w.m = next;
        leavers.after(&w.m, w.now);
    }
    println!(
        "THE LEAVER'S WAIT, drained by pokes (the founder asks for every share, ann owes 40% of the quote reserve, a poke every 600 s for 30 days): waits ended {}, the longest {} s; still waiting at the end {:?} (how many, the longest so far in s)",
        leavers.ended,
        leavers.worst,
        leavers.still(w.now)
    );
    // (Printed, not promised: where 30 days of slices leave the line.)
    let (line, y) = (w.m.line(MK, 1), w.m.markets[&MK].y);
    println!(
        "drained by pokes: after 30 days the quote reserve is {y}, the line reads RR {} against SD {}; a holder of 2^62 base owing one quote atom is inside: {}; ann is inside: {}",
        line.rr,
        line.sd,
        line.inside(1 << 62, 1, 0),
        weakest_inside(&w)
    );
    None
}

/// The quote reserve and what is lent of quote: after a sale that reaches 9b's other bound
/// (no band: `speed_ppm` 0), after ten minutes' interest, after a further sale (answered
/// with what it did), and after a keeper's cover two hours later.
type Lent = ((u8, (u64, u64)), (u64, u64), (u64, u64, u8), (u64, u64));

fn lent_whole(rules: Rules) -> Lent {
    let mut w = market(rules, 60_000_000);
    // (Run 5: the band off beside a debt limit is `bad params` now, rule 21's tie.)
    by_hand(&mut w, &|p| p.speed_ppm = 0);
    w.long("ann", 150_000_000, 40_000_000);
    let figures = |w: &World| (w.m.markets[&MK].y, w.m.s2.markets[&MK].debt[1].sd);
    let sold = (w.sell("mal", 1_000_000_000).2, figures(&w));
    w.wait(600);
    poke(&mut w);
    let later = figures(&w);
    let more = w.sell("mal", 1_000_000);
    // (Printed, not promised: M3 reads `z = RR + B - SD` at the AVERAGE; once the average has
    // followed the pool no holding is inside while the reserve is under what is lent.)
    let big = |w: &World| {
        let line = w.m.line(MK, 1);
        (line.rr, line.sd, line.inside(1 << 62, 1, 0))
    };
    let at_first = big(&w);
    for _ in 0..11 {
        w.wait(600);
        poke(&mut w);
    }
    println!(
        "the reserve against what is lent: at first the line reads (RR, SD, a holder of 2^62 base owing one quote atom is inside) {at_first:?}; after 11 more pokes 600 s apart {:?}, the reserve {:?}",
        big(&w),
        figures(&w)
    );
    // A cover still runs (its pool legs pay the quote straight back as the repayment).
    // A cover still runs (its pool legs pay the quote straight back as the repayment), one
    // step an action here, so that the per-step checks see the reserve under what is lent
    // after each; it ends in K6 (the price is far under what ann borrowed at).
    let mut steps = vec![];
    while let Ok(out) = cover(&mut w, "kee", 1) {
        let c = &out.more.covers[0];
        steps.push((c.debt, c.raised, c.sold, c.loss, figures(&w)));
    }
    println!("the reserve against what is lent: the cover's steps (owed, raised, sold, loss, (reserve, lent) after): {steps:?}; in all {} cover steps, K6 booked {}, interest not charged {}", w.covers, w.booked, w.forgone);
    (sold, later, more, figures(&w))
}

const LENT_WHOLE: Lent = (
    (3, (40_040_000, 40_040_000)),
    (40_000, 0),
    (1_000_000, 90, 0),
    (39_910, 0),
);

#[test]
fn the_reserve_against_what_is_lent() {
    // The hole (parameters BY HAND: the band off beside a debt limit; rule 21's tie refuses
    // them). One sale takes the quote reserve to exactly what is lent, and the trade says the
    // band stopped it (`stopped = 3`). UNTIL RUN 5'S 22:30 DECISIONS ten minutes' interest put
    // what is lent 38 over the reserve, and while it was so the pool paid out no quote to a
    // trade. NOW the poke ten minutes on does not charge the 38 (B: ann cannot be covered in
    // full) and K1 follows the interest that was due (A): one cover step, its pool legs
    // paying the quote straight back as the repayment, and it ends in K6 (22,759,808 booked:
    // the price is far under what ann borrowed at; no action reaches this state under
    // parameters that hold). The reserve is 40,000 and nothing is lent; a second sale of
    // 1,000,000 is paid 90. (The world runs the per-step checks: I8's statement, "not
    // further under than it was but by the clock step's interest and the covers' rounding",
    // accepts all of it.)
    let seen = lent_whole(ADOPTED);
    println!("the reserve against what is lent: {seen:?}");
    assert_eq!(seen, LENT_WHOLE);
    // The statement has teeth: a slice of the exit queue that may take the reserve under what
    // is lent (planted) is caught by it, and the rules as they are pass 30 days of slices.
    assert_eq!(drained_by_pokes(ADOPTED), None);
    let said = drained_by_pokes(planted(Fault::SliceIgnoresFloor)).expect("a complaint");
    assert!(
        said.starts_with("I8: market 1 token 1: the reserve")
            && said.contains("is under what is lent"),
        "{said}"
    );
}

// ---------------------------------------------------------------------------
// adv-notice-left, adv-notice-overlap, adv-notice-chain: a level's notices under run 5's
// rule (the coordinator's 19:40 line). An order under notice earns nothing. The level
// counts its notices as a BATCH by the formula; a notice given after the batch's earliest
// has run out starts a new batch, and the old one counts nothing from there.

/// The bid level's count as W reads it.
fn level_size(m: &ex_model::Model) -> u64 {
    m.walk_w(MK, 1).iter().map(|x| x.2).sum()
}

/// The EXACT count of the market's lend orders, from the orders themselves (as no service
/// can on the walk): one that gave no notice whole, one under notice by what is left of its
/// own time, one whose notice ran out nothing.
fn exact_size(m: &ex_model::Model) -> u64 {
    let m2 = &m.s2.markets[&MK];
    let (now, secs) = (m2.time, m2.params.notice_secs as u128);
    m.s2.lend_orders
        .iter()
        .filter(|(_, lo)| lo.sl > 0)
        .map(|(id, lo)| {
            let whole = m.order_figures(*id).map_or(0, |f| f.0) as u128;
            if lo.notice_ends == 0 {
                whole
            } else {
                whole * lo.notice_ends.saturating_sub(now) as u128 / secs
            }
        })
        .sum::<u128>() as u64
}

/// Ann and bea each owe 6,000,000 quote and stand on ONE lendable bid level just under the
/// price: an order of each given size, len1's, len2's, len3's.
fn stood(rules: Rules, sizes: &[u64]) -> (World, Vec<u64>) {
    let mut w = market(rules, 20_000_000);
    w.quick = true;
    for who in ["ann", "bea"] {
        w.long(who, 36_000_000, 6_000_000);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    let ids = sizes
        .iter()
        .zip(["len1", "len2", "len3"])
        .map(|(quote, who)| w.lend_bid(who, 1014, *quote))
        .collect();
    (w, ids)
}

/// The borrowers to their line with 1% to spare.
fn to_the_line(w: &mut World) {
    for who in ["ann", "bea"] {
        w.withdraw_to_the_line(who, 10_000);
    }
}

/// The borrowers add collateral for the day.
fn add_for_the_day(w: &mut World) {
    for who in ["ann", "bea"] {
        w.ok(
            who,
            Action::ToMargin {
                market: MK,
                token: BASE,
                amount: 4_000_000,
            },
        );
    }
}

/// A keeper pokes and covers every hour.
fn hourly(w: &mut World, hours: u32) {
    for _ in 0..hours {
        w.wait(HOUR);
        tick(w);
        w.cover_all("kee");
    }
}

fn give(order: u64) -> Action {
    Action::Two(Action2::GiveNotice { order })
}

fn end(order: u64) -> Action {
    Action::Two(Action2::EndNotice { order })
}

/// One run, measured from the block of the SECOND lender's notice.
#[derive(Debug, Clone, PartialEq)]
struct Left {
    /// The level's counted size just after the second notice, and that order's whole size.
    counted: u64,
    whole: u64,
    /// The hour after the second notice in which ann's position is first covered.
    first: Option<u32>,
    /// Cover steps in the day of the second notice, both positions.
    steps: u32,
    /// What ann is worth less than at the second notice, 0, 6, 12 and 24 hours after it.
    ann: [i128; 4],
}

/// Two orders of 10,000,000 quote on the level, len1's and len2's; the borrowers stand on
/// it with 1% to spare. Len1 gives notice; the borrowers add collateral for the day. A day
/// later the notice has run out. It is ended at once by a keeper (`ended_at_once`), or
/// nobody ends it. `left` seconds later the borrowers stand on len2's order again with 1%
/// to spare, and len2 gives notice. From there a keeper pokes and covers every hour for the
/// day of that notice.
fn notice_left(rules: Rules, left: u32, ended_at_once: bool) -> Left {
    let (mut w, ids) = stood(rules, &[10_000_000; 2]);
    let (a, b) = (ids[0], ids[1]);
    // What a claim of len1's order would pay in interest now (asked of a copy: a claim
    // settles the generation first, the query answers it as last settled).
    let interest = |w: &World| {
        w.m.step(w.now, "len1", &Action::Claim { order: a })
            .map_or(0, |(_, out)| {
                out.transfers
                    .iter()
                    .filter(|t| t.data.w == "interest")
                    .map(|t| t.amount)
                    .sum::<u64>()
            })
    };
    to_the_line(&mut w);
    w.ok("len1", give(a));
    let earned_then = interest(&w);
    add_for_the_day(&mut w);
    hourly(&mut w, 24);
    let ends = w.m.s2.lend_orders[&a].notice_ends;
    assert!(ends != 0 && ends <= w.now, "len1's notice has run out");
    if ended_at_once {
        w.ok("kee", end(a));
    } else {
        // Nothing holds len1's funds but len1: the order is free to leave (L2), un-ended.
        assert!(w.m.free_order(a), "an order whose notice ran out may leave");
    }
    hourly(&mut w, left / HOUR);
    to_the_line(&mut w);
    let whole = w.m.order_figures(b).expect("len2's order").0;
    // THE PROMISE (a batch never counts under 0): beside a notice that ran out, however
    // long ago, an order that gave no notice counts whole.
    assert_eq!(
        level_size(&w.m),
        whole,
        "an order that gave no notice counts whole"
    );
    // THE PROMISE (shape (c)): from its `giveNotice` on, len1's order earned nothing.
    assert_eq!(
        interest(&w),
        earned_then,
        "an order under notice earns nothing"
    );
    let start = w.worth("ann");
    w.ok("len2", give(b));
    let counted = level_size(&w.m);
    // THE PROMISE (the required outcome): a notice that ran out, ended or not, takes
    // nothing from a notice given after it ran out.
    assert_eq!(
        counted, whole,
        "a notice given after another ran out counts whole"
    );
    // THE PROMISE: ending the old notice afterwards changes no count. Asked of a copy.
    if !ended_at_once {
        let ended = w.m.step(w.now, "kee", &end(a)).expect("anybody ends it").0;
        assert_eq!(
            level_size(&ended),
            whole,
            "ending the old notice changes no count"
        );
    }
    let mut r = Left {
        counted,
        whole,
        first: None,
        steps: 0,
        ann: [0; 4],
    };
    for h in 0..=24u32 {
        let held = w.position("ann").0;
        r.steps += w.cover_all("kee");
        if r.first.is_none() && w.position("ann").0 < held {
            r.first = Some(h);
        }
        if let Some(i) = [0, 6, 12, 24].iter().position(|at| *at == h) {
            r.ann[i] = start - w.worth("ann");
        }
        if h < 24 {
            w.wait(HOUR);
            tick(&mut w);
        }
    }
    r
}

/// (how long the first notice was left; the run, the same ended at once and left un-ended).
const NOTICE_LEFT: [(u32, Left); 3] = [
    (
        HOUR,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 46,
            ann: [0, 11_679, 22_180, 36_505],
        },
    ),
    (
        DAY,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 46,
            ann: [0, 12_030, 22_910, 38_148],
        },
    ),
    (
        10 * DAY,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 46,
            ann: [0, 32_002, 58_892, 98_240],
        },
    ),
];

#[test]
fn adv_notice_left() {
    let mut got = vec![];
    for (left, _) in NOTICE_LEFT {
        let (e, u) = (
            notice_left(ADOPTED, left, true),
            notice_left(ADOPTED, left, false),
        );
        println!("{left}: {e:?}");
        println!("adv-notice-left: a notice that ran out, for {} h before the level's other lender gives notice. Ended at once: the second notice counts {} of {}; ann's position is first covered {:?} h after it; she is worth less by {:?} at 0, 6, 12 and 24 h; {} cover steps in the day. LEFT UN-ENDED: it counts {}; first covered {:?} h after it; worth less by {:?}; {} cover steps.", left / HOUR, e.counted, e.whole, e.first, e.ann, e.steps, u.counted, u.first, u.ann, u.steps);
        // COST 0: left un-ended, every figure is the one of the run where it was ended at once.
        assert_eq!(u, e, "left for {left} s: un-ended against ended at once");
        got.push((left, e));
    }
    assert_eq!(got, NOTICE_LEFT);
    println!("adv-notice-left: nobody gains and nobody loses by a notice left un-ended: the lender earns nothing from his `giveNotice` on, the next notice of the level counts whole, and ending the old one afterwards changes no count.");
}

/// One run of two notices that overlap, measured from the block of the SECOND notice.
#[derive(Debug, Clone, PartialEq)]
struct Overlap {
    /// Hours after the second notice at which the level first counts nothing, and at which
    /// nothing is left of the last notice.
    zero: Option<u32>,
    exact_zero: Option<u32>,
    /// The most the level counted UNDER the exact count, and the hour of it.
    short: (u64, u32),
    first: Option<u32>,
    steps: u32,
    /// What ann is worth less than at the second notice, 12, 18 and 24 hours after it.
    ann: [i128; 3],
}

/// Len1's and len2's orders of the given sizes on the level. Len1 gives notice; twelve
/// hours later, half its notice left, the borrowers stand on the level with 1% to spare and
/// len2 gives notice: the two run at the same time and are counted together. Twelve hours
/// after that len1's notice has run out: a keeper ends it at once (`end_first`) or nobody
/// touches the level's notices, for the rest of len2's day and `tail` days more.
fn notice_overlap(rules: Rules, sizes: [u64; 2], end_first: bool, tail: u32) -> Overlap {
    let (mut w, ids) = stood(rules, &sizes);
    to_the_line(&mut w);
    w.ok("len1", give(ids[0]));
    add_for_the_day(&mut w);
    hourly(&mut w, 12);
    to_the_line(&mut w);
    w.ok("len2", give(ids[1]));
    let start = w.worth("ann");
    let mut r = Overlap {
        zero: None,
        exact_zero: None,
        short: (0, 0),
        first: None,
        steps: 0,
        ann: [0; 3],
    };
    for h in 0..=24u32 {
        if end_first && h == 12 {
            w.ok("kee", end(ids[0]));
        }
        let (size, exact) = (level_size(&w.m), exact_size(&w.m));
        // THE PROMISE (safety): the level never counts more than its orders have committed.
        assert!(
            size <= exact + 2,
            "the level counts no more than its orders commit: {size} over {exact} at {h} h"
        );
        // THE PROMISE (ending mends): with the run-out notice ended, the level counts what
        // is left of the other, to the rounding.
        if end_first && h >= 12 {
            assert!(
                size + 2 >= exact,
                "ended, the level counts what is left of the other notice: {size} of {exact} at {h} h"
            );
        }
        if exact.saturating_sub(size) > r.short.0 {
            r.short = (exact - size, h);
        }
        if r.zero.is_none() && size == 0 {
            r.zero = Some(h);
        }
        if r.exact_zero.is_none() && exact == 0 {
            r.exact_zero = Some(h);
        }
        let held = w.position("ann").0;
        r.steps += w.cover_all("kee");
        if r.first.is_none() && w.position("ann").0 < held {
            r.first = Some(h);
        }
        if let Some(i) = [12, 18, 24].iter().position(|at| *at == h) {
            r.ann[i] = start - w.worth("ann");
        }
        if h < 24 {
            w.wait(HOUR);
            tick(&mut w);
        }
    }
    if tail > 0 {
        hourly(&mut w, tail * 24);
        assert_eq!((level_size(&w.m), exact_size(&w.m)), (0, 0), "days later");
    }
    r
}

/// (the two sizes; the first notice ended when it ran out; left with nobody touching the level).
const NOTICE_OVERLAP: [([u64; 2], Overlap, Overlap); 2] = [
    (
        [10_000_000, 10_000_000],
        Overlap {
            zero: Some(24),
            exact_zero: Some(24),
            short: (1, 7),
            first: Some(5),
            steps: 40,
            ann: [30_213, 37_108, 42_323],
        },
        Overlap {
            zero: Some(18),
            exact_zero: Some(24),
            short: (1_685_371, 18),
            first: Some(5),
            steps: 29,
            ann: [30_213, 41_783, 42_306],
        },
    ),
    (
        [15_000_000, 5_000_000],
        Overlap {
            zero: Some(24),
            exact_zero: Some(24),
            short: (1, 14),
            first: Some(2),
            steps: 46,
            ann: [37_053, 39_506, 42_161],
        },
        Overlap {
            zero: Some(15),
            exact_zero: Some(24),
            short: (1_264_305, 15),
            first: Some(2),
            steps: 29,
            ann: [37_053, 41_735, 42_137],
        },
    ),
];

#[test]
fn adv_notice_overlap() {
    // By the formula two notices of sizes a and b, the first with 12 h left when the second
    // is given, count (a * (12 - h) + b * (24 - h)) / 24 h hours on: 0 at the batch's
    // weighted mean end, 18 h for equal sizes and 15 h for 15 and 5; exactly, b has until 24 h.
    assert_eq!((12 + 24) / 2, 18);
    assert_eq!((15 * 12 + 5 * 24) / 20, 15);
    let mut got = vec![];
    for (sizes, _, _) in NOTICE_OVERLAP {
        let (e, u) = (
            notice_overlap(ADOPTED, sizes, true, 0),
            notice_overlap(
                ADOPTED,
                sizes,
                false,
                if sizes[0] == sizes[1] { 9 } else { 0 },
            ),
        );
        println!("adv-notice-overlap: orders of {sizes:?}; the second notice given with half the first left. The first ENDED when it ran out: the level counts nothing from {:?} h after the second notice (nothing is left at {:?} h); at most {} under the exact count (at {} h); ann first covered at {:?} h, worth less by {:?} at 12, 18 and 24 h; {} cover steps. NOBODY TOUCHES THE LEVEL: it counts nothing from {:?} h; at most {} under the exact count (at {} h); first covered at {:?} h, worth less by {:?}; {} cover steps.", e.zero, e.exact_zero, e.short.0, e.short.1, e.first, e.ann, e.steps, u.zero, u.short.0, u.short.1, u.first, u.ann, u.steps);
        println!("{sizes:?}: {e:?}\n    {u:?}");
        // THE BOUND: the level says "all run out" at the batch's weighted mean end, not at
        // its last end: under one notice period early.
        let early = u.exact_zero.unwrap() - u.zero.unwrap();
        assert!(early < 24, "{early} h early");
        got.push((sizes, e, u));
    }
    assert_eq!(got, NOTICE_OVERLAP);
}

/// One run of three notices, measured from the block of the THIRD.
#[derive(Debug, Clone, PartialEq)]
struct Chain {
    /// The level's count and the exact count just before the third notice, and just after.
    before: (u64, u64),
    after: (u64, u64),
    /// What the level counts beyond the third notice's own remaining size two hours after
    /// it: the older batch, still thinning.
    kept: u64,
    /// Hours after the third notice at which the level first counts nothing (the third
    /// notice ends at 24).
    zero: Option<u32>,
    /// The most the level counted UNDER what is left of the third notice alone, and the hour.
    under: (u64, u32),
    first: Option<u32>,
    steps: u32,
    /// What ann is worth less than at the third notice, 0, 6, 12 and 24 hours after it.
    ann: [i128; 4],
}

/// Three orders of 4,900,000 quote on the level (each of them needed by the borrowers). Len1 gives notice (A); 17 hours later
/// len2 (B), while A runs; A runs out at 24 hours and is ended at once (`end_a`) or left.
/// At 29 hours, B with half its notice left, the borrowers stand on the level with 1% to
/// spare and len3 gives notice (C). From there a keeper pokes and covers every hour.
/// `hold`: the two promises asserted (a rule that is only measured breaks one): the third
/// notice counts for its whole time; and its `giveNotice` drops nothing from the count.
fn notice_chain(rules: Rules, end_a: bool, hold: [bool; 2]) -> Chain {
    let (mut w, ids) = stood(rules, &[4_900_000; 3]);
    to_the_line(&mut w);
    w.ok("len1", give(ids[0]));
    add_for_the_day(&mut w);
    hourly(&mut w, 17);
    to_the_line(&mut w);
    w.ok("len2", give(ids[1]));
    add_for_the_day(&mut w);
    hourly(&mut w, 7);
    if end_a {
        w.ok("kee", end(ids[0]));
    }
    hourly(&mut w, 5);
    to_the_line(&mut w);
    let before = (level_size(&w.m), exact_size(&w.m));
    let start = w.worth("ann");
    w.ok("len3", give(ids[2]));
    let mut r = Chain {
        before,
        after: (level_size(&w.m), exact_size(&w.m)),
        kept: 0,
        zero: None,
        under: (0, 0),
        first: None,
        steps: 0,
        ann: [0; 4],
    };
    // THE SECOND PROMISE (the coordinator's 20:00 line): a notice that starts a new batch
    // drops nothing: the notices of the batch before it go on thinning by their own formula.
    assert!(
        !hold[1] || r.after.0 + 2 >= r.before.0,
        "a new notice drops nothing from the level's count: {} before it, {} after",
        r.before.0,
        r.after.0
    );
    for h in 0..=24u32 {
        let (size, exact) = (level_size(&w.m), exact_size(&w.m));
        // THE PROMISE (the required outcome): the third notice counts for its whole time,
        // whatever ran out before it was given.
        let own = w.m.order_figures(ids[2]).map_or(0, |f| f.0) * (24 - h) as u64 / 24;
        if own.saturating_sub(size) > r.under.0 {
            r.under = (own - size, h);
        }
        if h == 2 {
            r.kept = size.saturating_sub(own);
        }
        assert!(
            !hold[0] || size + 2 >= own,
            "a notice counts for its whole time whatever ran out before it: {size} under {own} at {h} h"
        );
        assert!(
            size <= exact + 2,
            "the level counts no more than its orders commit: {size} over {exact} at {h} h"
        );
        if r.zero.is_none() && size == 0 {
            r.zero = Some(h);
        }
        let held = w.position("ann").0;
        r.steps += w.cover_all("kee");
        if r.first.is_none() && w.position("ann").0 < held {
            r.first = Some(h);
        }
        if let Some(i) = [0, 6, 12, 24].iter().position(|at| *at == h) {
            r.ann[i] = start - w.worth("ann");
        }
        if h < 24 {
            w.wait(HOUR);
            tick(&mut w);
        }
    }
    r
}

/// The coordinator's own candidate, as a planted rule: the re-base by the formula's count.
fn by_the_count() -> Rules {
    Rules {
        name: "re-base by count",
        ..planted(Fault::RebaseWhenAllOut)
    }
}

/// Shape (a), the rule built first, as a planted rule: one batch, the old one set aside.
fn one_batch() -> Rules {
    Rules {
        name: "one batch",
        ..planted(Fault::OldBatchDropped)
    }
}

#[test]
fn adv_notice_chain() {
    // Before C's notice (29 h): C whole, and of the batch A is 5 h past its end and B has
    // 12 h left: (12 - 5) / 24 of an order by the formula, 12 / 24 exactly.
    assert_eq!(4_900_000u64 + 4_900_000 * 7 / 24, 6_329_166);
    assert_eq!(4_900_000u64 + 4_900_000 * 12 / 24, 7_350_000);
    // The candidate, A left: C joins and the batch is (-5 + 12 + 24 - 3 h) / 24 of an order
    // h hours on: under 0 from 10.33 h. A ended: (12 + 24 - 2 h) / 24: 0 at 18 h.
    assert!(31 - 3 * 10 > 0 && 31 - 3 * 11 < 0 && 36 - 2 * 18 == 0);
    // The rule as built: C's notice starts a new batch and the batch of A and B goes on
    // counting beside it: the same 7 / 24 of an order after the notice as before it
    // (`kept`, two hours on, is measured: a cover has taken from the level by then).
    let runs = [
        (
            "the rule as built (two batches), A LEFT UN-ENDED",
            ADOPTED,
            false,
            [true, true],
        ),
        (
            "the rule as built, A ended when it ran out",
            ADOPTED,
            true,
            [true, true],
        ),
        (
            "SHAPE (a) (one batch, the old one set aside), A LEFT UN-ENDED",
            one_batch(),
            false,
            [true, false],
        ),
        (
            "SHAPE (a), A ended when it ran out",
            one_batch(),
            true,
            [true, false],
        ),
        (
            "THE CANDIDATE (re-base when the formula counts 0), A LEFT UN-ENDED",
            by_the_count(),
            false,
            [false, true],
        ),
        (
            "THE CANDIDATE, A ended when it ran out",
            by_the_count(),
            true,
            [false, true],
        ),
    ];
    let mut got = vec![];
    for (name, rules, end_a, hold) in runs {
        // The rule as built holds both promises; each other rule is measured without the one it breaks.
        let r = notice_chain(rules, end_a, hold);
        println!("adv-notice-chain, {name}: the level counts {} (exact {}) before C's notice and {} (exact {}) after; {} beyond C's own two hours on; nothing from {:?} h after it; at most {} under what is left of C's own notice (at {} h); ann first covered at {:?} h, worth less by {:?} at 0, 6, 12 and 24 h; {} cover steps.", r.before.0, r.before.1, r.after.0, r.after.1, r.kept, r.zero, r.under.0, r.under.1, r.first, r.ann, r.steps);
        println!("{r:?}");
        got.push((name, r));
    }
    for (i, (name, r)) in got.into_iter().enumerate() {
        assert_eq!(r, NOTICE_CHAIN[i], "{name}");
    }
}

/// The rule as built (two batches) with A left, with A ended; shape (a) (one batch) likewise;
/// the candidate (re-base by the count) likewise.
const NOTICE_CHAIN: [Chain; 6] = [
    Chain {
        before: (6_329_166, 7_350_000),
        after: (6_329_166, 7_350_000),
        kept: 612_500,
        zero: Some(24),
        under: (1, 5),
        first: Some(1),
        steps: 50,
        ann: [0, 10_252, 15_320, 24_796],
    },
    Chain {
        before: (7_350_000, 7_350_000),
        after: (7_350_000, 7_350_000),
        kept: 2_041_666,
        zero: Some(24),
        under: (1, 17),
        first: Some(2),
        steps: 46,
        ann: [0, 9_772, 18_767, 27_414],
    },
    Chain {
        before: (6_329_166, 7_350_000),
        after: (4_900_000, 7_350_000),
        kept: 0,
        zero: Some(24),
        under: (1, 2),
        first: Some(0),
        steps: 48,
        ann: [5_060, 8_978, 14_012, 23_457],
    },
    Chain {
        before: (7_350_000, 7_350_000),
        after: (4_900_000, 7_350_000),
        kept: 0,
        zero: Some(24),
        under: (1, 5),
        first: Some(0),
        steps: 46,
        ann: [11_236, 13_351, 18_035, 26_820],
    },
    Chain {
        before: (6_329_166, 7_350_000),
        after: (6_329_166, 7_350_000),
        kept: 612_500,
        zero: Some(11),
        under: (2_167_511, 10),
        first: Some(1),
        steps: 26,
        ann: [0, 13_484, 21_599, 24_579],
    },
    Chain {
        before: (7_350_000, 7_350_000),
        after: (7_350_000, 7_350_000),
        kept: 2_041_667,
        zero: Some(18),
        under: (932_803, 18),
        first: Some(2),
        steps: 35,
        ann: [0, 9_772, 18_767, 27_358],
    },
];

/// One run of ONE notice beside an order that gives none, by the hour to 30 hours.
#[derive(Debug, Clone, PartialEq)]
struct Lump {
    /// The most the level's count fell from one hour to the next (the covers' own fills
    /// apart), and the hour it fell in.
    fall: (u64, u32),
    /// Cover steps before the notice's last hour, in the block of its end, and after it.
    steps: [u32; 3],
    /// Base atoms the covers sold of both positions before the end, and in the block of it.
    sold: [u64; 2],
    /// What ann is worth less than at the notice, 12, 23, 24 and 30 hours after it.
    ann: [i128; 4],
    /// What tak gains by selling 1,000,000 base one block (6 s) before the notice's end,
    /// known a day ahead, and buying it back after the covers of the end's block.
    tak: i128,
}

/// The level holds two orders: len1's, 4,900,000 quote, and len2's, `rest`; the borrowers stand
/// on it with 1% to spare; len1 gives notice for his. A keeper pokes and covers every hour.
/// `hold`: THE PROMISE of thinning is asserted: no hour takes more than a 24th of the noticed
/// order from the level's count, so no cover falls at a moment known a day ahead. (r4's own
/// notice, the sixth addition, counts the order whole until its lender's leaving action at
/// or after the end: planted `NoticeNotThinned` counts it whole until the end and then
/// nothing, which is that rule with the leaving action at the end.)
fn notice_lump(rules: Rules, rest: u64, hold: bool) -> Lump {
    let noticed = 4_900_000u64;
    // The borrowers' debt grows with the level, so that they need all of it: 6,000,000
    // each beside an equal order, 2.5 and 10 times that beside the larger ones.
    let k = ((noticed + rest) / (2 * noticed)).min(2);
    let mut w = market(rules, 20_000_000 * k);
    w.quick = true;
    for who in ["ann", "bea"] {
        w.long(who, 36_000_000 * k, 6_000_000 * k);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    let ids = [
        w.lend_bid("len1", 1014, noticed),
        w.lend_bid("len2", 1014, rest),
    ];
    for who in ["ann", "bea"] {
        w.withdraw_to_the_line(who, 0);
    }
    if let Err(text) = w.act("len1", give(ids[0])) {
        println!("adv-notice-lump, beside {rest}: giveNotice is {text}");
        return Lump {
            fall: (0, 0),
            steps: [0; 3],
            sold: [0; 2],
            ann: [0; 4],
            tak: 0,
        };
    }
    let start = w.worth("ann");
    let held = |w: &World| w.position("ann").0 + w.position("bea").0;
    let mut r = Lump {
        fall: (0, 0),
        steps: [0; 3],
        sold: [0; 2],
        ann: [0; 4],
        tak: 0,
    };
    let mut size = level_size(&w.m);
    let mut tak = 0;
    for h in 1..=30u32 {
        let (mut fell, mut by_k1) = (0, (0, 0));
        if h == 24 {
            w.wait(HOUR - 6);
            tak = w.worth("tak");
            // (Run 5: K1 of tak's sale covers the least that leaves the borrowers inside, and
            // a cover fills from the level. The count is read around his sale, the covers' own
            // fills apart, as it is around the keeper's; his sale's covers are counted with
            // the block of the end.)
            tick(&mut w);
            fell = size.saturating_sub(level_size(&w.m));
            let (covers, base) = (w.covers, held(&w));
            w.sell("tak", 1_000_000);
            by_k1 = (w.covers - covers, base - held(&w));
            size = level_size(&w.m);
            w.wait(6);
        } else {
            w.wait(HOUR);
        }
        tick(&mut w);
        let now = level_size(&w.m);
        let fell = fell + size.saturating_sub(now);
        if fell > r.fall.0 {
            r.fall = (fell, h);
        }
        assert!(
            !hold || fell <= noticed / 24 + 2,
            "no hour takes more than a 24th of the noticed order from the count: {fell} in hour {h}"
        );
        let before = held(&w);
        let n = w.cover_all("kee");
        let i = (h >= 24) as usize + (h > 24) as usize;
        r.steps[i] += n + by_k1.0;
        if i < 2 {
            r.sold[i] += before - held(&w) + by_k1.1;
        }
        if h == 24 {
            w.buy("tak", 1_000_000);
            r.tak = w.worth("tak") - tak;
        }
        size = level_size(&w.m);
        if let Some(i) = [12, 23, 24, 30].iter().position(|at| *at == h) {
            r.ann[i] = start - w.worth("ann");
        }
    }
    r
}

/// R4's notice without thinning, as a planted rule.
fn lump() -> Rules {
    Rules {
        name: "no thinning",
        ..planted(Fault::NoticeNotThinned)
    }
}

#[test]
fn adv_notice_lump() {
    // The notice is 5%, 20% and 50% of the level.
    assert_eq!(
        (4_900_000 * 20, 4_900_000 * 5, 4_900_000 * 2),
        (98_000_000, 24_500_000, 9_800_000)
    );
    let mut got = vec![];
    for (i, rest) in [93_100_000u64, 19_600_000, 4_900_000]
        .into_iter()
        .enumerate()
    {
        for (j, (name, rules)) in [
            ("thinning as built", ADOPTED),
            ("NO THINNING (r4's notice)", lump()),
        ]
        .into_iter()
        .enumerate()
        {
            let r = notice_lump(rules, rest, j == 0);
            println!("adv-notice-lump, a notice of 4900000 beside {rest} ({}% of the level), {name}: the count fell at most {} in one hour (hour {}); cover steps {:?} and base sold {:?} before the end and in its block; ann worth less by {:?} at 12, 23, 24 and 30 h; tak gains {}.", 490_000_000 / (4_900_000 + rest), r.fall.0, r.fall.1, r.steps, r.sold, r.ann, r.tak);
            println!("{r:?}");
            got.push((2 * i + j, r));
        }
    }
    assert_eq!(got.len(), NOTICE_LUMP.len());
    for (i, r) in got {
        assert_eq!(r, NOTICE_LUMP[i], "row {i}");
    }
}

/// Per level (the notice 5%, 20%, 50% of it): thinning as built, then no thinning. Beside
/// 93,100,000 the order is `not needed` (it may leave at once, L2): rows of nothing.
const NOTICE_LUMP: [Lump; 6] = [
    Lump {
        fall: (0, 0),
        steps: [0, 0, 0],
        sold: [0, 0],
        ann: [0, 0, 0, 0],
        tak: 0,
    },
    Lump {
        fall: (0, 0),
        steps: [0, 0, 0],
        sold: [0, 0],
        ann: [0, 0, 0, 0],
        tak: 0,
    },
    Lump {
        fall: (204_167, 1),
        steps: [41, 3, 0],
        sold: [10_385_793, 252_729],
        ann: [38_288, 62_303, 64_195, 64_996],
        tak: -1_069,
    },
    Lump {
        fall: (4_775_586, 24),
        steps: [10, 4, 0],
        sold: [100_283, 12_176_795],
        ann: [1_144, 2_998, 66_864, 67_622],
        tak: -10_579,
    },
    Lump {
        fall: (204_167, 1),
        steps: [46, 3, 0],
        sold: [4_854_380, 93_959],
        ann: [19_492, 27_658, 28_228, 28_553],
        tak: -1_148,
    },
    Lump {
        fall: (4_900_000, 24),
        steps: [4, 4, 0],
        sold: [40_100, 5_123_447],
        ann: [569, 1_471, 35_047, 35_351],
        tak: -3_983,
    },
];

// ---------------------------------------------------------------------------
// No vanity.

fn red(name: &str, f: impl FnOnce() + std::panic::UnwindSafe) {
    assert!(
        std::panic::catch_unwind(f).is_err(),
        "{name}: the promise held with its fault planted"
    );
}

/// As `red`, and the promise that failed is the one meant: the panic says `says`.
fn red_says(name: &str, says: &str, f: impl FnOnce() + std::panic::UnwindSafe) {
    let said = match std::panic::catch_unwind(f) {
        Ok(()) => panic!("{name}: the promise held with its fault planted"),
        Err(e) => e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|t| t.to_string()))
            .unwrap_or_default(),
    };
    assert!(said.contains(says), "{name}: it failed, but said: {said}");
}

#[test]
fn each_promise_fails_with_its_fault() {
    // Run 5, the 21:00 decision's point 6 (K1b).
    red_says("adv-weakest, no cover before the borrow", "I16", || {
        drop(weakest_holds(
            held_less("no cover ahead ", Fault::NoCoverAhead),
            true,
            false,
        ))
    });
    // (The cover made after the legs, in the same action, also leaves nobody short; what
    // it changes is the state the cover is made at, and with it what ann loses.)
    red_says(
        "adv-weakest, the cover made after the borrow",
        "not made at the state before the borrow",
        || {
            let r = weakest_holds(
                held_less("cover after    ", Fault::CoverAfterCause),
                true,
                false,
            );
            assert_eq!(
                r.ann, WEAKEST[0].3,
                "the cover was not made at the state before the borrow"
            );
        },
    );
    // The coordinator's 19 Dec 00:10 decision, (b): the cover made ahead pays the pot.
    red_says(
        "adv-weakest-shares, the sender paid for the cover his borrow causes",
        "the attacker was paid for the cover",
        || {
            let got = weakest_shares(held_less("ahead pays     ", Fault::AheadPaysSender));
            assert_eq!(
                got[0].2, WEAKEST_SHARES[0].2,
                "the attacker was paid for the cover"
            );
        },
    );
    red("adv-gap, interest for the whole gap", || {
        drop(gap(planted(Fault::InterestWholeGap), 20_000_000))
    });
    red(
        "adv-deposit, a cover that does not count the rows first",
        || drop(deposit(planted(Fault::CoverWithoutCount))),
    );
    red("adv-cover-grief, the line read at the pool", || {
        drop(push(planted(Fault::LineAtPool), 1_000, false))
    });
    red(
        "adv-cover-grief, the band from the pool's own price",
        || drop(push(planted(Fault::RefFromPool), 1_000, false)),
    );
    red("adv-cover-grief, the reward from the pool's row", || {
        drop(own_cover(planted(Fault::RewardFromPool)))
    });
    red("adv-cover-grief, a penalty on payBack", || {
        drop(own_cover(planted(Fault::PayBackPenalty)))
    });
    red(
        "adv-walk, the band measured from the pool's own price",
        || {
            drop(walk_as_written(
                planted(Fault::RefFromPool),
                1,
                10_000_000,
                600,
            ))
        },
    );
    red(
        "the reserve against what is lent, a pool leg may pay out what is lent",
        || assert_eq!(lent_whole(planted(Fault::LegIgnoresLent)), LENT_WHOLE),
    );
    red(
        "the reserve against what is lent, the loss from the reserve before the pot",
        || assert_eq!(lent_whole(planted(Fault::LossReserveFirst)), LENT_WHOLE),
    );
    red("adv-cover-grief, K1 without its limit", || {
        drop(dust(planted(Fault::K1Unbounded)))
    });
    red("adv-weakest, (g) not tested", || {
        drop(weakest(
            planted(Fault::ProtectWeakestOff),
            true,
            true,
            false,
            1,
        ))
    });
    red("adv-drain, (d) not tested", || {
        drop(drain(planted(Fault::DebtLimitOff), 1, false))
    });
    red("adv-clock, the band from the pool's own price", || {
        drop(clock(planted(Fault::RefFromPool), 6, 5, false))
    });
    // Run 4's candidate: the floor of a block's covers does not hold under the contract (the
    // switch off), nor under the shape whose edge moves with the average the cover carries.
    // Run 5, the coordinator's 19:40 line: a level's notices.
    red("adv-notice-left, no re-base", || {
        drop(notice_left(planted(Fault::NoRebase), DAY, false))
    });
    red("adv-notice-left, no clamp at 0", || {
        drop(notice_left(planted(Fault::NoticeNotClamped), DAY, false))
    });
    red("adv-notice-left, the wrong side at endNotice", || {
        drop(notice_left(planted(Fault::RebaseWrongSide), HOUR, false))
    });
    red("adv-notice-left, endNotice keeps the weight", || {
        drop(notice_left(
            planted(Fault::EndNoticeKeepsWeight),
            HOUR,
            true,
        ))
    });
    red("adv-notice-left, an order under notice earns", || {
        drop(notice_left(planted(Fault::NoticedEarns), DAY, false))
    });
    red("adv-notice-overlap, the commitment not thinned", || {
        drop(notice_overlap(
            planted(Fault::NoticeNotThinned),
            [10_000_000; 2],
            false,
            0,
        ))
    });
    red("adv-notice-overlap, ending does not mend", || {
        drop(notice_overlap(
            planted(Fault::EndNoticeKeepsWeight),
            [10_000_000; 2],
            true,
            0,
        ))
    });
    red("adv-notice-lump, the commitment not thinned", || {
        drop(notice_lump(
            planted(Fault::NoticeNotThinned),
            4_900_000,
            true,
        ))
    });
    red("adv-notice-chain, the re-base by the count", || {
        drop(notice_chain(
            planted(Fault::RebaseWhenAllOut),
            false,
            [true, true],
        ))
    });
    red("adv-notice-chain, no re-base", || {
        drop(notice_chain(planted(Fault::NoRebase), false, [true, true]))
    });
    // (Each of the two is seen by the first promise of the chain, by its words: the count
    // falls from 6,329,166 to 4,900,000 at C's notice.)
    red_says(
        "adv-notice-chain, one batch only",
        "a new notice drops nothing from the level's count: 6329166 before it, 4900000 after",
        || {
            drop(notice_chain(
                planted(Fault::OldBatchDropped),
                false,
                [true, true],
            ))
        },
    );
    red_says(
        "adv-notice-chain, the older batch not counted",
        "a new notice drops nothing from the level's count: 6329166 before it, 4900000 after",
        || {
            drop(notice_chain(
                planted(Fault::OlderNotCounted),
                false,
                [true, true],
            ))
        },
    );
    red("adv-notice-chain, a re-base at every notice", || {
        assert_eq!(
            notice_chain(planted(Fault::RebaseEarly), false, [true, true]),
            NOTICE_CHAIN[0]
        )
    });
    // I16 (run 5). The three causes, each planted: the band read at 5%; the action's legs going
    // on while K1 has left a position outside (the candidate less its part (b)); and K1 passing
    // over the sender's own is `the_walkers_own_position` in tests/k2.rs.
    // (Run 5, after the 21:00 decisions: with the least cover and legs that end, the band read
    // at 5% breaks I16 in one of the nine settings only, 20 longs and blocks of 6 s.)
    red("adv-no-default, the band at 5%", || {
        drop(holds_no_default(
            planted(Fault::BandTwice),
            20,
            40_000_000,
            6,
        ))
    });
    red(
        "adv-no-default, the legs go on past a position K1 left outside",
        || {
            drop(holds_no_default(
                held_less("D, legs go on  ", Fault::LegsPastBacklog),
                20,
                40_000_000,
                600,
            ))
        },
    );
    red("cover-worst, the switch off", || {
        cover_legs_keep_the_opening_edge(run4())
    });
    // Run 5, the 22:30 decisions A and B.
    red(
        "adv-interest-in-full, no K1 after the clock's interest",
        || {
            drop(pokes_hold(
                held_less("A off          ", Fault::ClockNoCover),
                20_000_000,
                48,
            ))
        },
    );
    red("adv-interest-in-full, the bound off", || {
        drop(the_bound_alone_holds(&[Fault::InterestBoundOff], 200))
    });
    red("adv-interest-in-full, the bound at the line", || {
        drop(the_bound_alone_holds(&[Fault::InterestBoundAtLine], 200))
    });
    red("adv-interest-in-full, the bound read from another", || {
        drop(the_bound_alone_holds(&[Fault::InterestBoundOther], 200))
    });
    red_says(
        "adv-crowd-past-100, the bound without the rounding's ppm",
        "150 at the line",
        || {
            drop(crowd_holds(
                held_less("B exact        ", Fault::InterestBoundExact),
                150,
                80,
            ))
        },
    );
    red("adv-crowd, the bound at the line", || {
        drop(crowd_holds(
            held_less("B at the line  ", Fault::InterestBoundAtLine),
            1,
            48,
        ))
    });
    red("cover-worst, the edge of the carried average", || {
        cover_legs_keep_the_opening_edge(shaped(CoverWorst::Edge))
    });
}

/// I16, "no default" (run 5), in the nine walk settings.
fn no_default_walk(rules: Rules, n: u32, owed: u64, gap: u32) -> Backlog {
    backlog(
        rules,
        &as_written,
        n,
        owed,
        Driver::Walk {
            blocks: 12,
            arbitrageur: false,
        },
        gap,
        false,
    )
}

/// The rules with one part of run 5's 21:00 decisions planted off.
fn held_less(name: &'static str, f: Fault) -> Rules {
    less(name, f)
}

/// The promise of a walk setting that holds I16: no step leaves a position that cannot be
/// covered in full, nothing is unpaid on the way by the spot measure, K6 books nothing.
fn holds_no_default(rules: Rules, n: u32, owed: u64, gap: u32) -> Backlog {
    let r = no_default_walk(rules, n, owed, gap);
    assert_eq!(
        (r.defaults, r.unpaid_worst, r.booked),
        (0, 0, 0),
        "{n} long(s) owing {owed}, blocks {gap} s, {}: first {:?}",
        rules.name,
        r.first_default
    );
    r
}

/// `adv_no_default_walk`, pinned, a row a setting: what the borrowers lose under the rules
/// before run 5's 21:00 decisions, under the rules as they stand, and under those with K3's
/// tenth steps planted; then, under the rules as they stand, the longest any position stood
/// outside its line in seconds (while it does, every take ends before its first leg), and how
/// many of the walker's twelve sales were so ended.
const NO_DEFAULT_WALK: [(i128, i128, i128, u32, u32); 9] = [
    (-38_275, -38_177, -38_275, 0, 0),
    (-196_340, -144_907, -196_340, 0, 0),
    (-1_484_143, -1_626_436, -1_484_143, 0, 0),
    (-285_001, -97_807, -285_001, 0, 0),
    (-175_672, -391_858, -175_672, 0, 0),
    (-5_366_573, -5_476_005, -5_366_573, 0, 0),
    (-21_663, -20_746, -63_265, 0, 0),
    (-108_806, -31_654, -232_682, 360, 8),
    (-5_845_050, -103_552, -551_253, 2_400, 10),
];

/// The same nine settings under the rules of PART ONE of the 21:00 decisions (`part_one`: no
/// least position, no cover before the action): the borrowers' loss, the longest outside, the
/// walker's sales ended. Beside `NO_DEFAULT_WALK`'s second, fourth and fifth figures, the cost
/// of points 5 and 6.
const NO_DEFAULT_WALK_PART_ONE: [(i128, u32, u32); 9] = [
    (-38_177, 0, 0),
    (-144_939, 60, 0),
    (-1_626_680, 0, 0),
    (-97_110, 0, 0),
    (-391_916, 0, 0),
    (-5_476_005, 0, 0),
    (-20_746, 0, 0),
    (-31_654, 360, 8),
    (-103_552, 2_400, 10),
];

/// `adv_no_default_walk`, pinned: with the band read at twice the speed limit (`BandTwice`:
/// a band of 5% beside the default margin, what rule 21's tie refuses), the steps after which
/// I16 did not hold, the worst unpaid on the way and K6's books, a row a setting.
const BAND_TWICE: [(u32, u64, u64); 9] = [
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (1, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
];

/// I16 in the nine walk settings (run 5): the rules before the 21:00 decisions beside the
/// rules as they stand (interest charged in full).
#[test]
fn adv_no_default_walk() {
    let tenth = held_less("tenth steps    ", Fault::CoverNotToInside);
    let (mut got, mut twice, mut one) = (vec![], vec![], vec![]);
    for (n, owed) in [(1u32, 10_000_000u64), (1, 40_000_000), (20, 40_000_000)] {
        for gap in [6u32, 60, 600] {
            // Before 21:00: eight settings hold it; the ninth does not (pinned: the first failure).
            let written = if (n, gap) == (20, 600) {
                let r = no_default_walk(before_2100(), n, owed, gap);
                let first = r.first_default.as_ref().map(|f| (f.0, f.1));
                assert_eq!(
                    (r.defaults, first, r.unpaid_worst, r.booked),
                    (12, Some((132, 3_601)), 145_372, 0),
                    "{:?}",
                    r.first_default
                );
                r
            } else {
                holds_no_default(before_2100(), n, owed, gap)
            };
            // Under the rules all nine hold it, with K3's tenth steps planted too.
            let held = holds_no_default(ADOPTED, n, owed, gap);
            let steps = holds_no_default(tenth, n, owed, gap);
            let part = holds_no_default(part_one(), n, owed, gap);
            println!(
                "adv-no-default, part one beside the rules: {n:>2} long(s) owing {owed}, blocks {gap:>3} s: borrowers {:>+9} | {:>+9}, covers {:>2} | {:>2}, longest outside {:>4} s | {:>4} s, sales ended {:>2} | {:>2}, walker {:>+9} | {:>+9}",
                part.borrowers_worth, held.borrowers_worth, part.covers, held.covers, part.oldest, held.oldest, part.ended, held.ended, part.driver, held.driver
            );
            one.push((part.borrowers_worth, part.oldest, part.ended));
            println!(
                "adv-no-default: {n:>2} long(s) owing {owed}, blocks {gap:>3} s: before 21:00 broke I16 after {:>2} steps, unpaid on the way {:>6}, {:>2} covers, borrowers {:>+9}, walker {:>+9} | the rules: {:>2} covers, longest outside {:>4} s, {:>2} of 12 sales ended, borrowers {:>+9}, walker {:>+9}, pool {:>+6} | with tenth steps: borrowers {:>+9}",
                written.defaults, written.unpaid_worst, written.covers, written.borrowers_worth, written.driver,
                held.covers, held.oldest, held.ended, held.borrowers_worth, held.driver, held.pool, steps.borrowers_worth
            );
            got.push((
                written.borrowers_worth,
                held.borrowers_worth,
                steps.borrowers_worth,
                held.oldest,
                held.ended,
            ));
            let wide = no_default_walk(planted(Fault::BandTwice), n, owed, gap);
            println!(
                "    the band read at 5%: I16 broken after {} steps, unpaid on the way {}, K6 booked {}, borrowers {:+}",
                wide.defaults, wide.unpaid_worst, wide.booked, wide.borrowers_worth
            );
            twice.push((wide.defaults, wide.unpaid_worst, wide.booked));
            // C4's bound (run 5, 22:30, B) never binds in the nine walks: every cover comes
            // in time, nothing is forgone.
            println!(
                "    C4's bound under the rules: {} clock steps charged less than was due, {} not charged",
                held.cut, held.forgone
            );
            assert_eq!((held.cut, held.forgone), (0, 0));
        }
    }
    println!("{got:?}\n{twice:?}");
    assert_eq!(got, NO_DEFAULT_WALK);
    assert_eq!(one, NO_DEFAULT_WALK_PART_ONE);
    assert_eq!(twice, BAND_TWICE);
}

// ---------------------------------------------------------------------------
// Run 5, the coordinator's 22:30 decisions A and B (the 21:00 decision's point 3 before them):
// K1 follows the interest in every clock step; interest is not charged past what the weakest
// can pay. MEASURED: the pokes at the line, and the crowd.

/// What hours of pokes came to for a long at its line.
#[derive(Debug, PartialEq)]
struct Pokes {
    /// The hour after whose poke "no default" first did not hold (None: it held throughout).
    broke: Option<u32>,
    /// Hours that ended with her outside her line; cover steps; K6's books; the worst that
    /// covering everything whole would have left unpaid; what she owed first and last.
    outside: u32,
    covers: u32,
    booked: u64,
    unpaid: u64,
    owed: [u64; 2],
    /// C4's bound: the first hour whose poke charged less than the interest due, the hours
    /// that did, and the interest not charged (it is not carried).
    bound: Option<u32>,
    bound_hours: u32,
    forgone: u64,
}

/// Ann is long `buy` quote at her line. Nobody trades: one poke an hour for `hours` hours.
/// Then a taker buys 1,000 base.
fn pokes_at_the_line(rules: Rules, buy: u64, hours: u32) -> Pokes {
    let mut w = market(rules, 30_000_000);
    w.long("ann", 2 * buy, buy);
    w.withdraw_to_the_line("ann", 0);
    let first = owes(&w, "ann");
    let (mut broke, mut outside, mut bound, mut bound_hours) = (None, 0, None, 0);
    for h in 1..=hours {
        w.wait(HOUR);
        let cut = w.bound;
        poke(&mut w);
        outside += !inside(&w, "ann") as u32;
        if broke.is_none() && w.defaults > 0 {
            broke = Some(h);
        }
        if w.bound > cut {
            bound.get_or_insert(h);
            bound_hours += 1;
        }
    }
    w.wait(6);
    w.buy("tak", 1_000);
    Pokes {
        broke,
        outside,
        covers: w.covers,
        booked: w.booked,
        unpaid: w.worst.1,
        owed: [first, owes(&w, "ann")],
        bound,
        bound_hours,
        forgone: w.forgone,
    }
}

/// The rules, then A planted off (no K1 after a clock step's interest), then B planted off
/// (the interest in full), then both (the rules before the 22:30 decisions).
fn clock_rules() -> [Rules; 4] {
    [
        ADOPTED,
        less("A off          ", Fault::ClockNoCover),
        less("B off          ", Fault::InterestBoundOff),
        Rules {
            name: "A and B off    ",
            faults: Faults::one(Fault::ClockNoCover).with(Fault::InterestBoundOff),
            ..ADOPTED
        },
    ]
}

/// THE PROMISE of the pokes under the rules: nobody is ever left short, nothing is booked,
/// and she is never outside her line at an hour's end (K1 followed the interest).
fn pokes_hold(rules: Rules, buy: u64, hours: u32) -> Pokes {
    let r = pokes_at_the_line(rules, buy, hours);
    assert_eq!(
        (r.broke, r.booked, r.unpaid, r.outside),
        (None, 0, 0, 0),
        "{}: {r:?}",
        rules.name
    );
    r
}

/// THE PROMISE of B alone (A planted off, with `more` planted beside it): with pokes and no
/// cover after them the bound alone keeps "no default", and it does not bind before it must
/// (she can be covered in full for more than a hundred hours at the ceiling).
fn the_bound_alone_holds(more: &[Fault], hours: u32) -> Pokes {
    let rules = Rules {
        name: "A off          ",
        faults: more
            .iter()
            .fold(Faults::one(Fault::ClockNoCover), |s, f| s.with(*f)),
        ..ADOPTED
    };
    let r = pokes_at_the_line(rules, 20_000_000, hours);
    assert_eq!((r.broke, r.booked), (None, 0), "{more:?}: {r:?}");
    assert!(r.bound.is_some_and(|h| h > 100), "{more:?}: {r:?}");
    r
}

/// `adv_interest_in_full`, pinned: 5,000,000 owed (under the target: the rate falls to its
/// floor) and 20,000,000 (over it: the rate climbs to its ceiling in four days), thirty days
/// of one poke an hour; a row for each of `clock_rules`: (I16 first broken after hour, hours
/// ended outside, cover steps, K6 booked, worst unpaid, owed first and last, the bound's first
/// hour, its hours, interest not charged).
type PokesRow = (
    Option<u32>,
    u32,
    u32,
    u64,
    u64,
    [u64; 2],
    Option<u32>,
    u32,
    u64,
);
const POKES: [[PokesRow; 4]; 2] = [
    [
        (None, 0, 2, 0, 0, [5_005_000, 4_987_439], None, 0, 0),
        (None, 720, 1, 0, 0, [5_005_000, 4_988_740], None, 0, 0),
        (None, 0, 2, 0, 0, [5_005_000, 4_987_439], None, 0, 0),
        (None, 720, 1, 0, 0, [5_005_000, 4_988_740], None, 0, 0),
    ],
    [
        (None, 0, 593, 0, 0, [20_020_000, 7_238_581], None, 0, 0),
        (
            None,
            720,
            1,
            0,
            0,
            [20_020_000, 17_958_608],
            Some(137),
            584,
            6_908_023,
        ),
        (None, 0, 593, 0, 0, [20_020_000, 7_238_581], None, 0, 0),
        (
            Some(137),
            720,
            1,
            4_113_408,
            4_094_744,
            [20_020_000, 0],
            None,
            0,
            0,
        ),
    ],
];

/// The 22:30 decisions A and B, measured on the smallest case that broke "no default" before
/// them: a long at her line and one poke an hour, nobody trading. UNDER THE RULES K1 follows
/// each hour's interest: she is never outside at an hour's end, nothing is left short, the
/// bound never binds (nothing is forgone). WITH A PLANTED OFF the bound alone holds it: she
/// stands outside her line every hour, and from the hour she could no longer be covered in
/// full the interest is cut (lenders forgo it; pinned). WITH B PLANTED OFF K1 alone holds
/// it here (one position: the two cover steps an action may make are enough). WITH BOTH OFF
/// it is the case as it was: she cannot be covered in full from hour 137 and K6 books
/// 4,113,408 at the taker's buy.
#[test]
fn adv_interest_in_full() {
    let mut got = vec![];
    for buy in [5_000_000u64, 20_000_000] {
        let mut rows = vec![];
        for rules in clock_rules() {
            let r = if rules == ADOPTED {
                pokes_hold(rules, buy, 30 * 24)
            } else {
                pokes_at_the_line(rules, buy, 30 * 24)
            };
            println!(
                "adv-interest-in-full, {}: ann owes {} at her line; 720 hours of one poke an hour: I16 first broken after hour {:?}; {} hours ended with her outside; {} cover steps; K6 booked {}; worst unpaid {}; she owes {} in the end; the bound first cut the interest in hour {:?}, in {} hours, {} not charged.",
                rules.name, r.owed[0], r.broke, r.outside, r.covers, r.booked, r.unpaid, r.owed[1], r.bound, r.bound_hours, r.forgone
            );
            rows.push((
                r.broke,
                r.outside,
                r.covers,
                r.booked,
                r.unpaid,
                r.owed,
                r.bound,
                r.bound_hours,
                r.forgone,
            ));
        }
        // Either rule alone keeps this case; the rules forgo nothing in it.
        assert_eq!((rows[0].6, rows[0].8), (None, 0), "{rows:?}");
        for row in &rows[..3] {
            assert_eq!((row.0, row.3), (None, 0), "{rows:?}");
        }
        got.push(rows);
    }
    println!("{got:?}");
    assert_eq!(the_bound_alone_holds(&[], 200).bound, POKES[1][1].6);
    assert_eq!(got, POKES);
}

/// What a crowd at the line came to.
#[derive(Debug, PartialEq)]
struct Crowd {
    /// The hour after whose poke somebody could not be covered in full (None: never), and
    /// the hours that ended so; K6's books; cover steps; the most positions outside their
    /// line at an hour's end.
    broke: Option<u32>,
    short_hours: u32,
    booked: u64,
    covers: u32,
    outside_most: u32,
    /// C4's bound: the first hour it cut the charge, the hours it did, the interest not
    /// charged; and what the crowd owed at first.
    bound: Option<u32>,
    bound_hours: u32,
    forgone: u64,
    owed: u64,
    /// The first step that left somebody short, as I16 says it.
    first: Option<String>,
    /// THE INTEREST DUE over all the hours: C4's figure of every hour's poke, before the
    /// bound (what was charged and what was not, together). And THE LARGEST SHORTFALL at any
    /// hour's end: the atoms of one position's debt that I16's test says its collateral does
    /// not repay (0: nobody was ever short).
    due: u64,
    shortfall: u64,
}

/// `n` longs of 100,000 quote each, all at their line in one block, the rate at its ceiling
/// (floor, initial and ceiling 5,000,000 ppm a year); nobody trades; one poke an hour, whose
/// clock step makes at most `covers_per_action` (2) cover steps.
fn crowd(rules: Rules, n: u32, hours: u32, held: bool) -> Crowd {
    crowd_of(rules, n, hours, held, 100_000, None)
}

/// `crowd` with every long buying `each` base on credit (100,000 in `crowd`), and with the
/// market's `penalty_ppm` and its two margins set (None: the defaults).
fn crowd_of(
    rules: Rules,
    n: u32,
    hours: u32,
    held: bool,
    each: u64,
    penalty: Option<(u32, u32)>,
) -> Crowd {
    let mut w = market(rules, n as u64 * each + 1_000_000);
    w.quick = true;
    // (A world that is only measured: what breaks is counted, not asserted.)
    w.held = w.held && held;
    set(&mut w, &|p| {
        p.rate_floor_ppm = p.rate_ceiling_ppm;
        p.rate_initial_ppm = p.rate_ceiling_ppm;
        if let Some((penalty, margin)) = penalty {
            p.penalty_ppm = penalty;
            p.maintenance_margin_ppm = margin;
            p.creation_margin_ppm = p.creation_margin_ppm.max(margin);
        }
    });
    assert!(params(&w).holds(), "the tie does not allow this market");
    let names: Vec<String> = (0..n).map(|i| format!("crowd{i}")).collect();
    for who in &names {
        for token in [BASE, QUOTE] {
            w.m.ledger
                .fund(&Address::spot(who), token, RICH, terms::SPOT);
            w.ok(who, Action::Two(Action2::OpenMargin { market: MK, token }));
        }
        w.long(who, 2 * each, each);
    }
    for who in &names {
        w.withdraw_to_the_line(who, 0);
    }
    let owed = w.m.s2.markets[&MK].debt[1].sd;
    let mut r = Crowd {
        broke: None,
        short_hours: 0,
        booked: 0,
        covers: 0,
        outside_most: 0,
        bound: None,
        bound_hours: 0,
        forgone: 0,
        owed,
        first: None,
        due: 0,
        shortfall: 0,
    };
    for h in 1..=hours {
        w.wait(HOUR);
        let (cut, short) = (w.bound, w.defaults);
        {
            // C4's figure of this hour's clock step, read from the state before it.
            let m2 = &w.m.s2.markets[&MK];
            let d = &m2.debt[1];
            let dt = w.now - m2.time;
            r.due += ex_model::debt::interest(d.sd, d.rate, dt, m2.params.accrue_max, d.icarry).0;
        }
        poke(&mut w);
        let worst = ex_model::check2::largest_shortfall(&w.m);
        r.shortfall = r.shortfall.max(worst.map_or(0, |s| s.3));
        if w.defaults > short {
            r.broke.get_or_insert(h);
            r.short_hours += 1;
        }
        if w.bound > cut {
            r.bound.get_or_insert(h);
            r.bound_hours += 1;
        }
        let out = names.iter().filter(|who| !inside(&w, who)).count() as u32;
        r.outside_most = r.outside_most.max(out);
    }
    r.booked = w.booked;
    r.covers = w.covers;
    r.forgone = w.forgone;
    r.first = w.first_default.as_ref().map(|f| f.2.clone());
    if n == 1 {
        println!(
            "adv-crowd: the rate is {} ppm a year at the end",
            w.m.s2.markets[&MK].debt[1].rate
        );
    }
    r
}

/// THE PROMISE of the crowd under the rules, at every size (1 to 40 and 150, 200 in the
/// suite; 300, 400 in `adv_crowd_long`): nobody is ever left short, not by an atom, and K6
/// books nothing; and one position alone is covered every hour, so nothing is forgone.
/// (Past 100 at the line it holds by C4b's ppm more, the 19 Dec 01:20 decision, shape (a):
/// with I16's own test planted for it, 150 at the line are short by an atom from hour 71.)
fn crowd_holds(rules: Rules, n: u32, hours: u32) -> Crowd {
    let r = crowd(rules, n, hours, true);
    assert_eq!((r.broke, r.booked), (None, 0), "{n} at the line: {r:?}");
    assert!(n > 1 || r.forgone == 0, "one at the line: {r:?}");
    r
}

fn crowd_report(sizes: &[u32], held: bool) -> Vec<(u32, Crowd, Crowd)> {
    let alone = less("A alone (B off)", Fault::InterestBoundOff);
    let mut got = vec![];
    for n in sizes {
        let hours = 240.max(3 * n);
        let started = std::time::Instant::now();
        let a = crowd(alone, *n, hours, false);
        let both = if held {
            crowd_holds(ADOPTED, *n, hours)
        } else {
            crowd(ADOPTED, *n, hours, false)
        };
        println!(
            "adv-crowd: {n:>3} at the line owing {}, {hours} hours of one poke an hour at the ceiling. A ALONE: short first after hour {:?}, {} hours short, K6 booked {}, {} cover steps, at most {} outside at an hour's end. A AND B: short {:?}, booked {}, {} cover steps, at most {} outside; the bound first cut the interest in hour {:?}, in {} hours, {} not charged. ({} s)",
            a.owed, a.broke, a.short_hours, a.booked, a.covers, a.outside_most,
            both.broke, both.booked, both.covers, both.outside_most, both.bound, both.bound_hours, both.forgone,
            started.elapsed().as_secs()
        );
        println!(
            "    {n:>3} at the line. THE INTEREST DUE over the {hours} hours: A alone {} (all of it charged), A and B {} ({} of it not charged). THE LARGEST SHORTFALL at an hour's end, in atoms of one position's debt: A alone {}, A and B {}.",
            a.due, both.due, both.forgone, a.shortfall, both.shortfall
        );
        println!(
            "    A and B, {} hours short; the first: {:?}\n    A alone, the first: {:?}",
            both.short_hours, both.first, a.first
        );
        got.push((*n, a, both));
    }
    got
}

/// The 22:30 decisions A and B, THE CROWD: N positions all at their line, one poke an hour
/// at the rate's ceiling, N from 1 to 20 times `covers_per_action`. Does anybody go short
/// with A alone (K1 after the interest, two cover steps an action, B planted off)? At these
/// sizes nobody does, with A alone or with A and B (asserted for A and B), and the bound
/// never binds. Pinned. The sizes beyond: `adv_crowd_long`, measured, with its finding.
#[test]
fn adv_crowd() {
    let got = crowd_report(&[1, 2, 10, 40], true);
    println!("{got:?}");
    assert_eq!(
        got.iter()
            .map(|(n, a, b)| (
                *n,
                (a.broke, a.short_hours, a.booked, a.covers, a.outside_most),
                (b.covers, b.outside_most, b.bound, b.bound_hours, b.forgone)
            ))
            .collect::<Vec<_>>(),
        CROWD
    );
}

type CrowdRow = (
    u32,
    (Option<u32>, u32, u64, u32, u32),
    (u32, u32, Option<u32>, u32, u64),
);
const CROWD: [CrowdRow; 4] = [
    (1, (None, 0, 0, 10, 0), (10, 0, None, 0, 0)),
    (2, (None, 0, 0, 20, 0), (20, 0, None, 0, 0)),
    (10, (None, 0, 0, 100, 8), (100, 8, None, 0, 0)),
    (40, (None, 0, 0, 346, 38), (346, 38, None, 0, 0)),
];

/// THE CROWD PAST 100 (run 5, the coordinator's 19 Dec 01:20 decision, shape (a)): 150 and
/// 200 at the line, where under I16's own test a position was left short by one atom of its
/// own debt (from hour 71 and from hour 64). With the ppm more of C4b's test nobody is ever
/// short and K6 books nothing (asserted); what it costs lenders is the interest not charged,
/// pinned beside the figures before (a): 67,703 of 15,015,000 owed and 1,618,073 of
/// 20,020,000.
#[test]
fn adv_crowd_past_100() {
    let mut got = vec![];
    for n in [150u32, 200] {
        let started = std::time::Instant::now();
        let r = crowd_holds(ADOPTED, n, 3 * n);
        println!(
            "adv-crowd-past-100: {n} at the line owing {}, {} hours of one poke an hour at the ceiling: short {:?}, K6 booked {}, {} cover steps, at most {} outside at an hour's end; the bound first cut the interest in hour {:?}, in {} hours, {} not charged ({} s)",
            r.owed, 3 * n, r.broke, r.booked, r.covers, r.outside_most, r.bound, r.bound_hours, r.forgone,
            started.elapsed().as_secs()
        );
        got.push((
            n,
            r.covers,
            r.outside_most,
            r.bound,
            r.bound_hours,
            r.forgone,
        ));
    }
    assert_eq!(got, CROWD_PAST_100);
}

/// (N, cover steps, most outside at an hour's end, the first hour the bound cut the
/// interest, the hours it did, the interest not charged.)
const CROWD_PAST_100: [(u32, u32, u32, Option<u32>, u32, u64); 2] = [
    (150, 900, 149, Some(71), 12, 70_683),
    (200, 1_200, 199, Some(64), 196, 1_625_722),
];

/// SEARCH (R1, measuring only): the crowd at a penalty of 10% with small positions, under the
/// bound's ppm taken of 1,000,000 (101) and under the rules (111). `EX_CROWD10`: a list of
/// `n:each:hours:margin` (the maintenance margin in ppm, 1,250,000 when left out).
#[test]
#[ignore]
fn adv_crowd_ten_percent_search() {
    let list = std::env::var("EX_CROWD10").unwrap_or_else(|_| "150:10000:450".to_string());
    for item in list.split(',') {
        let f: Vec<u64> = item
            .split(':')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        let (n, each, hours) = (f[0] as u32, f[1], f[2] as u32);
        let market = Some((100_000, f.get(3).copied().unwrap_or(1_250_000) as u32));
        let started = std::time::Instant::now();
        let of_one = crowd_of(
            less("B of one", Fault::InterestBoundOfOne),
            n,
            hours,
            false,
            each,
            market,
        );
        let rules = crowd_of(ADOPTED, n, hours, false, each, market);
        let exact = crowd_of(
            less("B exact", Fault::InterestBoundExact),
            n,
            hours,
            false,
            each,
            market,
        );
        println!(
            "crowd10 {n} x {each}: I16's own test, nothing more: short first {:?}, {} hours, largest shortfall {}, bound first {:?} in {} hours",
            exact.broke, exact.short_hours, exact.shortfall, exact.bound, exact.bound_hours
        );
        println!(
            "crowd10 {n} x {each}, {hours} h, market {market:?}: owed {}; 101: short first {:?}, {} hours, largest shortfall {}, bound first {:?} in {} hours, first: {:?}; 111: short {:?}, {} hours, shortfall {}, bound first {:?} in {} hours, not charged {} of {} due ({} s)",
            of_one.owed, of_one.broke, of_one.short_hours, of_one.shortfall, of_one.bound, of_one.bound_hours, of_one.first,
            rules.broke, rules.short_hours, rules.shortfall, rules.bound, rules.bound_hours, rules.forgone, rules.due,
            started.elapsed().as_secs()
        );
    }
}

/// The crowd at sizes too long for the suite (`EX_CROWD`, a list; default 300, 400).
/// A alone (C4b planted off) is MEASURED and printed; under the rules NOBODY IS SHORT and K6
/// books nothing, ASSERTED (the 19 Dec 01:20 decision, shape (a); before it a position was
/// left short by one atom of its own debt from 150 at the line on: CONTRACT-NOTES.md,
/// "The 22:30 decisions"; actions-2.md C4b).
#[test]
#[ignore]
fn adv_crowd_long() {
    let sizes: Vec<u32> = std::env::var("EX_CROWD")
        .ok()
        .map(|t| t.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![300, 400]);
    println!("{:?}", crowd_report(&sizes, true));
}
