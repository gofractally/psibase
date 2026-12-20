//! Stage 2's scripts (vectors-2.md): the conformance families of the
//! sub-stages built, 2a to 2d and 2f, and of rules 20 and 21. INPUTS ONLY, as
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
/// And LEND (2e).
const LENDS: u32 = 63;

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
        // Added to what an earlier call set (`wide` after a script's own fields).
        let mut o = match self.v["config"].get("params") {
            Some(Value::Object(o)) => o.clone(),
            _ => serde_json::Map::new(),
        };
        for (name, v) in fields {
            o.insert((*name).into(), json!(v));
        }
        self.v["config"]["params"] = Value::Object(o);
        self
    }
    /// The queue's market: 100,000,000 shares, all alice's.
    fn queue_market(self) -> V {
        self.people()
            .step("alice", create(1, 2, 100_000_000, 10_000_000_000, 1000))
    }
    /// The model after the steps so far (no fault, no invariant checked):
    /// for a script that needs a figure the model alone knows (a debt to
    /// repay down to a pinned amount).
    fn model(&self) -> crate::Model {
        let mut m =
            crate::vector::setup(&self.v).unwrap_or_else(|t| panic!("{}: {t}", self.v["name"]));
        let (mut block, mut block_time) = (0u32, None);
        for step in self.v["steps"].as_array().expect("steps") {
            let time = step["time"].as_u64().expect("time") as u32;
            if block_time != Some(time) {
                block += 1;
                block_time = Some(time);
            }
            m.at_block(block);
            let act =
                crate::vector::action(step["action"].as_str().expect("action"), &step["args"])
                    .expect("an action");
            if let Ok((next, _)) = m.step(time, step["sender"].as_str().expect("sender"), &act) {
                m = next;
            }
        }
        m
    }
    /// Whether the model accepts `s` from `sender` as the next step (asked of a copy).
    fn accepts(&self, sender: &str, s: &Step) -> bool {
        let probe = V {
            v: self.v.clone(),
            clock: self.clock,
        }
        .step(sender, s.clone());
        let out = crate::vector::write_unchecked(&probe.v, crate::Faults::NONE)
            .unwrap_or_else(|t| panic!("{}: {t:?}", self.v["name"]));
        out["steps"]
            .as_array()
            .and_then(|s| s.last())
            .expect("a step")["expect"]["refused"]
            .is_null()
    }
    /// A BOUNDARY, found by asking the model: the most `n` of `lo..=hi` for
    /// which `f(n)` from `sender` is accepted as the next step (accepted at
    /// `lo`, refused at `hi`, one change between them). The script then
    /// takes steps with `n` and `n + 1`: the file holds both sides, and a
    /// build or a planted fault that puts the line elsewhere fails it.
    fn most(&self, sender: &str, lo: u64, hi: u64, f: impl Fn(u64) -> Step) -> u64 {
        assert!(
            self.accepts(sender, &f(lo)),
            "{}: refused at {lo}",
            self.v["name"]
        );
        assert!(
            !self.accepts(sender, &f(hi)),
            "{}: accepted at {hi}",
            self.v["name"]
        );
        let (mut lo, mut hi) = (lo, hi);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.accepts(sender, &f(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
    /// The least `n` of `lo..=hi` for which `f(n)` is accepted (refused at `lo`, accepted at `hi`).
    fn least(&self, sender: &str, lo: u64, hi: u64, f: impl Fn(u64) -> Step) -> u64 {
        assert!(
            !self.accepts(sender, &f(lo)),
            "{}: accepted at {lo}",
            self.v["name"]
        );
        assert!(
            self.accepts(sender, &f(hi)),
            "{}: refused at {hi}",
            self.v["name"]
        );
        let (mut lo, mut hi) = (lo, hi);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.accepts(sender, &f(mid)) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }
    /// The script goes on with steps that need what was found, ALL IN THE
    /// BLOCK the question was asked for (a second later the average has
    /// moved and the line with it).
    fn then(self, f: impl FnOnce(&V) -> Vec<(&'static str, Step)>) -> V {
        let steps = f(&self);
        let mut v = steps
            .into_iter()
            .fold(self, |v, (who, s)| v.step(who, s).same());
        v.clock += 1;
        v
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
    (
        "setParams",
        json!({ "market": market, "params": params_json(&p) }),
    )
}
fn to_margin(market: u32, token: u32, amount: u64) -> Step {
    (
        "toMargin",
        json!({ "market": market, "token": token, "amount": n(amount) }),
    )
}
fn to_spot(market: u32, token: u32, amount: u64) -> Step {
    (
        "toSpot",
        json!({ "market": market, "token": token, "amount": n(amount) }),
    )
}
fn withdraw(market: u32, token: u32, amount: u64) -> Step {
    (
        "withdrawMargin",
        json!({ "market": market, "token": token, "amount": n(amount) }),
    )
}
/// A take in margin mode.
fn take_m(market: u32, side: u8, amount: u64, worst: (u64, u64), at_least: u64) -> Step {
    take_as(market, 1, side, amount, worst, at_least)
}
/// Rule 14.
fn cover(market: u32, max: u32) -> Step {
    ("cover", json!({ "market": market, "max": max }))
}
/// Rule 15.
fn pay_back(market: u32, amount: u64, worst: (u64, u64)) -> Step {
    (
        "payBack",
        json!({ "market": market, "amount": n(amount), "worstPrice": { "quote": n(worst.0), "base": n(worst.1) } }),
    )
}
/// 6L: a lendable order (kind 2).
fn lend(market: u32, side: u8, amount: u64, at: (u64, u64)) -> Step {
    order(market, 0, side, amount, at, 2)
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
    out.extend(debts());
    out.extend(lines());
    out.extend(pay_backs());
    out.extend(covers());
    out
}

// ----- C3: the rate ---------------------------------------------------------------

fn rates() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        s2(
            "rate-gate",
            &["C1", "C3", "20"],
            "C3's gate: the rate does not step before borrowing is open. The market is made at 1000 with BORROW closed; five whole periods later a poke runs the clock step and nothing of the rate moves (no event 7). `ex` opens BORROW at 19001: from then on the rate is `rate_initial_ppm` and `stepped` is 19001, which the market learns at its next clock step (20801: event 7 for both tokens, `stepped` 19001, the rate still 50,000). One period after 19001 it steps once: nothing is owed, so 5% down, to 47,500. A market made while BORROW is open starts at its own `createMarket`. BORROW closed again: no step, however long; opened again at 40004: the rate is back at `rate_initial_ppm` and steps from there.",
            35,
        )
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
        s2(
            "rate-idle",
            &["C3"],
            "C3 with nothing owed (`u = 0`): `dev = 125,000 * (0 - 105,573) / 105,573 = -125,000`, clamped to -50,000: the rate falls 5% a period, each step from the rate the step before left (50,000; 47,500; 45,125; 42,868; ...), a step for every whole period that passed since `stepped` whatever the number of blocks, and it stops at `rate_floor_ppm` (5,000). A second action of the same block steps nothing.",
            DEBT,
        )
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
        s2(
            "rate-catch-up",
            &["C3", "21"],
            "C3's bound: at most `rate_steps_max` steps are caught up in one clock step, and if more periods had passed `stepped` is the time of that clock step (the rest of the gap is not stepped later). With the floor at 1 and 512 steps allowed: 513 periods after `createMarket` one poke steps 512 times and `stepped` is the poke's time. Then with `rate_steps_max` 2 and a higher rate to see it: two periods and 100 s later two steps, `stepped` two periods on (not the poke's time); three periods and 100 s later two steps and `stepped` is the poke's time.",
            DEBT,
        )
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
    let mut v = s2("open-bits-each", &["20"], "Rule 20 on a build that has MARGIN (1), BAND (2), BORROW (4), COVER (8), LEND (16) and QUEUE (32): only `ex`; each bit the build lacks is `not built` (the parts of 2g: 64, 128, 256, 512; and 1024, which is no part); LEND without BORROW is `missing part` (16 alone, 17: the build has lend orders, so these are not `not built`); each bit it has opens (event 17 says `open`, `built` and `borrowSince`); LEND opens with BORROW and may be cleared (the last two steps); MARGIN, BAND and QUEUE are never cleared once set (`missing part`); BORROW opens only with BAND, COVER and QUEUE; COVER is never cleared once set; BORROW may be cleared and opened again (`borrowSince` is the time of the last opening); the same bits again are accepted.", 0)
        .step("bob", set_open(1));
    for part in [16, 64, 128, 256, 512, 1024, 1 | 16, 47 | 64] {
        v = v.step("ex", set_open(part));
    }
    for bits in [
        1,
        3,
        35,
        34,
        33,
        3,
        0,
        35,
        4,
        35 | 4,
        2 | 4 | 8,
        35 | 8,
        47,
        43,
        35,
        47,
        47,
        47 | 16,
        47,
    ] {
        v = v.step("ex", set_open(bits));
    }
    out.push(v.done());

    let mut v = s2(
        "open-bits-missing-part",
        &["20"],
        "Rule 20's `missing part`, each case: BORROW (4) needs BAND (2), COVER (8) and QUEUE (32), one lacking at a time; LEND (16) needs BORROW; SUPPORT (128), CLOSE (256), REST (512) need COVER; COVER is never cleared once set; BORROW, LEND and DISCIPLINE (64) may be cleared. 1024 is no part. Only `setOpen` is sent: the parts opened here do nothing in this vector.",
        0,
    )
    .model_only("`config.built` is 1023: no build has these parts yet, and a build cannot be told it has them. A build that has them all plays it as it stands.");
    v.v["config"]["built"] = json!(1023);
    for bits in [
        4,
        4 | 2 | 8,
        4 | 2 | 32,
        4 | 8 | 32,
        2 | 4 | 8 | 32,
        16 | 2 | 8 | 32,
        2 | 4 | 8 | 16 | 32,
        128 | 2,
        256 | 32,
        512,
        2 | 4 | 8 | 16 | 32 | 128 | 256 | 512,
        1023,
        1 | 2 | 8 | 32 | 64 | 128 | 256 | 512,
        2 | 32 | 64,
        1 | 2 | 32,
        1 | 2 | 8 | 32,
        1024,
    ] {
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
            .step("bob", pay_back(1, 0, ANY_SELL))
            .step("bob", cover(1, 1))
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
        // Run 5 (the tie, rule 21): the band off and no cushion only where nothing can be
        // borrowed; the old edge of the cushion (1.1 times the speed limit) likewise.
        &[
            ("creationMarginPpm", 1_000_000),
            ("maintenanceMarginPpm", 1_000_000),
            ("speedPpm", 0),
            ("debtLimitPpm", 0),
        ],
        &[
            ("maintenanceMarginPpm", 1_110_000),
            ("speedPpm", 100_000),
            ("debtLimitPpm", 0),
        ],
        // The largest debt limit, with the cushion the tie asks beside it (27.5%).
        &[
            ("debtLimitPpm", 900_000),
            ("creationMarginPpm", 1_275_000),
            ("maintenanceMarginPpm", 1_275_000),
            ("rateFloorPpm", 1),
            ("exitRatePpm", 1_000_000),
        ],
        &[("rateFloorPpm", 50_000), ("rateCeilingPpm", 50_000)],
        // The largest ceiling, with the longest clock step the tie allows beside it; a band
        // of 2% beside them (run 5, point 5), so that the least position has a floor: the
        // slack is 55,000 - 40,000 - 5,499 = 9,501, the floor 3,895.
        &[
            ("rateCeilingPpm", 100_000_000),
            ("rateInitialPpm", 100_000_000),
            ("accrueMax", 1_734),
            ("speedPpm", 20_000),
        ],
        &[
            ("ratePeriod", 1),
            ("slowWindow", 1),
            ("exitDay", 1),
            ("exitGenerationsMax", 1),
        ],
        &[("exitGenerationsMax", 32)],
        &[
            ("coversPerAction", 8),
            ("coverMax", 32),
            ("coverLevelsMax", 32),
            ("edgeWalkMax", 256),
            ("earnStep", 32),
            ("rateStepsMax", 4_096),
            // Run 5 (point 5): 32 levels a step ask a least position of 30,030 atoms.
            ("minPosition", 30_030),
        ],
        &[
            ("coversPerAction", 1),
            ("coverMax", 0),
            ("coverLevelsMax", 1),
            ("edgeWalkMax", 1),
            ("earnStep", 1),
            ("rateStepsMax", 0),
        ],
        &[("utilTargetPpm", 1)],
        &[
            ("utilTargetPpm", 1_000_000),
            ("rateGainPpm", 1_000_000),
            ("rateMaxUpPpm", 1_000_000),
            ("rateMaxDownPpm", 1_000_000),
            ("equityCutPpm", 1_000_000),
            ("minDebtPpm", 1_000_000),
            ("minLendPpm", 1_000_000),
            ("positionCapPpm", 1_000_000),
            ("penaltyPpm", 1_000_000),
            ("coverRewardPpm", 1_000_000),
            ("surchargeCapPpm", 1_000_000),
            ("supportFactorPpm", 1_000_000),
            ("supportSharePpm", 1_000_000),
            ("protectWeakest", 1),
        ],
    ];
    let bad: &[(&str, u64)] = &[
        ("creationMarginPpm", 1_054_999),
        ("maintenanceMarginPpm", 999_999),
        ("speedPpm", 50_001),
        ("maintenanceMarginPpm", 1_027_499),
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
        ("coversPerAction", 0),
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
        "Rule 21's `bad params`, each condition of actions-2.md section 1 one step outside (refused) and at its edge (accepted), on the defaults (market 0). The tie of the margin to the speed limit on the defaults (maintenance margin 1,055,000; speed 25,000 since run 4, so the defaults no longer stand on the tie): with the default margin a speed of 50,001 is refused ((1,055,000 - 1,000,000) * 10 = 50,000 * 11); with the default speed a maintenance margin of 1,027,499 is refused (27,500 * 10 = 25,000 * 11). `cover_levels_max` is tested against `max_levels` (32 here).",
        0,
    );
    for fields in bad {
        v = v.step("ex", set_params(0, &[*fields]));
    }
    // Two conditions that need a second field to be reached alone.
    v = v
        .step("ex", set_params(0, &[("rateCeilingPpm", 49_999)]))
        .step(
            "ex",
            set_params(
                0,
                &[
                    ("creationMarginPpm", 999_999),
                    ("maintenanceMarginPpm", 999_999),
                    ("speedPpm", 0),
                ],
            ),
        );
    // Run 5: the old tie (the cushion at least 1.1 times the speed limit) is still asked
    // where nothing can be borrowed: one atom under its edge.
    v = v.step(
        "ex",
        set_params(
            0,
            &[
                ("maintenanceMarginPpm", 1_109_999),
                ("speedPpm", 100_000),
                ("debtLimitPpm", 0),
            ],
        ),
    );
    for fields in ok {
        v = v.step("ex", set_params(0, fields));
    }
    v.v["note"] = json!(format!("{} RUN 5 (the coordinator's 21:00 decision, point 4): rule 21 also asks the tie that keeps no default (I16); its three lines have their own vectors (`tie-band-off`, `tie-cushion`, `tie-interest`). Here the steps that were accepted at an edge and are past the tie were moved to the nearest parameters that hold: the band off and a margin of 1 only with `debtLimitPpm` 0; margin 1,110,000 beside speed 100,000 only with `debtLimitPpm` 0 (one atom under, 1,109,999, is refused there by the old tie); `debtLimitPpm` 900,000 with a margin of 1,275,000; `rateCeilingPpm` 100,000,000 with `accrueMax` 1,734.", v.v["note"].as_str().expect("a note")));
    out.push(v.done());
    // Run 5 (the coordinator's 21:00 decision, point 4): THE TIE, a vector for each line.
    // `(maintenanceMarginPpm - 1,000,000) * (1,000,000 - debtLimitPpm) * 10 >= speedPpm * 11 * 1,000,000`
    // and `rateCeilingPpm * accrueMax * 10 <= (maintenanceMarginPpm - 1,000,000) * 31,536,000`.
    out.push(
        s2("tie-band-off", &["21", "P"], "Rule 21's tie, first line: where borrowing is possible (`debtLimitPpm` over 0) the band is on (`speedPpm` at least 1). The defaults with `speedPpm` 0 are `bad params`; with `speedPpm` 1 they are taken; with `speedPpm` 0 AND `debtLimitPpm` 0 they are taken (nothing can be borrowed, so no position can default); `debtLimitPpm` 1 beside the band off is refused again.", 0)
            .step("ex", set_params(0, &[("speedPpm", 0)]))
            .step("ex", set_params(0, &[("speedPpm", 1)]))
            .step("ex", set_params(0, &[("speedPpm", 0), ("debtLimitPpm", 0)]))
            .step("ex", set_params(0, &[("speedPpm", 0), ("debtLimitPpm", 1)]))
            .done(),
    );
    out.push(
        s2("tie-cushion", &["21", "P"], "Rule 21's tie, second line: the cushion times the part of the reserve that is NOT lent at the debt limit is at least 1.1 times the speed limit. The defaults stand ON it: 55,000 * 500,000 * 10 = 275,000,000,000 = 25,000 * 11 * 1,000,000 (equality is allowed). One atom past it each way is `bad params`: `speedPpm` 25,001 (275,011,000,000 on the right); `maintenanceMarginPpm` 1,054,999 (274,995,000,000 on the left); `debtLimitPpm` 500,001 (274,999,450,000). A market's own params are held to it too (the fourth refusal is on market 1). A band of 5% is taken with a margin of 1,110,000 (110,000 * 500,000 * 10 = 550,000,000,000 = 50,000 * 11,000,000) and refused with 1,109,999.", 0)
            .usual()
            .step("ex", set_params(0, &[]))
            .step("ex", set_params(0, &[("speedPpm", 25_001)]))
            .step("ex", set_params(0, &[("maintenanceMarginPpm", 1_054_999)]))
            .step("ex", set_params(0, &[("debtLimitPpm", 500_001)]))
            .step("ex", set_params(1, &[("speedPpm", 25_001)]))
            .step("ex", set_params(0, &[("speedPpm", 50_000), ("maintenanceMarginPpm", 1_110_000)]))
            .step("ex", set_params(0, &[("speedPpm", 50_000), ("maintenanceMarginPpm", 1_109_999)]))
            .done(),
    );
    out.push(
        s2("tie-interest", &["21", "P", "C4"], "Rule 21's tie, third line: what one clock step can charge at the rate's ceiling is at most a tenth of the cushion: `rateCeilingPpm * accrueMax * 10 <= (maintenanceMarginPpm - 1,000,000) * 31,536,000`. With the defaults (ceiling 5,000,000, cushion 55,000) the right side is 1,734,480,000,000: `accrueMax` 34,689 is taken (1,734,450,000,000) and 34,690 is `bad params` (1,734,500,000,000); both beside a band of 2% (`speedPpm` 20,000), because at the default band the second line stands on its edge and leaves 5,000 of the cushion, less than the 5,500 this step charges: no least position would be enough (run 5, the 21:00 decision's point 5; vector `least-floor`). Thirty days in one step (2,592,000) at that ceiling is refused; it is taken with a margin of 5,110,000 (cushion 4,110,000: 129,612,960,000,000 against 129,600,000,000,000). The edge to the atom: a margin of 5,109,590 is taken (129,600,030,240,000) and 5,109,589 is `bad params` (129,599,998,704,000).", 0)
            .step("ex", set_params(0, &[("accrueMax", 34_689), ("speedPpm", 20_000)]))
            .step("ex", set_params(0, &[("accrueMax", 34_690), ("speedPpm", 20_000)]))
            .step("ex", set_params(0, &[("accrueMax", 2_592_000)]))
            .step("ex", set_params(0, &[("accrueMax", 2_592_000), ("maintenanceMarginPpm", 5_110_000), ("creationMarginPpm", 5_110_000)]))
            .step("ex", set_params(0, &[("accrueMax", 2_592_000), ("maintenanceMarginPpm", 5_109_590), ("creationMarginPpm", 5_109_590)]))
            .step("ex", set_params(0, &[("accrueMax", 2_592_000), ("maintenanceMarginPpm", 5_109_589), ("creationMarginPpm", 5_109_589)]))
            .done(),
    );
    // Run 5 (the coordinator's 22:30 decision, G): at least one cover step an action.
    out.push(
        s2("tie-covers-per-action", &["21", "P", "K1"], "Rule 21 (run 5, the coordinator's 22:30 decision, G): every action has at least one cover step to its name: `coversPerAction` is from 1 to 8. The defaults with `coversPerAction` 0 are `bad params`; with 1 they are taken; 0 is refused also where nothing can be borrowed (`debtLimitPpm` 0: the smallest reading, the text does not say otherwise); 8 is taken and 9 is not; a market's own parameters are held to the same (market 1: 0 refused, 1 taken). (Planted: 0 is taken.)", 0)
            .usual()
            .step("ex", set_params(0, &[("coversPerAction", 0)]))
            .step("ex", set_params(0, &[("coversPerAction", 1)]))
            .step("ex", set_params(0, &[("coversPerAction", 0), ("debtLimitPpm", 0)]))
            .step("ex", set_params(0, &[("coversPerAction", 8)]))
            .step("ex", set_params(0, &[("coversPerAction", 9)]))
            .step("ex", set_params(1, &[("coversPerAction", 0)]))
            .step("ex", set_params(1, &[("coversPerAction", 1)]))
            .done(),
    );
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
        v = v
            .step("bob", make(9, 1, 5))
            .step("bob", make(1, 3, 5))
            .step("bob", make(1, 1, 0));
    }
    out.push(
        v.step("erin", to_margin(1, 1, 5))
            .step("bob", to_spot(1, 1, 5))
            .step("bob", withdraw(1, 1, 5))
            .step("bob", to_margin(1, 2, 700))
            .step("bob", to_spot(1, 2, 701))
            .step("bob", withdraw(1, 2, 701))
            .step("bob", to_spot(1, 1, 1))
            .done(),
    );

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
        s2("m-take-from-margin", &["9m", "M1", "I9", "I10", "C1"], "Rule 9m without debt. Bob moves 200,000,000 quote into his margin account and buys in margin mode: the pool leg of stage 1's pin (624,414 base up to 100.125) is paid MARGIN -> POOL and delivered POOL -> MARGIN; then a take through carol's ask at 100.25 is delivered LEVEL -> MARGIN and paid MARGIN -> PAID. He sells 300,000 base back from the margin account. No spot row is named; event 10 says what is counted after each; the result's `borrowed`, `repaid`, `covers` are 0. A trade the account cannot pay, either way, is `borrowing not open`.", MARGIN)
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
        // (Takes under the default least take are part of this script: it plays at 1.)
            .min_take(1)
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
    for (i, gap) in [
        1u32, 2, 3, 7, 59, 60, 61, 599, 600, 601, 3_600, 86_400, 1_000_000, 31_536_000,
    ]
    .into_iter()
    .enumerate()
    {
        let side = if i % 3 == 2 { SELL } else { BUY };
        let any = if side == BUY { ANY_BUY } else { ANY_SELL };
        v = v
            .wait(gap)
            .step("bob", take(1, side, 400_000_000, any, 0))
            .same()
            .step("bob", take(2, side, 20_000, any, 0))
            .same()
            .step("bob", take(3, side, 2_000_000_000, any, 0));
    }
    out.push(v.done());

    out.push(
        s2("band-edge", &["9b", "I14", "9"], "9b, one atom either side. Markets 1 and 2 are the same pool (fees 1,000 and 1,001 ppm). The largest buy that leaves the pool's price within 2.5% above the reference price (the default band since run 4) is 12,270,403 base. In market 1 a take of exactly that fills whole (`stopped` 0); in market 2 a take of one atom more fills 12,270,403 and returns the atom (`stopped` 3: the band left pool trade undone). A second buy in the same block finds the pool at its band: `nothing done`. Markets 3 and 4 the same for a sell, 2.5% below: 12,739,366 base. A sell from the upper band, toward the average, trades.", BAND)
            // (Takes under the default least take are part of this script: it plays at 1.)
            .min_take(1)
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
        s2("band-level-beyond", &["9b", "I14", "9", "6"], "9b bounds the pool leg ONLY. Carol's ask at 106 and dave's bid at 94 lie beyond the band of 2.5%. Bob's buy takes the pool to its band and then fills carol's ask at 106 whole; what is left cannot trade with the pool and is returned (`stopped` 3). In market 2 the same on the sell side through dave's bid. A margin take is bounded alike (market 1, erin sells from her margin account into the band).", MARGIN | BAND)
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
        s2("band-beyond-toward", &["9b", "I14", "21", "C2"], "A pool beyond its band trades only toward the average. Bob takes the pool to 2.5% above the reference; `ex` then narrows the band to 1% (`speed_ppm` 10,000), which leaves the pool beyond it. A buy does nothing (`nothing done`). A sell trades, toward the average, and is itself bounded 1% below the reference: `stopped` 3. Ten minutes later the average has moved toward the pool and the same sell trades again.", BAND)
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
        s2("band-speed-zero", &["9b", "P"], "`speed_ppm` 0 is the band switched off for that market: with BAND open a take moves the pool 10% in one leg (`stopped` 0). (`config.params` sets the defaults a new market copies; the maintenance margin's tie to the speed limit holds for any speed below.) Run 5: rule 21's tie takes the band off only where nothing can be borrowed, so this vector's config also has `debtLimitPpm` 0.", BAND)
            .defaults(&[("speedPpm", 0), ("debtLimitPpm", 0)])
            .usual()
            .step("bob", take(1, BUY, 46_000_000, ANY_BUY, 0))
            .done(),
    );
    out
}

/// 9b's edge on the usual pool at its starting price (tests/hand2.rs works
/// both out again with its own arithmetic).
const BAND_BUY: u64 = 12_270_403;
const BAND_SELL: u64 = 12_739_366;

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
    out.push(
        v.same()
            .step("bob", claim_exit(1))
            .same()
            .step("bob", cancel_exit(1))
            .same()
            .step("alice", cancel_exit(1))
            .done(),
    );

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
    out.push(
        v.same()
            .step("bob", claim_exit(1))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );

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
    let drained = |v: V, market: u32| {
        v.step("alice", exit(market, TWO40, (0, 0)))
            .same()
            .step("alice", enter(market, TWO40 - 1, TWO40 - 1, 0))
    };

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
    out.push(
        drained(v.same(), 1)
            .same()
            .step("carol", exit(1, 1, (0, 0)))
            .same()
            .step("bob", exit(1, TWO40 - 1, (0, 0)))
            .step("bob", exit(1, TWO40 - 1, (0, 0)))
            .done(),
    );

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
        s2("exit-net-entry-rounded", &["4n", "18s", "I5'", "I6", "4c"], "4n where a share is not a whole number of atoms: the product is set again. Bob's take leaves the pool 98,765,433 base against 100,000,000 shares. Alice then waits with 50,000,000 shares. Carol enters in proportion with 1,000,000 base: she is minted 1,012,499 shares (one more would cost 1,000,001) and pays in what they cost rounded UP; at once as many waiting shares are retired and what they are worth is put aside for alice rounded DOWN. The share count is what it was; an atom of base and an atom of quote stay in the pool, and the pool's kept product is set again from the reserves as they then stand (an entry and an exit both set it; no trade moved it). (Planted: the slice leaves the product as the entry set it.)", QUEUE)
            .queue_market()
            .step("bob", take(1, BUY, 1_234_567, ANY_BUY, 0))
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .step("carol", enter_in(1, 1, 1_000_000, u64::MAX))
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

/// The same steps with `gap` seconds between blocks, on a market where
/// nothing is owed and nobody is leaving: C1 has only the average to move.
fn timeless2(name: &str, gap: u32) -> (String, Value) {
    let steps: Vec<(&str, Step)> = vec![
        ("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000)),
        ("carol", take(1, BUY, 624_414, p(801), 0)),
        ("bob", post(1, SELL, 1001, p(801))),
        ("bob", post(1, BUY, 1000, p(799))),
        ("dave", limit(1, BUY, 2_000_000, p(802))),
        ("carol", take(1, SELL, 3_000_000, p(799), 0)),
        ("dave", open_margin(1, 1)),
        ("dave", open_margin(1, 2)),
        ("dave", to_margin(1, 2, 1_000_000_000)),
        ("dave", take_m(1, BUY, 1_000_000, ANY_BUY, 0)),
        ("dave", to_spot(1, 1, 500_000)),
        ("dave", withdraw(1, 2, 1_000)),
        ("dave", enter(1, 1_000_000, 0, 0)),
        ("bob", claim(1)),
        ("bob", claim(2)),
        ("dave", cancel_all(1)),
        ("erin", cover(1, 1)),
        ("dave", pay_back(1, 0, ANY_SELL)),
        ("carol", take(1, SELL, 3_000_000, p(799), 0)),
        ("bob", claim(2)),
        ("bob", cancel(2)),
    ];
    let mut v = s2(name, &["T0", "C1", "C2", "9", "9m", "12", "4", "6", "7", "8", "14", "15"], "timeless-2: the same twenty-one steps as the other `timeless-2-…-apart` vector with a different gap between blocks (a second, five years), on a market with margin, the band, borrowing, covers and the queue open, where nothing is owed and nobody is leaving. Results, refusals, transfers and every event but C1's own (8, and 7 when a rate steps) are the same in both; only the times and the average differ (tests/hand2.rs compares the two files as the model answers them). The trades are small enough to stay inside the band whether the average has followed the pool (five years) or not (a second).", DEBT).people();
    for (i, (who, s)) in steps.into_iter().enumerate() {
        if i > 0 {
            v = v.wait(gap);
        }
        v = v.step(who, s);
    }
    v.done()
}

/// shares-2: a long, a fall, a cover step, a leaver and a `payBack` in
/// market 2, whose base is token `base`: market 1's share token (3), or a
/// plain token of the same precision (5).
fn shares2(name: &str, base: u32, note: &str) -> (String, Value) {
    let mut v = s2(
        name,
        &[
            "3", "9m", "12", "14", "15", "18", "18b", "K3", "M3", "M4", "D 1.11",
        ],
        note,
        DEBT,
    )
    .usual();
    if base != 3 {
        v = v.token(base, 4).fund("alice", base, 1_000_000_000);
    }
    v.step("alice", create(base, 2, 500_000_000, 100_000_000_000, 3000))
        .step("bob", take(2, BUY, 2_000_000, ANY_BUY, 0))
        .step("bob", open_margin(2, base))
        .step("bob", open_margin(2, 2))
        .step("bob", to_margin(2, base, 2_000_000))
        .step("bob", take_m(2, BUY, 1_000_000, ANY_BUY, 0))
        .then(|v| {
            let n = v.most("bob", 1, 3_000_000, |n| to_spot(2, base, n));
            vec![("bob", to_spot(2, base, n))]
        })
        .step("alice", take(2, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("dave", cover(2, 1))
        .step("alice", exit(2, 100_000_000, (0, 0)))
        .wait(600)
        .step("carol", poke(2))
        .step("alice", claim_exit(2))
        .step("bob", pay_back(2, 0, ANY_SELL))
        .done()
}

/// rounding-2: the numbers at their edges.
fn rounding2() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        long(
            s2("rounding-2-wide-line", &["M3", "M4", "12", "N2"], "rounding-2: M3 and M4 (b) need more than 128 bits. A pool of 50,000,000,000 base and 5,000,000,000,000 quote; bob owes the price of 500,000,000 base against 1,500,000,000: `C * z^2 * PPM` is about 2^135. The most collateral he may take back is found by asking the model; one atom more is `over the margin limit`, the amount itself is accepted. (Planted: the two sides of the line kept to their low 128 bits put the boundary elsewhere.)", DEBT)
                .people()
                .step("alice", create(1, 2, 50_000_000_000, 5_000_000_000_000, 1000))
                .step("alice", post(1, SELL, 10_000_000_000, p(801))),
            "bob",
            1_000_000_000,
            500_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 1_500_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n + 1)), ("bob", to_spot(1, 1, n))]
        })
        .done(),
    );
    out.push(
        margins(
            s2("rounding-2-one-atom", &["M2", "C4", "9m", "12", "I7", "21"], "rounding-2: debts and repayments of one atom, as M2's two floors make them, with run 5's `too little to repay`. A market with no least debt and a rate of 100% a year that may charge 30 days at once (`minDebtPpm` 0, the three rate figures 1,000,000 and `accrueMax` 2,592,000 in this vector's config). Carol holds 100,000 quote in her margin account and buys 1,000 base from the pool: the 102 atoms she is short are borrowed. Thirty days later dave's poke charges the interest: she owes 110, and a share is no longer one atom's worth. A deposit of ONE atom would burn shares worth a little under one atom and lower `SD` by nothing: `too little to repay` (run 5, the coordinator's (xiv); before it the atom went to the pot and she owed what she owed). Her own repayment of 109 would leave her owing 2 atoms: `position too small` (run 5, the coordinator's 21:00 decision, point 5: an owner's own action leaves nothing owed or a position of size; `minPosition` is 54 in this vector's config, the floor of its parameters). A stranger can still leave such a remainder: bob sends 109 into her margin row and her `credit` counts them (M1, M2): the shares burnt are worth a little under 109, `SD` falls by 108 and the atom of rounding goes to the pot; 2 are owed. ONE atom of the 2 is `too little to repay` again (half her shares are worth a little under one atom). She repays 2, what `debt(t)` says: her shares go and nothing is owed (a repayment of the whole debt is never refused). Then collateral leaves freely. (Planted: a repayment burns shares rounded up. Planted: the repayment that lowers nothing is accepted.)", DEBT)
                .defaults(&[("minDebtPpm", 0), ("rateFloorPpm", 1_000_000), ("rateInitialPpm", 1_000_000), ("rateCeilingPpm", 1_000_000), ("accrueMax", 2_592_000), ("maintenanceMarginPpm", 1_830_000), ("creationMarginPpm", 1_830_000), ("minPosition", 54)])
                .usual()
                .wallet("bob", 2, 1_000)
                .step("alice", post(1, SELL, 100_000_000, p(801))),
            "carol",
        )
        .step("carol", to_margin(1, 2, 100_000))
        .step("carol", take_m(1, BUY, 1_000, ANY_BUY, 0))
        .wait(2_592_000)
        .step("dave", poke(1))
        .then(|v| {
            let m = v.model();
            let owes = m.debt(1, 1, m.s2.positions[&("carol".to_string(), 1)].ds[1]);
            vec![("carol", to_margin(1, 2, 1)), ("carol", to_margin(1, 2, owes - 1)), ("bob", move_tokens(2, "bob.bob.0.0", "ex.carol.17.1", owes - 1)), ("carol", credit(1)), ("carol", to_margin(1, 2, 1)), ("carol", to_margin(1, 2, 2)), ("carol", to_spot(1, 1, 1_000))]
        })
        .done(),
    );
    out.push(
        margins(
            s2("rounding-2-precision", &["M3", "M4", "9m", "12", "N5", "N6"], "rounding-2: Tokens' smallest and largest precisions, 0 for the base and 8 for the quote (the contract's family table says 18; Tokens allows at most 8). One whole base unit is one atom, so the pool's base floor is the 2,048 atoms of the least pool. Bob puts 30,000 base in his margin account and buys 10,000 more with borrowed quote (run 5: it was 400 and 200, under the least position of 10,000 atoms a side that the 21:00 decision's point 5 asks; a token whose atom is a whole unit cannot carry a smaller position); the most he may take back is found by asking the model, one atom either side of his line; then he repays all with one deposit.", DEBT)
                .token(1, 0)
                .token(2, 8)
                .fund("alice", 1, 10_000_000_000_000)
                .fund("alice", 2, 10_000_000_000_000)
                .fund("bob", 1, 10_000_000_000_000)
                .fund("bob", 2, 10_000_000_000_000)
                .step("alice", create(1, 2, 1_000_000, 10_000_000_000_000, 1000)),
            "bob",
        )
        .step("bob", to_margin(1, 1, 30_000))
        .step("bob", take_m(1, BUY, 10_000, ANY_BUY, 0))
        .then(|v| {
            let n = v.most("bob", 1, 40_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n + 1)), ("bob", to_spot(1, 1, n))]
        })
        .step("bob", to_margin(1, 2, 1_000_000_000_000))
        .done(),
    );
    out
}

