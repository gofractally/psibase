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

fn poke(w: &mut World) {
    w.ok("kee", Action::Two(Action2::Poke { market: MK }));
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

/// Hours pass, a poke in each, until interest has put `who` outside the line.
fn until_outside(w: &mut World, who: &str) {
    for _ in 0..500 {
        if !inside(w, who) {
            return;
        }
        w.wait(HOUR);
        poke(w);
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
    let (sold, _, stopped) = w.sell("mal", POOL);
    assert_eq!(stopped, 3, "the band did not end the push");
    assert_eq!(
        cover(&mut w, "kee", 1).err().as_deref(),
        Some("nothing to cover"),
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
    for who in GRIEFERS {
        until_outside(&mut w, who);
    }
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
    unpaid_inside: u64,
}

/// Ann is long at her line with a thousandth to spare. Mal borrows 25%
/// of the quote reserve above her; his second account covers her; then
/// the pool is traded back to the price outside by mal himself (`alone`)
/// or by an arbitrageur. `holder`: the pool's shares are the attacker's.
/// `rounds`: the blocks in which his second account covers (1: the one block of the borrow).
fn weakest(rules: Rules, protect: bool, alone: bool, holder: bool, rounds: u32) -> Weakest {
    let mut w = market(rules, 60_000_000);
    if protect {
        set(&mut w, &|p| p.protect_weakest = true);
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
    // (b), the pool alone, asks much of him at this size: 100,000,000 base against 25,000,000 owed.
    w.ok(
        "mal",
        Action::ToMargin {
            market: MK,
            token: BASE,
            amount: 100_000_000,
        },
    );
    let refused = borrow(&mut w, "mal", 25_000_000).err();
    if protect {
        // (g): the weakest is another account's and was inside before the action.
        assert_eq!(
            refused.as_deref(),
            Some("over the margin limit"),
            "the borrow that puts ann outside was not refused"
        );
    } else {
        assert_eq!(refused, None);
        assert!(!inside(&w, "ann"), "the borrow did not reach her");
    }
    let mut covers = if refused.is_none() {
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
        unpaid_inside: w.worst_inside,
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

#[test]
fn adv_weakest() {
    for (protect, alone, holder) in [
        (false, true, false),
        (false, false, false),
        (false, true, true),
        (true, true, false),
    ] {
        let r = weakest(ADOPTED, protect, alone, holder, 1);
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

/// The residual of run 3's K2a tables, measured: positions with no lend
/// level in reach while a seller walks the pool to the band's edge in
/// every block. As written, and under each candidate.
#[test]
fn adv_walk_residual() {
    type Tweak = (&'static str, fn(&mut MarginParams));
    let candidates: [Tweak; 6] = [
        (
            "as written (2 covers an action, steps of 10%, band 2.5%)",
            as_written,
        ),
        ("covers_per_action 8", |p| p.covers_per_action = 8),
        ("cover_step_ppm 250,000", |p| p.cover_step_ppm = 250_000),
        ("cover_step_ppm 1,000,000 (whole)", |p| {
            p.cover_step_ppm = 1_000_000
        }),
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
                    walk_as_written(ADOPTED, n, owed, gap)
                } else {
                    backlog(
                        ADOPTED,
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
                ADOPTED,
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
                ADOPTED,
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

fn shaped(shape: CoverWorst) -> Rules {
    Rules {
        worst: shape,
        ..ADOPTED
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
    for _ in 0..(30 * DAY / 600) {
        w.wait(600);
        let (next, out) = w.m.step(w.now, "kee", &poke).expect("a poke");
        if let Err(t) = check_invariants(&w.m, "kee", &poke, &next, &out) {
            return Some(t);
        }
        w.m = next;
    }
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
    set(&mut w, &|p| p.speed_ppm = 0);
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
    println!("the reserve against what is lent: the cover's steps (owed, raised, sold, loss, (reserve, lent) after): {steps:?}");
    (sold, later, more, figures(&w))
}

const LENT_WHOLE: Lent = (
    (3, (40_040_000, 40_040_000)),
    (40_040_000, 40_040_038),
    (0, 0, 9),
    (40_000, 0),
);

#[test]
fn the_reserve_against_what_is_lent() {
    // The hole. One sale takes the quote reserve to exactly what is lent, and the trade says
    // the band stopped it (`stopped = 3`). Ten minutes' interest: what is lent is 38 over the
    // reserve. While it is so the pool pays out no quote to a trade (`nothing done`). (The
    // world runs the per-step checks: the statement that holds, "not further under than it
    // was but by the clock step's interest and the covers' rounding", accepts all of it.)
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
// adv-notice-left: a notice that has run out and that nobody ends (W as written; run 5,
// the coordinator's (xii) withdrawn). What it costs the positions that stand on the level,
// and what it costs the lender who leaves it.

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
    /// What the first lender's order earned from the end of its notice to the second notice.
    earned: u64,
}

/// Ann and bea each owe 6,000,000 quote and stand, with 1% to spare, on ONE lendable bid
/// level just under the price: two orders of 10,000,000 quote, len1's and len2's. Len1
/// gives notice; the borrowers add collateral for the day. A day later the notice has run
/// out. It is ended at once by a keeper (`ended_at_once`), or nobody ends it. `left`
/// seconds later the borrowers stand on len2's order again with 1% to spare, and len2
/// gives notice. From there a keeper pokes and covers every hour for the day of that notice.
fn notice_left(rules: Rules, left: u32, ended_at_once: bool) -> Left {
    let mut w = market(rules, 20_000_000);
    w.quick = true;
    for who in ["ann", "bea"] {
        w.long(who, 36_000_000, 6_000_000);
    }
    w.ok("mm", Action::CancelAll { market: MK });
    let a = w.lend_bid("len1", 1014, 10_000_000);
    let b = w.lend_bid("len2", 1014, 10_000_000);
    for who in ["ann", "bea"] {
        w.withdraw_to_the_line(who, 10_000);
    }
    w.ok("len1", Action::Two(Action2::GiveNotice { order: a }));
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
    let hourly = |w: &mut World, hours: u32| {
        for _ in 0..hours {
            w.wait(HOUR);
            poke(w);
            w.cover_all("kee");
        }
    };
    hourly(&mut w, 24);
    let ends = w.m.s2.lend_orders[&a].notice_ends;
    assert!(ends != 0 && ends <= w.now, "len1's notice has run out");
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
    let earned_then = interest(&w);
    let end_a = Action::Two(Action2::EndNotice { order: a });
    if ended_at_once {
        w.ok("kee", end_a.clone());
    } else {
        // Nothing holds len1's funds but len1: the order is free to leave (L2), un-ended.
        assert!(w.m.free_order(a), "an order whose notice ran out may leave");
    }
    hourly(&mut w, left / HOUR);
    for who in ["ann", "bea"] {
        w.withdraw_to_the_line(who, 10_000);
    }
    let size = |m: &ex_model::Model| m.walk_w(MK, 1).iter().map(|x| x.2).sum::<u64>();
    let whole = w.m.order_figures(b).expect("len2's order").0;
    // THE PROMISE (the level's noticed part is never under 0): beside a notice that ran out,
    // however long ago, an order that gave no notice counts whole.
    assert_eq!(
        size(&w.m),
        whole,
        "an order that gave no notice counts whole"
    );
    let earned = interest(&w) - earned_then;
    let start = w.worth("ann");
    w.ok("len2", Action::Two(Action2::GiveNotice { order: b }));
    let counted = size(&w.m);
    // THE PROMISE (anybody mends it with one action): with the notice that ran out ended,
    // the notice just given counts whole. Asked of a copy where it was left.
    let mended = if ended_at_once {
        counted
    } else {
        size(&w.m.step(w.now, "kee", &end_a).expect("anybody ends it").0)
    };
    assert_eq!(mended, whole, "ended, the notice just given counts whole");
    let mut r = Left {
        counted,
        whole,
        first: None,
        steps: 0,
        ann: [0; 4],
        earned,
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
            poke(&mut w);
        }
    }
    r
}

/// (how long the notice was left, ended at once, left un-ended), run 5.
const NOTICE_LEFT: [(u32, Left, Left); 3] = [
    (
        HOUR,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 14,
            ann: [0, 11_820, 23_546, 38_022],
            earned: 0,
        },
        Left {
            counted: 9_583_333,
            whole: 10_000_000,
            first: Some(1),
            steps: 14,
            ann: [0, 22_732, 35_987, 37_478],
            earned: 80,
        },
    ),
    (
        DAY,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 14,
            ann: [0, 12_154, 24_242, 39_586],
            earned: 0,
        },
        Left {
            counted: 0,
            whole: 10_000_000,
            first: Some(0),
            steps: 14,
            ann: [34_846, 35_373, 36_078, 38_291],
            earned: 2_360,
        },
    ),
    (
        10 * DAY,
        Left {
            counted: 10_000_000,
            whole: 10_000_000,
            first: Some(2),
            steps: 14,
            ann: [0, 31_979, 59_941, 98_928],
            earned: 0,
        },
        Left {
            counted: 0,
            whole: 10_000_000,
            first: Some(0),
            steps: 14,
            ann: [32_976, 44_563, 56_188, 81_856],
            earned: 262_065,
        },
    ),
];

#[test]
fn adv_notice_left() {
    // 10,000,000 * 23 / 24: an hour past its end, the first notice takes an hour's worth
    // (3,600 of 86,400) from the second, which was given this block.
    assert_eq!(10_000_000u64 * 82_800 / 86_400, 9_583_333);
    for (left, ended, un) in NOTICE_LEFT {
        let (e, u) = (
            notice_left(ADOPTED, left, true),
            notice_left(ADOPTED, left, false),
        );
        println!("adv-notice-left: a notice that ran out, for {} h before the level's other lender gives notice. Ended at once: the second notice counts {} of {}; ann's position is first covered {:?} h after it; she is worth less by {:?} at 0, 6, 12 and 24 h; {} cover steps in the day. LEFT UN-ENDED: it counts {}; first covered {:?} h after it; worth less by {:?}; {} cover steps. The lender who left it earned {} more interest on his 10,000,000 than had it been ended, and could cancel at any time.", left / HOUR, e.counted, e.whole, e.first, e.ann, e.steps, u.counted, u.first, u.ann, u.steps, u.earned);
        assert_eq!((&e, &u), (&ended, &un), "left for {left} s");
        // What is measured, as relations: left un-ended the position is covered no later, and
        // from a day on the second notice counts nothing from its first second.
        assert!(u.first <= e.first);
        assert_eq!(e.earned, 0, "ended, the order earns no more");
        if left >= DAY {
            assert_eq!((u.counted, u.first), (0, Some(0)));
        }
    }
    println!("adv-notice-left: gains: the lender who leaves his notice un-ended (his order stays in `SL` and earns; he may cancel when he likes) and whoever covers. Loses: the positions that stand on the level, their warning: after a day the next notice of the level counts nothing at once. By the end of that notice's day both runs have covered about as much. Avoidable: yes, by anybody, with one `endNotice`; the borrower is the one with a reason to send it.");
}

// ---------------------------------------------------------------------------
// No vanity.

fn red(name: &str, f: impl FnOnce() + std::panic::UnwindSafe) {
    assert!(
        std::panic::catch_unwind(f).is_err(),
        "{name}: the promise held with its fault planted"
    );
}

#[test]
fn each_promise_fails_with_its_fault() {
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
    // Run 5: W as written, a notice that ran out and nobody ended.
    red("adv-notice-left, the formula not applied", || {
        assert_eq!(
            notice_left(planted(Fault::RunOutCountsNothing), HOUR, false),
            NOTICE_LEFT[0].2
        )
    });
    red("adv-notice-left, no clamp at 0", || {
        drop(notice_left(planted(Fault::NoticeNotClamped), DAY, false))
    });
    red("adv-notice-left, ending does not mend", || {
        drop(notice_left(
            planted(Fault::EndNoticeKeepsWeight),
            HOUR,
            false,
        ))
    });
    red("cover-worst, the switch off", || {
        cover_legs_keep_the_opening_edge(ADOPTED)
    });
    red("cover-worst, the edge of the carried average", || {
        cover_legs_keep_the_opening_edge(shaped(CoverWorst::Edge))
    });
}
