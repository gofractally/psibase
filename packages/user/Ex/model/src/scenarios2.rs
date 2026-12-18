//! Stage 2's scripts (vectors-2.md): the conformance families of the
//! sub-stages built, 2a, 2b and 2f, and of rules 20 and 21. INPUTS ONLY, as
//! scenarios.rs: every `expect` and `final` is written by the model; the
//! pinned and hand-computed figures are held by tests/hand2.rs.
//!
//! Every vector here states `config.open`: that makes it a stage 2 vector
//! (vector2.rs). The usual market is stage 1's: 1,000,000,000 base and
//! 100,000,000,000 quote (price 100), fee 1,000 ppm, created by alice at
//! time 1000. The queue's market has 100,000,000 shares, the size of
//! actions-2.md's pin of rule 18s.

use crate::params::MarginParams;
use crate::scenarios::*;
use crate::vector2::params_json;
use serde_json::{json, Value};

const MARGIN: u32 = 1;
const BAND: u32 = 2;
const QUEUE: u32 = 32;
/// Every part of 2a to 2d and 2f: MARGIN, BAND, BORROW, COVER, QUEUE.
const DEBT: u32 = 47;

fn s2(name: &str, rules: &[&str], note: &str, open: u32) -> V {
    let mut v = vec(name, rules, note);
    v.v["config"]["open"] = json!(open);
    v
}

impl V {
    /// The next step is `secs` after the last one.
    fn wait(mut self, secs: u32) -> V {
        self.clock = self.clock - 1 + secs;
        self
    }
    /// The next step is in the block of the last one.
    fn same(mut self) -> V {
        self.clock -= 1;
        self
    }
    /// `config.params`: the defaults new markets start with.
    fn defaults(mut self, fields: &[(&str, u64)]) -> V {
        let mut o = serde_json::Map::new();
        for (name, v) in fields {
            o.insert((*name).into(), json!(v));
        }
        self.v["config"]["params"] = Value::Object(o);
        self
    }
    /// The queue's market: 100,000,000 shares, all alice's.
    fn queue_market(self) -> V {
        self.people().step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1000))
    }
}

fn n(v: u64) -> String {
    v.to_string()
}
fn open_margin(market: u32, token: u32) -> Step {
    ("openMargin", json!({ "market": market, "token": token }))
}
fn credit(market: u32) -> Step {
    ("credit", json!({ "market": market }))
}
fn claim_exit(market: u32) -> Step {
    ("claimExit", json!({ "market": market }))
}
fn cancel_exit(market: u32) -> Step {
    ("cancelExit", json!({ "market": market }))
}
fn poke(market: u32) -> Step {
    ("poke", json!({ "market": market }))
}
fn set_open(bits: u32) -> Step {
    ("setOpen", json!({ "bits": bits }))
}
/// `setParams` with the defaults of actions-2.md P and these fields changed.
fn set_params(market: u32, fields: &[(&str, u64)]) -> Step {
    let mut p = MarginParams::default();
    for (name, v) in fields {
        assert!(p.set(name, *v), "no field {name}");
    }
    ("setParams", json!({ "market": market, "params": params_json(&p) }))
}
fn to_margin(market: u32, token: u32, amount: u64) -> Step {
    ("toMargin", json!({ "market": market, "token": token, "amount": n(amount) }))
}
fn to_spot(market: u32, token: u32, amount: u64) -> Step {
    ("toSpot", json!({ "market": market, "token": token, "amount": n(amount) }))
}
fn withdraw(market: u32, token: u32, amount: u64) -> Step {
    ("withdrawMargin", json!({ "market": market, "token": token, "amount": n(amount) }))
}
/// A take in margin mode.
fn take_m(market: u32, side: u8, amount: u64, worst: (u64, u64), at_least: u64) -> Step {
    take_as(market, 1, side, amount, worst, at_least)
}
fn set_reject(token: u32, on: bool) -> Step {
    ("tokens.setReject", json!({ "token": token, "on": on }))
}

pub fn all() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.extend(bits_and_params());
    out.extend(margin_account());
    out.extend(clock_and_band());
    out.extend(queue());
    out.extend(across());
    out.extend(rates());
    out
}

/// What a vector needs while BORROW and COVER are not in the build's `built`.
fn later_build(v: V) -> V {
    let mut v = v.model_only("`config.built` is 47: this vector opens BORROW, which needs COVER; a build that has 2c and 2d plays it as it stands.");
    v.v["config"]["built"] = json!(DEBT);
    v
}

// ----- C3: the rate ---------------------------------------------------------------

fn rates() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        later_build(s2(
            "rate-gate",
            &["C1", "C3", "20"],
            "C3's gate: the rate does not step before borrowing is open. The market is made at 1000 with BORROW closed; five whole periods later a poke runs the clock step and nothing of the rate moves (no event 7). `ex` opens BORROW at 19001: from then on the rate is `rate_initial_ppm` and `stepped` is 19001, which the market learns at its next clock step (20801: event 7 for both tokens, `stepped` 19001, the rate still 50,000). One period after 19001 it steps once: nothing is owed, so 5% down, to 47,500. A market made while BORROW is open starts at its own `createMarket`. BORROW closed again: no step, however long; opened again at 40004: the rate is back at `rate_initial_ppm` and steps from there.",
            35,
        ))
        .usual()
        .wait(18_000)
        .step("carol", poke(1))
        .step("ex", set_open(DEBT))
        .wait(1_800)
        .step("carol", poke(1))
        .wait(1_800)
        .step("carol", poke(1))
        .step("bob", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
        .wait(3_600)
        .step("carol", poke(2))
        .step("ex", set_open(DEBT - 4))
        .wait(7_200)
        .step("carol", poke(1))
        .at(40_004)
        .step("ex", set_open(DEBT))
        .wait(3_599)
        .step("carol", poke(1))
        .step("carol", poke(1))
        .done(),
    );
    out.push(
        later_build(s2(
            "rate-idle",
            &["C3"],
            "C3 with nothing owed (`u = 0`): `dev = 125,000 * (0 - 105,573) / 105,573 = -125,000`, clamped to -50,000: the rate falls 5% a period, each step from the rate the step before left (50,000; 47,500; 45,125; 42,868; ...), a step for every whole period that passed since `stepped` whatever the number of blocks, and it stops at `rate_floor_ppm` (5,000). A second action of the same block steps nothing.",
            DEBT,
        ))
        .usual()
        .wait(3_600)
        .step("carol", poke(1))
        .same()
        .step("carol", poke(1))
        .wait(3_599)
        .step("carol", poke(1))
        .wait(1)
        .step("carol", poke(1))
        .wait(10_800)
        .step("carol", poke(1))
        .wait(360_000)
        .step("carol", poke(1))
        .done(),
    );
    out.push(
        later_build(s2(
            "rate-catch-up",
            &["C3", "21"],
            "C3's bound: at most `rate_steps_max` steps are caught up in one clock step, and if more periods had passed `stepped` is the time of that clock step (the rest of the gap is not stepped later). With the floor at 1 and 512 steps allowed: 513 periods after `createMarket` one poke steps 512 times and `stepped` is the poke's time. Then with `rate_steps_max` 2 and a higher rate to see it: two periods and 100 s later two steps, `stepped` two periods on (not the poke's time); three periods and 100 s later two steps and `stepped` is the poke's time.",
            DEBT,
        ))
        .defaults(&[("rateFloorPpm", 1)])
        .usual()
        .wait(513 * 3_600)
        .step("carol", poke(1))
        .step("ex", set_params(1, &[("rateStepsMax", 2), ("rateFloorPpm", 40_000)]))
        .wait(7_300)
        .step("carol", poke(1))
        .wait(10_900)
        .step("carol", poke(1))
        .done(),
    );
    out
}