// ----- Run 5, the coordinator's 21:00 decision, points 5 and 6 ---------------------------

/// Bob is long 19,100 base on borrowed quote with 20,000 base of his own, taken back to
/// his line; carol's sale of 10,000,000 base and a day put him outside; then the market's
/// least position is set to `least` and dave covers.
fn least_cover(name: &str, note: &str, least: u64) -> (String, Value) {
    long(
        s2(name, &["K3", "14", "M4", "21", "P"], note, DEBT)
            .defaults(&[("minDebtPpm", 0)])
            .usual()
            .step("alice", post(1, SELL, 100_000_000, p(801))),
        "bob",
        20_000,
        19_100,
    )
    .then(|v| {
        let n = v.most("bob", 1, 39_100, |n| to_spot(1, 1, n));
        vec![("bob", to_spot(1, 1, n))]
    })
    .same()
    // (Run 5, K1c: the parameter is set while bob is inside his line. Set after the day, its
    // own clock step would cover him under the least position as it was.)
    .step(
        "ex",
        set_params(1, &[("minDebtPpm", 0), ("minPosition", least)]),
    )
    .step("carol", take(1, SELL, 10_000_000, ANY_SELL, 0))
    .wait(86_400)
    .step("dave", cover(1, 1))
    .step("dave", cover(1, 1))
    .done()
}

fn run5_least() -> Vec<(String, Value)> {
    let mut out = vec![];
    // Point 5: the least position at an owner's own actions.
    let v = margins(
        margins(
            s2("least-position", &["M4", "9m", "12", "15", "M2", "21"], "THE LEAST POSITION (run 5, the coordinator's 21:00 decision, point 5): a position that owes holds at least `minPosition` atoms of its collateral and owes at least `minPosition` atoms (10,000, the default), or its owner's own action is refused `position too small`. A market with no least debt (`minDebtPpm` 0 in this vector's config), so that only the least position speaks. COLLATERAL: bob holds 9,000 base and buys on margin from the pool: 999 more would leave him owing with 9,999 base, refused; 1,000 is taken (10,000 base, 100,102 quote owed: 100,001 and the fee of 101). DEBT: carol holds 50,000 base: buying 99 would leave her owing 9,911 quote (9,901 and the fee of 10), refused; 100 is taken (10,012 owed). A REPAYMENT of his own that would leave bob owing under 10,000 is refused (90,103 would leave 9,999); 90,102 is taken and he owes 10,000. Then `payBack` of one atom (it would sell one base atom and repay about 100: 9,900 left), `toSpot` and `withdrawMargin` of one base atom (9,999 left) are each `position too small`. Paying all is never refused: 20,000 quote repay the 10,000 and the rest stays in his row; then his collateral leaves freely. (Planted: the least position is not asked.)", DEBT)
                .defaults(&[("minDebtPpm", 0)])
                .usual()
                .step("alice", post(1, SELL, 100_000_000, p(801))),
            "bob",
        ),
        "carol",
    )
    .step("bob", to_margin(1, 1, 9_000))
    .then(|v| {
        let n = v.least("bob", 1, 5_000, |n| take_m(1, BUY, n, ANY_BUY, 0));
        vec![("bob", take_m(1, BUY, n - 1, ANY_BUY, 0)), ("bob", take_m(1, BUY, n, ANY_BUY, 0))]
    })
    .step("carol", to_margin(1, 1, 50_000))
    .then(|v| {
        let n = v.least("carol", 1, 1_000, |n| take_m(1, BUY, n, ANY_BUY, 0));
        vec![("carol", take_m(1, BUY, n - 1, ANY_BUY, 0)), ("carol", take_m(1, BUY, n, ANY_BUY, 0))]
    })
    .then(|v| {
        let m = v.model();
        let owes = m.debt(1, 1, m.s2.positions[&("bob".to_string(), 1)].ds[1]);
        let n = v.most("bob", 1, owes - 1, |n| to_margin(1, 2, n));
        vec![
            ("bob", to_margin(1, 2, n + 1)),
            ("bob", to_margin(1, 2, n)),
            ("bob", pay_back(1, 1, ANY_SELL)),
            ("bob", to_spot(1, 1, 1)),
            ("bob", withdraw(1, 1, 1)),
            ("bob", to_margin(1, 2, 20_000)),
            ("bob", to_spot(1, 1, 10_000)),
        ]
    });
    out.push(v.done());
    // Point 5: a cover step that would leave less than the least position takes all.
    out.push(least_cover("least-cover-partial", "THE LEAST POSITION after a cover step (run 5, the coordinator's 21:00 decision, point 5), one side of the edge: bob holds 20,211 base at his line and owes 1,911,948 quote; carol's sale and a day put him outside. K3's least amount sells 7,358 base for 721,323 quote (fee 8, penalty 7) and leaves him inside his line with 12,838 base, owing 1,190,636; the market's least position is set to exactly 12,838: the step stays partial, he still owes, and the second `cover` is `nothing to cover`.", 12_838));
    out.push(least_cover("least-cover-whole", "THE LEAST POSITION after a cover step (run 5, the coordinator's 21:00 decision, point 5), the other side of the edge (`least-cover-partial` is the first): the market's least position is one atom over what K3's least amount would leave bob, (12,839 against the 12,838 it would leave), so the step takes his WHOLE debt (S2): his debt shares go, what is left of his collateral is his, and the second `cover` is `nothing to cover`. (Planted: the step leaves a position under the least position.)", 12_839));
    // Point 5: rule 21 and the floor of the least position.
    out.push(
        s2("least-floor", &["21", "P"], "Rule 21 and THE FLOOR of the least position (run 5, the coordinator's 21:00 decision, point 5): `minPosition >= ceil((4 * coverLevelsMax + 5) * 1,000,000 / slack)`, `slack = (maintenanceMarginPpm - 1,000,000) - ceil(speedPpm * 1,000,000 / (1,000,000 - debtLimitPpm)) - ceil(rateCeilingPpm * accrueMax / 31,536,000)`, asked where borrowing is possible. The defaults: slack 55,000 - 50,000 - 571 = 4,429, 37 atoms a cover step, floor 8,355: 8,355 is taken and 8,354 is `bad params`. With 32 levels a step (133 atoms) the floor is 30,030: taken, and 30,029 refused. Where nothing can be borrowed (`debtLimitPpm` 0) a least position of 0 is taken. Where the tie's other lines leave no slack no least is enough: the defaults with `accrueMax` 34,689 (a step of 5,500 beside a band that uses 50,000 of the 55,000) are refused with the largest `minPosition` there is. (Planted: a least under its floor is taken.)", 0)
            .step("ex", set_params(0, &[("minPosition", 8_355)]))
            .step("ex", set_params(0, &[("minPosition", 8_354)]))
            .step("ex", set_params(0, &[("coverLevelsMax", 32), ("minPosition", 30_030)]))
            .step("ex", set_params(0, &[("coverLevelsMax", 32), ("minPosition", 30_029)]))
            .step("ex", set_params(0, &[("debtLimitPpm", 0), ("minPosition", 0)]))
            .step("ex", set_params(0, &[("accrueMax", 34_689), ("minPosition", 4_294_967_295)]))
            .done(),
    );
    // Point 6: the covers an action causes are made before it.
    let v = long(
        s2("ahead-borrow", &["K1", "K3", "9m", "M4", "14", "21"], "COVERS BEFORE THE ACTION THAT CAUSES THEM (K1b; run 5, the coordinator's 21:00 decision, point 6; G of 22:30: every action has at least one cover step). Bob and dave are long at their lines; nobody is outside. Carol's margin buy of 200,000,000 base would borrow a fifth of the quote reserve and leave BOTH outside their lines. With ONE cover step to its name (`coversPerAction` 1 on the market, the least rule 21 takes) bob gets his cover step first, at the prices before carol's legs, of the least amount after which her legs leave him inside: 4,493,654 base sold to the pool for 447,913,082 quote (penalty 4,493: a cover made ahead of an action pays the pool, so all of it stays in the fee pot and carol, whose buy caused it, is paid nothing); the trial of her legs then leaves dave outside and no step is left, so the take ENDS before its first leg: accepted, `stopped` 2, nothing traded or borrowed, and bob's cover STANDS. With the default two steps her next take makes dave's cover step first (4,595,545 base for 453,940,716 quote), then her legs run (she borrows 20,036,814,548), and alice's `cover` right after is `nothing to cover`. (Planted: the cover is made after her legs. Planted: her legs run although they leave him outside. Planted: carol is paid half the penalty, the rule before 19 Dec.)", DEBT)
            .usual()
            .step("alice", post(1, SELL, 400_000_000, p(801))),
        "bob",
        10_000_000,
        5_000_000,
    );
    let v = long(v, "dave", 10_000_000, 5_000_000)
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        });
    out.push(
        margins(v, "carol")
            .step("carol", to_margin(1, 1, 400_000_000))
            .step("ex", set_params(1, &[("coversPerAction", 1)]))
            .step("carol", take_m(1, BUY, 200_000_000, ANY_BUY, 0))
            .step("ex", set_params(1, &[]))
            .step("carol", take_m(1, BUY, 200_000_000, ANY_BUY, 0))
            .step("alice", cover(1, 1))
            .done(),
    );
    out
}

fn across() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.extend(rounding2());
    out.extend(lenders());
    out.extend(run5_small());
    out.extend(run5_clock());
    out.extend(run5_least());
    out.push(shares2("shares-2-on-share-token", 3, "shares-2: stage 2 on a market whose base is another market's share token (token 3, market 1's): the same rules, no test of what a token is. Bob buys shares of market 1 in market 2, puts them in his margin account there, borrows quote against them and buys more; he takes collateral back to his line; alice sells into the pool and a day later dave's `cover` makes one step; alice asks to leave market 2 and is paid by the queue; bob pays back by selling shares. `shares-2-on-plain-token` is the same steps on a market whose base is a plain token of the same precision: tests/hand2.rs compares the two step by step (results, refusals, transfers, events). (Planted: a market on a share token refuses borrowing.)"));
    out.push(shares2("shares-2-on-plain-token", 5, "shares-2, the twin of `shares-2-on-share-token`: the same steps on a market whose base is a plain token (5) of the same precision. Every result, refusal, transfer amount and event is the same in both (tests/hand2.rs)."));
    out.push(timeless2("timeless-2-a-second-apart", 1));
    out.push(timeless2("timeless-2-five-years-apart", 157_680_000));
    out.push(
        s2("timeless-2-untouched", &["T0", "C1", "C4", "C5", "18s", "19"], "timeless-2: nothing of a market changes without an action that names it. Markets 1 and 2 are two pools of the same pair. In market 2 bob owes quote and alice has asked to leave with a fifth of the pool (the queue). Two days pass in which every action names market 1: carol's trades and dave's `poke`. None of them sends an event of market 2 or moves a figure of it: its clock, its debt and its queue stand as they were (no interest charged, no slice paid). Then one `poke` of market 2: its clock step runs for the whole gap at once, bounded as C1 says: the average takes the two days, interest is charged for `accrue_max` (an hour) and the queue is paid `exit_gap_cap` (ten minutes) of slices. (Planted: an action steps the clock of every market, a sweep: market 2's events come with carol's first trade in market 1.)", DEBT)
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .step("bob", open_margin(2, 1))
            .step("bob", open_margin(2, 2))
            .step("bob", to_margin(2, 1, 10_000_000))
            .step("bob", take_m(2, BUY, 5_000_000, ANY_BUY, 0))
            .step("alice", exit(2, 200_000_000, (0, 0)))
            .wait(86_400)
            .step("carol", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("dave", poke(1))
            .wait(86_400)
            .step("carol", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .step("dave", poke(2))
            .step("alice", claim_exit(2))
            .done(),
    );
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

// ----- 2c: borrowing, the creation test, repayment, interest (9m, M2, M4, C4) ---------

/// Both margin rows of `who` in market 1.
fn margins(v: V, who: &str) -> V {
    v.step(who, open_margin(1, 1)).step(who, open_margin(1, 2))
}

/// `who` is long in market 1: `collateral` base in the margin account,
/// `buy` base bought with borrowed quote.
fn long(v: V, who: &str, collateral: u64, buy: u64) -> V {
    margins(v, who)
        .step(who, to_margin(1, 1, collateral))
        .step(who, take_m(1, BUY, buy, ANY_BUY, 0))
}

/// The mirror: `collateral` quote, `sell` borrowed base sold.
fn short(v: V, who: &str, collateral: u64, sell: u64) -> V {
    margins(v, who)
        .step(who, to_margin(1, 2, collateral))
        .step(who, take_m(1, SELL, sell, ANY_SELL, 0))
}

fn debts() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        long(
            long(
                s2("borrow-shares", &["9m", "M4", "C4", "I7"], "9m steps 3 to 5 for a long. Bob puts 10,000,000 base in his margin account and buys 5,000,000 more: the margin row holds no quote, so the whole price is borrowed (the transfer POOL -> MARGIN `borrow` comes before the legs' own), and the first shares are `b * 2^32`. An hour later (interest: the debt is no longer a whole number of shares' worth) carol borrows: her shares are `b * DS / SD` rounded down, worked out BEFORE `SD` rises. A second borrow of hers and one base atom more for bob add to the shares they have. Event 7 after each says debt, shares and the weakest.", DEBT)
                    .usual(),
                "bob",
                10_000_000,
                5_000_000,
            )
            .wait(3_600),
            "carol",
            10_000_000,
            3_000_000,
        )
        .step("carol", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
        .step("bob", take_m(1, BUY, 1, ANY_BUY, 0))
        .done(),
    );
    out.push(
        short(
            short(s2("borrow-short", &["9m", "M4", "C4", "I7"], "The mirror of `borrow-shares`: dave puts 1,000,000,000 quote in his margin account and sells 5,000,000 base he does not hold: the base is borrowed, the quote the legs deliver stays in the margin row as collateral. An hour later carol does the same with 3,000,000: her shares are worked out before `SD[base]` rises.", DEBT).usual(), "dave", 1_000_000_000, 5_000_000)
                .wait(3_600),
            "carol",
            1_000_000_000,
            3_000_000,
        )
        .step("carol", take_m(1, SELL, 1_000_000, ANY_SELL, 0))
        .done(),
    );
    out.push(
        long(wide(s2("borrow-flip", &["9m", "M2", "M4"], "A long turned short in one trade, and back. Bob holds 15,000,000 base against borrowed quote. He sells 20,000,000: the 5,000,000 he does not hold are borrowed, the quote delivered repays his whole quote debt (M2) and the rest stays as collateral: he owes base now, and the new debt meets the creation test with the pool as the trade left it. Buying 20,000,000 turns him back: the base delivered repays the base debt, the quote he lacks is borrowed.", DEBT)).usual(), "bob", 10_000_000, 5_000_000)
            .step("bob", take_m(1, SELL, 20_000_000, ANY_SELL, 0))
            .step("bob", take_m(1, BUY, 20_000_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        margins(s2("creation-margin", &["M4", "9m"], "M4 (a) at its boundary, one atom either side: with 1,000,000 base of collateral, the most base bob can buy on borrowed quote (found by asking the model; the first step asks one atom more and is refused `over the margin limit`, the second is accepted). After it nothing more can be borrowed, and a `toSpot` of one atom of collateral is refused by the line's own test only when the line is met: here it is accepted (the line, M3, is lower than the creation margin).", DEBT).usual(), "bob")
            .step("bob", to_margin(1, 1, 1_000_000))
            .then(|v| {
                let n = v.most("bob", 200_000, 20_000_000, |n| take_m(1, BUY, n, ANY_BUY, n));
                vec![("bob", take_m(1, BUY, n + 1, ANY_BUY, n + 1)), ("bob", take_m(1, BUY, n, ANY_BUY, n)), ("bob", take_m(1, BUY, 1_000, ANY_BUY, 0)), ("bob", to_spot(1, 1, 1))]
            })
            .done(),
    );
    out.push(
        margins(s2("creation-margin-short", &["M4", "9m"], "M4 (a) for a short, one atom either side: with 100,000,000 quote of collateral, the most base dave can sell borrowed.", DEBT).usual(), "dave")
            .step("dave", to_margin(1, 2, 100_000_000))
            .then(|v| {
                let n = v.most("dave", 200_000, 20_000_000, |n| take_m(1, SELL, n, ANY_SELL, 0));
                vec![("dave", take_m(1, SELL, n + 1, ANY_SELL, 0)), ("dave", take_m(1, SELL, n, ANY_SELL, 0)), ("dave", take_m(1, SELL, 1_000, ANY_SELL, 0))]
            })
            .done(),
    );
    out.push(
        margins(
            long(
                s2("creation-pool-alone", &["M4", "9m", "M3"], "M4 (b): the pool ALONE, AS IT STANDS after the trade, must hold the new position. Carol owes 9% of the pool's quote (bought from alice's ask, so the pool did not move); dave then sells 10,000,000 base into the pool: its price is 2% under the average, and its quote reserve as it stands is smaller than the reference reserve. With that much owed, (b) asks more than the creation margin (a) and more than the line (c), which reads the reference: the most bob can borrow is (b)'s, one atom either side.", DEBT)
                    .usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801))),
                "carol",
                500_000_000,
                90_000_000,
            )
            .step("dave", take(1, SELL, 10_000_000, ANY_SELL, 0)),
            "bob",
        )
        .step("bob", to_margin(1, 1, 1_000_000))
        .then(|v| {
            let n = v.most("bob", 200_000, 10_000_000, |n| take_m(1, BUY, n, ANY_BUY, n));
            vec![("bob", take_m(1, BUY, n + 1, ANY_BUY, n + 1)), ("bob", take_m(1, BUY, n, ANY_BUY, n))]
        })
        .done(),
    );
    out.push(
        margins(
            margins(
                margins(
                    s2("creation-limits", &["M4", "9m", "21"], "M4 (e), (f), (d), each one atom either side. (e) `debt too small`: the least bob can borrow is 100 ppm of the pool's quote. (f) with `position_cap_ppm` 1,000, the most carol can owe is 0.1% of it (`over the margin limit`, her collateral is ample). (d) with `debt_limit_ppm` 2,000, dave's borrow may not take all debt over 0.2% of it (`over the debt limit`).", DEBT).usual(),
                    "bob",
                ),
                "carol",
            ),
            "dave",
        )
        .step("bob", to_margin(1, 1, 10_000_000))
        .step("carol", to_margin(1, 1, 10_000_000))
        .step("dave", to_margin(1, 1, 10_000_000))
        .then(|v| {
            let n = v.least("bob", 1_000, 1_000_000, |n| take_m(1, BUY, n, ANY_BUY, 0));
            vec![("bob", take_m(1, BUY, n - 1, ANY_BUY, 0)), ("bob", take_m(1, BUY, n, ANY_BUY, 0))]
        })
        .step("ex", set_params(1, &[("positionCapPpm", 1_000)]))
        .then(|v| {
            let n = v.most("carol", 200_000, 5_000_000, |n| take_m(1, BUY, n, ANY_BUY, 0));
            vec![("carol", take_m(1, BUY, n + 1, ANY_BUY, 0)), ("carol", take_m(1, BUY, n, ANY_BUY, 0))]
        })
        .step("ex", set_params(1, &[("debtLimitPpm", 2_000)]))
        .then(|v| {
            let n = v.most("dave", 200_000, 5_000_000, |n| take_m(1, BUY, n, ANY_BUY, 0));
            vec![("dave", take_m(1, BUY, n + 1, ANY_BUY, 0)), ("dave", take_m(1, BUY, n, ANY_BUY, 0))]
        })
        .done(),
    );
    out.push(
        margins(
            s2("creation-debt-limit-floor", &["M4", "9m", "21"], "M4 (d) OF THE RESERVE ABOVE ITS FLOOR (19 Dec, the coordinator's ruling C (3): one reading of the debt limit, of what the pool can sell). With `debt_limit_ppm` 2,000 dave sells base that he borrows: what is lent of base may not pass 0.2% of the base reserve LESS ITS FLOOR, the reserve as his own sale leaves it: 2,003,983 lent (the 2,001,981 sold and the fee's 2,002) against 1,002,001,981 less the floor's 10,000. One atom more sold is `over the debt limit`. (The limit of the whole reserve, the reading before, accepts 20 atoms more: the floor's 0.2%.)", DEBT).usual(),
            "dave",
        )
        .step("dave", to_margin(1, 2, 1_000_000_000))
        .step("ex", set_params(1, &[("debtLimitPpm", 2_000)]))
        .then(|v| {
            let n = v.most("dave", 200_000, 5_000_000, |n| take_m(1, SELL, n, ANY_SELL, 0));
            vec![("dave", take_m(1, SELL, n + 1, ANY_SELL, 0)), ("dave", take_m(1, SELL, n, ANY_SELL, 0))]
        })
        .done(),
    );
    out.push(
        margins(
            long(s2("creation-protect-weakest", &["M4", "9m", "21", "M3"], "M4 (g). Carol takes collateral back to the atom at which she is still inside her line: she is the weakest, and inside. Any new debt raises `SD` and would put her outside. With `protect_weakest` on, bob's borrow is refused `over the margin limit`; with it off (the default) the same borrow is accepted. RUN 5, POINT 6 (K1b): accepted, and carol is covered FIRST, at the state before it, by the least that leaves her inside after bob's legs (`covers` 1 in his answer).", DEBT).usual(), "carol", 1_000_000, 2_000_000)
                .then(|v| {
                    let n = v.most("carol", 1, 3_000_000, |n| to_spot(1, 1, n));
                    vec![("carol", to_spot(1, 1, n))]
                }),
            "bob",
        )
        .step("bob", to_margin(1, 1, 10_000_000))
        .step("ex", set_params(1, &[("protectWeakest", 1)]))
        .step("bob", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
        .step("ex", set_params(1, &[]))
        .step("bob", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
        .done(),
    );
    out.push(
        long(long(s2("repay-part-and-whole", &["M2", "12", "C4", "I7"], "M2. Bob and carol owe quote, with an hour's interest between and after their borrows (a share is no longer one atom's worth). A deposit of the owed token repays: bob's 100,000,000 repay a part (`drop` shares' worth leaves `SD`; the atoms of rounding go to the pot); carol's 1,000,000,000 repay all she owes, her shares go, and the rest stays in her margin row; bob, the last borrower, then pays `SD` exactly and nothing is owed. With no debt, collateral moves freely again.", DEBT).usual(), "bob", 10_000_000, 5_000_000).wait(3_600), "carol", 10_000_000, 3_000_000)
            .wait(3_600)
            .step("bob", to_margin(1, 2, 100_000_000))
            .step("carol", to_margin(1, 2, 1_000_000_000))
            .step("bob", to_margin(1, 2, 1_000_000_000))
            .step("bob", to_spot(1, 1, 15_000_000))
            .step("carol", to_spot(1, 1, 13_000_000))
            .done(),
    );
    out.push(
        long(s2("repay-once-on-deposit", &["12", "M1", "M2", "I13", "I9"], "Run 4 (vi): `toMargin` sends ONE repayment. Bob owes quote. Carol sends 1,000,000 quote into his margin row (not counted: he owes what he owed). Bob's `toMargin` of 2,000,000 quote counts the stranger's deposit (M1), moves his own, and repays ONCE with both: two transfers, `move` then one `repay` of 3,000,000. Then the same with the deposit in the token he does NOT owe: carol's 10,000 base are counted into `held` and only what he moved repays. A move OUT keeps its order: carol sends 1,000,000 quote again and bob's `toSpot` of base repays it first (it reads the line after the repayment), then moves: `repay`, `move`. (Planted: the counted deposit repays apart, before the move: three transfers.) ALL IN THE BLOCK OF HIS BORROW: no clock step. (19 Dec 01:20: in a later block whose clock step charges interest, the clock's K1 looks at the weakest position first, the sender's own too; a deposit it finds in that row is counted and repaid there, apart from and before the move.)", DEBT).usual().wallet("carol", 2, 2_000_000).wallet("carol", 1, 10_000), "bob", 10_000_000, 5_000_000)
            .same()
            .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 1_000_000))
            .same()
            .step("bob", to_margin(1, 2, 2_000_000))
            .same()
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.bob.17.1", 10_000))
            .same()
            .step("bob", to_margin(1, 2, 2_000_000))
            .same()
            .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 1_000_000))
            .same()
            .step("bob", to_spot(1, 1, 1_000))
            .done(),
    );
    out.push(
        long(s2("m-credit-repays", &["23", "M1", "M2", "I9"], "M1 then M2: a stranger's deposit of the owed token. Carol sends 1,000,000 quote into bob's margin row: nothing is counted and bob owes what he owed. Bob's `credit` reads the row, counts the deposit once, and it repays (M2). The mirror for a short: carol's 10,000 base into dave's row.", DEBT).usual().wallet("carol", 2, 1_000_000).wallet("carol", 1, 10_000), "bob", 10_000_000, 5_000_000)
            .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 1_000_000))
            .step("bob", credit(1))
            .step("bob", credit(1))
            .step("dave", open_margin(1, 1))
            .step("dave", open_margin(1, 2))
            .step("dave", to_margin(1, 2, 1_000_000_000))
            .step("dave", take_m(1, SELL, 5_000_000, ANY_SELL, 0))
            .step("carol", move_tokens(1, "carol.carol.0.0", "ex.dave.17.1", 10_000))
            .step("dave", credit(1))
            .done(),
    );
    out.push(
        s2("interest-pin", &["C4", "C3", "C1", "M2"], "C4's pin (actions-2.md section 7): `SD = 1,000,000,000`, `rate = 50,000`, `dt = 3,600`: `I = 5,707`, `icarry = 24,048,000,000,000`. In the block the market is made (time 1000) bob borrows a little more than 1,000,000,000 quote and deposits what is over (the script asks the model for the debt): `SD` is 1,000,000,000 at time 1000. A poke at 4600 charges 5,707 at the rate BEFORE that clock step's C3 (which lowers it to 47,500 in the same step), all of it to the pot (`LIN = 0`). A second poke 7,200 s later charges `accrue_max` (3,600 s) and no more: 5,423 at 47,500.", DEBT)
            .usual()
            .same()
            .step("bob", open_margin(1, 1))
            .same()
            .step("bob", open_margin(1, 2))
            .same()
            .step("bob", to_margin(1, 1, 100_000_000))
            .same()
            .step("bob", take_m(1, BUY, 11_000_000, ANY_BUY, 0))
            .same()
            .then(|v| {
                let d = v.model().s2.markets[&1].debt[1].sd;
                vec![("bob", to_margin(1, 2, d - 1_000_000_000))]
            })
            .at(4_600)
            .step("carol", poke(1))
            .wait(7_200)
            .step("carol", poke(1))
            .done(),
    );
    out.push(
        long(s2("rate-used", &["C3", "C4", "M2"], "C3 with debt over the target. Carol owes 22% of the pool's quote (bought from alice's ask): `u` is over twice the target, `dev` is clamped to +50,000 and the rate rises 5% a period: one period, then two in one clock step. She repays most of it: `u` falls under the target and the rate falls.", DEBT).usual().step("alice", post(1, SELL, 250_000_000, p(801))), "carol", 800_000_000, 220_000_000)
            .wait(3_600)
            .step("dave", poke(1))
            .wait(7_200)
            .step("dave", poke(1))
            .step("carol", to_margin(1, 2, 21_000_000_000))
            .wait(3_600)
            .step("dave", poke(1))
            .done(),
    );
    out
}

// ----- 2c: the line (M3) and rule 12 with debt -------------------------------------------

fn lines() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        long(s2("m-move-line", &["12", "M3", "I8"], "Rule 12 with debt: collateral may leave down to the line (M3) and not an atom further. Bob owes quote against 15,000,000 base. The most he may take back to spot is found by asking the model; one atom more is refused `over the margin limit`, by `toSpot` and by `withdrawMargin`; the amount itself is accepted; then not one atom more. The line is M3's, well under the creation margin: a `toSpot` tested by M4 would refuse the amount.", DEBT).usual(), "bob", 10_000_000, 5_000_000)
            .then(|v| {
                let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![("bob", to_spot(1, 1, n + 1)), ("bob", withdraw(1, 1, n + 1)), ("bob", to_spot(1, 1, n)), ("bob", to_spot(1, 1, 1)), ("bob", withdraw(1, 1, 1)), ("bob", to_margin(1, 1, 1)), ("bob", withdraw(1, 1, 1))]
            })
            .done(),
    );
    out.push(
        short(s2("m-move-line-short", &["12", "M3", "I8"], "The mirror of `m-move-line`: dave owes base against quote; the most quote he may take back, one atom either side.", DEBT).usual(), "dave", 1_000_000_000, 5_000_000)
            .then(|v| {
                let n = v.most("dave", 1, 1_500_000_000, |n| to_spot(1, 2, n));
                vec![("dave", to_spot(1, 2, n + 1)), ("dave", withdraw(1, 2, n + 1)), ("dave", to_spot(1, 2, n)), ("dave", to_spot(1, 2, 1))]
            })
            .done(),
    );
    out.push(
        long(
            long(s2("line-weakest-order", &["M3", "C4", "I7", "14"], "The weakest index's order under interest: it is kept by collateral per DEBT SHARE, so two positions stand in it as their collateral per atom owed NOW, whenever each borrowed, and interest never moves one past another. A market whose rate is 100% a year and may charge 30 days at once (`rateFloorPpm`, `rateInitialPpm`, `rateCeilingPpm` 1,000,000 and `accrueMax` 2,592,000 in this vector's config). Bob borrows the price of 5,000,000 base against 15,000,000 base. Thirty days later carol borrows the same against 14,400,000 base: 4% less collateral per atom BORROWED than bob, but bob's debt has grown 8% since, so bob is the weaker of the two: `weakest` in the debt figures stays bob's (15,000,000 and his shares). (Planted: the index is kept by collateral over the atoms borrowed, and says carol.)", DEBT)
                .defaults(&[("rateFloorPpm", 1_000_000), ("rateInitialPpm", 1_000_000), ("rateCeilingPpm", 1_000_000), ("accrueMax", 2_592_000), ("maintenanceMarginPpm", 1_830_000), ("creationMarginPpm", 1_830_000)])
                .usual()
                .step("alice", post(1, SELL, 100_000_000, p(801))),
                "bob", 10_000_000, 5_000_000)
            .wait(2_592_000),
            "carol", 9_400_000, 5_000_000)
        .step("dave", poke(1))
        .done(),
    );
    out.push(
        long(
            long(
                s2("line-levels", &["M3", "W", "6L", "12", "I8"], "M3 with lend levels: depth counts from a level the position REACHES and from no other. Carol owes 9% of the pool's quote (bought from alice's ask), so the pool alone holds a new position only with much collateral. Dave lends two bids: 50,000,000 base at 99 and 50,000,000 at 80. Bob owes quote; the collateral he must keep is found by asking the model, one atom either side. At that collateral he reaches the bid at 99 (`C * p * PPM >= D * FF`), and its depth is what holds him (the same position without the bid is `m-move-line`'s, which must keep more per unit of debt); he does not reach the bid at 80, and it adds nothing.", LENDS)
                    .usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801)))
                    .step("dave", lend(1, BUY, 50_000_000, p(792)))
                    .step("dave", lend(1, BUY, 50_000_000, p(640))),
                "carol",
                500_000_000,
                90_000_000,
            ),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n + 1)), ("bob", to_spot(1, 1, n))]
        })
        .done(),
    );
    out.push(
        margins(
            s2("line-pool-at-bound", &["M3", "I16", "9b", "C4", "K1", "18"], "A POOL AT ITS BOUND PUTS NOBODY OUTSIDE (19 Dec, the coordinator's ruling on a play found by the stage 2 service's builder: a position is covered only for a reason in its own collateral at the worst price; whether the pool holds the tokens is asked at the pool as it stands). By actions only. Base has precision 6 (the pool's base floor is 1,000,000 atoms), quote 4; alice's pool holds 5,000,000 base and 500,000,000 quote and its queue pays a whole exit in one clock step. Carol brings 3,000,000 quote and sells 10,400 base on margin: she owes 10,411 base and holds 4,037,841 quote, 3.8 times her debt. Alice asks for 4,900,000 of her 5,000,000 shares; ten minutes on, the poke's slice stops at 1,020,822 base (the debt limit of what the pool can sell). Bob buys 20,000 base: the pool leg ends where the reserve above its floor is exactly what is lent, 1,010,411, `stopped` 3. An hour later a poke; THIRTY DAYS LATER, the average long since at the pool's own price, a poke COVERS NOBODY, nor does the one ten minutes after it, and `cover` is `nothing to cover`: carol's collateral is ample, and the pool one atom short of its floor at the average's reading is no reason in her collateral. (The interest of base is under an atom at the first two pokes; the atom that comes due at the third is not charged: C4b's tokens test, the pool could not sell it: what is lent stays 10,411.) (Planted, the floor read by M3 at the average, ruling C's reading (alpha) as first built: the average's reserve reads one atom under the pool's, so `z` is one atom under the floor, she is outside whatever she holds, and the poke after the thirty days covers her whole: 1,069,276 quote sold for the 10,411, penalty 1,069, reward 534 to the poker. Planted, the floor not read where the tokens are asked at the pool as it stands: the third poke charges the atom, 10,412 lent beside 10,411 the pool can sell.)", DEBT)
                .token(1, 6)
                .token(2, 4)
                .fund("alice", 1, 1 << 50)
                .fund("alice", 2, 1 << 50)
                .fund("bob", 1, 1 << 50)
                .fund("bob", 2, 1 << 50)
                .fund("carol", 1, 1 << 50)
                .fund("carol", 2, 1 << 50)
                .step("alice", create(1, 2, 5_000_000, 500_000_000, 1000))
                .step("ex", set_params(1, &[("exitRatePpm", 1_000_000), ("exitDay", 600)])),
            "carol",
        )
        .step("carol", to_margin(1, 2, 3_000_000))
        .step("carol", take_m(1, SELL, 10_400, ANY_SELL, 0))
        .step("alice", exit(1, 4_900_000, (0, 0)))
        .wait(600)
        .step("bob", poke(1))
        .step("bob", take(1, BUY, 20_000, ANY_BUY, 0))
        .wait(3_600)
        .step("bob", poke(1))
        .wait(2_592_000)
        .step("bob", poke(1))
        .wait(600)
        .step("bob", poke(1))
        .step("bob", cover(1, 2))
        .done(),
    );
    out
}

// ----- 2c: rule 15 ----------------------------------------------------------------------

fn pay_backs() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        long(s2("payback-part-and-all", &["15", "M2", "9b"], "Rule 15 for a long: `payBack` sells collateral for the token owed and repays, with no penalty and no reward. A part (100,000,000 quote): base is sold until that much is raised. `amount = 0`: all of it; the sale stops at the least base that raises the debt, and the atoms over stay in the margin row. Then `nothing owed`, for bob and for carol who never borrowed; `no market`; `bad price`.", DEBT).usual(), "bob", 10_000_000, 5_000_000)
            .step("bob", pay_back(1, 100_000_000, ANY_SELL))
            .step("bob", pay_back(1, 0, ANY_SELL))
            .step("bob", pay_back(1, 0, ANY_SELL))
            .step("carol", pay_back(1, 0, ANY_SELL))
            .step("bob", pay_back(9, 0, ANY_SELL))
            .step("bob", pay_back(1, 0, (0, 0)))
            .done(),
    );
    out.push(
        short(s2("payback-short", &["15", "M2"], "Rule 15 for a short: dave buys back 1,000,000 of the base he owes with his quote, then all of it (exactly the base owed is bought).", DEBT).usual(), "dave", 1_000_000_000, 5_000_000)
            .step("dave", pay_back(1, 1_000_000, ANY_BUY))
            .step("dave", pay_back(1, 0, ANY_BUY))
            .step("dave", pay_back(1, 0, ANY_BUY))
            .done(),
    );
    out.push(
        long(s2("payback-outside-and-band", &["15", "9b", "M3", "12"], "Rule 15 is never refused for margin, and the band applies to it. Bob buys from alice's ask and takes collateral back to his line. Carol sells a little into the pool (0.4% down; bob is inside, K1 covers nobody); an hour later the average has followed the pool and bob is outside his line: one atom of collateral may not leave (`over the margin limit`). His own `payBack` of a part is accepted all the same, and no cover of his own position comes before it (rule 15's own K1 passes over the sender's own position; the rate is 1 ppm a year in this vector's config, so no interest is due and the clock's K1 does not run: where interest is due the clock's K1 covers the weakest whoever owns it, the sender of a `payBack` too, 19 Dec 01:20). With a worst price over the market's it sells nothing and is accepted all the same, `stopped` 0 (the coordinator's readings at rule 15, 19 Dec: nothing sold is accepted; a repayment is never refused for the price). Carol then sells into the pool to the band's edge (`stopped = 3`; bob is inside again, so K1 covers nobody); bob's `payBack` of the rest sells only what the band lets the pool take (`stopped = 3`).", DEBT).defaults(&[("rateFloorPpm", 1), ("rateInitialPpm", 1), ("rateCeilingPpm", 1)]).usual().step("alice", post(1, SELL, 100_000_000, p(801))), "bob", 10_000_000, 5_000_000)
            .then(|v| {
                let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![("bob", to_spot(1, 1, n))]
            })
            .step("carol", take(1, SELL, 2_000_000, ANY_SELL, 0))
            .wait(3_600)
            .step("bob", to_spot(1, 1, 1))
            .step("bob", pay_back(1, 100_000_000, ANY_SELL))
            .step("bob", pay_back(1, 0, p(900)))
            .step("carol", take(1, SELL, 100_000_000, ANY_SELL, 0))
            .step("bob", pay_back(1, 0, ANY_SELL))
            .done(),
    );
    // Run 5, the coordinator's readings at rule 15 (19 Dec), (2): nothing sold is accepted.
    out.push(
        long(
            long(
                s2("payback-nothing-sold", &["15", "C1", "C4", "K1", "12"], "Rule 15, run 5 (the coordinator's readings at rule 15, 19 Dec): NOTHING SOLD IS ACCEPTED. A `payBack` whose sale sells nothing is not refused: its clock step and the covers that step made stand (they are for others; a refusal would take them back), and a repayment is never refused for the price. Dave is long on borrowed quote with 25,000,000 base of collateral beside the 5,000,000 he bought; bob is long the same 5,000,000 with his collateral taken back to his line. Carol sells 2,000,000 base into the pool; an hour later the average has followed and bob is outside his line. The first action of that block is dave's `payBack` of all he owes at a worst price of 112.5, over the market's: its clock step charges the hour's interest and K1 follows, one cover step of bob (the reward dave's); the sale itself sells nothing. Accepted: nothing traded, `repaid` 0, `stopped` 0 (his own price), and bob's cover stands. Again in that block: no clock step, nothing sold, accepted, no transfer. (Planted, the rule before: the first is `nothing done`, and bob's cover is undone with it.)", DEBT)
                    .usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801))),
                "dave",
                25_000_000,
                5_000_000,
            ),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .step("carol", take(1, SELL, 2_000_000, ANY_SELL, 0))
        .wait(3_600)
        .step("dave", pay_back(1, 0, p(900)))
        .same()
        .step("dave", pay_back(1, 0, p(900)))
        .done(),
    );
    // Run 5, the coordinator's word on rule 15 (19 Dec): a repayment never weakens the position.
    out.push(
        long(s2("payback-not-under-break-even", &["15", "9b", "I17"], "Rule 15, run 5 (the coordinator's word on rule 15, 19 Dec): A REPAYMENT NEVER WEAKENS THE POSITION. `payBack` sells collateral only at a price that, with the fee, is not under the position's own break-even (debt over collateral), and after every leg `C' * D >= C * D'`, exact. Bob owes 501,086,550 quote against 5,369,071 base (his collateral is set so): break-even 93.328, with the fee of 0.1% 93.422. Carol sells into the pool to the band's edge (97.5; `stopped = 3`). Dave rests three bids: 200,000 base at 96 (over bob's break-even), 500,000 at 93.375 (over his break-even, UNDER it once the fee is counted) and 3,000,000 at 93 (under it). (1) Bob's `payBack` of ONE atom: one base atom would raise 97 quote and its fee is one more base atom, two atoms of collateral for 97 of debt where his collateral is worth 93.3 an atom: the exact test does not make the leg and nothing is sold: ACCEPTED, `stopped` = 4, his own break-even (the coordinator's readings at rule 15, 19 Dec: nothing sold is accepted, and the own break-even has a code of its own; planted: `nothing done`; planted: `stopped` 0; planted, the exact test not asked: an atom is sold and he is an atom weaker). (2) His `payBack` of everything: the pool leg takes the 106,485 base the band lets it (10,381,239 quote), the bid at 96 is filled whole (200,000 base, 19,200,000 quote), and the sale STOPS at the bid at 93.375: 93.375 * 5,369,071 * 1,000,000 < 501,086,555 * 1,001,000 (what he owes at that second). `stopped = 3` (the band left pool trade undone: where the band did and the own break-even ended the sale too, 3 is said, not 4, since a later block lets the pool take more; planted: 4); 29,581,239 repaid, fee 307; he owes 471,505,317 against 5,062,279, and both bids under his break-even are untouched. (Planted, the break-even taken without the fee: the bid at 93.375 is taken too. Planted, the rule before, any price: all three bids are taken and he is left WEAKER, break-even 93.33 before and 93.55 after; the model's checker says so.) (3) The same `payBack` again, in the same block: his position is stronger now (break-even 93.141, with the fee 93.234), so the bid at 93.375 is over it and is filled, 500,000 base for 46,687,500; the bid at 93 is still under it and stays. The break-even is taken ONCE, when a `payBack`'s sale begins.", DEBT).usual().step("alice", post(1, SELL, 100_000_000, p(801))), "bob", 10_000_000, 5_000_000)
            .then(|v| {
                // His collateral is set so that the bid at 93.375 lies between his break-even
                // and his break-even with the fee: `C = D * 1.0005 / 93.375`.
                let m = v.model();
                let pos = &m.s2.positions[&("bob".to_string(), 1)];
                let d = m.debt(1, 1, pos.ds[1]) as u128;
                let c = (d * 1_000_500 * 8 / (747 * 1_000_000)) as u64;
                vec![("bob", to_spot(1, 1, pos.held[0] - c))]
            })
            .step("carol", take(1, SELL, 100_000_000, ANY_SELL, 0))
            .step("dave", post(1, BUY, 200_000, p(768)))
            .step("dave", post(1, BUY, 500_000, p(747)))
            .step("dave", post(1, BUY, 3_000_000, p(744)))
            .step("bob", pay_back(1, 1, ANY_SELL))
            .step("bob", pay_back(1, 0, ANY_SELL))
            .same()
            .step("bob", pay_back(1, 0, ANY_SELL))
            .done(),
    );
    out.push(
        short(s2("payback-short-not-over-break-even", &["15", "9b", "I17"], "Rule 15, run 5 (the coordinator's word on rule 15), for a SHORT: the mirror of `payback-not-under-break-even`. Dave owes 5,005,001 base against 535,802,874 quote (his collateral is set so): he can buy back at 107.053 at most, with the fee at 106.946. Carol buys the pool up to the band's edge (102.5; `stopped = 3`). Alice rests three asks: 200,000 base at 104 (under his break-even), 500,000 at 107 (under it, OVER it once the fee is counted) and 3,000,000 at 107.5 (over it). (1) Dave's `payBack` of ONE base atom is taken: it costs 103 quote and a fee of 1, under the 107 his collateral holds for each atom he owes (for a short an atom of what he owes is a hundred atoms of collateral, and the fee's rounding is small beside it). (2) His `payBack` of everything: the pool sells him the 101,279 base the band lets it, the ask at 104 is taken whole, and the sale stops at the ask at 107 (`stopped = 3`): 301,279 base repaid for 31,182,119 quote and 31,183 of fee. (Planted, the break-even without the fee: the ask at 107 is taken. Planted, any price: all three asks, and he is left weaker.) (3) Again in the same block: he is stronger (107.274, with the fee 107.167), the ask at 107 is under it and is taken; the ask at 107.5 stays.", DEBT).usual().step("alice", post(1, BUY, 10_000_000, p(799))), "dave", 1_000_000_000, 5_000_000)
            .then(|v| {
                // The mirror: the ask at 107 lies between his break-even without the fee and with it.
                let m = v.model();
                let pos = &m.s2.positions[&("dave".to_string(), 1)];
                let d = m.debt(1, 0, pos.ds[0]) as u128;
                let c = (d * 856 * 1_000_500 / (8 * 1_000_000)) as u64;
                vec![("dave", to_spot(1, 2, pos.held[1] - c))]
            })
            .step("carol", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .step("alice", post(1, SELL, 200_000, p(832)))
            .step("alice", post(1, SELL, 500_000, p(856)))
            .step("alice", post(1, SELL, 3_000_000, p(860)))
            .step("dave", pay_back(1, 1, ANY_BUY))
            .step("dave", pay_back(1, 0, ANY_BUY))
            .same()
            .step("dave", pay_back(1, 0, ANY_BUY))
            .done(),
    );
    out
}