// ----- rules 20 and 21 ----------------------------------------------------------

fn bits_and_params() -> Vec<(String, Value)> {
    let mut out = vec![];
    let mut v = s2("open-bits-each", &["20"], "Rule 20 on a build that has MARGIN (1), BAND (2) and QUEUE (32): only `ex`; each bit the build lacks is `not built`; each bit it has opens, alone and together (event 17 says `open` and `built`); MARGIN, BAND and QUEUE are never cleared once set (`missing part`); the same bits again are accepted.", 0)
        .step("bob", set_open(1));
    for part in [4, 8, 16, 64, 128, 256, 512, 1024, 1 | 4, 35 | 8] {
        v = v.step("ex", set_open(part));
    }
    out.push(v.step("ex", set_open(1)).step("ex", set_open(3)).step("ex", set_open(35)).step("ex", set_open(34)).step("ex", set_open(33)).step("ex", set_open(3)).step("ex", set_open(0)).step("ex", set_open(35)).done());

    let mut v = s2(
        "open-bits-missing-part",
        &["20"],
        "Rule 20's `missing part`, each case: BORROW (4) needs BAND (2), COVER (8) and QUEUE (32), one lacking at a time; LEND (16) needs BORROW; SUPPORT (128), CLOSE (256), REST (512) need COVER; COVER is never cleared once set; BORROW, LEND and DISCIPLINE (64) may be cleared. 1024 is no part. Only `setOpen` is sent: the parts opened here do nothing in this vector.",
        0,
    )
    .model_only("`config.built` is 1023: no build has these parts yet, and a build cannot be told it has them. A build that has them all plays it as it stands.");
    v.v["config"]["built"] = json!(1023);
    for bits in [4, 4 | 2 | 8, 4 | 2 | 32, 4 | 8 | 32, 2 | 4 | 8 | 32, 16 | 2 | 8 | 32, 2 | 4 | 8 | 16 | 32, 128 | 2, 256 | 32, 512, 2 | 4 | 8 | 16 | 32 | 128 | 256 | 512, 1023, 1 | 2 | 8 | 32 | 64 | 128 | 256 | 512, 2 | 32 | 64, 1 | 2 | 32, 1 | 2 | 8 | 32, 1024] {
        v = v.step("ex", set_open(bits));
    }
    out.push(v.done());

    out.push(
        s2("open-bits-closed-texts", &["20", "5", "9", "12", "22", "23"], "Every closed part's refusal text a build of 2a, 2b and 2f can give. With nothing open: the margin account's actions and a take or an order in margin mode answer `margin not open`; `claimExit` and `cancelExit` answer `not open`; `exitPool` is stage 1's rule 5 (paid at once); a take is not bounded by any band (it moves the pool 10% in one leg, `stopped` 0). `poke` needs no part. With MARGIN open and BORROW not: a margin trade the account cannot pay is `borrowing not open`, and an order in margin mode is `margin cannot rest`.", 0)
            .usual()
            .step("bob", open_margin(1, 1))
            .step("bob", credit(1))
            .step("bob", to_margin(1, 1, 5))
            .step("bob", to_spot(1, 1, 5))
            .step("bob", withdraw(1, 1, 5))
            .step("bob", take_m(1, BUY, 1000, ANY_BUY, 0))
            .step("bob", order(1, 1, BUY, 1000, p(790), 0))
            .step("alice", claim_exit(1))
            .step("alice", cancel_exit(1))
            .step("alice", exit(1, 1_000_000, (0, 0)))
            .step("bob", take(1, BUY, 46_000_000, ANY_BUY, 0))
            .step("carol", poke(1))
            .step("ex", set_open(MARGIN))
            .step("bob", take_m(1, BUY, 1000, ANY_BUY, 0))
            .step("bob", order(1, 1, BUY, 1000, p(790), 0))
            .done(),
    );

    out.push(
        s2("params-set", &["21", "P", "C1", "3"], "Rule 21: only `ex`; `no market`; a market's params change and event 16 says all of them; market 0 sets the defaults, which the next `createMarket` copies (its events 16 and 8 come after its event 0). C1 runs FIRST with the old values: bob moves the pool, ten minutes pass, and the `setParams` that shortens `slow_window` to 60 s moves the average over those ten minutes by the old window of 600 s (event 8), not the new one.", BAND)
            .usual()
            .step("bob", set_params(1, &[]))
            .step("ex", set_params(9, &[]))
            .step("ex", set_params(1, &[("speedPpm", 20_000), ("exitRatePpm", 100_000)]))
            .step("ex", set_params(0, &[("slowWindow", 300), ("rateInitialPpm", 60_000)]))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .step("bob", take(1, BUY, 5_000_000, ANY_BUY, 0))
            .wait(600)
            .step("ex", set_params(1, &[("slowWindow", 60)]))
            .wait(600)
            .step("carol", poke(1))
            .done(),
    );

    // Rule 21's conditions, one step inside and one outside each.
    let ok: &[&[(&str, u64)]] = &[
        &[("creationMarginPpm", 1_055_000)],
        &[("creationMarginPpm", 1_000_000), ("maintenanceMarginPpm", 1_000_000), ("speedPpm", 0)],
        &[("maintenanceMarginPpm", 1_110_000), ("speedPpm", 100_000)],
        &[("debtLimitPpm", 900_000), ("rateFloorPpm", 1), ("exitRatePpm", 1_000_000)],
        &[("rateFloorPpm", 50_000), ("rateCeilingPpm", 50_000)],
        &[("rateCeilingPpm", 100_000_000), ("rateInitialPpm", 100_000_000)],
        &[("ratePeriod", 1), ("slowWindow", 1), ("exitDay", 1), ("exitGenerationsMax", 1)],
        &[("exitGenerationsMax", 32)],
        &[("coverStepPpm", 1), ("coversPerAction", 8), ("coverMax", 32), ("coverLevelsMax", 32), ("edgeWalkMax", 256), ("earnStep", 32), ("rateStepsMax", 4_096)],
        &[("coverStepPpm", 1_000_000), ("coversPerAction", 0), ("coverMax", 0), ("coverLevelsMax", 1), ("edgeWalkMax", 1), ("earnStep", 1), ("rateStepsMax", 0)],
        &[("utilTargetPpm", 1)],
        &[("utilTargetPpm", 1_000_000), ("rateGainPpm", 1_000_000), ("rateMaxUpPpm", 1_000_000), ("rateMaxDownPpm", 1_000_000), ("equityCutPpm", 1_000_000), ("minDebtPpm", 1_000_000), ("minLendPpm", 1_000_000), ("positionCapPpm", 1_000_000), ("penaltyPpm", 1_000_000), ("coverRewardPpm", 1_000_000), ("surchargeCapPpm", 1_000_000), ("supportFactorPpm", 1_000_000), ("supportSharePpm", 1_000_000), ("protectWeakest", 1)],
    ];
    let bad: &[(&str, u64)] = &[
        ("creationMarginPpm", 1_054_999),
        ("maintenanceMarginPpm", 999_999),
        ("speedPpm", 50_001),
        ("maintenanceMarginPpm", 1_054_999),
        ("debtLimitPpm", 900_001),
        ("rateFloorPpm", 0),
        ("rateFloorPpm", 50_001),
        ("rateInitialPpm", 5_000_001),
        ("rateCeilingPpm", 100_000_001),
        ("ratePeriod", 0),
        ("slowWindow", 0),
        ("exitDay", 0),
        ("exitRatePpm", 1_000_001),
        ("exitGenerationsMax", 0),
        ("exitGenerationsMax", 33),
        ("coverStepPpm", 0),
        ("coverStepPpm", 1_000_001),
        ("coversPerAction", 9),
        ("coverMax", 33),
        ("coverLevelsMax", 0),
        ("coverLevelsMax", 33),
        ("edgeWalkMax", 0),
        ("edgeWalkMax", 257),
        ("earnStep", 0),
        ("earnStep", 33),
        ("rateStepsMax", 4_097),
        ("utilTargetPpm", 1_000_001),
        ("rateGainPpm", 1_000_001),
        ("rateMaxUpPpm", 1_000_001),
        ("rateMaxDownPpm", 1_000_001),
        ("equityCutPpm", 1_000_001),
        ("minDebtPpm", 1_000_001),
        ("minLendPpm", 1_000_001),
        ("positionCapPpm", 1_000_001),
        ("penaltyPpm", 1_000_001),
        ("coverRewardPpm", 1_000_001),
        ("surchargeCapPpm", 1_000_001),
        ("supportFactorPpm", 1_000_001),
        ("supportSharePpm", 1_000_001),
        ("utilTargetPpm", 0),
    ];
    let mut v = s2(
        "params-bad-each",
        &["21", "P"],
        "Rule 21's `bad params`, each condition of actions-2.md section 1 one step outside (refused) and at its edge (accepted), on the defaults (market 0). The defaults themselves stand exactly on the tie of the margin to the speed limit: (1,055,000 - 1,000,000) * 10 = 50,000 * 11; a speed of 50,001 or a maintenance margin of 1,054,999 is refused. `cover_levels_max` is tested against `max_levels` (32 here).",
        0,
    );
    for fields in bad {
        v = v.step("ex", set_params(0, &[*fields]));
    }
    // Two conditions that need a second field to be reached alone.
    v = v.step("ex", set_params(0, &[("rateCeilingPpm", 49_999)])).step("ex", set_params(0, &[("creationMarginPpm", 999_999), ("maintenanceMarginPpm", 999_999), ("speedPpm", 0)]));
    for fields in ok {
        v = v.step("ex", set_params(0, fields));
    }
    out.push(v.done());
    out
}