// ----- 2d: K1 to K6, rule 14 ---------------------------------------------------------------

/// A market whose band is 5% a block (the default until run 4), for a
/// script whose single trade is larger than the default band of 2.5% lets
/// the pool take. The note says so.
fn wide(mut v: V) -> V {
    let by_hand = v.v["config"].get("byHand").is_some();
    let why = if by_hand {
        "`speedPpm` 50,000 in this vector's config beside the default cushion of 5.5%: a band of 5% a block, PAST rule 21's tie; put into the state by hand (`config.byHand`), and no default (I16) is not promised in this vector"
    } else {
        "`speedPpm` 50,000 and `maintenanceMarginPpm` 1,110,000 in this vector's config: a band of 5% a block, which one trade of this script needs, with the cushion of 11% that rule 21's tie asks beside it at a debt limit of a half (run 5). The defaults are 25,000 and 1,055,000"
    };
    let note = format!("{} ({why}.)", v.v["note"].as_str().expect("a note"));
    v.v["note"] = json!(note);
    if by_hand {
        // A state set by hand (K5's cap, K6's accounting): the band at 5% beside the default cushion.
        return v.defaults(&[("speedPpm", 50_000)]);
    }
    // Run 5 (rule 21's tie): a band of 5% needs a cushion of 11% at a debt limit of a half.
    v.defaults(&[("speedPpm", 50_000), ("maintenanceMarginPpm", 1_110_000)])
}

/// Run 5: the vector's `config.params` are PAST rule 21's tie and are put into the state by
/// hand (`config.byHand`); no action can make such a state. Only K6's accounting and 9b's
/// bound on a pool leg need one.
fn by_hand(mut v: V) -> V {
    let why = "`config.byHand` (run 5): the parameters of `config.params` are past rule 21's tie; they are put into the state by hand, which no action can do.";
    let old =
        v.v.get("modelOnly")
            .and_then(|w| w.as_str())
            .map(|w| format!("{w} "))
            .unwrap_or_default();
    v.v["modelOnly"] = json!(format!("{old}{why}"));
    v.v["config"]["byHand"] = json!(true);
    v
}

/// Run 5, the 22:30 decision, H: THE SERVICE'S RULE in a state made by hand
/// (`config.noBooking`): a position K1 cannot cover in full is left outside; nothing is booked.
fn no_booking(mut v: V) -> V {
    v.v["config"]["noBooking"] = json!(true);
    v
}

/// Bob is long on borrowed quote (`buy` base bought from alice's ask at
/// 100.125, so the pool did not move), his collateral taken back to his
/// line; carol then sells `push` base into the pool and `gap` seconds
/// pass: the average has followed the pool down and bob is outside his line.
fn outside(v: V, buy: u64, push: u64, gap: u32) -> V {
    // A push the default band (2.5% a block) would cut short.
    let v = if push > 10_000_000 { wide(v) } else { v };
    long(
        v.usual().step("alice", post(1, SELL, 100_000_000, p(801))),
        "bob",
        10_000_000,
        buy,
    )
    .then(|v| {
        let n = v.most("bob", 1, 10_000_000 + buy, |n| to_spot(1, 1, n));
        vec![("bob", to_spot(1, 1, n))]
    })
    .step("carol", take(1, SELL, push, ANY_SELL, 0))
    .wait(gap)
}

/// Dave's bid of 100,000 base `k` grid steps of an eighth under the pool's price as it stands.
fn bid_under(v: &V, k: u64) -> Vec<(&'static str, Step)> {
    let m = v.model();
    let mk = &m.markets[&1];
    // The pool's price in eighths of a quote atom a base atom, rounded down.
    let top = (mk.y as u128 * 8 / mk.x as u128) as u64;
    vec![("dave", post(1, BUY, 100_000, p(top - k)))]
}

/// Bob owes two fifths of the quote reserve, with the collateral the pool
/// alone asks for that (M4 (b)), on a market whose band is off (`speedPpm`
/// 0: only 9b's `R[t] >= SD[t]` bounds a pool leg) and whose cover step is
/// the whole debt.
fn lent_out(v: V, fee: u32) -> V {
    long(
        v.defaults(&[("speedPpm", 0)])
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, fee))
            .step("alice", post(1, SELL, 400_000_000, p(801))),
        "bob",
        1_000_000_000,
        400_000_000,
    )
}

/// THE CROWD: each of `who` is long 5,000,000 base bought on borrowed quote
/// beside 10,000,000 of collateral, taken back to the line; alice sells the
/// pool down and a day passes: all of them are outside their line.
fn crowd(v: V, who: &[&'static str]) -> V {
    let mut v = v.usual().step("alice", post(1, SELL, 100_000_000, p(801)));
    for a in who {
        if !["alice", "bob", "carol", "dave"].contains(a) {
            v = v
                .fund(a, 1, 10_000_000_000_000)
                .fund(a, 2, 10_000_000_000_000);
        }
        v = long(v, a, 10_000_000, 5_000_000);
    }
    for a in who {
        v = v
            .then(|v| {
                let n = v.most(a, 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![(*a, to_spot(1, 1, n))]
            })
            .same();
    }
    v.step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
}

/// Two amounts EXACTLY in the proportion of market 1's rows as they stand
/// (`base * RY == quote * RX`, rule 4's own test): the rows' ratio in lowest
/// terms, the least whole number of times that brings `least` base or more.
fn exact(v: &V, least: u64) -> Step {
    let (rx, ry) = v.model().markets[&1].totals();
    let (mut a, mut b) = (rx, ry);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (x, y) = (rx / a, ry / a);
    let k = (least as u128).div_ceil(x).max(1);
    enter(1, (x * k) as u64, (y * k) as u64, 0)
}

fn covers() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        outside(s2("cover-before-enter", &["4", "K1", "K3", "K4", "K5"], "K1 on `enterPool`: an entry whose amounts are not in the proportion of the pool's rows converts, and a conversion is a trade. Bob is outside his line. Dave enters with base alone: before the conversion's legs bob is covered one step (events 13 and 3 of the cover come before the entry's own), and the reward is dave's. A second entry finds nobody outside and covers nobody, and a `cover` then is `nothing to cover`.", DEBT), 5_000_000, 2_000_000, 86_400)
            .step("dave", enter(1, 1_000_000, 0, 0))
            .step("dave", enter(1, 1_000_000, 0, 0))
            .step("dave", cover(1, 1))
            .done(),
    );
    // Run 5, the coordinator's decision of 19 Dec (one rule for both entries).
    out.push(
        crowd(s2("cover-before-enter-exact", &["4", "K1", "K3", "K5", "C1"], "ONE RULE FOR BOTH ENTRIES (run 5, the coordinator's decision of 19 Dec): `enterPool` makes its clock step and then K1 by the turns FIRST, whatever its amounts, exactly as `enterInProportion` does; whether it converts is read from the rows they leave. Here the two amounts are EXACTLY in the pool's proportion as the action finds it (`base * RY == quote * RX`: the pool's own two rows, the one pair that is surely so). Bob, carol and dave are long at their line; alice sells the pool down and a day passes: all three are outside. Alice's `poke`: the clock step charges the interest and its K1 covers two (carol, dave); bob is still outside. Her entry with the rows as they stand, 1,005,510,446 base and 99,454,147,781 quote, same block (no clock step): K1 covers bob first (576,321 base sold into the pool for 56,970,260 quote; the reward, 288, is hers; the cover's events 13 and 3 come before the entry's own). The cover raised the base row and lowered the quote row, so amounts that were exact are a CONVERSION now, with too much quote: nobody is outside any more, so its legs run: 28,488,090 quote sold for 288,273 base, fee 28,489; 999,999,363 shares for (1,005,798,719, 99,425,630,768), 434 quote returned. No second K1 in the action. Her second entry with the rows as they stand then, same block: nobody outside, nothing converted, three transfers. `cover` is `nothing to cover`. (Planted, the rule before: K1 only where the rows as the action found them say a conversion: the exact entry covers nobody and converts nothing; bob is never covered.)", DEBT), &["bob", "carol", "dave"])
            .step("alice", poke(1))
            .same()
            .then(|v| vec![("alice", exact(v, 1_000_000))])
            .same()
            .then(|v| vec![("alice", exact(v, 1_000_000))])
            .same()
            .step("erin", cover(1, 1))
            .done(),
    );
    out.push(
        crowd(s2("cover-before-enter-exact-crowd", &["4", "K1", "K1a", "K3", "K5", "C1"], "ONE RULE FOR BOTH ENTRIES, PAST THE COVER BOUND (run 5, the coordinator's decision of 19 Dec): more are outside than one action covers (`coversPerAction`, 2). Bob, carol, dave, erin and frank are long at their line; alice sells the pool down and a day passes: all five are outside. Alice's `poke`: the clock step's K1 covers two (carol, dave); three are still outside. Her entry with amounts EXACTLY in the pool's proportion (its two rows as they stand, 1,005,304,033 base and 99,475,544,247 quote), same block: K1 covers two more first (erin: 467,601 base for 46,247,060 quote; frank: 472,152 for 46,653,555; both rewards hers), and somebody is STILL outside: bob, whom no step has reached (and those covered before him are a hair outside again: a cover leaves its position nothing to spare, and the next cover's sale moves the pool). The covers moved the rows, so the amounts are a conversion now (too much quote), and K1a ends a conversion's legs before their first while somebody is outside: the entry GOES IN WITH NO LEG. Nothing is sold or bought (every trade field 0, no event 3 of its own); it is given the shares its amounts pay for on the rows the covers left, 999,064,676 for (1,005,304,033, 99,289,688,663), and the 185,855,584 quote that are over never leave her (`returned`). An entry's result has no `stopped` and it sends no event 18: `returned` says it. The pool is twice as deep after her entry and everybody is inside the line without a further cover: `cover` right after is `nothing to cover`, and her next exact entry, same block, covers nobody and converts nothing. (Planted, the rule before: the exact entry makes no cover at all. Planted, K1a skipped: its legs run while somebody is outside.)", DEBT), &["bob", "carol", "dave", "erin", "frank"])
            .step("alice", poke(1))
            .same()
            .then(|v| vec![("alice", exact(v, 1_000_000))])
            .same()
            .step("gail", cover(1, 1))
            .same()
            .then(|v| vec![("alice", exact(v, 1_000_000))])
            .done(),
    );
    out.push(
        outside(s2("cover-step-tenth", &["14", "K3", "K4", "K5", "C2", "I8"], "K3 and K4 (run 5: K3 is the LEAST amount that leaves the position inside its line; the vector keeps its name from the rule before, a tenth of the debt a step). Bob owes about 503,000,000 quote and is outside his line (the pool was sold 4% down and a day passed). Dave's `cover` with `max` 1 makes one step: `T` is the least amount whose cover leaves bob inside (found by K3's search on the step's own arithmetic: 178,113,185 is raised by selling 1,854,188 base into the pool, best price first; the last leg takes the least base that reaches it); what was raised repays without passing through bob's row; the penalty is taken from his collateral, half to dave (MARGIN -> SPOT, `reward` 927), half to the pot with the pool's part. The cover carries the average (`slow` moves by the pool's own move). Events 13, 3 and 10. Bob is inside again after ONE step, with nothing to spare: a second `cover` is `nothing to cover`, and his `toSpot` of one base atom is `over the margin limit`. (Planted: a tenth of the debt is taken and he is still outside; the search's last failing amount is taken and he is one step short.)", DEBT), 5_000_000, 20_000_000, 86_400)
            .step("dave", cover(1, 1))
            .step("dave", cover(1, 8))
            .step("bob", to_spot(1, 1, 1))
            .done(),
    );
    out.push(
        outside(s2("cover-step-minimum", &["14", "K3", "K4"], "K3's minimum: bob owes about 50,000,000 quote; a tenth of it is under `ceil(R[quote] * min_debt_ppm / PPM)` (about 10,000,000), so a step covers that minimum instead. RUN 5 (K3 is the least that leaves the position inside): the least that brings bob inside is UNDER K3's least amount, so the step still covers that least amount, and bob is inside after it: the second `cover` is `nothing to cover`.", DEBT), 500_000, 20_000_000, 86_400)
            .step("dave", cover(1, 1))
            .step("dave", cover(1, 1))
            .done(),
    );
    out.push(
        outside(s2("cover-step-whole", &["14", "K3", "K4"], "K3's remainder: bob owes about 15,000,000 quote; after the minimum step less than the minimum would be left, so the step covers ALL of it (`T = D`): his debt shares go, what is left of his collateral stays in his margin row, and he may take it to spot. RUN 5 (K3 is the least that leaves the position inside): unchanged in its story: any amount under the whole debt would leave less than the least amount, so the one step covers all of it and the second `cover` is `nothing to cover`.", DEBT), 150_000, 20_000_000, 86_400)
            .step("dave", cover(1, 1))
            .step("dave", cover(1, 1))
            .step("bob", to_spot(1, 1, 1_000))
            .done(),
    );
    out.push(
        outside(s2("cover-step-levels", &["K4", "K3", "14", "21"], "K4's bound `Lc`: a cover step takes from at most `cover_levels_max` levels (1 in this vector's config; the default is 8), and ends there even if `T` is not raised. Bob owes about 2,000,000,000 quote and is outside his line. Dave rests three bids of 100,000 base on the three grid prices just under the pool's. Erin's `cover` makes one step: `T` is a tenth of the debt, about 200,000,000; the sale runs the pool down to the first bid, takes it, and STOPS: one level (`levels` 1 in the cover's event 3), far less than `T` raised (event 13). The next step starts where it ended and stops at the second bid. (Planted: the step goes on through the pool and the next bid until `T` is raised.) RUN 5 (K3 is the least that leaves the position inside): `T` is that least amount, no longer a tenth; `Lc` ends each step before it is raised, so bob is still outside after the first step and the second goes on, one level a step. RUN 5, 22:30 (K1c): dave's bids rest in the block of carol's sale, before the day passes: the first action after it is erin's `cover`, whose own clock step charges the day's interest and is followed by K1 (two steps, `covers_per_action`), each ending at `Lc`; they are the action's steps, and its second `cover` in the block makes the third.", DEBT).defaults(&[("coverLevelsMax", 1)]), 20_000_000, 20_000_000, 0)
            .then(|v| bid_under(v, 0))
            .same()
            .then(|v| bid_under(v, 1))
            .same()
            .then(|v| bid_under(v, 2))
            .wait(86_400)
            .step("erin", cover(1, 1))
            .step("erin", cover(1, 1))
            .done(),
    );
    out.push(
        outside(by_hand(s2("cover-penalty-capped", &["K5", "K3", "K4", "14"], "K5's cap: the penalty is `penalty_ppm` of the collateral sold, but never more than is left. A market whose penalty is 30% and whose cover step is the whole debt (`penaltyPpm` 300,000 in this vector's config; a penalty that large so that one fall of the band's 5% is enough). Bob is outside his line. Dave's `cover` sells what raises the whole debt; three tenths of what was sold is more than the base left, so the penalty is ALL that is left (event 13's `penalty`; event 10: bob holds no base and owes nothing), half of it dave's reward. Nothing is lost (no event 15): the debt was paid. Bob's `toSpot` of one base atom is `insufficient funds`. (Planted: the whole three tenths are asked of bob's margin row, which does not hold them.) RUN 5: K3 takes the least that leaves bob inside; with a penalty of three tenths no amount under the whole debt does (each atom repaid costs more collateral than it is worth), so the step still covers all of it (the parameter that once said so, `cover_step_ppm`, is struck: D of 22:30). K5's cap is reached only by a position that I16 (no default) would not let exist: this vector's parameters are past rule 21's tie, by hand.", DEBT).defaults(&[("penaltyPpm", 300_000)])), 5_000_000, 40_000_000, 86_400)
            .step("dave", cover(1, 1))
            .step("bob", to_spot(1, 1, 1))
            .done(),
    );
    out.push(
        outside(s2("cover-penalty-own", &["14", "K5", "K4"], "K5: the penalty is `penalty_ppm` of the collateral SOLD (fees apart), half to whoever sent the action, half to the pot. A person covering their own position still pays it: bob sends `cover` himself; the reward comes back to his SPOT row, the pot's half does not.", DEBT), 5_000_000, 20_000_000, 86_400)
            .step("bob", cover(1, 1))
            .done(),
    );
    out.push(
        outside(s2("wall-cover-step", &["S1", "S2", "I10", "K4", "14"], "The wall across a cover step: bob has funds in SPOT and in MARGIN; dave's `cover` debits bob's MARGIN row of market 1 and nothing else of bob's (S2: a look or a cover step of (a, M) may debit that row); the reward goes to dave's SPOT row. RUN 5 (K3): `cover` with `max` 2 makes ONE step and returns 1: the first leaves bob inside.", DEBT), 5_000_000, 20_000_000, 86_400)
            .step("dave", cover(1, 2))
            .done(),
    );
    out.push(
        outside(s2("cover-before-take", &["K1", "9", "K3", "K5"], "K1: before a trade's own legs, at most `covers_per_action` (2) cover steps, the reward to the sender; the sender's own position is covered like any other (run 4: K1 does not pass over it). Bob is far outside his line. Dave buys 1,000,000 base: ONE cover step of bob comes first (run 5, K3: a step takes the least that leaves him inside, 237,593,102 here; `covers` 1 in the result; its events before the take's), then dave's own legs, on the pool the cover left. Bob's own take of 1,000 base and carol's sale then cover nobody (`covers` 0): he is inside. A resting order covers nobody. Dave's margin take with no collateral is `over the margin limit`.", DEBT), 5_000_000, 40_000_000, 86_400)
            .step("dave", take(1, BUY, 1_000_000, ANY_BUY, 0))
            .step("bob", take(1, BUY, 1_000, ANY_BUY, 0))
            .step("carol", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .step("dave", post(1, BUY, 1_000_000, p(700)))
            .step("dave", take_m(1, BUY, 1_000, ANY_BUY, 0))
            .done(),
    );
    out.push(
        outside(s2("cover-before-own-margin", &["K1", "9m", "M2", "I9", "K3"], "K1 before the sender's OWN margin take (run 4: K1 does not pass over the sender's own position). Bob is outside his line (the pool was sold 0.4% down and an hour passed; the rate is 1 ppm a year in this vector's config, so no interest is due in the hour and the clock's K1, which follows the interest, does not run: where interest is due, the clock's K1 covers him before the take's own, 19 Dec 01:20). He sells 100,000 base from his margin account: K1 covers his own position one step first (`covers` 1 in the result; the reward comes to his SPOT row), and the take's own legs then work on the position AS THE COVER LEFT IT: after the action the position holds and owes the cover's figures less the sale and what the sale repaid (event 10), and the margin rows hold exactly `held`. He is inside again: a second margin sale covers nobody. RUN 5 (K3): the one step K1 makes takes the least that leaves bob inside.", DEBT).defaults(&[("rateFloorPpm", 1), ("rateInitialPpm", 1), ("rateCeilingPpm", 1)]), 5_000_000, 2_000_000, 3_600)
            .step("bob", take_m(1, SELL, 100_000, ANY_SELL, 0))
            .step("bob", take_m(1, SELL, 100_000, ANY_SELL, 0))
            .done(),
    );
    // Run 5 (the coordinator's 21:00 decision, point 2): K1a.
    out.push(
        margins(
            long(
                long(
                    long(
                        s2("hold-take-ends", &["K1", "K3", "9", "12", "15", "14"], "K1a (run 5, the coordinator's 21:00 decision, point 2): while a weakest position is not inside its line after K1, an action's legs that TAKE end before their first; `payBack` is never stopped. Bob, carol and dave are long on borrowed quote and take their collateral back to their lines in one block; in that block alice sells 5,000,000 base, and a day later the average has followed the pool down: all three are outside. (1) Alice's `toSpot` of 2,000 quote atoms out of her own margin row, which holds 1,000 and owes nothing, is `insufficient funds`, and so is her `withdrawMargin` of them: these actions make K1's cover steps first (run 5, the 22:30 decision, E), a request that is wrong in itself is still refused, and a refusal undoes the covers it made: all three are still outside. (What is taken out while somebody is outside: `hold-take-out`.) (2) Alice buys 1,000 base: K1 covers two of the three (`covers` 2; each step the least that leaves its position inside), the third is still outside, and her own legs END before their first: the action is accepted, `stopped` 2, nothing bought; the two covers and the clock step stand. (3) In that block her `toSpot` of the 2,000 is `insufficient funds` again, and the cover it made of the third is undone with it. (4) In that block (no clock step: since 19 Dec 01:20 the clock's K1 would cover him, the sender, first) bob, the one still outside, sends `payBack` of all he owes: rule 15's own K1 passes over his own position, and the sale is made while he is outside: paying back is never stopped. (5) In that block nobody is outside: alice's `toSpot` is taken and her take buys. (Planted: the legs go on in (2); `payBack` is refused in (4); K1 without its bound covers all three in (2) and the take buys.)", DEBT)
                            .usual()
                            .step("alice", post(1, SELL, 100_000_000, p(801))),
                        "bob",
                        10_000_000,
                        5_000_000,
                    ),
                    "carol",
                    10_000_000,
                    5_000_000,
                ),
                "dave",
                10_000_000,
                5_000_000,
            ),
            "alice",
        )
        .step("alice", to_margin(1, 2, 1_000))
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("alice", to_spot(1, 2, 2_000))
        .same()
        .step("alice", withdraw(1, 2, 2_000))
        .step("alice", take(1, BUY, 1_000, ANY_BUY, 0))
        .same()
        .step("alice", to_spot(1, 2, 2_000))
        .same()
        .step("bob", pay_back(1, 0, ANY_SELL))
        .same()
        .step("alice", to_spot(1, 2, 1))
        .same()
        .step("alice", take(1, BUY, 1_000, ANY_BUY, 0))
        .done(),
    );
    // Run 5 (the merge of claude/exchange): rule 4b's read under stage 2.
    out.push(
        margins(
            long(
                long(
                    long(
                        s2("hold-read-answers", &["4b", "4", "K1", "9"], "Rule 4b's read `inProportion` under stage 2 (run 5, the merge of stage 1's rule 4b): it is NEVER STOPPED and does no clock step and no cover. Bob, carol and dave are long at their line; alice sells the pool down and a day passes: all three are outside. (1) Alice's `toSpot` does not move (K1a). (2) In the same block erin reads `inProportion(1, base, 1,000,000)`: answered on the pool's rows as they stand, the clock not stepped (a day's interest is due and not yet in the fee pot). (3) Alice's take: the clock step puts the pool's part of the interest in the pot, K1 covers two of the three, the third is still outside and her legs end. (4) Erin reads again, same block, one position still outside: answered, and the answer has MOVED, because the rows moved under the take's clock step and covers. (5) Alice enters with 1,000,000 base and the answer of (4): her own K1 covers the third first, which moves the rows again, so her entry is no longer in proportion and converts the difference. (6) Erin reads a third time and alice enters with that answer in the same block, nobody outside and the clock at the block's time: nothing is converted. So under stage 2 the answer is exact for an entry only where the entry's own clock step and covers have nothing to do. (Planted: the read stopped while somebody is outside refuses in (2) and (4); the read made to step the clock changes the state in (2).)", DEBT)
                            .usual()
                            .step("alice", post(1, SELL, 100_000_000, p(801))),
                        "bob",
                        10_000_000,
                        5_000_000,
                    ),
                    "carol",
                    10_000_000,
                    5_000_000,
                ),
                "dave",
                10_000_000,
                5_000_000,
            ),
            "alice",
        )
        .step("alice", to_margin(1, 2, 1_000))
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("alice", to_spot(1, 2, 1))
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .step("alice", take(1, BUY, 1_000, ANY_BUY, 0))
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .then(|v| {
            let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
            vec![("alice", enter(1, 1_000_000, n, 0))]
        })
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .then(|v| {
            let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
            vec![("alice", enter(1, 1_000_000, n, 0))]
        })
        .same()
        .done(),
    );
    // Run 5, R1 (the coordinator's decision on the stale read, shape (a)): poke, read, enter.
    out.push(
        long(
            s2("proportion-after-poke", &["4b", "4", "C1", "C4", "K1", "19"], "Rule 4b's read under stage 2, THE RULE (run 5, R1; the coordinator's decision on the stale read): the answer of `inProportion` is exact for an entry when the same transaction poked the market first. Bob is long at his line; alice sells the pool down and a day passes: a day's interest is due and bob is outside. (1) Erin reads `inProportion(1, base, 1,000,000)` as the block begins: answered on the rows as they stand; the clock is not stepped, so the pool's part of the day's interest is not yet in the fee pot and bob is not yet covered: an entry made with this answer would step the clock, cover bob, and find its amounts off the proportion (it converts the difference; the caller bounds that with `atLeast`). (2) Alice sends `poke`: the clock step charges the interest and K1 covers bob. (3) Erin reads again, same block: the answer has moved. (4) Alice enters with 1,000,000 base and the answer of (3), same block: no clock step (C1 is once a block time), nobody outside, nothing converted: 0 sold, 0 bought, no leg; she is given the shares of exactly what she brought. (Planted: the entry's clock step made again after the poke, the interest charged twice: the entry converts. Planted: the poke's cover left unmade: the entry's own K1 covers bob, the rows move, and it converts.)", DEBT)
                .usual()
                .step("alice", post(1, SELL, 100_000_000, p(801))),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .step("alice", poke(1))
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .then(|v| {
            let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
            vec![("alice", enter(1, 1_000_000, n, 0))]
        })
        .done(),
    );
    // A FINDING beside it: more positions outside than one action covers.
    out.push(
        long(
            long(
                long(
                    s2("proportion-after-poke-crowd", &["4b", "4", "C1", "K1", "19"], "A FINDING (run 5, R1): `poke`, then `inProportion`, then `enterPool` in one block is NOT exact while more positions are outside their line than one action covers (`coversPerAction`, 2). Bob, carol and dave are long at their line; alice sells the pool down and a day passes: all three are outside. (1) Erin reads as the block begins (the clock not stepped). (2) Alice's `poke`: the clock step charges the interest and K1 covers two of the three; the third is still outside. (3) Erin reads again: the answer has moved. (4) Alice enters with 1,000,000 base and the answer of (3), same block: no clock step, but her entry's own K1 covers the third position first, which moves the rows, so her amounts are off the proportion and the difference is converted (a small leg, with its fee). (5) Erin reads a third time and alice enters with that answer in the same block, nobody outside: nothing is converted. A second `poke` in the block would not help (no clock step, so no cover), and `cover` is refused `nothing to cover` when nobody is outside, so a caller cannot make the read exact blind; it bounds the leg with `atLeast`.", DEBT)
                        .usual()
                        .step("alice", post(1, SELL, 100_000_000, p(801))),
                    "bob",
                    10_000_000,
                    5_000_000,
                ),
                "carol",
                10_000_000,
                5_000_000,
            ),
            "dave",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .step("alice", poke(1))
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .then(|v| {
            let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
            vec![("alice", enter(1, 1_000_000, n, 0))]
        })
        .same()
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .then(|v| {
            let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
            vec![("alice", enter(1, 1_000_000, n, 0))]
        })
        .done(),
    );
    // Run 5, rule 4c under stage 2 (the coordinator's six points): the entry
    // `enterInProportion` makes its clock step and covers first and reads its figure then.
    out.push(
        long(
            long(
                long(
                    s2("proportion-enter-crowd", &["4c", "4b", "4", "C1", "K1", "K1a", "19"], "Rule 4c under stage 2, AT THE CROWD STATE (three outside, two covered per action; the state of `proportion-after-poke-crowd`): `enterInProportion` makes the action's clock step and K1 FIRST and reads its figure from the rows they leave. Bob, carol and dave are long at their line; alice sells the pool down and a day passes: all three are outside. (1) Erin reads as the block begins (the clock not stepped). (2) Alice's `poke`: the clock step charges the interest and its K1 covers two of the three; the third is still outside. (3), (4) Erin reads for 1,000,000 base and for 100,000,000 quote, same block. (5) Alice enters FROM QUOTE with 100,000,000 and `atMost` = the read's answer: her entry's own K1 would cover the third long first (base is sold into the pool: the base row rises, the quote row falls), so the figure of base ROSE over the read's: `too much`, and nothing stands, the cover included: the same entry is refused again until somebody's action makes that cover. (6) Alice enters FROM BASE with 1,000,000 and `atMost` = the read's answer: the same cover is made by the entry, the figure of quote FELL: accepted; the third cover is the entry's (event 13 and the cover's own trade, its reward to alice), and the entry itself sells nothing and buys nothing: `sold`, `bought`, `fee`, `levels` are 0, `returned` 0, `paidIn` at most (amount, figure). The entry is never stopped (no legs for K1a). (7), (8) Erin reads for quote again and alice enters from quote with that answer, nobody outside: exact. (Planted: the figure read before the covers; no K1 of the entry's own; a cover's trade tripping the entry's leg guard; a cover's trade said in the entry's result.)", DEBT)
                        .usual()
                        .step("alice", post(1, SELL, 100_000_000, p(801))),
                    "bob",
                    10_000_000,
                    5_000_000,
                ),
                "carol",
                10_000_000,
                5_000_000,
            ),
            "dave",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("erin", proportion(1, 1, 1_000_000))
        .same()
        .step("alice", poke(1))
        .same()
        .then(|v| {
            let m = v.model();
            let quote = m.in_proportion(1, 1, 1_000_000).expect("the read");
            let base = m.in_proportion(1, 2, 100_000_000).expect("the read");
            vec![
                ("erin", proportion(1, 1, 1_000_000)),
                ("erin", proportion(1, 2, 100_000_000)),
                ("alice", enter_in(1, 2, 100_000_000, base)),
                ("alice", enter_in(1, 1, 1_000_000, quote)),
            ]
        })
        .same()
        .then(|v| {
            let base = v.model().in_proportion(1, 2, 100_000_000).expect("the read");
            vec![
                ("erin", proportion(1, 2, 100_000_000)),
                ("alice", enter_in(1, 2, 100_000_000, base)),
            ]
        })
        .done(),
    );
    // (5): the clock step alone moves the proportion between a read and the entry.
    for (name, note, short_side) in [
        ("proportion-enter-clock-long", "Rule 4c under stage 2, THE CLOCK STEP BETWEEN A READ AND THE ENTRY, where QUOTE is owed. Bob is long (he owes quote) and stays inside his line throughout: no cover. (1), (2) Erin reads for 1,000,000,000 base and for 100,000,000,000 quote in the block of bob's take. An hour passes. (3) Alice enters from BASE with `atMost` = the read's answer: her entry's clock step puts the pool's part of the hour's interest in the QUOTE pot, so the figure of quote ROSE: `too much`. (4) She enters from QUOTE with `atMost` = the read's answer, same block: the same clock step (a refused action changed nothing), the figure of base FELL: accepted, no leg, `paidIn` at most (amount, figure). (5), (6) Erin reads for base again and alice enters from base with that answer, same block: exact. (Planted: the figure read before the clock step: (3) is not `too much`.)", false),
        ("proportion-enter-clock-short", "Rule 4c under stage 2, THE CLOCK STEP BETWEEN A READ AND THE ENTRY, where BASE is owed: the mirror of `proportion-enter-clock-long`. Carol is short (she owes base) and stays inside her line: no cover. (1), (2) Erin reads for 1,000,000,000 base and for 100,000,000,000 quote in the block of carol's take. An hour passes. (3) Alice enters from QUOTE with `atMost` = the read's answer: her entry's clock step puts the pool's part of the hour's interest in the BASE pot, so the figure of base ROSE: `too much`. (4) She enters from BASE with `atMost` = the read's answer, same block: the figure of quote FELL: accepted, no leg. (5), (6) Erin reads for quote again and alice enters from quote with that answer: exact.", true),
    ] {
        let v = s2(name, &["4c", "4b", "4", "C1", "C4"], note, DEBT).usual();
        let v = if short_side {
            short(v, "carol", 1_000_000_000, 3_000_000)
        } else {
            long(v, "bob", 10_000_000, 5_000_000)
        };
        let m = v.model();
        let quote = m.in_proportion(1, 1, 1_000_000_000).expect("the read");
        let base = m.in_proportion(1, 2, 100_000_000_000).expect("the read");
        // The token whose figure rises: the other one of the token that is owed.
        let (rises, falls) = if short_side {
            (enter_in(1, 2, 100_000_000_000, base), enter_in(1, 1, 1_000_000_000, quote))
        } else {
            (enter_in(1, 1, 1_000_000_000, quote), enter_in(1, 2, 100_000_000_000, base))
        };
        out.push(
            v.same()
                .step("erin", proportion(1, 1, 1_000_000_000))
                .same()
                .step("erin", proportion(1, 2, 100_000_000_000))
                .wait(3_600)
                .step("alice", rises)
                .same()
                .step("alice", falls)
                .same()
                .then(|v| {
                    let m = v.model();
                    if short_side {
                        let n = m.in_proportion(1, 2, 100_000_000_000).expect("the read");
                        vec![
                            ("erin", proportion(1, 2, 100_000_000_000)),
                            ("alice", enter_in(1, 2, 100_000_000_000, n)),
                        ]
                    } else {
                        let n = m.in_proportion(1, 1, 1_000_000_000).expect("the read");
                        vec![
                            ("erin", proportion(1, 1, 1_000_000_000)),
                            ("alice", enter_in(1, 1, 1_000_000_000, n)),
                        ]
                    }
                })
                .done(),
        );
    }
    // 4n: an entry in proportion nets against the exit queue first, as `enterPool`.
    out.push(
        s2("proportion-enter-netted", &["4c", "4n", "18s", "I5'", "I12"], "Rule 4c under stage 2 and 4n: new money nets first, as for `enterPool` (the state of `exit-net-entry`). Alice waits with 50,000,000 shares. (1) Bob enters in proportion from BASE with 1,000,000: he is minted the shares the two amounts pay for and his result says them and `paidIn`, as with nobody waiting; at once a slice of as many of the waiting shares is retired at the pool's value per share then, and the pool ends with the shares, reserves and price it had before he came (to the rounding of his entry); alice's money is put aside for her claim. (2) Carol enters in proportion from QUOTE with 6,000,000,000 and no bound: more than is waiting: every waiting share is retired and the generation closes. (3) Alice claims. No trade anywhere. (Planted: an entry in proportion that does not net.)", QUEUE)
            .queue_market()
            .step("alice", exit(1, 50_000_000, (0, 0)))
            .same()
            .then(|v| {
                let n = v.model().in_proportion(1, 1, 1_000_000).expect("the read");
                vec![("bob", enter_in(1, 1, 1_000_000, n))]
            })
            .same()
            .step("carol", enter_in(1, 2, 6_000_000_000, u64::MAX))
            .same()
            .step("alice", claim_exit(1))
            .done(),
    );
    // (6): the bound of the band, for trade through the pool between a read and the entry.
    out.push(
        s2("proportion-enter-band-edge", &["4c", "4b", "9b", "C2"], "Rule 4c under stage 2, AT THE BOUND OF THE BAND (the coordinator's point 6; the one case with a bound from the market's parameters): between a read and the entry in ONE BLOCK, with nobody outside their line, other people's trade THROUGH THE POOL moves the pool's price by no more than `(1,000,000 + speedPpm) / (1,000,000 - speedPpm)` (from one edge of the band to the other: 1,025,000 / 975,000), and the fee of that trade in the pot adds no more than `feePpm` of what was paid into the pool over the pool's row (under `feePpm` while less than the whole row is paid in between). Nobody owes anything here: no cover, no interest. ONE BLOCK: (1) alice sells base until the band stops her (the pool at the band's lower edge); (2), (3) erin reads for 1,000,000 base and for 100,000,000 quote; (4) bob buys base until the band stops him (the pool at the upper edge); (5) alice enters from BASE with `atMost` = the read's answer: `too much`; (6) with `atMost` = the read's answer times 1,025,000 / 975,000 times 1,001,000 / 1,000,000, rounded down, and one atom: accepted; what she pays is the read's answer times 1,025,000 / 975,000 and the fee of bob's one crossing (a fortieth of `feePpm`), to the atom of the band's own rounding; (7) from QUOTE with `atMost` = the read's answer: the figure of base FELL: accepted. (What has NO bound of this kind is written at rule 4c in actions-2.md: a cover step's legs are not bounded by the band, and the fees of trade through levels are bounded by the book alone.)", DEBT)
            .usual()
            .step("alice", take(1, SELL, 500_000_000, ANY_SELL, 0))
            .same()
            .then(|v| {
                let m = v.model();
                let quote = m.in_proportion(1, 1, 1_000_000).expect("the read");
                let base = m.in_proportion(1, 2, 100_000_000).expect("the read");
                // The bound: (PPM + speed) / (PPM - speed) * (PPM + fee) / PPM, and the atom.
                let most = (quote as u128 * 1_025_000 * 1_001_000 / (975_000u128 * 1_000_000)) as u64 + 1;
                vec![
                    ("erin", proportion(1, 1, 1_000_000)),
                    ("erin", proportion(1, 2, 100_000_000)),
                    ("bob", take(1, BUY, 500_000_000, ANY_BUY, 0)),
                    ("alice", enter_in(1, 1, 1_000_000, quote)),
                    ("alice", enter_in(1, 1, 1_000_000, most)),
                    ("alice", enter_in(1, 2, 100_000_000, base)),
                ]
            })
            .done(),
    );
    out.push(
        margins(
            long(
                long(
                    s2("cover-order-weakest", &["14", "K3", "M1", "M2", "I8"], "Rule 14's order. Carol is long with ample collateral (the oldest debt, never outside). Bob is long and dave short. Dave takes collateral back to his line, to the atom, and in that block alice buys 2,000,000 base: a day on the average has followed the pool up and dave is outside. Bob then takes collateral back to his line (no trade: nobody is covered), and a day later the interest has put him outside too. `cover` with `max` 0 and 9 is `bad number`; in market 9 `no market`. With `max` 3: the weakest owing quote first (bob, not carol who has owed longest), then, bob being inside again, the weakest owing base (dave); the third look finds nobody, and 2 is returned. Then M1 first: carol borrows the price of 20,000,000 base more and bob is outside again; a stranger deposits 100,000,000 quote into his margin row; the cover's look counts it and it repays: he is inside, `nothing to cover`. RUN 5 (K1a and K3): nothing is taken out of a margin row while somebody is outside, so bob takes his collateral back to his line in the block dave does, alice's buy is gone from the script, and two days on it is the INTEREST of one clock step that has put both outside. `cover` with `max` 3 then makes ONE step and returns 1: bob's (quote first), by the least that leaves him inside; that sale moves the pool and the average in dave's favour, and dave is inside again without a step. RUN 5, POINT 6 (K1b): carol's borrow would put bob outside, so her take covers him FIRST, at the state before it, by the least that leaves him inside after her legs (`covers` 1 in her answer): he is inside when she has borrowed. A day's interest then puts him outside again, and dave too. K1 TAKES TURNS (the coordinator's decision on K1's order, 19 Dec): carol's take covered a position owing quote, so the turn is base's and the last `cover` begins with dave: the one step made is his (1 is returned; before point 6 this last `cover` was `nothing to cover`). The turn is then quote's and the look goes on to bob: the stranger's deposit is in his row (M1 first): it repays (the last transfer of that `cover`; under the fixed order, quote first, it was the first) and he is inside.", DEBT)
                        .usual()
                        .wallet("carol", 2, 100_000_000)
                        .step("alice", post(1, SELL, 100_000_000, p(801))),
                    "carol",
                    100_000_000,
                    5_000_000,
                ),
                "bob",
                10_000_000,
                5_000_000,
            ),
            "dave",
        )
        .step("dave", to_margin(1, 2, 1_000_000_000))
        .step("dave", take_m(1, SELL, 2_000_000, ANY_SELL, 0))
        .wait(3_600)
        .then(|v| {
            let n = v.most("dave", 1, 1_300_000_000, |n| to_spot(1, 2, n));
            vec![("dave", to_spot(1, 2, n))]
        })
        // Run 5 (K1a): nothing is taken out of a margin row while somebody is outside, so
        // bob takes his collateral back to his line in the block dave does; the interest
        // of the next clock step then puts BOTH outside (nobody trades in between).
        .same()
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .wait(172_800)
        .step("alice", cover(1, 0))
        .same()
        .step("alice", cover(1, 9))
        .same()
        .step("alice", cover(9, 1))
        .same()
        .step("alice", cover(1, 3))
        .same()
        .step("carol", take_m(1, BUY, 20_000_000, ANY_BUY, 0))
        // Run 5 (K1b): carol's take has covered bob before its legs and he is inside; a
        // day's interest puts him outside again before the stranger's deposit.
        .wait(86_400)
        .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 100_000_000))
        .same()
        .step("alice", cover(1, 1))
        .done(),
    );
    out.push(
        lent_out(
            by_hand(s2(
                "band-reserve-lent",
                &["9b", "I8", "C4", "9"],
                "BROKEN PARAMETER, set by hand (run 5; actions-2.md I16 \"no default\" and rule 21's run 5 line): the band is OFF (`speedPpm` 0). Rule 21 as written takes it; no default is not promised in this vector, and what it shows is the books' accounting, not a cost the rules let anybody carry. 9b's second bound to the atom, and what interest then does to I8. `speedPpm` is 0 in this vector's config (no price band: only `R[t] >= SD[t]` bounds a pool leg). Bob owes 40,090,010,925 quote, two fifths of the reserve. Carol sells base: 1,495,011,358 is the most the pool takes in full (the quote reserve ends at 40,090,010,991, three atoms over what is lent after a second's interest, 40,090,010,988); one base atom more is `filled too little`. Ten minutes later a poke, bob's own (the market has one cover step an action, the least rule 21 takes since G of 22:30, and the clock's K1 covers the weakest whoever owns it). C4's figure is 38,137 quote of interest and NONE of it is charged: with the reserve three atoms over what is lent bob cannot be covered in full (C4b). K1 follows, and in this by-hand state the cover cannot repay bob in full: K6, the model's detector, books 25,696,420,976 quote (the detector is asserted silent in every vector that is not by hand). (Planted: a pool leg may pay out what the pool has lent.)",
                DEBT,
            ))
            .defaults(&[("coversPerAction", 1)]),
            1000,
        )
        .then(|v| {
            // (From the least take up: a smaller sell is `order too small`, point 6 (b).)
            let n = v.most("carol", 10_000, 3_000_000_000, |n| take(1, SELL, n, ANY_SELL, n));
            vec![
                ("carol", take(1, SELL, n + 1, ANY_SELL, n + 1)),
                ("carol", take(1, SELL, n, ANY_SELL, n)),
            ]
        })
        .wait(600)
        .step("bob", poke(1))
        .same()
        .step("carol", take(1, SELL, 1_000_000, ANY_SELL, 0))
        .done(),
    );
    out.push(
        lent_out(
            by_hand(s2(
                "loss-reaches-lost",
                &["K6", "K3", "K4", "14", "I1'", "9b"],
                "BROKEN PARAMETER, set by hand (run 5; actions-2.md I16 \"no default\" and rule 21's run 5 line): the band is OFF (`speedPpm` 0) on a market without a fee. Rule 21 as written takes it; no default is not promised in this vector, and what it shows is the books' accounting, not a cost the rules let anybody carry. K6 to its end: the pot, the reserve down to its floor, the rest to LOST; `lost` in the query and `toLost` in event 15 (run 4, run 5). A market WITHOUT a fee (`feePpm` 0: with a fee, the pot of the token lent holds the fee of the borrow itself, far more than a loss can be short of), the band off (`speedPpm` 0 in this vector's config). Bob owes 40,049,960,963 quote against 1,400,000,000 base. Carol sells base until the quote reserve stands at what is lent (`stopped = 3`); the price is a sixteenth of what it was. A day later dave covers bob whole: all his base raises 14,388,414,908, and the 25,661,774,715 still owed is the loss. It takes the pot (the interest charged, 228,660), the reserve down to its floor of 2,048, and the last 1,982 go to LOST: event 15's last figure (what of THIS loss went to LOST) and the query's `debt.lost`, the total (run 5, the coordinator's (xv): the event no longer carries the total). The POOL row of quote then holds 66 = 2,048 - 1,982 (I1'). (Planted: the event says nothing of LOST; the query answers 0.) 19 DEC, THE TRADE'S BOUND ABOVE THE FLOOR (the coordinator's ruling, shape (a): a trade's pool leg ends where `R[t] - floor[t] = SD[t]`): the figures above are of the rule before. Carol's sale now ends 2,058 quote atoms sooner (the floor of 2,048 and 10 of rounding to whole base atoms): 1,497,505,617 base for 60,012,517,331. Dave's cover raises 14,379,202,815 and the 25,670,758,212 still owed is the loss; THE RESERVE TAKES ALL OF IT and stands 72 over its floor (2,120): NOTHING GOES TO LOST. Event 15's last figure is 0 and the query answers `lost` 0. This script no longer reaches LOST, and no vector does: after a trade the reserve holds its floor above what is lent, and a loss is never more than what is lent. Event 15's figure and the query's `lost` over 0 are held by a typed test on a state set by hand (model/tests/hand2.rs, `a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost`).",
                DEBT,
            )),
            0,
        )
        .step("carol", take(1, SELL, 3_000_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("dave", cover(1, 1))
        .done(),
    );
    out.push(
        lent_out(
            by_hand(s2(
                "loss-pot-then-reserve",
                &["K6", "K3", "K4", "K5", "I1'", "14"],
                "BROKEN PARAMETER, set by hand (`config.byHand`; run 5, actions-2.md I16 and rule 21): the band is OFF (`speedPpm` 0) where borrowing is possible, which rule 21's tie refuses; no action can make this state, no default is not promised in it, and what the vector shows is the books' accounting (K6), not a cost the rules let anybody carry. (Run 5: with the band on, the rules cover bob before every trade and by the least that leaves him inside, so the six blocks of sales this vector used to make book nothing; under K1a they would not even be made.) A market with a fee of 0.1%. Bob owes 40,090,010,988 quote against 1,400,000,000 base. Carol sells 1,495,011,358 base in one take (`stopped = 3`: the quote reserve stands at what is lent); the price is a sixteenth of what it was. A day later dave covers bob: no amount under the whole debt leaves him inside, so the step sells all his base, 1,397,205,589, for 14,393,590,013, and the 25,696,420,976 still owed is the loss (event 15; run 5, 22:30: the day's interest, 228,824, is not charged, since he cannot be covered in full, C4b): taken from the fee pot first, then from the reserve; nothing goes to `LOST` (its last figure is 0: the reserve is far from its floor). Bob's shares go; a second `cover` is `nothing to cover`.",
                DEBT,
            )),
            1000,
        )
        .step("carol", take(1, SELL, 1_500_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("dave", cover(1, 1))
        .step("dave", cover(1, 1))
        .done(),
    );
    out.push(
        lent_out(
            no_booking(by_hand(s2(
                "hold-cannot-cover",
                &["K6", "K5", "K1", "9", "12", "14", "15"],
                "THE SERVICE'S RULE WHERE A POSITION CANNOT BE COVERED IN FULL (run 5, the coordinator's 22:30 decision, H): the service builds neither K6 nor K5's cap; such a position is LEFT OUTSIDE and the market stops taking instead of booking. A state no action can make: a BROKEN PARAMETER set by hand (`config.byHand`: the band is OFF, as in `loss-pot-then-reserve`), and `config.noBooking`, the model's switch for the service's rule (off, the model's K6 books: the detector the tests read). Bob borrowed 40,090,010,925 quote against 1,400,000,000 base; carol's sale of 1,495,011,358 base leaves the price a sixteenth of what it was. A day later dave's `cover` is `nothing to cover`: the sale of all bob's base would leave 25,696,420,976 quote unpaid, so no step is made and nothing is sold. Carol buys 1,000,000 base: K1 meets bob and leaves him outside, event 19 (`coverShort`: market 1, token 2, 25,696,420,976) says so, and her legs END before their first (K1a): accepted, `stopped` 2, nothing bought. Bob's `payBack` of 100,000,000 base is not stopped, but rule 15 lets him sell nothing below his own break-even: accepted, nothing sold, `stopped` 4. His `toMargin` of 30,000,000,000 quote repays that much: he is inside his line. Carol's buy is taken: 1,000,000 base for 16,078,536. Bob's `payBack` of all he owes sells 838,160,843 base for 10,090,010,996 and repays 10,090,010,989: he owes nothing and keeps 561,000,996 base. Nothing was booked; nothing left the fee pot or the reserve. (Planted: the cover step is made all the same and K6 books the 25,696,420,976, as in `loss-pot-then-reserve`; the legs go on while he is outside.)",
                DEBT,
            ))),
            1000,
        )
        .step("carol", take(1, SELL, 1_500_000_000, ANY_SELL, 0))
        .wait(86_400)
        .step("dave", cover(1, 1))
        .step("carol", take(1, BUY, 1_000_000, ANY_BUY, 0))
        .same()
        .step("bob", pay_back(1, 100_000_000, ANY_SELL))
        .same()
        .step("bob", to_margin(1, 2, 30_000_000_000))
        .same()
        .step("carol", take(1, BUY, 1_000_000, ANY_BUY, 0))
        .same()
        .step("bob", pay_back(1, 0, ANY_SELL))
        .done(),
    );
    // 19 Dec (found by the stage 2 service's builder): rule H's trial is the very step made.
    out.push(
        margins(
            long(
                no_booking(by_hand(s2(
                    "hold-cannot-cover-ahead",
                    &["K6", "K5", "K1", "K3", "9m", "14"],
                    "THE SERVICE'S RULE (H of 22:30) WHERE THE STEP IS ONE AN ACTION CAUSES (K1b): THE TRIAL IS THE VERY STEP THAT IS MADE (19 Dec, found by the stage 2 service's builder). A state no action can make: the band OFF by hand (`config.byHand`), and `config.noBooking`, the model's switch for the service's rule. Bob owes 10,022,473,504 quote against 131,852,130 base, a million base atoms inside his line. Carol's sale of 1,500,000,000 base leaves the pool's price a sixth of what it was; in that block the average has not moved, so bob is still INSIDE his line, but the sale of all his base at the pool as it stands would leave 8,021,354,514 quote unpaid. In the same block dave's margin buy of 280,000,000 base would borrow 3,576,280,363 quote, and with that much more owed bob would be outside: the cover his action causes (K1b) is the least after which bob is inside AFTER dave's legs, and no amount is: the whole debt. That step cannot be covered in full, so NO STEP IS MADE: bob is left outside, event 19 (`coverShort`: market 1, token 2, 8,021,354,514) says so, and dave's legs END before their first: accepted, `stopped` 2, nothing borrowed, nothing bought, nothing booked. `cover` is `nothing to cover` (bob is inside as the state stands). A buy of 1,000,000 base, which leaves bob inside, is taken. (Planted, `TrialWithoutAction`: the trial as it was, its amount searched WITHOUT the action that follows: bob is inside as the state stands, so it tries a least step, which can be covered in full; the step then made is the whole debt: all 131,852,130 base are taken, 131,588,953 sold for 2,001,118,991, and K6 BOOKS 8,021,354,514 under the rule that books nothing; dave's legs run. The checker names it: rule H.)",
                    DEBT,
                )))
                .defaults(&[("speedPpm", 0)])
                .people()
                .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
                .step("alice", post(1, SELL, 400_000_000, p(801))),
                "bob",
                1_000_000_000,
                100_000_000,
            )
            .then(|v| {
                let n = v.most("bob", 1, 1_100_000_000, |n| to_spot(1, 1, n));
                vec![("bob", to_spot(1, 1, n - 1_000_000))]
            }),
            "dave",
        )
        .step("dave", to_margin(1, 1, 3_000_000_000))
        .step("carol", take(1, SELL, 1_500_000_000, ANY_SELL, 0))
        .same()
        .step("dave", take_m(1, BUY, 280_000_000, ANY_BUY, 0))
        .same()
        .step("dave", cover(1, 1))
        .same()
        .step("dave", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
        .done(),
    );
    out.push(
        long(
            long(
                s2("cover-before-k2", &["K2", "K1", "9", "6L", "W", "M3"], "K2 and K2a on a build with LEND. Carol owes 9% of the pool's quote, so the pool alone holds a new long only with much collateral. Dave lends a bid of 50,000,000 base at 99. Bob is long and takes collateral back to the atom at which he is inside only by reaching that bid. Alice sells 30,000,000 base: the pool leg runs down to 99 and the legs END at the bid (K2: the weakest is inside and needs it), `stopped = 2`, the rest returned; in the same block she buys 5,000,000 back. An hour later bob is outside his line (interest, and the average has followed the pool). His own sale from SPOT covers his own position one step first (run 4: K1 does not pass over the sender's own position; `covers` 1): he is inside again, reaches the bid, and K2 ends his legs there, `stopped = 2`. Alice's buy then covers nobody. Her sale after it covers nobody, and K2 ends her legs at the bid again. (K2a, which ends the legs at a lendable level while the weakest is still outside after K1, is held by the model's `tests/k2.rs`: one cover step is enough here.)", LENDS)
                    .usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801)))
                    .step("dave", lend(1, BUY, 50_000_000, p(792))),
                "carol",
                500_000_000,
                90_000_000,
            ),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .step("alice", take(1, SELL, 30_000_000, ANY_SELL, 0))
        .same()
        .step("alice", take(1, BUY, 5_000_000, ANY_BUY, 0))
        .wait(3_600)
        .step("bob", take(1, SELL, 30_000_000, ANY_SELL, 0))
        .step("alice", take(1, BUY, 5_000_000, ANY_BUY, 0))
        .step("alice", take(1, SELL, 30_000_000, ANY_SELL, 0))
        .done(),
    );
    out.push(
        long(
            long(
                s2("cover-before-ended", &["K2", "K1", "9", "9m", "6", "15", "C1"], "Run 4 (v): a trade K2 ends BEFORE ITS FIRST LEG is accepted with nothing traded, and K1's covers and the clock step stand. The market of `cover-before-k2`: bob is inside his line only by reaching dave's lendable bid at 99. Alice sells 30,000,000 base: the pool leg runs down to 99 and K2 ends her legs at the bid; the pool now stands at the bid, so the first leg of any further sale is the bid itself. An hour later bob is outside his line. Alice's sale of 30,000,000 with `atLeast` 1 is `filled too little` (her own floor: a refusal, and the cover step K1 made before it is undone with it). The same sale with `atLeast` 0 is ACCEPTED: K1 covers bob one step (`covers` 1; events 13, 3 and 10 of the cover, the reward to her SPOT row); he is inside again and needs the bid, K2 ends her legs before the first (`stopped` 2), nothing is traded, and the clock step stands (event 8, the hour's interest in event 7). In the same block, each accepted with nothing done and nothing sent: her `placeLimit` of 30,000,000 that would take the bid (all of it `returned`, nothing rests); carol's sale from her margin account (rule 9m's steps 3 to 5 have nothing to pay, deliver or test); carol's `payBack` of all she owes (nothing sold). (Planted: each of the four is `nothing done`, and the cover and the clock step go with alice's.)", LENDS)
                    .usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801)))
                    .step("dave", lend(1, BUY, 50_000_000, p(792))),
                "carol",
                500_000_000,
                90_000_000,
            ),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .step("alice", take(1, SELL, 30_000_000, ANY_SELL, 0))
        .wait(3_600)
        .step("alice", take(1, SELL, 30_000_000, ANY_SELL, 1))
        .same()
        .step("alice", take(1, SELL, 30_000_000, ANY_SELL, 0))
        .same()
        .step("alice", limit(1, SELL, 30_000_000, p(700)))
        .same()
        .step("carol", take_m(1, SELL, 30_000_000, ANY_SELL, 0))
        .same()
        .step("carol", pay_back(1, 0, ANY_SELL))
        .done(),
    );
    out
}

// ----- 2e: lending by people ---------------------------------------------------------------

fn give_notice(id: u64) -> Step {
    ("giveNotice", json!({ "order": n(id) }))
}
fn end_notice(id: u64) -> Step {
    ("endNotice", json!({ "order": n(id) }))
}

/// Rule 24.
fn claim_due(market: u32) -> Step {
    ("claimDue", json!({ "market": market }))
}

/// The parameters of the lent-out market: the queue may pay a whole pool in ten minutes;
/// 500% a year, thirty days a clock step; a cushion of 4.11.
const LENT_PARAMS: [(&str, u64); 8] = [
    ("exitRatePpm", 1_000_000),
    ("exitDay", 600),
    ("rateFloorPpm", 5_000_000),
    ("rateInitialPpm", 5_000_000),
    ("rateCeilingPpm", 5_000_000),
    ("accrueMax", 2_592_000),
    ("maintenanceMarginPpm", 5_110_000),
    ("creationMarginPpm", 5_110_000),
];

/// The first eight steps of the lent-out market: the usual pool, dave's two lend bids
/// (`first` is order 1, `second` order 2: base and price), bob's long, carol's sale that
/// brings the price back.
fn lent_start(v: V, first: (u64, (u64, u64)), second: (u64, (u64, u64))) -> V {
    long(
        v.defaults(&LENT_PARAMS)
            .usual()
            .step("dave", lend(1, BUY, first.0, first.1))
            .step("dave", lend(1, BUY, second.0, second.1)),
        "bob",
        300_000_000,
        20_000_000,
    )
    .step("carol", take(1, SELL, 12_270_403, ANY_SELL, 0))
}

/// THE LENT-OUT STATE, by play (the vector `lend-earn-pool-lent-out`): alice leaves with
/// 999 of every 1,000 shares and the queue pays her to the debt limit (`alice_claims`: she
/// claims hers); three clock steps thirty days apart carry `SD` past `R + F`, and the POOL
/// row is short of what it owes.
fn lent_market(v: V, alice_claims: bool, first: (u64, (u64, u64)), second: (u64, (u64, u64))) -> V {
    let mut v = lent_start(v, first, second)
        .step("alice", exit(1, 999_000_000, (0, 0)))
        .wait(600)
        .step("carol", poke(1));
    if alice_claims {
        v = v.step("alice", claim_exit(1));
    }
    for _ in 0..3 {
        v = v.wait(2_592_000).step("carol", poke(1));
    }
    v
}

/// THE DUE FIGURE (run 5, 19 Dec; rule 24, I19): the vectors of the family `due`.
fn dues() -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let bid = (150_000_000, p(792));
    out.push(
        lent_market(
            s2("due-lender-leaves", &["24", "I19", "7L", "7", "I1'", "I11"], "THE DUE FIGURE, A LENDER WHO LEAVES (19 Dec, the coordinator's decision: no action fails because the POOL row cannot make a payment that is not the action's purpose; what the row cannot pay now stays owed to the account on its position row and is claimed later; rule 24, I19). The lent-out market of `lend-earn-pool-lent-out` (its note has the figures: after three thirty-day clock steps OWED is 1,687,351,929 quote and the row is 443,586,813 short of it). Dave's `claim` for order 2 is paid 843,675,964: the row pays whoever asks first. HIS `cancel` OF ORDER 1 IS ACCEPTED (until today `pool is lent out`): the order's 14,850,000,000 quote go back to him, and its interest, 843,675,964, which the row cannot pay, leaves OWED and is owed to him: `DUE[quote]` and his position's `due` are 843,675,964 (events 7 and 10 say it; the order's `interestTaken` counts it; no transfer). `claimDue(1)` is `pool is lent out` while the row holds less than the figure: whole or wait. Bob repays 400,000,000 with a deposit: still refused. 50,000,000 more: `claimDue` pays 843,675,964 POOL to SPOT (data word `due`) and both figures are 0. Again: `nothing to claim`. `claimDue(9)`: `no market`. I1' counts DUE in the row and I19 holds DUE to the sum of the positions' figures after every step (the runner asks both).", LENDS),
            true,
            bid,
            bid,
        )
        .same()
        .step("dave", claim(2))
        .same()
        .step("dave", cancel(1))
        .same()
        .step("dave", claim_due(1))
        .same()
        .step("bob", to_margin(1, 2, 400_000_000))
        .same()
        .step("dave", claim_due(1))
        .same()
        .step("bob", to_margin(1, 2, 50_000_000))
        .same()
        .step("dave", claim_due(1))
        .same()
        .step("dave", claim_due(1))
        .same()
        .step("dave", claim_due(9))
        .done(),
    );
    out.push(
        lent_market(
            s2("due-lender-leaves-all", &["24", "I19", "7L", "7"], "THE DUE FIGURE UNDER `cancelAll` (19 Dec; the reasoning is in `due-lender-leaves`). The same lent-out market; dave's `claim` for order 2 is paid 843,675,964 and the row is short of order 1's interest. HIS `cancelAll` IS ACCEPTED (until today `pool is lent out`): {cancelled 1, more false}. Order 1 leaves: 14,850,000,000 quote back to him, its interest 843,675,964 owed to him (`DUE[quote]`, his position's `due`). Order 2 is not free once order 1 is out (what stays of the level is lent: rule 16's notice is its way) and stays on the book. His `claimDue(1)` is `pool is lent out`: the figure waits for repayments.", LENDS),
            true,
            bid,
            bid,
        )
        .same()
        .step("dave", claim(2))
        .same()
        .step("dave", cancel_all(1))
        .same()
        .step("dave", claim_due(1))
        .done(),
    );
    out.push(
        lent_market(
            s2("due-claim-filled", &["24", "I19", "7L", "8"], "THE DUE FIGURE AT A `claim` THAT HAS STAGE 1'S PART TO DO (19 Dec, the coordinator's (3a), place 2: the claim makes stage 1's part; the interest goes to the account's figure when the order is removed and stays on the order when the order stays; `pool is lent out` only for a claim that would do nothing else). The lent-out market of `lend-earn-pool-lent-out` with dave's lending in two bids: order 1, 90,000,000 base at 99.5 (8,955,000,000 quote), and order 2, 210,000,000 at 99, which lies beyond the earning edge and earns nothing: all the interest, 1,687,351,928, is order 1's, and the row cannot pay it. Carol sells 1,000,000 base into order 1 (99,500,000 quote). DAVE'S `claim` 1 IS ACCEPTED: the proceeds, 999,999 base, are paid; the order stays on the book and its interest stays on the order (no figure moves). Carol sells 89,000,000 more (8,855,500,000 quote): the order is filled. HIS `claim` 1 IS ACCEPTED AGAIN: 89,000,000 base and the order's atom of dust; the order is removed and its interest, 1,687,351,928, is owed to him (`DUE[quote]`, his position's `due`; `interestTaken` counts it). `claimDue(1)`: `pool is lent out`. Bob repays 600,000,000 with a deposit: `claimDue` pays 1,687,351,928.", LENDS),
            true,
            (90_000_000, p(796)),
            (210_000_000, p(792)),
        )
        .same()
        .step("carol", take(1, SELL, 1_000_000, ANY_SELL, 0))
        .same()
        .step("dave", claim(1))
        .same()
        .step("carol", take(1, SELL, 89_000_000, ANY_SELL, 0))
        .same()
        .step("dave", claim(1))
        .same()
        .step("dave", claim_due(1))
        .same()
        .step("bob", to_margin(1, 2, 600_000_000))
        .same()
        .step("dave", claim_due(1))
        .done(),
    );
    let emptied = 7_777_621;
    out.push(
        margins(lent_start(s2("due-cover-excess", &["24", "I19", "K4", "K1", "I1'", "I9"], "THE COVER THAT FAILED NOW SUCCEEDS, ITS EXCESS OWED (19 Dec; the finding `an emptied pool row stops the market`, ended by the due figure: K4, rule 24, I19). The lent-out market of `lend-earn-pool-lent-out` with a small position beside bob's: carol puts in 2,000,000 base, buys 100,000 base on borrowed quote, repays most of it with a deposit of 9,911,004 quote and takes 2,083,000 base out. Alice leaves and claims; three thirty-day clock steps carry the debt past the row. DAVE EMPTIES THE ROW: `claim` 2 is paid 843,746,303; his `enterInProportion` of 443,621,090 quote (3,617,379 base and 443,621,054 quote go in) puts in what `claim` 1 then takes, 843,746,303: the POOL row holds 82 atoms of quote. 1,084,473 s later alice's `poke` charges the interest and K1 covers carol, who is outside her line by then: 3,293 of her base are sold to the pool for 329,327 quote (3,299 base leave her margin row with the fee and the penalty; the reward, 1, goes to alice); 329,228 repay her whole debt without leaving the row, and THE EXCESS, 99, IS MORE THAN THE ROW HOLDS: IT IS OWED TO HER (`DUE[quote]` 99 and her position's `due` 99; `held` is not raised: 13,700 base, 0 quote; no transfer). Until today that transfer failed in the ledger, and with it every action that makes the market's clock step, for good. THE MARKET GOES ON. Bob's margin `take` in the same block is refused in its own rule's words, `pool is lent out` (rule 9m: the borrow is the take's means and the row does not hold it). Carol takes all her collateral out, `toSpot` 13,700 base: a due figure is neither collateral nor set against debt, and her position row stays for it. Her `claimDue(1)` is `pool is lent out` (82 beside 99). Bob's deposit of 1,000 quote repays into the row; her `claimDue` is paid 99 (data word `due`); again: `nothing to claim`. (An excess the row holds is paid as before: the typed test `an_emptied_pool_row_does_not_stop_the_market` has both, second by second.) 19 DEC, RULING C (3), ONE READING OF THE DEBT LIMIT: the slices of this market stop 2,101 quote atoms sooner (the limit is of the reserve above its floor) and the row holds as much more before dave's entry. The entry was 443,623,112 and left the row 12 atoms; it is made 2,022 smaller so that the row is again all but emptied (82) and the excess of 99 is owed as before.", LENDS), bid, bid), "carol")
            .step("carol", to_margin(1, 1, 2_000_000))
            .step("carol", take_m(1, BUY, 100_000, ANY_BUY, 0))
            .step("carol", to_margin(1, 2, 9_911_004))
            .step("carol", to_spot(1, 1, 2_083_000))
            .at(1020)
            .step("alice", exit(1, 999_000_000, (0, 0)))
            .at(1620)
            .step("carol", poke(1))
            .step("alice", claim_exit(1))
            .at(2_593_621)
            .step("alice", poke(1))
            .at(5_185_621)
            .step("alice", poke(1))
            .at(emptied)
            .step("alice", poke(1))
            .same()
            .step("dave", claim(2))
            .same()
            .step("dave", enter_in(1, 2, 443_621_090, u64::MAX))
            .same()
            .step("dave", claim(1))
            .at(emptied + 1_084_473)
            .step("alice", poke(1))
            .same()
            .step("bob", take_m(1, BUY, 1_000, ANY_BUY, 0))
            .then(|v| {
                let n = v.most("carol", 1, 17_000, |n| to_spot(1, 1, n));
                vec![("carol", to_spot(1, 1, n))]
            })
            .step("carol", claim_due(1))
            .step("bob", to_margin(1, 2, 1_000))
            .step("carol", claim_due(1))
            .step("carol", claim_due(1))
            .done(),
    );
    out
}

fn lenders() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(
        long(
            s2("lend-place-refusals", &["6L", "6m", "20", "I11", "I15"], "6L: a lend order (`kind` 2) and every refusal of its own, in order. While LEND is closed: `lending not open`. Carol borrows; LEND opens. In margin mode a lend order is `margin cannot rest` like any order (planted: it rests). Carol, who owes: `borrower cannot lend`. `lend too small` is judged in the token offered against the pool's reserve of it as it stands (0.1%): the least bid at 99 and the least ask at 101 are found by asking the model; one atom less is refused, and a bid that is too small AND would cross is `lend too small` (the order of the checks); the least bid at 101 `would cross`. An accepted lend order sends stage 1's events and transfer and, with them, 9 (the level's `SL`), 11 (its `sl`, `gacc0`) and 10 (`lendOrders`); a second order on the level adds to `SL`; the lend book in the final answers has one entry a level.", DEBT)
            .usual()
            .step("dave", lend(1, BUY, 2_000_000, p(792))),
            "carol",
            100_000_000,
            10_000_000,
        )
        .step("ex", set_open(LENDS))
        .step("dave", order(1, 1, BUY, 2_000_000, p(792), 2))
        .step("carol", lend(1, BUY, 2_000_000, p(792)))
        .then(|v| {
            let bid = v.least("dave", 1, 2_000_000, |n| lend(1, BUY, n, p(792)));
            vec![
                ("dave", lend(1, BUY, bid - 1, p(792))),
                ("dave", lend(1, BUY, 500_000, p(900))),
                ("dave", lend(1, BUY, bid, p(900))),
                ("dave", lend(1, BUY, bid, p(792))),
                ("alice", lend(1, BUY, bid, p(792))),
            ]
        })
        .then(|v| {
            let ask = v.least("dave", 1, 2_000_000, |n| lend(1, SELL, n, p(840)));
            vec![
                ("dave", lend(1, SELL, ask - 1, p(840))),
                ("dave", lend(1, SELL, ask, p(840))),
            ]
        })
        .done(),
    );
    out.push(
        s2("role-one-at-a-time", &["I15", "6L", "9m", "7L", "L2", "15"], "I15: in one market an account lends or borrows, never both, and is free to change sides once the order or the debt is gone. Dave lends a bid. His margin take that needs a borrow is `lender cannot borrow` (planted: accepted); a margin take he can pay for from his margin account is accepted (it borrows nothing). He cancels the lend order (nobody owes: it is free), `lendOrders` is 0 (planted: the count is not lowered, and the next step is refused), and now the same take borrows. Owing, his lend order is `borrower cannot lend`. He pays all back and lends again.", LENDS)
        .usual()
        .step("dave", lend(1, BUY, 2_000_000, p(792)))
        .step("dave", open_margin(1, 1))
        .step("dave", open_margin(1, 2))
        .step("dave", to_margin(1, 1, 50_000_000))
        .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
        .step("dave", to_margin(1, 2, 200_000_000))
        .step("dave", take_m(1, BUY, 1_000_000, ANY_BUY, 0))
        .step("dave", cancel(1))
        .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
        .step("dave", lend(1, BUY, 2_000_000, p(792)))
        .step("dave", pay_back(1, 0, ANY_SELL))
        .step("dave", lend(1, BUY, 2_000_000, p(792)))
        .done(),
    );
    let six = |v: V| {
        [792u64, 784, 776, 768, 760, 752]
            .into_iter()
            .fold(v, |v, at| v.step("dave", lend(1, BUY, 2_000_000, p(at))))
    };
    out.push(
        long(
            six(s2("threshold-walk", &["C6", "W", "L1", "I11", "C1", "C2"], "C6: who earns, and how the earning set follows the threshold. `earnStep` is 1 in this vector's config (the default is 4), so the lag shows. Dave lends six bids, at 99 down to 94. Bob borrows about 1.2% of the pool's quote; his buy pushes the pool to the band's edge, 102.5. THE THRESHOLD is taken at the REFERENCE reserves (the average, still near 100 a second later): the pool's part down to 99 and to 98 is less than the debt, so those two levels earn; with them the pool's part down to 97 covers the debt, so 97 and the three behind it do not. The edge moves ONE level a clock step: 99, then 98, then it rests (event 7's `earnM`, `earnX` and `lendIn`; event 9 for the level that flips, settled first). (Planted: the pool's part taken at the pool's own price, 102.5: the pool alone covers the debt before 99 and nobody earns. Planted: no `earn_step`: the edge is at 98 at once.) An hour later the average has followed the pool to 102.5 and the pool's part alone covers the debt: the edge goes back a level a clock step, 99, then none, and each level is settled as it stops earning (event 9's `gacc`). Carol sells the price back to 100; an hour later the two levels earn again. Bob repays all: nothing is owed, so nobody earns: back a level a clock step.", LENDS)
            .defaults(&[("earnStep", 1)])
            .usual()),
            "bob",
            300_000_000,
            20_000_000,
        )
        .step("carol", poke(1))
        .step("carol", poke(1))
        .step("carol", poke(1))
        .wait(3_600)
        .step("carol", poke(1))
        .step("carol", poke(1))
        .step("carol", take(1, SELL, 12_270_403, ANY_SELL, 0))
        .wait(3_600)
        .step("carol", poke(1))
        .step("carol", poke(1))
        .step("bob", to_margin(1, 2, 2_100_000_000))
        .step("carol", poke(1))
        .step("carol", poke(1))
        .done(),
    );
    out.push(
        long(
            s2("lend-earn-settle", &["L1", "C4", "C6", "7L", "8", "I11", "I1'"], "Lenders' earnings: C4's split, L1 at a join, at a fill and at a closing generation, interest by size, and `claim` paying it. Dave lends a bid at 99. Bob borrows about 1.2% of the pool's quote and carol sells the price back to 100, so the level earns. An hour: C4 charges the debt and splits it: a quarter to the pool, and of the rest the part of the debt that stands on earning lend orders (`min(LIN, SD) / SD`) to `OWED`, counted per lendable atom in `A` (event 7's `acc`, `owed`); the rest to the pot. Carol joins the level: L1 settles it FIRST (event 9's `gacc` and `snapA`), so her `gacc0` is the level's `gacc` and she earns nothing of the hour before. An hour. Alice sells into the level: L1 settles it at the size it had BEFORE the fill (planted: at the size the fill left). An hour. Dave claims: his proceeds as stage 1, and his interest POOL -> SPOT (`interest`), `itaken` and `OWED` follow (planted: `itaken` not raised, and the second claim pays again; planted: `OWED` not lowered; planted: the pool takes no cut); a second claim is `nothing done`. Alice sells the rest of the level: the generation CLOSES: it is settled, leaves the lend index and `LIN` (planted: its size stays in `LIN`), and its orders keep what they earned. An hour later nothing more is theirs. Each claims: proceeds and interest, two parts to dave for one to carol over the time both lent; the orders go and `lendOrders` is 0.", LENDS)
            .usual()
            .step("dave", lend(1, BUY, 3_000_000, p(792))),
            "bob",
            300_000_000,
            20_000_000,
        )
        .step("carol", take(1, SELL, 12_270_403, ANY_SELL, 0))
        .wait(3_600)
        .step("carol", poke(1))
        .step("carol", lend(1, BUY, 1_500_000, p(792)))
        .wait(3_600)
        .step("alice", take(1, SELL, 7_000_000, ANY_SELL, 0))
        .wait(3_600)
        .step("dave", claim(1))
        .step("dave", claim(1))
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(3_600)
        .step("carol", poke(1))
        .step("carol", claim(2))
        .step("dave", claim(1))
        .done(),
    );
    out.push(
        long(
            s2("lend-earn-pool-short", &["7L", "8", "18s", "C4", "I1'", "I8"], "What run 5's 22:30 decisions made of the case that showed 7L's `pool is lent out` (the refusal is kept; THIS vector no longer reaches it; since 19 Dec `lend-earn-pool-lent-out` does, by play). A market whose queue may pay a whole pool in ten minutes and whose rate is 500% a year, charged for up to 30 days at once (`exitRatePpm` 1,000,000, `exitDay` 600, the three rate figures 5,000,000, `accrueMax` 2,592,000, both margins 5,110,000 so that rule 21's tie holds). Dave lends a bid at 99; bob borrows 1.2% of the pool's quote. Alice, the only member, asks to leave with 999 of every 1,000 of her shares. UNTIL 22:30 the slice paid the pool out down to what is lent (18b's floor), thirty days of interest then carried the debt past the reserve, bob could not be covered in full and the POOL row could not pay dave's interest. NOW (C) the slice takes the reserve no further than leaves what is lent within the debt limit (half the reserve): alice is paid 975,127,108 of her 999,000,000 shares and the rest waits, earning. Thirty days on carol's `poke` charges the interest (B: in full, bob can still be covered in full after it) and K1 follows it in the same step (A): bob's deposit repays, two cover steps sell collateral into dave's bid and the pool, carol is paid the reward. Dave's `claim` is paid out of a row that holds it. \"No default\" holds after every step (the runner asks it).", LENDS)
            .defaults(&[
                ("exitRatePpm", 1_000_000),
                ("exitDay", 600),
                ("rateFloorPpm", 5_000_000),
                ("rateInitialPpm", 5_000_000),
                ("rateCeilingPpm", 5_000_000),
                ("accrueMax", 2_592_000),
                // Run 5 (rule 21's tie): thirty days at 500% in one clock step is a
                // tenth of a cushion of 4.11, no less.
                ("maintenanceMarginPpm", 5_110_000),
                ("creationMarginPpm", 5_110_000),
            ])
            .usual()
            .step("dave", lend(1, BUY, 3_000_000, p(792))),
            "bob",
            300_000_000,
            20_000_000,
        )
        .step("carol", take(1, SELL, 12_270_403, ANY_SELL, 0))
        .step("alice", exit(1, 999_000_000, (0, 0)))
        .wait(600)
        .step("carol", poke(1))
        .step("alice", claim_exit(1))
        .wait(2_592_000)
        .step("carol", poke(1))
        .step("dave", claim(1))
        .done(),
    );
    // 19 Dec, a finding on the coordinator's decision on the three from the service, 3: BOTH
    // refusals `pool is lent out` are reached by play, where a lend level many times the
    // pool takes most of the interest.
    for (name, rules, note, first) in [
        ("lend-earn-pool-lent-out", ["7L", "C4", "I1'", "18b"], "7L's `pool is lent out`, REACHED BY PLAY (19 Dec, a finding on the coordinator's decision on the three from the service, 3). A lender's interest is paid in tokens out of the POOL row; what the borrowers were charged is not in the row before they repay. I1': the row holds R + F + OWED + EXITDUE - SD of a token, so it holds all it owes its lenders and its leavers exactly while SD <= R + F. A borrow and a slice keep SD within the debt limit of R; interest does not: C4's bound asks that the weakest can be covered in full, and W's levels count in that. The market of `lend-earn-pool-short` (the queue may pay a whole pool in ten minutes; 500% a year, thirty days a clock step; a cushion of 4.11) with dave's lending a hundred times larger, in two lend bids at 99 (orders 1 and 2, 150,000,000 base each: 29,700,000,000 quote). Bob borrows 1,243,525,905 quote; alice exits 999,000,000 of the 1,000,000,000 shares, the queue pays her down to the debt limit (rule C: the pool keeps 2,487,289,201 quote) and she claims hers. Dave's level is twelve times the pool and C4's split gives it most of the interest: three thirty-day clock steps carry SD to 3,493,328,679 beside R + F = 2,487,289,201 + 562,452,665; OWED is 1,687,351,929 and the row is 443,586,813 short of it. Nobody is outside a line (bob's collateral is ample and he counts dave's level): no cover is made. THE ROW PAYS WHOEVER ASKS FIRST: dave's `claim` for order 2 is paid 843,675,964. His `claim` for order 1 is `pool is lent out` (planted, not asked: the transfer fails in the ledger): the order stays on the book and the claim would do nothing else. (Until 19 Dec his `cancel` and `cancelAll` were refused alike, steps 15 and 16 of this vector as it stood; since the due figure a lender free to leave leaves and the interest the row cannot pay is owed to him: the vectors `due-lender-leaves` and `due-lender-leaves-all`.) Bob repays 400,000,000 with a deposit: the claim is still refused. 50,000,000 more: it is paid 843,675,964. Nothing is lost; the interest waits for repayments.", true),
        ("exit-claim-pool-lent-out", ["18b", "C4", "I1'", "7L"], "18b's `pool is lent out`, REACHED BY PLAY (19 Dec, the same finding as `lend-earn-pool-lent-out`, whose note has the reasoning): the same market, but alice does NOT claim what the queue paid her: 975,139,072 base and 97,513,951,263 quote stay in the POOL row as EXITDUE. After the three thirty-day clock steps the row holds 443,586,400 less than OWED + EXITDUE, and it pays whoever asks first: dave's two claims are paid 843,675,757 each, and alice's `claimExit` is then `pool is lent out` (planted, not asked: the transfer fails in Tokens): a lender's interest was paid out of what the slices put aside for a leaver. Bob repays 400,000,000 with a deposit: still refused. 50,000,000 more: she is paid.", false),
    ] {
        let mut v = lent_market(
            s2(name, &rules, note, LENDS),
            first,
            (150_000_000, p(792)),
            (150_000_000, p(792)),
        );
        let asks = if first {
            // (The row pays the first claim. Since the due figure, 19 Dec, the order's
            // `cancel` and `cancelAll` are no longer refused: the vectors `due-...`.)
            v = v.same().step("dave", claim(2));
            ("dave", claim(1))
        } else {
            v = v
                .same()
                .step("dave", claim(1))
                .same()
                .step("dave", claim(2));
            ("alice", claim_exit(1))
        };
        out.push(
            v.same()
                .step(asks.0, asks.1.clone())
                .same()
                .step("bob", to_margin(1, 2, 400_000_000))
                .same()
                .step(asks.0, asks.1.clone())
                .same()
                .step("bob", to_margin(1, 2, 50_000_000))
                .same()
                .step(asks.0, asks.1)
                .done(),
        );
    }
    out.extend(dues());
    // A position that stands on a lend level: carol owes 9% of the pool's
    // quote, so the pool alone holds little; bob takes his collateral back
    // to `slack` atoms inside his line, which counts dave's bid at 99.
    let needed = |v: V, slack: u64| {
        long(
            long(
                v.usual()
                    .step("alice", post(1, SELL, 100_000_000, p(801)))
                    .step("dave", lend(1, BUY, 50_000_000, p(792)))
                    .step("dave", lend(1, BUY, 50_000_000, p(640))),
                "carol",
                500_000_000,
                90_000_000,
            ),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n - slack))]
        })
    };
    out.push(
        needed(s2("lend-leave-free", &["L2", "7L", "7", "M3", "W", "I11"], "L2 and 7L: when a lend order may leave, and what it is paid. Dave lends a bid at 99 and one at 80. Carol owes 9% of the pool's quote; bob's position is at its line and stands on the bid at 99 (it does not reach the one at 80). Dave's `cancel` of the bid at 99 is `notice needed`: the weakest position would be outside its line without it (planted: accepted). `cancelAll` cancels his free order, the bid at 80, and SKIPS the locked one: it answers cancelled 1, more false (planted: 2). An hour passes and the level earns. Bob repays with a deposit; the weakest is now carol, who is inside her line without the bid: dave's `cancel` is accepted and pays what remains of the order as stage 1 and its interest POOL -> SPOT (planted: no interest); nothing is charged. (L2's other cases: nothing owed, in `role-one-at-a-time`; a closed generation, in `lend-earn-settle`; a notice that has ended, in `notice-thins`.)", LENDS), 0)
        .step("dave", cancel(2))
        .step("dave", cancel_all(1))
        .wait(3_600)
        .step("carol", poke(1))
        .step("bob", to_margin(1, 2, 600_000_000))
        .step("dave", cancel(2))
        .done(),
    );
    // 19 Dec, the coordinator's answer on rule C's shapes, (a): L2 for `cancel` is read after
    // the action's clock step and K1.
    out.push({
        let mut v = needed(s2("lend-leave-after-covers", &["L2", "7L", "7", "K1", "K3", "M3"], "L2 IS READ AFTER THE ACTION'S CLOCK STEP AND K1 (19 Dec, the coordinator's answer on rule C's shapes, (a)): `notice needed` is decided from the state the `cancel` is made in, as `cancelAll` decides it for each order. Dave lends a bid at 99 (order 2) and one at 80 (order 3); bob, erin and frank each stand at their line on the bid at 99; none reaches the one at 80; no notice is given. An hour passes: its interest puts all three outside. Carol's `poke` charges it and the clock's K1 covers two (an action has two cover steps); the third is still outside. In the same block (no clock step, so the action's two steps are its own): dave's `cancel` of the bid at 99 makes K1's cover of the third, and with nobody outside the bid is still NEEDED: `notice needed`, and as a refused action changes nothing the cover does not stand. His `cancel` of the bid at 80 makes the same cover, and with nobody outside the bid at 80 is free: it leaves and is paid, and the cover stands. The bid at 99 is `notice needed` again. Planted (`LeaveReadsFirst`: L2 read before K1, as until 19 Dec): the `cancel` of the bid at 80 is `notice needed` while the third is outside, though the action's own cover would have freed it.", LENDS), 0);
        for who in ["erin", "frank"] {
            v = long(v.fund(who, 1, 1_000_000_000_000), who, 10_000_000, 5_000_000).then(|v| {
                let n = v.most(who, 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![(who, to_spot(1, 1, n))]
            });
        }
        // A day: the average has come to the pool's price; each takes back to its line again.
        v = v.wait(86_400).step("carol", poke(1));
        for who in ["bob", "erin", "frank"] {
            v = v.same().then(|v| {
                let n = v.most(who, 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![(who, to_spot(1, 1, n))]
            });
        }
        v.wait(3_600)
            .step("carol", poke(1))
            .same()
            .step("dave", cancel(2))
            .same()
            .step("dave", cancel(3))
            .same()
            .step("dave", cancel(2))
            .done()
    });
    // 19 Dec, the coordinator's decision on the three from the service, 1: `cancelAll` examines
    // the first 64 of the sender's orders of the market and says whether more remain.
    out.push({
        let mut v = s2("lend-leave-bound", &["7b", "L2", "7L", "7", "M3", "W"], "RULE 7b, WHAT `cancelAll` READS (19 Dec, the coordinator's decision on the three from the service, 1): it examines the first 64 of the sender's orders of the market in the order of their ids (twice the 32 it may cancel; the index is owner, market, order id, and one row more is read to answer `more`), cancels of them what may leave, at most 32, and answers `{ cancelled, more }`: `more` is true when an order of the sender's in the market lies beyond the last one it judged. Dave lends 64 bids at 99 (orders 2 to 65, 1,100,000 base each; a lend order is no smaller than a thousandth of the pool's reserve) and rests an ordinary bid at 80 after them (order 66); erin rests 64 ordinary bids at 75 (orders 67 to 130) and lends an ask at 112.5 after them (order 131). Carol owes 9% of the pool's quote and bob's position is at its line: it counts the level at 99, and without any ONE of dave's 64 it is outside, so each is `notice needed` (L2). Dave's `cancelAll` examines the 64, none may leave, and order 66, which may, is beyond them: it is NOT cancelled and the answer is cancelled 0, more true (planted, reads on past the 64: it takes order 66 and answers 1, false; the step's check names the order and its number, 65). His `cancel` of order 66 by its id cancels it; his next `cancelAll` has nothing beyond the 64 and is `nothing done`. Bob repays with a deposit and an hour passes. THE PLAIN CASE: erin's `cancelAll` examines her first 64, the ordinary bids; her lend order is beyond them, so the action makes NO clock step (no `clockChanged`; planted: it makes one) and cancels 32: cancelled 32, more true. Again: 33 orders are hers, the lend order among them: this action makes the clock step (the hour's interest is charged here) and K1, cancels the other 32 bids, and the lend order is left at the limit: 32, more true. Again: the lend order, free (nothing is owed of base), leaves: 1, more false.", LENDS)
            .usual()
            .step("alice", post(1, SELL, 100_000_000, p(801)));
        for _ in 0..64 {
            v = v.step("dave", lend(1, BUY, 1_100_000, p(792)));
        }
        v = v
            .step("dave", post(1, BUY, 1_000_000, p(640)))
            .fund("erin", 1, 1_000_000_000_000)
            .fund("erin", 2, 1_000_000_000_000);
        for _ in 0..64 {
            v = v.step("erin", post(1, BUY, 1_000_000, p(600)));
        }
        v = v.step("erin", lend(1, SELL, 2_000_000, p(900)));
        long(
            long(v, "carol", 500_000_000, 90_000_000),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .step("dave", cancel_all(1))
        .same()
        .step("dave", cancel(66))
        .same()
        .step("dave", cancel_all(1))
        .same()
        .step("bob", to_margin(1, 2, 600_000_000))
        .wait(3_600)
        .step("erin", cancel_all(1))
        .same()
        .step("erin", cancel_all(1))
        .same()
        .step("erin", cancel_all(1))
        .done()
    });
    // Run 5, the coordinator's 21:50 decision, C: NO THINNING. (`notice-thins`, the vector of
    // the thinning commitment, is retired with the rule; commit 4954408f82 has it.)
    out.push(
        needed(s2("notice-whole", &["16", "16b", "W", "L2", "C3", "7L", "M3", "K1", "K3", "14", "I11"], "Rules 16 and 16b with NO THINNING (run 5, the coordinator's 21:50 decision, C). Bob's position stands on dave's lend bid at 99 (order 2, 50,000,000 quote). Rule 16's refusals first: another account's `giveNotice` is `not owner`; of an order that is not there `no order`; of an ordinary order `not lendable`; of dave's bid at 80, which nobody needs, `not needed`. Bob adds 20,000 base. Dave gives notice for order 2 at 1,018: its end is 87,418, fixed; the level's row is SL 4,950,000,000 and SN 4,950,000,000; again it is `notice given`. From there THE ORDER COUNTS WHOLE UNTIL IT HAS LEFT and earns nothing (44 of interest at the notice, 44 when it leaves). `endNotice` before the end is `no notice`; dave's `cancel` is `notice needed`. THE DAY PASSES WITH NO COVER: `cover` is `nothing to cover` twelve hours on and 100 s before the end, where `cancel` and `endNotice` are still refused. AT THE END (87,422) alice's `endNotice`, anybody's, is the order's LEAVING: the cover its leaving causes is made FIRST, at the state before it leaves: bob, the least after which he is inside his line WITHOUT the order: 2,183,982 base sold for 218,194,367 quote, penalty 2,183 to the pool's fee pot, nobody rewarded. Then the order leaves the count (SL 0, SN 0) and rests on as an ordinary order; nobody is outside: `endNotice` again is `no notice`, `cover` is `nothing to cover`, and dave's `cancel` takes the order with its 44 of interest. Planted: `NoticeCountedLess` (the level counts the noticed shares as nothing: bob is outside from the notice on), `LeavesBeforeCovers` (the order leaves and bob is outside: I18), `NoticedEarns` and `EndNoticeKeepsWeight` (I11).", LENDS), 0)
        .step("carol", give_notice(2))
        .step("dave", give_notice(9))
        .step("alice", give_notice(1))
        .step("dave", give_notice(3))
        .step("bob", to_margin(1, 1, 20_000))
        .step("dave", give_notice(2))
        .step("dave", give_notice(2))
        .step("bob", end_notice(2))
        .step("bob", end_notice(9))
        .step("dave", cancel(2))
        .wait(43_200)
        .step("carol", cover(1, 1))
        .wait(43_100)
        .step("carol", cover(1, 1))
        .same()
        .step("dave", cancel(2))
        .same()
        .step("alice", end_notice(2))
        .wait(100)
        .step("alice", end_notice(2))
        .same()
        .step("alice", end_notice(2))
        .same()
        .step("carol", cover(1, 1))
        .same()
        .step("dave", cancel(2))
        .done(),
    );
    out.push({
        let mut v = needed(s2("notice-leave-waits", &["16", "7L", "7", "W", "K1", "K3", "M3", "I13"], "A LEAVING THAT DOES NOT FIT ONE ACTION (run 5, the coordinator's 21:50 decision, C, with E of 22:30). Bob, erin and frank each stand on dave's lend bid at 99 (order 2) with 20,000 base to spare; dave gives notice and the day passes. At the end his `cancel` is the order's leaving, and all three need the order. An action has two cover steps: frank (1,872,929 base for 188,440,870 quote) and erin (1,764,260 for 176,861,511) are covered, each by the least after which it is inside its line without the order, penalty to the pool's fee pot, nobody rewarded; bob has had no step: THE CANCEL IS ACCEPTED WITH NOTHING OF THE ORDER MOVED, the covers stand and event 18 names the order (action 3, order 2). Pressed again in the same block: bob's cover (1,657,546 for 165,595,931), and the order leaves with its interest; nobody is outside. A third press is `no order`. Planted: `LeavePastBound` (the first press takes the order and bob is outside: I18), `LeavesBeforeCovers` (no cover at all: I18 names frank).", LENDS), 0);
        for who in ["erin", "frank"] {
            v = long(v.fund(who, 1, 1_000_000_000_000), who, 10_000_000, 5_000_000).then(|v| {
                let n = v.most(who, 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![(who, to_spot(1, 1, n))]
            });
        }
        for who in ["bob", "erin", "frank"] {
            v = v.same().step(who, to_margin(1, 1, 20_000));
        }
        v.same()
            .step("dave", give_notice(2))
            .wait(86_400)
            .step("dave", cancel(2))
            .same()
            .step("dave", cancel(2))
            .same()
            .step("dave", cancel(2))
            .done()
    });
    out
}

// ----- Run 5: the coordinator's (xi) to (xiv) ---------------------------------------------

fn run5_small() -> Vec<(String, Value)> {
    let mut out = vec![];
    // (xiv)
    out.push(
        short(
            long(s2("repay-too-little", &["M2", "12", "9m", "15", "23", "M1"], "M2 with run 5's refusal (the coordinator's (xiv)): a repayment that would lower the debt by nothing is refused, `too little to repay`. Bob borrows quote; in the block of his borrow a share is one atom's worth and a deposit of ONE atom repays one atom. Dave sells borrowed base. An hour later interest has been charged on both debts: ONE atom burns shares worth a little under an atom and would lower `SD` by nothing. It is refused where the action ITSELF brings what repays: bob's `toMargin` of one quote atom; dave's margin buy of one base atom (what the trade delivers repays, rule 9m step 4); dave's `payBack` of one atom. Two atoms are accepted (bob's `toMargin`, dave's buy): `SD` falls by one and the other atom goes to the pot. It is NOT refused where the action only FOUND the atom in the margin row (M1): carol sends one quote atom into bob's margin row, twice; bob's `credit` counts it and it repays, lowering nothing (the atom goes to the pot), and so does his `toMargin` of BASE, the token he does not owe (the second atom and that `toMargin` in the block of his `credit`: no clock step looks at his row before it). Nobody's action is refused by an atom somebody else sent (actions-2.md, M2, the run 5 line). (Planted: the repayment that lowers nothing is accepted where the action brought it.)", DEBT).usual().wallet("carol", 2, 2), "bob", 10_000_000, 5_000_000)
                .same()
                .step("bob", to_margin(1, 2, 1)),
            "dave",
            1_000_000_000,
            5_000_000,
        )
        .wait(3_600)
        .step("carol", poke(1))
        .step("bob", to_margin(1, 2, 1))
        .step("bob", to_margin(1, 2, 2))
        .step("dave", take_m(1, BUY, 1, ANY_BUY, 0))
        .step("dave", pay_back(1, 1, ANY_BUY))
        .step("dave", take_m(1, BUY, 2, ANY_BUY, 0))
        .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 1))
        .step("bob", credit(1))
        .same()
        .step("carol", move_tokens(2, "carol.carol.0.0", "ex.bob.17.1", 1))
        .same()
        .step("bob", to_margin(1, 1, 1_000))
        .done(),
    );
    // (xiii)
    out.push(
        s2("role-filled-lender", &["I15", "9m", "8", "7L", "6L"], "I15 and the words of its refusal (run 5, the coordinator's (xiii)): a lender whose order was filled whole stays a lender of the market until he claims, and the refusal says what he can do. Dave lends a bid at 99. His margin take that needs a borrow is `lender cannot borrow`: the order is on the book. Alice sells through the level: the order is filled whole, its generation closes, and dave has not claimed: `lendOrders` is still 1. The same take is now `claim filled lend orders first` (planted: `lender cannot borrow`, which does not say that a claim is all it takes; planted: accepted). He lends a second bid, at 97: with an order on the book the text is `lender cannot borrow` again. He cancels it (nobody owes: it is free) and the text is the claim's again. He claims: the proceeds, `lendOrders` 0, and the same take borrows.", LENDS)
            .usual()
            .step("dave", lend(1, BUY, 2_000_000, p(792)))
            .step("dave", open_margin(1, 1))
            .step("dave", open_margin(1, 2))
            .step("dave", to_margin(1, 1, 50_000_000))
            .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
            .step("alice", take(1, SELL, 10_000_000, ANY_SELL, 0))
            .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
            .step("dave", lend(1, BUY, 2_000_000, p(776)))
            .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
            .step("dave", cancel(2))
            .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
            .step("dave", claim(1))
            .step("dave", take_m(1, BUY, 5_000_000, ANY_BUY, 0))
            .done(),
    );
    // The coordinator's 19:40 line: a noticed order earns nothing, and the
    // level's notices re-base ((xii) withdrawn before it).
    let stands = |v: V, base: u64| {
        let mut v = v.usual().step("alice", post(1, SELL, 100_000_000, p(801)));
        for _ in 0..(50_000_000 / base) {
            v = v.step("dave", lend(1, BUY, base, p(792)));
        }
        long(
            long(v, "carol", 500_000_000, 90_000_000),
            "bob",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
    };
    // Run 5, the coordinator's 21:50 decision, D: a notice's end is fixed when it is given.
    // (`notice-run-out` and `notice-rebase`, the vectors of the level's batches of notices,
    // are retired with the batches; commit 4954408f82 has them.)
    out.push(
        stands(s2("notice-end-fixed", &["16", "16b", "21", "L2", "7L", "W", "K3", "I11"], "A NOTICE'S END IS FIXED WHEN IT IS GIVEN (run 5, the coordinator's 21:50 decision, D). Dave has two orders of 25,000,000 quote on the bid at 99 and bob stands on both. Dave gives notice for order 2 at 1,014: its end is 87,414. In the same block the market's `noticeSecs` becomes 3,600 (rule 21), and dave gives notice for order 3: its end is 4,614. At 4,714 order 2 is still under notice (`cancel` is `notice needed`, `endNotice` is `no notice`): the changed period is for the notices given after it. Order 3 has ended: its `cancel` covers bob first (1,301,119 base for 130,105,151 quote) and takes it; the level's row is SL 2,475,000,000, SN 2,475,000,000: order 2 still counts whole. At 87,414 dave's `cancel` of order 2: K1 covers bob, whom a day's interest put outside (100,078 base for 9,993,269 quote), then the cover its leaving causes (782,909 for 78,108,307), and it leaves. Planted: `NoticeEndFollows` (order 2's end becomes 4,614 with the change: its `cancel` at 4,714 is taken).", LENDS), 25_000_000)
        .step("bob", to_margin(1, 1, 20_000))
        .step("dave", give_notice(2))
        .same()
        .step("ex", set_params(1, &[("noticeSecs", 3_600)]))
        .same()
        .step("dave", give_notice(3))
        .wait(3_700)
        .step("dave", cancel(2))
        .same()
        .step("alice", end_notice(2))
        .same()
        .step("dave", cancel(3))
        .wait(82_700)
        .step("dave", cancel(2))
        .done(),
    );
    // (xi)
    out.push(
        long(
            s2("bounds-lend-order", &["I13", "7L", "8", "7", "L1"], "I13 for a lend order's `claim` and `cancel` (actions-2.md section 6; run 5, the coordinator's (xi)): 7L pays stage 1's transfers and ONE more, the interest. Dave (twice) and carol lend three bids on one level, 98.875, and dave one at 98; bob borrows and the levels come to earn. Alice sells through the first level and into the second: the first is left with 3 quote atoms, too little to buy one base atom, and its generation closes with them; the second is filled in part. A poke moves the earning set on, and an hour passes. Carol's and dave's claims of the two small orders send 2 transfers each (the proceeds, the interest; their part of the 3 atoms is 0). Dave's claim of the LAST order of the closed generation sends 5: the proceeds, what remains (1 atom), stage 1's sweep of the generation, which is two transfers (2 quote atoms of what was offered and 1 base atom of proceeds, both to the pool's pot), and the interest. That is one more than the 4 the coordinator's (xi) counts; it is this corner only (the last order of a closed generation that kept something of what it offered), and the model's checker holds 5 there and 4 everywhere else (section 6, the run 5 line). Dave's cancel of the order on the second level, the last of an OPEN generation, sends 4: what remains, the proceeds, the dust of the proceeds, the interest. (Planted: the interest paid in two transfers: I13 fails.)", LENDS)
                .usual()
                .step("dave", lend(1, BUY, 4_000_007, p(791)))
                .step("carol", lend(1, BUY, 1_011_383, p(791)))
                .step("dave", lend(1, BUY, 1_011_383, p(791)))
                .step("dave", lend(1, BUY, 3_000_000, p(784))),
            "bob",
            300_000_000,
            20_000_000,
        )
        .step("carol", take(1, SELL, 12_270_403, ANY_SELL, 0))
        .wait(3_600)
        .step("carol", poke(1))
        .step("alice", take(1, SELL, 17_500_000, ANY_SELL, 0))
        .step("carol", poke(1))
        .wait(3_600)
        .step("carol", claim(2))
        .step("dave", claim(3))
        .step("dave", claim(1))
        .step("dave", cancel(4))
        .done(),
    );
    out
}

// ----- Run 5: the coordinator's 22:30 decisions A, B, C ------------------------------------

/// C4's bound (B): no interest past what the weakest can pay; `penalty`: the market's
/// `penaltyPpm` (1,000 the default; 100,000 where the bound's ppm more is 111, not 101).
/// The crowd of `interest-bound`: bob's short (and dave's, with collateral to spare) on a
/// market with one cover step an action; `pokes` thirty-day pokes of bob's.
/// SINCE K1 TAKES TURNS (run 5, the coordinator's decision on K1's order, 19 Dec) a short
/// no longer waits behind one long: of two clock steps one covers a position owing base.
/// So the crowd has grown. Four more shorts (erin, frank, gail, hank) stand at their line
/// beside bob, who keeps 1,000 atoms more than the least: every step that covers base
/// takes the weakest of the five, bob is the last of them, and carol's long takes the
/// steps between. Carol goes to her line first and is covered once, an hour on, before
/// the shorts take their collateral back: from there the turn is base's at the odd pokes
/// and quote's at the even ones, and bob has had no step when the eighth poke comes.
fn starved_short(v: V, penalty: u64, pokes: usize) -> V {
    const OTHERS: [&str; 4] = ["erin", "frank", "gail", "hank"];
    let mut v = short(
        short(
            v.defaults(&[
                ("rateFloorPpm", 1_000_000),
                ("rateInitialPpm", 1_000_000),
                ("rateCeilingPpm", 1_000_000),
                ("accrueMax", 2_592_000),
                ("maintenanceMarginPpm", 1_830_000),
                ("creationMarginPpm", 1_830_000),
                ("coversPerAction", 1),
                ("penaltyPpm", penalty),
            ])
            .usual(),
            "dave",
            1_250_000_000,
            2_500_000,
        ),
        "bob",
        400_000_000,
        2_000_000,
    );
    // (Six shorts within the debt limit of the base reserve: 2,500,000 and five of 2,000,000.)
    for who in OTHERS {
        v = short(
            v.fund(who, 2, 1_000_000_000_000),
            who,
            400_000_000,
            2_000_000,
        );
    }
    let mut v = long(v, "carol", 10_000_000, 5_000_000)
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .wait(3_600)
        .step("alice", poke(1))
        .same()
        .then(|v| {
            let n = v.most("bob", 1_001, 1_600_000_000, |n| to_spot(1, 2, n));
            vec![("bob", to_spot(1, 2, n - 1_000))]
        });
    for who in OTHERS {
        v = v.same().then(|v| {
            let n = v.most(who, 1, 1_600_000_000, |n| to_spot(1, 2, n));
            vec![(who, to_spot(1, 2, n))]
        });
    }
    for _ in 0..pokes {
        v = v.wait(2_592_000).step("bob", poke(1));
    }
    v
}

fn interest_bound(name: &str, note: &str, penalty: u64) -> (String, Value) {
    let v = starved_short(
        s2(name, &["C4", "C1", "I16", "K1", "19", "21"], note, DEBT),
        penalty,
        9,
    );
    v.same()
        .step(
            "ex",
            set_params(
                1,
                &[
                    ("rateFloorPpm", 1_000_000),
                    ("rateInitialPpm", 1_000_000),
                    ("rateCeilingPpm", 1_000_000),
                    ("accrueMax", 2_592_000),
                    ("maintenanceMarginPpm", 1_830_000),
                    ("creationMarginPpm", 1_830_000),
                    ("penaltyPpm", penalty),
                ],
            ),
        )
        .wait(6)
        .step("carol", poke(1))
        .wait(3_600)
        .step("carol", poke(1))
        .done()
}

fn run5_clock() -> Vec<(String, Value)> {
    let mut out = vec![];
    // K1 takes turns (the coordinator's decision on K1's order, 19 Dec).
    out.push({
        let v = s2("turn-long-short", &["K1", "C1", "14", "21"], "K1 TAKES TURNS (run 5, the coordinator's decision on K1's order, 19 Dec): a market keeps which token's weakest position its next cover step looks at first (`coverTurn` in the market's clock: 1, quote, at first); a step covers the weakest position outside of the token whose turn it is, or, if nobody owing it is outside, of the other; after a step that covered, the turn is the token it did not cover. A market with one cover step an action (`coversPerAction` 1), a rate of 100% a year and a thirty-day clock step (the config of `interest-bound`). Bob is short 5,000,000 borrowed base and carol long on borrowed quote, each with the collateral taken back to the line. Alice pokes four times, thirty days apart: every poke's interest puts BOTH outside and the clock's K1 has one step. First poke: carol (the turn was quote's; event 8 says it is base's now). Second: BOB (186,828,800 quote sold for 1,868,166 base). Third: carol. Fourth: bob (147,737,811 for 1,477,231). Then `cover` with `max` 2, six seconds on: the clock's step is carol's and the look that follows finds nobody outside: 1. (Planted, the fixed order, quote first always: all four pokes cover carol, bob waits 120 days outside his line while his debt grows from 5,005,000 to 6,864,693, and the last `cover` then sells 401,871,108 of his quote in one step: 67,304,497 more than the two steps with turns, and 67,306 more penalty. The checker names the second poke.)", DEBT)
            .defaults(&[
                ("rateFloorPpm", 1_000_000),
                ("rateInitialPpm", 1_000_000),
                ("rateCeilingPpm", 1_000_000),
                ("accrueMax", 2_592_000),
                ("maintenanceMarginPpm", 1_830_000),
                ("creationMarginPpm", 1_830_000),
                ("coversPerAction", 1),
            ])
            .usual();
        let mut v = long(
            short(v, "bob", 1_000_000_000, 5_000_000),
            "carol",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 1_600_000_000, |n| to_spot(1, 2, n));
            vec![("bob", to_spot(1, 2, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        });
        for _ in 0..4 {
            v = v.wait(2_592_000).step("alice", poke(1));
        }
        v.wait(6).step("alice", cover(1, 2)).done()
    });
    // F of 22:30: K2a, where it alone ends a leg: `payBack`'s sale while a position that
    // has waited for its cover is outside.
    out.push(
        starved_short(
            s2("payback-lend-level-held", &["K2", "15", "K1", "6L", "W", "C4"], "K2a, WHERE IT ALONE ENDS A LEG (run 5, a finding on the coordinator's 22:30 decision, F): `payBack`'s sale, which K1a never stops, while a position that waits for its cover is outside. The crowd of `interest-bound` on a build with LEND: one cover step an action, K1 taking turns (the coordinator's decision on K1's order, 19 Dec): the odd thirty-day pokes cover the weakest of five shorts at their line, the even ones carol's long; bob, the last of the five, is not reached before the ninth, and dave's short has collateral to spare. After the sixth poke alice places a lend order, 2,000,000 base at 98.75, three quarters of a percent over the pool. The seventh poke covers gail. Thirty days after it dave pays back all he owes: the turn is quote's and the clock step's one cover is carol's (904,999 base sold), bob is still outside his line, and bob does not count alice's level (it is beyond what his line reaches). Dave's sale buys 904,999 base from the pool, up to the level's price, and ENDS there: `stopped` 2, 904,999 repaid; the level is not touched. He presses again in the same block: the turn is base's, this action's one cover step is bob's, nobody is outside, and the sale goes on to the end of his debt (3,647,642 base more). (Planted, K2a off: the first press takes alice's level while bob is outside. K2's first sentence planted off changes nothing here: it is K2a alone that ends the leg.)", LENDS),
            1_000,
            6,
        )
        .same()
        .step("alice", lend(1, SELL, 2_000_000, p(790)))
        .wait(2_592_000)
        .step("bob", poke(1))
        .wait(2_592_000)
        .step("dave", pay_back(1, 0, ANY_BUY))
        .same()
        .step("dave", pay_back(1, 0, ANY_BUY))
        .done(),
    );
    // 19 Dec, the coordinator's decision on the three from the service, 2: K2a speaks of a
    // generation's lendable shares (`SL > 0`), not of its lend row.
    out.push({
        let mut v = long(
            long(
                long(
                    s2("payback-lend-level-ended", &["K2", "15", "16b", "K1", "W"], "K2a SPEAKS OF LENDABLE SHARES (19 Dec, the coordinator's decision on the three from the service, 2: the contract's words, a level `whose open generation has SL > 0`, are the rule; the model had read the generation's lend row). A market with one cover step an action, a fixed rate of 100% a year and clock steps of up to thirty days. Bob, carol and dave are long at their lines and count alice's lend bid at 99 (order 2, 20,000,000 base, 1,980,000,000 quote). She gives notice. A day and a second later it has ended, and her `endNotice` is pressed six times: each press makes one cover step (K1's while somebody is outside, then those the leaving causes: 99,948, 99,958, 99,968, 130,850, 130,891 and 130,913 base sold), five are accepted with nothing moved (event 18), and with the sixth the order STOPS BEING LENDABLE (16b): it rests on as an ordinary order in its open generation, whose lend row stays with SL 0, counted in nobody's B. A seventh press is `no notice`. Thirty days later the three are outside their lines. Bob's `payBack` of all he owes: the action's one cover step is made (864,539 base sold for 86,367,460 quote), somebody is still outside, and his sale sells 4,105,162 base to the pool, down to the level's price, and 245,620 to the level, which pays 24,316,380 quote: 432,394,171 repaid, `stopped` 0. Nobody stands on that level: taking from it lowers no position's B, which is all K2a is for. (Planted, K2a by the lend row, the reading before: the sale ENDS at the level, `stopped` 2, 408,077,866 repaid, and bob still owes.) His next `payBack` is `nothing owed`.", LENDS)
                        .defaults(&[
                            ("rateFloorPpm", 1_000_000),
                            ("rateInitialPpm", 1_000_000),
                            ("rateCeilingPpm", 1_000_000),
                            ("accrueMax", 2_592_000),
                            ("maintenanceMarginPpm", 1_830_000),
                            ("creationMarginPpm", 1_830_000),
                            ("coversPerAction", 1),
                        ])
                        .usual()
                        .step("alice", post(1, SELL, 100_000_000, p(801)))
                        .step("alice", lend(1, BUY, 20_000_000, p(792))),
                    "bob",
                    10_000_000,
                    5_000_000,
                ),
                "carol",
                10_000_000,
                5_000_000,
            ),
            "dave",
            10_000_000,
            5_000_000,
        );
        for who in ["bob", "carol", "dave"] {
            v = v.same().then(|v| {
                let n = v.most(who, 1, 15_000_000, |n| to_spot(1, 1, n));
                vec![(who, to_spot(1, 1, n))]
            });
        }
        v = v
            .same()
            .step("alice", give_notice(2))
            .wait(86_401)
            .step("alice", end_notice(2));
        for _ in 0..6 {
            v = v.same().step("alice", end_notice(2));
        }
        v.wait(2_592_000)
            .step("bob", pay_back(1, 0, ANY_SELL))
            .same()
            .step("bob", pay_back(1, 0, ANY_SELL))
            .done()
    });
    // K1a for what is taken out of a margin row or a lend order (G and E of 22:30).
    out.push(
        long(
            long(
                long(
                    s2("hold-take-out", &["K1", "12", "13", "7", "7L", "M3", "21"], "K1a FOR WHAT IS TAKEN OUT of a margin row or a lend order (run 5, the coordinator's 22:30 decision, E): K1 FIRST, and if somebody is still outside the action is ACCEPTED WITH NOTHING MOVED; its covers stand, event 18 (`coversFirst`) says so, and pressing again goes on. A market with ONE cover step an action (`coversPerAction` 1, the least rule 21 takes). Bob, carol and dave are long at their lines; alice has 3,000,000 base in a margin row of her own (she owes nothing) and a lend order at 99 the three stand on. She gives notice for it and sells 5,000,000 base into the pool. A day and a second later the notice has ended (the order still counts whole: run 5, the coordinator's 21:50 decision, C), the average has followed the pool, and all three are outside: three covers are needed and an action carries one. HER `toSpot` of 1,000,000: the clock step's cover is bob's (586,400 base for 58,096,260 quote; its reward, 293, is hers); carol and dave are still outside: accepted, NOTHING MOVED, event 18 (alice, market 1, action 1, token 1, 1,000,000, order 0). HER `endNotice`, a leaving since C of 21:50: this action's cover step is carol's (592,084 base for 58,616,882); dave is still outside: accepted, the order STAYS lendable, event 18 (action 5, order 2). HER `cancel` of the lend order: the cover is dave's (592,158 for 58,623,642); nobody is outside, but the three still need the order and the action has no cover step left for the covers its leaving causes: the order STAYS, event 18 (action 3, order 2). `toSpot` again: nobody is outside, and the 1,000,000 move. `cancel` three times more: each press makes ONE cover that the leaving causes (carol, dave, bob: 100,504 base for 9,949,896 quote each, the least after which the position is inside its line without the order; penalty to the pool's fee pot, nobody rewarded); after the third nobody needs the order and it LEAVES, paid as rule 7. A further `cancel` is `no order`. `withdrawMargin`: 1,000,000 to her own account. Every press moved it forward. (Planted, the rule before E: no cover step in these actions and `covers come first`, which undoes the clock's cover too: no press gets through. Planted: the first `toSpot` moves although carol and dave are outside. Planted, `LeavePastBound`: her first `cancel` takes the order although the covers its leaving causes had no step: all three are outside, I18.)", LENDS)
                        .defaults(&[("coversPerAction", 1)])
                        .usual()
                        .step("alice", post(1, SELL, 100_000_000, p(801)))
                        .step("alice", lend(1, BUY, 2_000_000, p(792)))
                        .step("alice", open_margin(1, 1))
                        .step("alice", open_margin(1, 2))
                        .step("alice", to_margin(1, 1, 3_000_000)),
                    "bob",
                    10_000_000,
                    5_000_000,
                ),
                "carol",
                10_000_000,
                5_000_000,
            ),
            "dave",
            10_000_000,
            5_000_000,
        )
        .then(|v| {
            let n = v.most("bob", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("bob", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("carol", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("carol", to_spot(1, 1, n))]
        })
        .same()
        .then(|v| {
            let n = v.most("dave", 1, 15_000_000, |n| to_spot(1, 1, n));
            vec![("dave", to_spot(1, 1, n))]
        })
        .same()
        .step("alice", give_notice(2))
        .same()
        .step("alice", take(1, SELL, 5_000_000, ANY_SELL, 0))
        .wait(86_401)
        .step("alice", to_spot(1, 1, 1_000_000))
        .same()
        .step("alice", end_notice(2))
        .same()
        .step("alice", cancel(2))
        .same()
        .step("alice", to_spot(1, 1, 1_000_000))
        .same()
        .step("alice", cancel(2))
        .same()
        .step("alice", cancel(2))
        .same()
        .step("alice", cancel(2))
        .same()
        .step("alice", cancel(2))
        .same()
        .step("alice", withdraw(1, 1, 1_000_000))
        .done(),
    );
    // A: K1 follows the interest of a clock step.
    out.push(
        outside(
            s2("clock-covers", &["C1", "C4", "K1", "19", "14"], "K1c (run 5, the coordinator's 22:30 decision, A; 19 Dec 01:20: THE CLOCK'S K1 COVERS THE WEAKEST WHOEVER OWNS IT): K1 follows the interest in every clock step in which interest was due, whatever the action and whoever sends it. Bob is long on borrowed quote, his collateral taken back to his line; carol sells 2,000,000 base into the pool. An hour later the average has followed the pool down and bob is outside his line. The first action of that block is bob's OWN `poke`: its clock step charges the hour's interest, then K1: one cover step of bob's own position, the least that takes him back inside (K3). K5 pays its reward as for any cover step that is not made ahead of an action's legs, out of the covered row to the sender's spot row: bob's margin row pays the penalty, and the reward's half of it comes back to his own spot row. Carol's `poke` in the same block has no clock step: nothing. Six seconds later her `poke` has one: bob was covered to the atom of his line, six seconds of interest put him outside again, and K1 covers him again, the least that takes him back inside, this reward hers. Her `cover` in that block finds nobody outside: `nothing to cover`. (Planted: the clock passes over the sender's own position, the rule before 19 Dec 01:20: bob's poke sends nothing, and carol's poke makes the whole cover six seconds later, the reward hers. Planted: the clock step is not followed by K1, the rule before 22:30: no poke sends anything and her `cover` makes the step.)", DEBT),
            5_000_000,
            2_000_000,
            3_600,
        )
        .step("bob", poke(1))
        .same()
        .step("carol", poke(1))
        .wait(6)
        .step("carol", poke(1))
        .same()
        .step("carol", cover(1, 1))
        .done(),
    );
    // B: no interest past what the weakest can pay.
    out.push(interest_bound("interest-bound", "C4's bound (run 5, the coordinator's 22:30 decision, B; r4 section 4: interest is never charged past what the worst level can pay): a clock step charges of a token no more interest than leaves the weakest position owing it able to be covered in full. A market whose rate is 100% a year and may charge thirty days in one clock step, with the cushion of 83% rule 21's tie asks beside that (the three rate figures 1,000,000, `accrueMax` 2,592,000, both margins 1,830,000 in this vector's config), and ONE cover step an action (`coversPerAction` 1, the least rule 21 takes since G of 22:30). WHO IS NOT COVERED, SINCE K1 TAKES TURNS (the coordinator's decision on K1's order, 19 Dec): of two clock steps one covers a position owing base, so a short no longer waits behind one long; it takes a crowd. Carol is long on borrowed quote, her collateral taken back to her line; an hour on alice pokes and the clock's one step is carol's: the turn is base's. Then five shorts take their collateral back to their line: bob, erin, frank, gail and hank, each short 2,000,000 borrowed base with 400,000,000 quote beside it, bob keeping 1,000 atoms more than the least; dave is short 2,500,000 with 1,250,000,000 quote and is never outside. Bob alone acts: one `poke` every thirty days. Every thirty days' interest puts carol and the five outside. The odd pokes' one step covers the weakest short (hank, erin, frank, gail), the even ones carol; bob, the last of the five, has had no step when the eighth comes. Each poke charges 8.2% of the base owed, in full, until the eighth: there the interest in full (1,148,276) would leave bob short of what covers him in full, and the step charges only what does not, less the rounding of the positions beside him (the bound's test asks 101 ppm more than `no default` itself: 591,475 charged where 592,900 would still leave him covered in full); its one step is carol's. The ninth charges 25,477, the room the eighth's cover of carol made (what was not charged is not carried), and its one step, the turn being base's, is bob's at last: he is covered, the least that takes him back inside his line. Then `ex` sets `coversPerAction` to 2 (in the block of the ninth poke: no clock step), and carol pokes: K1 follows the interest with two steps, one of each token (carol's and hank's), and from the next clock step base interest is charged in full again. (Planted: the bound off: the eighth poke charges in full and bob cannot be covered in full. The bound read at the weakest's line, not at what covers it: the first thirty-day poke charges a small part of the 1,028,543 due. The bound read from the position after the weakest: in full. The bound without the 101 ppm: 592,900.)", 1_000));
    out.push(interest_bound("interest-bound-penalty", "C4b's EXACT MARGIN (run 5, R1): the bound's test asks `ceil(FF0 / (min_position - 1))` ppm more than `no default` itself, `FF0 = 1,000,000 + fee_ppm + penalty_ppm`: the atom by which the debt of a position beside the weakest is rounded up is under `1 / (min_position - 1)` of what it owes, and it is owed with the cover's fee and penalty on top. The script of `interest-bound` on a market whose penalty is 10% (`penaltyPpm` 100,000 in this vector's config; rule 21 and its tie allow it): `FF0` = 1,101,000 and the bound asks 1,101,000 + ceil(1,101,000 / 9,999) = 1,101,111. The eighth poke, at which the interest in full (1,116,085 base) would leave bob's short not covered in full, charges what that test lets through: 18,848 (20,182 by `no default`'s own test at 1,101,000). (Planted: the ppm more taken of 1,000,000, the form before the derivation: 101, the test at 1,101,101, and 18,969 is charged.)", 100_000));
    // C: a slice of the exit queue keeps what is lent within the debt limit.
    out.push(
        long(
            s2("exit-queue-debt-limit", &["18s", "C5", "I8", "12", "M2"], "The slice and the debt limit (run 5, the coordinator's 22:30 decision, C): a slice of the exit queue takes the reserves down no further than leaves what is lent of each token within the debt limit of its reserve, `SD * 1,000,000 <= debt_limit_ppm * R`, the bound a borrow keeps to; what it cannot take waits in the queue. A market whose debt limit is 1% and whose queue would pay every waiting share in ten minutes (`debtLimitPpm` 10,000, `exitRatePpm` 1,000,000, `exitDay` 600 in this vector's config). Bob owes about 500,000,000 quote, half a percent of the reserve. Alice asks to leave with 999,000,000 of the 1,000,000,000 shares. Ten minutes later the slice may retire all of them by its rate; it retires what leaves the quote reserve at a hundred times what bob owes, and the rest waits. Alice claims what the slice put aside. Bob pays 300,000,000 quote back into his margin row (M2); the next slice goes on to the new bound. Bob pays the rest back; the last slice retires what is left. (Planted: the slice takes the reserves down to what is lent, the rule before.)", DEBT)
                .defaults(&[("debtLimitPpm", 10_000), ("exitRatePpm", 1_000_000), ("exitDay", 600)])
                .usual()
                .step("alice", post(1, SELL, 100_000_000, p(801))),
            "bob",
            10_000_000,
            5_000_000,
        )
        .step("alice", exit(1, 999_000_000, (0, 0)))
        .wait(600)
        .step("carol", poke(1))
        .step("alice", claim_exit(1))
        .step("bob", to_margin(1, 2, 300_000_000))
        .wait(600)
        .step("carol", poke(1))
        .then(|v| {
            let m = v.model();
            let owes = m.debt(1, 1, m.s2.positions[&("bob".to_string(), 1)].ds[1]);
            vec![("bob", to_margin(1, 2, owes))]
        })
        .wait(600)
        .step("carol", poke(1))
        .step("alice", claim_exit(1))
        .done(),
    );
    out
}