// ----- 2a: the margin account -------------------------------------------------------

fn margin_account() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("m-open-terms", &["22", "S2"], "Rule 22: `margin not open` while the part is closed; `no market`; `not this market's token`; then the row opens EMPTY on terms 0x25 (37: only `ex` withdraws, anyone may deposit, kept at zero), once: a second `openMargin` is accepted and changes nothing. On those terms carol's deposit into bob's row and bob's own are accepted by Tokens, bob's own withdrawal from it is not (`MayNotWithdraw`), and a deposit into a row nobody opened is not (`NotOpen`). No event, no transfer, and nothing is counted yet: `me.margin` shows the rows, no position exists.", 0)
            .usual()
            .token(3, 4)
            .wallet("carol", 1, 1000)
            .wallet("bob", 1, 1000)
            .step("bob", open_margin(1, 1))
            .step("ex", set_open(MARGIN))
            .step("bob", open_margin(9, 1))
            .step("bob", open_margin(1, 3))
            .step("bob", open_margin(1, 1))
            .step("bob", open_margin(1, 1))
            .step("bob", open_margin(1, 2))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.bob.17.1", 500))
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.bob.17.1", 300))
            .step("bob", move_tokens(1, "ex.bob.17.1", "bob.bob.0.0", 100))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.dave.17.1", 100))
            .done(),
    );

    let mut v = s2("m-move-refusals", &["12"], "Rule 12, every refusal of the three moves in the order written: `margin not open` (before the part is opened); `no market`; `not this market's token` (token 3 exists and bob holds it); `zero amount`; `insufficient funds` (the spot row for `toMargin`; what is counted in the margin account for the other two). With no debt possible no move is refused for the position.", 0).usual().token(3, 4).fund("bob", 3, 1_000_000);
    let moves: [fn(u32, u32, u64) -> Step; 3] = [to_margin, to_spot, withdraw];
    for make in moves {
        v = v.step("bob", make(1, 1, 5));
    }
    v = v.step("ex", set_open(MARGIN));
    for make in moves {
        v = v.step("bob", make(9, 1, 5)).step("bob", make(1, 3, 5)).step("bob", make(1, 1, 0));
    }
    out.push(v.step("erin", to_margin(1, 1, 5)).step("bob", to_spot(1, 1, 5)).step("bob", withdraw(1, 1, 5)).step("bob", to_margin(1, 2, 700)).step("bob", to_spot(1, 2, 701)).step("bob", withdraw(1, 2, 701)).step("bob", to_spot(1, 1, 1)).done());

    out.push(
        s2("m-move-free", &["12", "M1", "I9", "C1"], "Rule 12 with no debt: free. `toMargin` moves SPOT -> MARGIN (`data.w` = `move`) and opens the row on 0x25; `toSpot` moves it back; `withdrawMargin` pays the person's own balance. Each sends event 10 with what is counted, and event 5 for the spot row it moved. After each, what is counted equals the row (I9). The first move of a block runs the clock step (event 8).", MARGIN)
            .usual()
            .step("bob", to_margin(1, 1, 1000))
            .step("bob", to_margin(1, 2, 5000))
            .step("bob", to_spot(1, 1, 400))
            .step("bob", withdraw(1, 2, 5000))
            .step("bob", to_spot(1, 1, 601))
            .step("bob", to_spot(1, 1, 600))
            .step("bob", withdraw(1, 2, 1))
            .done(),
    );

    out.push(
        s2("m-move-withdraw-rejected", &["12"], "`withdrawMargin` to a balance that does not take the token: bob has set `reject` for token 1, so Tokens refuses `ex`'s payment into his own balance and the action fails with Tokens' text; nothing moved. With the setting off the same action pays. (A service driver compares THAT it was refused, not Tokens' text.)", MARGIN)
            .usual()
            .step("bob", to_margin(1, 1, 1000))
            .step("bob", set_reject(1, true))
            .step("bob", withdraw(1, 1, 500))
            .step("bob", set_reject(1, false))
            .step("bob", withdraw(1, 1, 500))
            .done(),
    );

    out.push(
        s2("m-credit-deposits", &["23", "M1", "I9", "22"], "M1 and rule 23. Bob opens his margin row; he deposits 300 from his own balance and carol, a stranger, 200: Tokens rows change and `ex` has counted nothing (I9: the row holds at least what is counted). `credit` reads the two rows and counts 500, once: a second `credit` counts nothing more and still sends event 10. Carol deposits 50 more; bob's `toSpot` of 550 counts it first (M1) and then moves all of it. Dave's `credit` is for himself: he has no row, and his event says so. `credit` sends no transfer.", 0)
            .usual()
            .wallet("carol", 1, 1000)
            .wallet("bob", 1, 1000)
            .step("bob", credit(1))
            .step("ex", set_open(MARGIN))
            .step("bob", credit(9))
            .step("bob", open_margin(1, 1))
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.bob.17.1", 300))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.bob.17.1", 200))
            .step("bob", credit(1))
            .step("bob", credit(1))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.bob.17.1", 50))
            .step("dave", credit(1))
            .step("bob", to_spot(1, 1, 551))
            .step("bob", to_spot(1, 1, 550))
            .done(),
    );
    out.push(
        s2("m-credit-uncounted", &["23", "M1", "I9"], "A deposit `ex` did not make stays uncounted until an action of its owner reads the position: carol's 200 into bob's row are in `me.margin` at the end and in no position (the final queries show both), because bob did nothing after it.", MARGIN)
            .usual()
            .wallet("carol", 1, 1000)
            .step("bob", to_margin(1, 1, 100))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.bob.17.1", 200))
            .done(),
    );

    out.push(
        s2("m-take-from-margin", &["9m", "M1", "I9", "I10", "C1"], "Rule 9m without debt. Bob moves 200,000,000 quote into his margin account and buys in margin mode: the pool leg of stage 1's pin (624,414 base up to 100.125) is paid MARGIN -> POOL and delivered POOL -> MARGIN; then a take through carol's ask at 100.25 is delivered LEVEL -> MARGIN and paid MARGIN -> PAID. He sells 300,000 base back from the margin account. No spot row is named (no event 5); event 10 says what is counted after each; the result's `borrowed`, `repaid`, `covers` are 0. A trade the account cannot pay, either way, is `borrowing not open`.", MARGIN)
            .usual()
            .step("bob", to_margin(1, 2, 200_000_000))
            .step("bob", take_m(1, BUY, 1_000_000, p(801), 0))
            .step("carol", post(1, SELL, 1000, p(802)))
            .step("bob", take_m(1, BUY, 700_000, p(802), 0))
            .step("bob", take_m(1, SELL, 300_000, ANY_SELL, 0))
            .step("bob", take_m(1, BUY, 10_000_000, ANY_BUY, 0))
            .step("bob", take_m(1, SELL, 5_000_000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("m-take-refusals", &["9m", "6m"], "Rule 9m's refusals in the order written, with MARGIN open: `no market`; `bad side`; `zero amount`; `bad price`; then `filled too little` and `nothing done` as rule 9 (before any borrow is looked at); `borrowing not open` last. Rule 6m: an order in margin mode is `margin cannot rest`, whatever else is wrong with it.", MARGIN)
            .usual()
            .step("bob", to_margin(1, 2, 1_000_000))
            .step("bob", take_m(9, BUY, 1000, ANY_BUY, 0))
            .step("bob", take_m(1, 2, 1000, ANY_BUY, 0))
            .step("bob", take_m(1, BUY, 0, ANY_BUY, 0))
            .step("bob", take_m(1, BUY, 1000, (0, 1), 0))
            .step("bob", take_m(1, BUY, 1000, p(801), 1001))
            .step("bob", take_m(1, BUY, 1000, p(790), 0))
            .step("bob", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("bob", order(1, 1, BUY, 1000, p(790), 0))
            .step("bob", order(1, 1, 2, 0, (0, 1), 7))
            .step("bob", order(9, 1, BUY, 1000, p(790), 0))
            .done(),
    );

    out.push(
        s2("wall-every-action", &["S1", "S2", "I10", "9", "9m", "12"], "The wall (I10) across the actions of 2a, 2b and 2f. Bob and carol each hold funds in SPOT and in MARGIN. A SPOT take by bob is paid from his spot row and names no margin row, though his margin account could pay it; it fills carol's ask and touches no row of hers but the level's. A MARGIN take by bob names no spot row. Carol cannot move more than she has counted, cannot take from bob's margin row by her own transfer, and bob cannot either (only `ex` withdraws). `credit`, `claimExit` and `cancelExit` act for their sender alone.", MARGIN | BAND | QUEUE)
            .usual()
            .step("bob", to_margin(1, 1, 5_000_000))
            .step("bob", to_margin(1, 2, 500_000_000))
            .step("carol", to_margin(1, 1, 3_000_000))
            .step("carol", post(1, SELL, 2000, p(801)))
            .step("bob", take(1, BUY, 700_000, p(801), 0))
            .step("bob", take_m(1, SELL, 100_000, ANY_SELL, 0))
            .step("carol", to_spot(1, 1, 3_000_001))
            .step("carol", move_tokens(1, "ex.bob.17.1", "carol.carol.0.0", 10))
            .step("bob", move_tokens(1, "ex.bob.17.1", "bob.bob.0.0", 10))
            .step("carol", move_tokens(1, "ex.bob.17.1", "ex.carol.17.1", 10))
            .step("alice", exit(1, 1_000_000, (0, 0)))
            .step("carol", claim_exit(1))
            .step("carol", cancel_exit(1))
            .step("carol", credit(1))
            .step("carol", withdraw(1, 1, 3_000_000))
            .done(),
    );
    out
}

// ----- 2b: the clock and the band ---------------------------------------------------

fn clock_and_band() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("clock-average", &["C1", "C2", "19", "3"], "C1 and C2. `createMarket` starts the average at the pool's price (event 8: `slow` = lq << 16). Bob's take a second later runs the clock step first: the average is fed the price the LAST action of an earlier block left, which is still the starting price, so `slow` stays and only `time` moves; the take then moves the pool. Carol's take ten seconds later feeds the average the price bob left, before her own trade. A second action in the same block runs no clock step (no event 8). Then `poke` after 1 s, after 600 s (the window) and after a year: the average ends exactly at the pool's price. The reference reserves are in the final answers.", BAND)
            .usual()
            .step("bob", take(1, BUY, 5_000_000, ANY_BUY, 0))
            .wait(10)
            .step("carol", take(1, BUY, 3_000_000, ANY_BUY, 0))
            .same()
            .step("dave", poke(1))
            .step("dave", poke(1))
            .wait(600)
            .step("dave", poke(1))
            .wait(31_536_000)
            .step("dave", poke(1))
            .step("dave", poke(9))
            .done(),
    );

    // The logarithm, the power and the average through what a driver can see.
    let mut v = s2("clock-gaps", &["C2", "9b"], "`log2_q32`, `pow_q64`, `ema` and `exp2_int` as a service shows them: three markets of very different prices and sizes (100 at precision 4; 140 with a base of precision 0; 0.0000225 with a base of precision 8), each pushed to its band, then the clock stepped over gaps of 1, 2, 3, 7, 59, 60, 61, 599, 600, 601, 3,600, 86,400, 1,000,000 seconds and a year, with a push back to the band in between. Every event 8 pins the average; the final answers pin the reference reserves. (The functions on the paper model's own inputs: vectors/clock-functions.txt, held by the model's tests/clock.rs.)", BAND)
        .people()
        .token(3, 0)
        .token(4, 8)
        .fund("alice", 3, 1_000_000_000)
        .fund("alice", 4, 1_000_000_000_000)
        .fund("bob", 3, 1_000_000_000)
        .fund("bob", 4, 1_000_000_000_000)
        .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
        .same()
        .step("alice", create(3, 2, 50_000, 7_000_000, 3000))
        .same()
        .step("alice", create(4, 1, 4_000_000_000, 90_000, 0));
    for (i, gap) in [1u32, 2, 3, 7, 59, 60, 61, 599, 600, 601, 3_600, 86_400, 1_000_000, 31_536_000].into_iter().enumerate() {
        let side = if i % 3 == 2 { SELL } else { BUY };
        let any = if side == BUY { ANY_BUY } else { ANY_SELL };
        v = v.wait(gap).step("bob", take(1, side, 400_000_000, any, 0)).same().step("bob", take(2, side, 20_000, any, 0)).same().step("bob", take(3, side, 2_000_000_000, any, 0));
    }
    out.push(v.done());

    out.push(
        s2("band-edge", &["9b", "I14", "9"], "9b, one atom either side. Markets 1 and 2 are the same pool (fees 1,000 and 1,001 ppm). The largest buy that leaves the pool's price within 5% above the reference price is 24,099,927 base. In market 1 a take of exactly that fills whole (`stopped` 0); in market 2 a take of one atom more fills 24,099,927 and returns the atom (`stopped` 3: the band left pool trade undone). A second buy in the same block finds the pool at its band: `nothing done`. Markets 3 and 4 the same for a sell, 5% below: 25,978,351 base. A sell from the upper band, toward the average, trades.", BAND)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1002))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1003))
            .step("bob", take(1, BUY, BAND_BUY, ANY_BUY, 0))
            .same()
            .step("bob", take(2, BUY, BAND_BUY + 1, ANY_BUY, 0))
            .same()
            .step("bob", take(2, BUY, 1, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 1, ANY_BUY, 0))
            .same()
            .step("bob", take(3, SELL, BAND_SELL, ANY_SELL, 0))
            .same()
            .step("bob", take(4, SELL, BAND_SELL + 1, ANY_SELL, 0))
            .same()
            .step("bob", take(4, SELL, 1, ANY_SELL, 0))
            .same()
            .step("bob", take(2, SELL, 1000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-level-beyond", &["9b", "I14", "9", "6"], "9b bounds the pool leg ONLY. Carol's ask at 106 and dave's bid at 94 lie beyond the band of 5%. Bob's buy takes the pool to its band and then fills carol's ask at 106 whole; what is left cannot trade with the pool and is returned (`stopped` 3). In market 2 the same on the sell side through dave's bid. A margin take is bounded alike (market 1, erin sells from her margin account into the band).", MARGIN | BAND)
            .people()
            .fund("erin", 1, 1_000_000_000_000)
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .same()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("carol", post(1, SELL, 5_000_000, p(848)))
            .step("dave", post(2, BUY, 5_000_000, p(752)))
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .step("bob", take(2, SELL, 40_000_000, ANY_SELL, 0))
            .step("erin", to_margin(1, 1, 100_000_000))
            .step("erin", take_m(1, SELL, 100_000_000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-beyond-toward", &["9b", "I14", "21", "C2"], "A pool beyond its band trades only toward the average. Bob takes the pool to 5% above the reference; `ex` then narrows the band to 1% (`speed_ppm` 10,000), which leaves the pool beyond it. A buy does nothing (`nothing done`). A sell trades, toward the average, and is itself bounded 1% below the reference: `stopped` 3. Ten minutes later the average has moved toward the pool and the same sell trades again.", BAND)
            .usual()
            .step("bob", take(1, BUY, 40_000_000, ANY_BUY, 0))
            .same()
            .step("ex", set_params(1, &[("speedPpm", 10_000)]))
            .same()
            .step("bob", take(1, BUY, 1000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, SELL, 200_000_000, ANY_SELL, 0))
            .same()
            .step("bob", take(1, SELL, 1000, ANY_SELL, 0))
            .wait(600)
            .step("bob", take(1, SELL, 200_000_000, ANY_SELL, 0))
            .done(),
    );

    out.push(
        s2("band-follows-average", &["9b", "C2", "I14"], "The band is measured from the AVERAGE, not from the pool. Bob buys to the band; a second buy in the block is `nothing done`. A minute later the average has moved a tenth of the way toward the pool and a buy trades that much further; after a day it trades a whole band further.", BAND)
            .usual()
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .same()
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .wait(60)
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .wait(86_400)
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .done(),
    );

    out.push(
        s2("band-enter-and-order", &["9b", "4", "6", "I14"], "9b on every pool leg, not only a take's. Bob enters the pool with base alone: the conversion sells base to the pool only as far as the band, the entry takes what proportion that leaves, and the rest of his base is returned. Carol's limit order far above the market buys from the pool to the band and its remainder, which would cross the pool's price, is returned (stage 1's rule for a remainder; the band does not make it rest).", BAND)
            .usual()
            .step("bob", enter(1, 400_000_000, 0, 0))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("carol", limit(2, BUY, 100_000_000, p(900)))
            .done(),
    );

    out.push(
        s2("band-speed-zero", &["9b", "P"], "`speed_ppm` 0 is the band switched off for that market: with BAND open a take moves the pool 10% in one leg (`stopped` 0). (`config.params` sets the defaults a new market copies; the maintenance margin's tie to the speed limit holds for any speed below.)", BAND)
            .defaults(&[("speedPpm", 0)])
            .usual()
            .step("bob", take(1, BUY, 46_000_000, ANY_BUY, 0))
            .done(),
    );
    out
}

/// 9b's edge on the usual pool at its starting price (tests/hand2.rs works
/// both out again with its own arithmetic).
const BAND_BUY: u64 = 24_099_927;
const BAND_SELL: u64 = 25_978_351;

// ----- 2f: the exit queue -------------------------------------------------------------

fn queue() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("exit-queue-pin", &["18", "18s", "C5", "I5'", "I12", "I1'"], "Rule 18 and the pin of 18s. Alice asks to leave with 50,000,000 of the pool's 100,000,000 shares: they go SPOT -> QUEUE, generation 1 opens, nothing is paid. Ten minutes later a `poke` runs the slice: 50,000 ppm a day of 100,000,000 shares over 600 s is 34,722 shares (num = 3 * 10^15) and 19,200,000,000 is carried. One second later the carry shows: 58 shares, where whole shares a second with nothing carried would be 57. The slice sends no transfer; both reserves and both pots fall by the same part, so the price stays.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("bob", poke(1))
            .wait(600)
            .step("bob", poke(1))
            .step("bob", poke(1))
            .same()
            .step("bob", poke(1))
            .done(),
    );

    let mut v = s2("exit-queue-small-pool", &["18", "18s", "C5"], "The carried fraction ([model rep:L37]: with whole shares only, a small pool never paid). A pool of 1,000,000 shares pays 0.5787 of a share a second. Poked every second for twelve seconds it retires 0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0 shares: six, with 0.944 of a share carried (6.944 by the rate, which falls with the shares), where a slice that drops its fraction would retire none.", QUEUE).people().step("alice", create(1, 2, 1_000_000, 100_000_000, 1000)).step("alice", exit(1, 1000, (0, 0)));
    for _ in 0..12 {
        v = v.step("bob", poke(1));
    }
    out.push(v.done());

    let mut v = s2(
        "exit-queue-steps-equal",
        &["18s", "C5", "I12"],
        "600 steps of 1 s against one of 600 s. Markets 1 and 2 are the same pool of 100,000,000 shares with 50,000,000 waiting. Market 1 is poked every second for 600 seconds, market 2 once at the end. Market 2 retires 34,722. Market 1 retires 34,716: no fraction is lost to the steps (each second's remainder is carried), and the 6 shares of difference are the rule itself, which takes each slice from the shares the pool has THEN (`T` falls with every slice).",
        QUEUE,
    )
    .people()
    .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1000))
    .same()
    .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1001))
    .same()
    .step("alice", exit(1, 50_000_000, (0, 0)))
    .same()
    .step("alice", exit(2, 50_000_000, (0, 0)));
    for _ in 0..600 {
        v = v.step("bob", poke(1));
    }
    out.push(v.same().step("bob", poke(2)).done());

    out.push(
        s2("exit-queue-gap-cap", &["18s", "C5", "I12", "P"], "`exit_gap_cap`: after a quiet day one action pays 600 seconds' worth (34,722 shares), not the day's 5,000,000; the rest of the gap is lost to the queue. The next second pays one second's.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .wait(86_400)
            .step("bob", poke(1))
            .step("bob", poke(1))
            .done(),
    );

    out.push(
        s2("exit-queue-two-leavers", &["18", "18s", "18b", "I12"], "Two leavers, pro rata. Alice asks to leave with 30,000,000 shares; after one slice of 600 s bob, who entered the pool before, asks to leave with 10,000,000 and gets stake units at the queue's rate then (floor(shares * QS / QR), so his units stand for the same shares each as alice's). Two more slices are shared by stake. Both claim: each is paid floor(stake * (qacc - acc0) / 2^160) and burns the retired shares that are theirs; alice's second claim in the block is `nothing to claim`.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 20_000_000, 2_000_000_000, 0))
            .step("alice", exit(1, 30_000_000, (0, 0)))
            .wait(600)
            .step("bob", exit(1, 10_000_000, (0, 0)))
            .wait(600)
            .step("carol", poke(1))
            .wait(600)
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-second-generation", &["18", "18s", "18b", "I5'", "I12"], "A second generation. Bob's 20,000 shares are retired whole by one slice (34,722 a slice of ten minutes are allowed): generation 1 closes with nothing waiting. Carol's request then opens generation 2 with `paid_at` at that moment and nothing carried. Bob asks to leave again without having claimed: what generation 1 paid him is moved to `owed` in his row, the row joins generation 2, and generation 1, now without rows, is swept (its event 12 says it is gone). His claim pays `owed` and what generation 2 has paid since, and burns the retired shares that are his: the 20,000 of generation 1 and his part of generation 2's.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("carol", enter(1, 1_000_000, 100_000_000, 0))
            .step("bob", exit(1, 20_000, (0, 0)))
            .wait(600)
            .step("dave", poke(1))
            .wait(100)
            .step("carol", exit(1, 500_000, (0, 0)))
            .wait(300)
            .step("bob", exit(1, 300_000, (0, 0)))
            .wait(600)
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-floors", &["18s", "C5", "I6", "P"], "The floors. A pool just above its minimum (10,100 base where 10,000 is the floor at precision 4; 2,070 quote where 2,048 is) whose rate would let every waiting share go in one second (`exit_rate_ppm` 1,000,000, `exit_day` 1). The slice is cut to the most that leaves both reserves at their floors: 100 of the 5,000 shares. What is cut waits, it is not lost: the queue keeps 4,900, and later slices retire nothing while the pool stands at its floor. Carol's entry then lifts the pool, and her new money nets against the queue at once.", QUEUE)
            .defaults(&[("exitRatePpm", 1_000_000), ("exitDay", 1)])
            .people()
            .step("alice", create(1, 2, 10_100, 2_070, 1000))
            .step("alice", exit(1, 5_000, (0, 0)))
            .step("bob", poke(1))
            .step("bob", poke(1))
            .step("carol", enter(1, 2_000, 410, 0))
            .step("bob", poke(1))
            .done(),
    );

    let mut v = s2(
        "exit-queue-late-joiner",
        &["18", "18s", "18b", "18c", "4n", "I12"],
        "Netting to one share, then a joiner (the set-up package A2 reported against the first text of rule 18, where `qacc` had 64 fraction bits: it left bob NO base and 99.8% of the quote for 70,809 retired shares). Alice asks to leave with 10,000,000 shares and in the same block enters with the value of 9,999,999: 4n retires all but ONE of her waiting shares, and the generation keeps `QS` = 10,000,000 * 2^32 units for `QR` = 1. Bob then asks to leave with 2,000,000 shares and gets 2,000,000 * 10,000,000 * 2^32 units, far under the bound of 2^112: he joins generation 1. Twenty slices of a minute retire 70,809 of the waiting shares. Each puts aside about 3,541 base and 354,100 quote and states them in `qacc` to 2^-160 of an atom per unit (the remainder is carried), so bob's claim pays his part by stake of ALL of it, 2,000,000 of every 2,000,001, short by under an atom a token: the set-up cost him nothing and gained alice nothing. He cancels: the shares still waiting come back. When alice's row, the last, goes, what is swept to the fee pot is the atoms the two floors left, no more.",
        QUEUE,
    )
    .queue_market()
    .step("bob", enter(1, 2_000_000, 200_000_000, 0))
    .step("alice", exit(1, 10_000_000, (0, 0)))
    .same()
    .step("alice", enter(1, 9_999_999, 999_999_900, 0))
    .same()
    .step("alice", claim_exit(1))
    .same()
    .step("bob", exit(1, 2_000_000, (0, 0)));
    for _ in 0..20 {
        v = v.wait(60).step("carol", poke(1));
    }
    out.push(v.same().step("bob", claim_exit(1)).same().step("bob", cancel_exit(1)).same().step("alice", cancel_exit(1)).done());

    let mut v = s2(
        "exit-queue-last-joiner",
        &["18", "18s", "18b", "21", "I12"],
        "A joiner in the last hundredth of a percent of a generation, with a slice every second (honest use; under the first text of rule 18 such a joiner lost about a fifth of each slice to the fee pot). Alice asks to leave with 10,201,000 shares. With a fast rate (all shares in 100 s) one slice of ten seconds retires 10,200,000 of them, a tenth of the pool's 102,000,000: 1,000 wait, each standing for 10,201 times the units of a fresh share. The operator sets the rate back to 5% a day. Bob asks to leave with 2,000,000 shares and joins the generation at 2,000 times alice's remaining stake. Twenty slices of one second retire about 53 shares each, 53 base and 5,300 quote put aside a slice. Bob's claim pays his part by stake of each, 2,000 of every 2,001 units, short by under one atom a token for the whole of it.",
        QUEUE,
    )
    .defaults(&[("exitRatePpm", 1_000_000), ("exitDay", 100)])
    .queue_market()
    .step("bob", enter(1, 2_000_000, 200_000_000, 0))
    .step("alice", exit(1, 10_201_000, (0, 0)))
    .wait(10)
    .step("ex", set_params(1, &[]))
    .same()
    .step("bob", exit(1, 2_000_000, (0, 0)));
    for _ in 0..20 {
        v = v.step("carol", poke(1));
    }
    out.push(v.same().step("bob", claim_exit(1)).same().step("alice", claim_exit(1)).done());

    // Rule 18's bound, 2^112 stake units, needs a generation drained far: a
    // pool of 4 * 10^12 shares (one share an atom of each token) in which a
    // request of 2^40 shares is netted to one share by its own entry.
    const POOL: u64 = 4_000_000_000_000;
    const BIG: u64 = 40_000_000_000_000;
    const TWO40: u64 = 1 << 40;
    let big = |name: &str, rules: &[&str], note: &str| {
        let mut v = s2(name, rules, note, QUEUE).token(1, 4).token(2, 4);
        for who in ["alice", "bob", "carol"] {
            v = v.fund(who, 1, BIG).fund(who, 2, BIG);
        }
        v
    };
    // Alice's request of 2^40 shares, netted to one: `QS` = 2^72 for `QR` = 1.
    let drained = |v: V, market: u32| v.step("alice", exit(market, TWO40, (0, 0))).same().step("alice", enter(market, TWO40 - 1, TWO40 - 1, 0));

    let mut v = big(
        "exit-queue-bound",
        &["18", "18s", "18b", "4n", "I12"],
        "Rule 18's bound, one share either side. A generation takes a request only while its stake units stay under 2^112 (then what a slice cannot state in `qacc`, which counts 2^-160 of an atom per unit, is under 2^-48 of an atom). Markets 1 and 2 are the same pool. In each alice asks to leave with 2^40 shares and nets all but one by her own entry: 2^72 units for one waiting share. Bob's request of 2^40 - 2 shares in market 1 gets (2^40 - 2) * 2^72 units: with alice's that is 2^112 - 2^72, under the bound, and he joins generation 1. His request of 2^40 - 1 shares in market 2 would make it 2^112 exactly: generation 1 is closed to joiners and his request opens generation 2, at 2^32 units a share. A minute later one slice is split over what waits: in market 2, alice's one share of generation 1 (the share a slice cannot split goes to the oldest generation) and the rest from generation 2. At the bound itself, in market 1, bob's claim still pays his part to the atom.",
    )
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("alice", create(1, 2, POOL, POOL, 1001))
    .same()
    .step("bob", enter(1, TWO40, TWO40, 0))
    .same()
    .step("bob", enter(2, TWO40, TWO40, 0));
    v = drained(v.same(), 1);
    v = drained(v.same(), 2);
    out.push(
        v.same()
            .step("bob", exit(1, TWO40 - 2, (0, 0)))
            .same()
            .step("bob", exit(2, TWO40 - 1, (0, 0)))
            .wait(60)
            .step("carol", poke(1))
            .same()
            .step("carol", poke(2))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("bob", claim_exit(2))
            .same()
            .step("alice", claim_exit(2))
            .done(),
    );

    let v = big(
        "exit-queue-busy",
        &["18", "18s", "21", "P", "I13"],
        "`exit queue busy`: the work of a slice is bounded by `exit_generations_max`, here 1. Alice's request is netted to one share, which leaves generation 1 closed to a joiner of 2^40 - 1 shares (rule 18's bound). Carol's small request still fits and joins it. Bob's does not fit and would open a second generation while shares wait in the first: refused in words, and nothing changes. A second later the slice retires what waits in generation 1 (the rate allows 2,912 shares; two wait), and the same request opens generation 2.",
    )
    .defaults(&[("exitGenerationsMax", 1)])
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("bob", enter(1, TWO40, TWO40, 0))
    .same()
    .step("carol", enter(1, 1000, 1000, 0));
    out.push(drained(v.same(), 1).same().step("carol", exit(1, 1, (0, 0))).same().step("bob", exit(1, TWO40 - 1, (0, 0))).step("bob", exit(1, TWO40 - 1, (0, 0))).done());

    const TWO30: u64 = 1 << 30;
    const TWO20: u64 = 1 << 20;
    let v = big(
        "exit-queue-generations",
        &["18", "18s", "18b", "18c", "4n", "I5'", "I12", "I13"],
        "Two generations with shares waiting, and a row that moves. Alice's request of 2^40 shares is netted to one; dave's request of 3 shares joins her generation (3 * 2^72 units); she asks again with 2^30 and nets all but 2^20: generation 1 now holds 2^20 + 4 waiting shares at about 2^82 units a share. Carol's request of 2^30 shares would carry it past 2^112 units: it opens generation 2. Every slice is then split over the two pro rata to the shares waiting in each (about 1 to 1,024), every share retired is paid for at the same figures of the pool, and each generation's part goes to its own rows by stake; the share a slice cannot split goes to the older. Bob's request joins generation 2, the newest. Alice asks to leave with 1,000 shares more: her row is in generation 1, which takes no joiners, so the shares of it that still wait leave generation 1 with her (no transfer: they stay in the queue's row) and she joins generation 2 with both; what she had earned goes along as `owed`. Generation 1 keeps dave's row, his 3 waiting shares less what slices retired and what was put aside for him: nothing of his changes by her move. All four claim after another slice; bob then cancels.",
    )
    .fund("dave", 1, BIG)
    .fund("dave", 2, BIG)
    .step("alice", create(1, 2, POOL, POOL, 1000))
    .same()
    .step("bob", enter(1, TWO30, TWO30, 0))
    .same()
    .step("carol", enter(1, 2 * TWO30, 2 * TWO30, 0))
    .same()
    .step("dave", enter(1, 1000, 1000, 0));
    out.push(
        drained(v.same(), 1)
            .same()
            .step("dave", exit(1, 3, (0, 0)))
            .same()
            .step("alice", exit(1, TWO30, (0, 0)))
            .same()
            .step("alice", enter(1, TWO30 - TWO20, TWO30 - TWO20, 0))
            .same()
            .step("carol", exit(1, TWO30, (0, 0)))
            .wait(60)
            .step("bob", poke(1))
            .same()
            .step("bob", exit(1, TWO20, (0, 0)))
            .wait(7)
            .step("alice", exit(1, 1000, (0, 0)))
            .wait(60)
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .same()
            .step("bob", cancel_exit(1))
            .done(),
    );

    // Three generations with shares waiting: 128, 128 and 2^44.
    const TWO44: u64 = 1 << 44;
    let mut v = s2(
        "exit-queue-three-generations",
        &["18", "18s", "18b", "4n", "I12", "I13"],
        "Three generations with shares waiting, and a slice that leaves two shares over. A pool of 5 * 2^44 shares, one atom of each token a share; `exit_rate_ppm` 160,000. Alice's request of 2^44 shares is netted to 256 (2^68 units a share); bob's 2^43 still join (2^111 + 2^76 units); carol's 2^43 would pass 2^112 and open generation 2. Carol's entry nets 2^44 of the 2^44 + 256 that wait, pro rata: 128 shares are left in each. Dave's request of 2^44 shares would be 2^112 units in generation 2 by itself: generation 3. Ten minutes later the rate allows 97,734,366,913 shares. Pro rata to 128, 128 and 2^44 waiting that is 0.71, 0.71 and 97,734,366,911.58: two shares cannot be split, and they go one each to the oldest generations: 1, 1 and 97,734,366,911. Each generation's part is paid at the same figures of the pool and goes to its rows by stake.",
        QUEUE,
    )
    .token(1, 4)
    .token(2, 4)
    .defaults(&[("exitRatePpm", 160_000)]);
    for who in ["alice", "bob", "carol", "dave"] {
        v = v.fund(who, 1, 1 << 48).fund(who, 2, 1 << 48);
    }
    out.push(
        v.step("alice", create(1, 2, 2 * TWO44, 2 * TWO44, 1000))
            .same()
            .step("bob", enter(1, TWO44, TWO44, 0))
            .same()
            .step("carol", enter(1, TWO44, TWO44, 0))
            .same()
            .step("dave", enter(1, TWO44, TWO44, 0))
            .same()
            .step("alice", exit(1, TWO44, (0, 0)))
            .same()
            .step("alice", enter(1, TWO44 - 256, TWO44 - 256, 0))
            .same()
            .step("bob", exit(1, TWO44 / 2, (0, 0)))
            .same()
            .step("carol", exit(1, TWO44 / 2, (0, 0)))
            .same()
            .step("carol", enter(1, TWO44, TWO44, 0))
            .same()
            .step("dave", exit(1, TWO44, (0, 0)))
            .wait(600)
            .step("alice", poke(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-queue-carry-after-params", &["18s", "21", "I12", "C5"], "Found by the stream of model/tests/fuzz2.rs (seed 11, flavour 3, step 646) and reduced. The carried fraction is a numerator over `exit_day * PPM`. After one second the queue has retired 57 shares and carries 0.87 of one, counted in a day of 86,400 s: 75,200,000,000. The operator then sets `exit_day` to 1. Kept, that carry would be worth 75,200 shares under the new day, and the next second's slice would retire them on top of the 4,999,997 the rate allows (I12). So `setParams` drops the carry when `exit_day` changes: the slice is 4,999,997.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .step("bob", poke(1))
            .same()
            .step("ex", set_params(1, &[("exitDay", 1)]))
            .step("bob", poke(1))
            .done(),
    );

    out.push(
        s2("exit-queue-refusals", &["18"], "Rule 18's refusals: `no market`; `insufficient shares` for nothing and for more than the spot row holds. `atLeast` is not read: a request whose `atLeast` stage 1 would refuse (`too little`) is accepted, because nothing is paid at the request.", QUEUE)
            .queue_market()
            .step("alice", exit(9, 1000, (0, 0)))
            .step("alice", exit(1, 0, (0, 0)))
            .step("bob", exit(1, 1, (0, 0)))
            .step("alice", exit(1, 100_000_001, (0, 0)))
            .step("alice", exit(1, 1000, (u64::MAX, u64::MAX)))
            .done(),
    );

    out.push(
        s2("exit-net-entry", &["4n", "18s", "I5'", "I12", "4"], "4n: new money nets first. Alice waits with 50,000,000 shares. Bob enters in proportion and is minted 1,000,000 shares; at once, with no rate and no waiting, a slice of 1,000,000 of the waiting shares is retired at the pool's value per share then: the pool ends with the shares, reserves and price it had before he came (to the rounding of his entry), alice's money is put aside for her claim, and bob's shares are his. Carol then enters with more than is waiting: every waiting share is retired and the generation closes. No transfer is sent to alice; she claims.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .same()
            .step("carol", enter(1, 60_000_000, 6_000_000_000, 0))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

    out.push(
        s2("exit-claim-payments", &["18b", "18s", "I5'", "I12", "I1'", "I13"], "Rule 18b. Before any slice a claim has nothing to pay and nothing to burn: `nothing to claim`. After the slice of the pin alice's claim pays her part of both tokens POOL -> SPOT (`data.w` = `exit`) and burns the 34,722 retired shares (QUEUE -> ISSUER, then the burn): supply = T + RETIRED before and after (I5'). A second claim in the block is `nothing to claim`. Carol has no exit: `no exit`. The row stays while shares of it wait; event 14 says its `taken` and `burnt`.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("alice", claim_exit(1))
            .wait(600)
            .step("bob", poke(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("alice", claim_exit(9))
            .done(),
    );

    out.push(
        s2("exit-claim-cancel", &["18c", "18b", "I5'", "I12", "I13"], "Rule 18c. After one slice alice cancels: she is paid for the 34,722 shares already retired (18b's payment), those are burnt, and the 49,965,278 shares still waiting go back QUEUE -> SPOT: four transfers, the most the rule sends. Her row is gone (event 14: stake 0, nothing owed), the generation is closed and swept, and the atom rounding left of what the slice put aside goes to the fee pot. `cancelExit` again: `no exit`. Bob's cancel before any slice returns all his shares and pays nothing. Then alice and bob both ask to leave, in one generation; after a slice bob cancels: he is paid his part of what the slice put aside, the shares of his that still wait go back (his part of what waits, rounded down), and his stake leaves the generation's units. Alice's row, her waiting shares and what was put aside for her stay as they were.", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .wait(600)
            .step("alice", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(9))
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("bob", exit(1, 400_000, (0, 0)))
            .same()
            .step("bob", cancel_exit(1))
            .same()
            .step("alice", exit(1, 1_000_000, (0, 0)))
            .same()
            .step("bob", exit(1, 400_000, (0, 0)))
            .wait(600)
            .step("bob", cancel_exit(1))
            .done(),
    );

    out.push(
        s2("exit-claim-dust", &["18b", "18c", "18s", "I12", "I1'"], "The dust of a closed generation. Three leavers with 7, 11 and 13 shares are retired whole by one slice; each stake's part is rounded down, so the generation was put aside more than its rows can claim. Each claim removes its row (a closed generation has nothing waiting); the last one sweeps what rounding left into the fee pot (as E5) and the generation is gone. Part of a request cancelled while it waits returns: dave cancels in the open generation after a slice took some of his shares.", QUEUE)
            .queue_market()
            .step("bob", enter(1, 1_000_000, 100_000_000, 0))
            .step("carol", enter(1, 1_000_000, 100_000_000, 0))
            .step("dave", enter(1, 1_000_000, 100_000_000, 0))
            .step("alice", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("bob", exit(1, 7, (0, 0)))
            .same()
            .step("carol", exit(1, 11, (0, 0)))
            .same()
            .step("dave", exit(1, 13, (0, 0)))
            .wait(5)
            .step("bob", claim_exit(1))
            .same()
            .step("carol", claim_exit(1))
            .same()
            .step("dave", claim_exit(1))
            .step("dave", exit(1, 100_000, (0, 0)))
            .wait(60)
            .step("dave", cancel_exit(1))
            .done(),
    );
    out
}

// ----- all sub-stages --------------------------------------------------------------------

fn across() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2("events-2-every-event", &["3", "12", "9m", "18", "18s", "18b", "18c", "4n", "19", "20", "21", "23", "C1"], "live-2.md over the events this build sends (8, 10, 12, 14, 16, 17), in the fixed order among stage 1's: a picture built from one read and then only events equals a fresh read after every step (tests/live2.rs plays every stage 2 vector so; this one holds each event at least twice). 17 at `setOpen`; 0, 16, 8 at `createMarket`; 8 at the first action of a block, also when the average did not move; 10 for a move, a credit and a margin take; 12 and 14 at a request to leave; 12 alone at each slice (no personal event: derivation 7); 12 and 14 at a claim and at a cancel; 16 at `setParams`.", 0)
            .queue_market()
            .wallet("bob", 1, 5000)
            .step("ex", set_open(MARGIN))
            .step("ex", set_open(MARGIN | BAND | QUEUE))
            .step("bob", to_margin(1, 2, 300_000_000))
            .step("bob", take_m(1, BUY, 100_000, ANY_BUY, 0))
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.bob.17.1", 5000))
            .step("bob", credit(1))
            .step("bob", to_spot(1, 1, 105_000))
            .step("alice", exit(1, 20_000_000, (0, 0)))
            .step("carol", poke(1))
            .wait(600)
            .step("bob", enter(1, 500_000, 50_300_000, 0))
            .step("alice", claim_exit(1))
            .step("ex", set_params(1, &[("exitRatePpm", 100_000)]))
            .wait(600)
            .step("alice", cancel_exit(1))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .done(),
    );

    let mut v = s2("bounds-worst-cases", &["I13", "9m", "12", "18", "18b", "18c", "19", "22", "23", "C1"], "I13, the worst case of each row of actions-2.md section 6 that 2a, 2b and 2f have, with `max_levels` 4 (L). The clock step sends nothing, also when it runs a slice (`poke`: 0 transfers); `openMargin` 0; `toMargin` 1 (2 with a repayment, 2c); `toSpot` 1; `withdrawMargin` 1; `credit` 0 (2 with a repayment); a margin take through four levels and the pool on both sides of them L + 3 = 7 (L + 5 with a borrow and a repayment); `exitPool` 1; `claimExit` 3 (two payments and the shares to burn); `cancelExit` 4.", MARGIN | BAND | QUEUE).max_levels(4).queue_market().step("bob", open_margin(1, 1)).step("bob", to_margin(1, 2, 9_000_000_000));
    for i in 0..4 {
        v = v.step("carol", post(1, SELL, 1000, p(802 + 2 * i)));
    }
    out.push(
        v.step("bob", take_m(1, BUY, 2_000_000, p(809), 0))
            .step("bob", to_spot(1, 1, 1000))
            .step("bob", withdraw(1, 1, 1000))
            .step("bob", credit(1))
            .step("alice", exit(1, 20_000_000, (0, 0)))
            .wait(600)
            .step("dave", poke(1))
            .step("alice", claim_exit(1))
            .wait(600)
            .step("alice", cancel_exit(1))
            .done(),
    );
    out
}
