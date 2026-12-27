//! COVERS BY THE GROUP'S RECORD (22 Dec).
//!
//! A forced cover writes its group's record and nothing of any member: no row of a
//! position, no transfer out of a member's margin row, no event to a member. Each member is
//! brought to date later, by the HAND-OVER: at the start of his own next action that reads
//! or changes his position or his margin row, or by anybody's action in the market (the
//! COLLECTION, at most `sweep` positions an action).
//!
//! What these tests hold, each with a planted fault that turns it red:
//!
//! - every kind of action that must hand over first does (one fault for each kind);
//! - the read `position` answers what the hand-over then writes, and nothing is owed and no
//!   forced-cover price is read after a whole cover;
//! - every hand-over leaves the borrower where the member-by-member way would have left
//!   him, within the bounds `common/per_borrower.rs` states, in the plays here, in the
//!   cover streams, the chase streams and the plays of the vectors;
//! - the collection takes the groups covered whole first and never more than `sweep`;
//! - the work of ONE cover (transfers, rows written, events) is the same for a group of 3
//!   and of 3,000.

use ex_model::check::check_invariants;
use ex_model::cover::CoverEvent;
use ex_model::fault::{Fault, Faults};
use ex_model::ledger::{flags, terms};
use ex_model::margin::Now;
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::params::MarginParams;
use ex_model::scenarios2::{self, StreamOp, StreamWorld};
use ex_model::stage2::{Action2, Event2};
use ex_model::{Address, Ledger, Model, Outcome, Ratio, Token};

#[path = "common/per_borrower.rs"]
mod per_borrower;
#[path = "common/picture.rs"]
mod picture;
use per_borrower::{Ahead, Reference, Seen};

const BASE: u32 = 1;
const QUOTE: u32 = 2;
const MK: u32 = 1;
const BUY: u8 = 0;
const SELL: u8 = 1;
const RICH: u64 = 1 << 58;

type Play = Result<(), String>;

fn check(label: &str, ok: bool, what: impl FnOnce() -> String) -> Play {
    if ok {
        Ok(())
    } else {
        Err(format!("[{label}] {}", what()))
    }
}

/// A market of base and quote (4 decimals each) at 0.1%, margin and its protections open.
/// Every accepted action is held to the member-by-member reference FIRST, then to every
/// invariant.
struct World {
    m: Model,
    now: u32,
    reference: Reference,
}

impl World {
    /// `people` are funded as borrowers; "lp" makes the pool, "cyd" trades.
    fn new(
        f: Faults,
        pool: (u64, u64),
        people: &[String],
        set: impl FnOnce(&mut MarginParams),
    ) -> World {
        let mut ledger = Ledger::default();
        for id in [BASE, QUOTE] {
            ledger.tokens.insert(
                id,
                Token {
                    precision: 4,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            );
            ledger.accepted.insert(id);
            for who in ["lp", "cyd"] {
                ledger.fund(&Address::spot(who), id, RICH, terms::SPOT);
            }
            for who in people {
                ledger.fund(&Address::spot(who), id, 1 << 44, terms::SPOT);
            }
        }
        let mut m = Model::new(ledger);
        m.faults = f;
        m.apply(1, "ex", &Action::Two(Action2::SetOpen { bits: 35 }))
            .expect("the parts");
        m.apply(
            1,
            "lp",
            &Action::CreateMarket {
                base: BASE,
                quote: QUOTE,
                base_amount: pool.0,
                quote_amount: pool.1,
                fee_ppm: 1_000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .expect("the market");
        let mut params = m.s2.markets[&MK].params;
        set(&mut params);
        m.apply(
            1,
            "ex",
            &Action::Two(Action2::SetParams { market: MK, params }),
        )
        .expect("the params");
        let reference = Reference::read(&m, MK);
        World {
            m,
            now: 1,
            reference,
        }
    }

    /// An action the model accepted is taken: the reference first, then every invariant.
    fn adopt(&mut self, who: &str, a: &Action, next: Model, out: &Outcome) -> Play {
        self.reference.follow(&self.m, &next, who, out)?;
        check_invariants(&self.m, who, a, &next, out)
            .map_err(|t| format!("[invariants] after {who} {a:?}: {t}"))?;
        self.m = next;
        Ok(())
    }

    fn act(&mut self, who: &str, a: Action) -> Result<Outcome, String> {
        let (next, out) = self.m.step(self.now, who, &a)?;
        self.adopt(who, &a, next, &out)?;
        Ok(out)
    }

    /// An action the play says is accepted.
    fn ok(&mut self, label: &str, who: &str, a: Action) -> Result<Outcome, String> {
        self.act(who, a.clone()).map_err(|t| {
            if t.starts_with('[') {
                t
            } else {
                format!("[{label}] {who} {a:?} was refused: {t}")
            }
        })
    }

    fn params(
        &mut self,
        label: &str,
        set: impl FnOnce(&mut MarginParams),
    ) -> Result<Outcome, String> {
        let mut params = self.m.s2.markets[&MK].params;
        set(&mut params);
        self.ok(
            label,
            "ex",
            Action::Two(Action2::SetParams { market: MK, params }),
        )
    }

    /// The line is moved: `maintMarginPpm`.
    fn line(&mut self, label: &str, ppm: u32) -> Result<Outcome, String> {
        self.params(label, |p| p.pos.maint_margin_ppm = ppm)
    }

    fn poke(&mut self, label: &str) -> Result<Outcome, String> {
        self.ok(label, "lp", Action::Two(Action2::Poke { market: MK }))
    }

    fn held(&self, who: &str, token: u32) -> u64 {
        self.m.ledger.balance(&Address::margin(who, MK), token)
    }

    /// `who` puts `own` quote in his margin row and sells `base` he borrows.
    fn lend(&mut self, who: &str, base: u64, own: u64) -> Play {
        self.ok("a loan", who, to_margin(QUOTE, own))?;
        self.ok("a loan", who, take(1, SELL, base))?;
        Ok(())
    }

    /// The step `who` is filed on.
    fn step_of(&self, who: &str) -> Option<(i32, u32)> {
        let p = self.m.s2.margin.positions.get(&(who.to_string(), MK))?;
        Some((p.step, p.round))
    }

    /// Everybody a cover has touched is handed over for, by pokes (the collection).
    fn collect_all(&mut self, label: &str) -> Play {
        for _ in 0..10_000 {
            if self.m.s2.margin.late(MK, Faults::NONE).is_none() {
                return Ok(());
            }
            let out = self.poke(label)?;
            check(label, !out.more.handed.is_empty(), || {
                "somebody is behind and a poke handed over for nobody".into()
            })?;
        }
        Err(format!(
            "[{label}] ten thousand pokes and somebody is behind"
        ))
    }
}

fn to_margin(token: u32, amount: u64) -> Action {
    Action::ToMargin {
        market: MK,
        token,
        amount,
    }
}

fn take(mode: u8, side: u8, amount: u64) -> Action {
    Action::Take {
        market: MK,
        mode,
        side,
        amount,
        worst_price: if side == BUY {
            Ratio {
                quote: u64::MAX,
                base: 1,
            }
        } else {
            Ratio {
                quote: 1,
                base: u64::MAX,
            }
        },
        at_least: 0,
    }
}

/// A margin order: `amount` base at `quarters / 4` quote a base atom.
fn order(side: u8, amount: u64, quarters: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode: 1,
        side,
        amount,
        limit: Ratio {
            quote: quarters,
            base: 4,
        },
        kind: 0,
    })
}

fn placed(out: &Outcome) -> u64 {
    match &out.result {
        Answer::Place(p) => p.order,
        other => panic!("not a placement: {other:?}"),
    }
}

/// The covers an action made (events 13): the token owed, the time, the tape's number.
fn covers_made(out: &Outcome) -> Vec<(u32, u32, u64)> {
    let made = |e: &Event2| match e {
        Event2::Cover(CoverEvent::CoverMade {
            token, time, seq, ..
        }) => Some((*token, *time, *seq)),
        _ => None,
    };
    out.more.events.iter().filter_map(made).collect()
}

/// The play clean, then with each fault planted: the named check is red.
fn red(name: &str, play: fn(Faults) -> Play, faults: &[(Fault, &str)]) {
    if let Err(t) = play(Faults::NONE) {
        panic!("{name}: {t}");
    }
    for (f, label) in faults {
        match play(Faults::one(*f)) {
            Ok(()) => panic!("{name}: {f:?} is planted and nothing is red"),
            Err(t) => assert!(
                t.starts_with(&format!("[{label}]")),
                "{name}: {f:?} is planted and another check is red: {t}"
            ),
        }
    }
}

fn names(them: &[&str]) -> Vec<String> {
    them.iter().map(|s| s.to_string()).collect()
}

// ----- every action that must hand over first does ----------------------------------------

const X: u64 = 1_000_000_000;
const Y: u64 = 150_000_000_000;

/// ONE ACTION OF `who`, who is behind: it hands over first. Held: the action is accepted;
/// it makes ONE hand-over, his own, for covers made before it; the first transfer that
/// touches his margin row is the hand-over's, ONE transfer of all that his row owes; the
/// read said beforehand what the hand-over wrote; and his event carries the cover's own
/// time and number.
fn hands_over_first(w: &mut World, kind: &str, who: &str, a: Action, cover: (u32, u64)) -> Play {
    let label = format!("{kind} hands over first");
    let read = w.m.position(who, MK);
    let row = Address::margin(who, MK);
    let done = w.m.step(w.now, who, &a);
    let wrote: Option<Now> = match &done {
        Ok((_, out)) => match &out.more.handed[..] {
            [(MK, whose, now)] if whose == who && now.covers > 0 => {
                let own: Vec<_> = out
                    .transfers
                    .iter()
                    .filter(|t| t.from == row || t.to == row)
                    .collect();
                let first = own.first().is_some_and(|t| {
                    t.data.w == "cover"
                        && t.from == row
                        && t.to == Address::pool(MK)
                        && t.amount == now.owes
                });
                let once = own.iter().filter(|t| t.data.w == "cover").count() == 1;
                (first && once && now.owes > 0).then(|| now.clone())
            }
            _ => None,
        },
        Err(_) => None,
    };
    check(&label, wrote.is_some(), || match &done {
        Ok((_, out)) => format!(
            "{who} was behind; his {kind} handed over {:?} and moved {:?}",
            out.more.handed,
            out.transfers
                .iter()
                .map(|t| (t.data.w, t.amount))
                .collect::<Vec<_>>()
        ),
        Err(t) => format!("{who} was behind and his {kind} is refused: {t}"),
    })?;
    let (next, out) = done.expect("accepted");
    let wrote = wrote.expect("handed over");
    check(
        "the read says what the hand-over then writes",
        read.as_ref() == Some(&wrote),
        || format!("{who}: the read said {read:?}, the hand-over wrote {wrote:?}"),
    )?;
    let said: Vec<_> = out
        .more
        .events
        .iter()
        .filter_map(|e| match e {
            Event2::Cover(CoverEvent::Covered {
                account,
                sold,
                covers,
                time,
                seq,
                ..
            }) if account == who => Some((*sold, *covers, *time, *seq)),
            _ => None,
        })
        .collect();
    check(
        "his event carries the cover's own time and number",
        said == [(wrote.owes, wrote.covers, cover.0, cover.1)],
        || format!("{who}: the cover was made at {cover:?}; his events say {said:?}"),
    )?;
    w.adopt(who, &a, next, &out)
}

fn each_action_hands_over(f: Faults) -> Play {
    let people = names(&["tak", "plc", "clm", "cnl", "cal", "inn", "out"]);
    // No 1.25: a loan stands near its line. Nobody collects: each one's own action alone
    // hands over.
    let mut w = World::new(f, (X, Y), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.cover.sweep = 0;
    });
    // Three borrow by an order that rests: an ask of base they do not hold.
    let own = 360_000_000;
    let mut ids = vec![];
    for (who, quarters) in [("clm", 601), ("cnl", 640), ("cal", 640)] {
        w.ok("a loan by an order", who, to_margin(QUOTE, own))?;
        let out = w.ok("a loan by an order", who, order(SELL, 2_000_000, quarters))?;
        ids.push(placed(&out));
    }
    // clm's is filled by another's purchase: there is something to claim.
    w.ok("the order is filled", "cyd", take(0, BUY, 4_000_000))?;
    // Four borrow by a sale.
    for who in ["tak", "plc", "inn", "out"] {
        w.lend(who, 2_000_000, 60_000_000)?;
    }
    // THE COVER: the line is moved past every one of them.
    w.now += 60;
    let out = w.line("the line is raised", 250_000)?;
    let made = covers_made(&out);
    check(
        "the play",
        !made.is_empty() && out.more.handed.is_empty(),
        || {
            format!(
                "the raised line made {made:?} and handed over {:?}",
                out.more.handed
            )
        },
    )?;
    // Each one's group, and the last cover of it: its time and its number on the tape.
    let mut cover = std::collections::BTreeMap::new();
    for who in &people {
        let Some((step, round)) = w.step_of(who) else {
            return Err(format!("[the play] {who} has no position"));
        };
        let last = out
            .more
            .cover_steps
            .iter()
            .rev()
            .find(|c| (c.step, c.round) == (step, round));
        let Some(c) = last else {
            return Err(format!("[the play] the group of {who} was not covered"));
        };
        cover.insert(who.clone(), (w.now, c.seq));
    }
    // The line goes back: everybody has room again. A minute later each one acts.
    w.line("the line goes back", 55_000)?;
    w.now += 60;
    let acts = [
        ("a margin take", "tak", take(1, BUY, 100_000)),
        ("a margin order", "plc", order(SELL, 100_000, 640)),
        ("a claim", "clm", Action::Claim { order: ids[0] }),
        ("a cancel", "cnl", Action::Cancel { order: ids[1] }),
        ("a cancelAll", "cal", Action::CancelAll { market: MK }),
        ("toMargin", "inn", to_margin(QUOTE, 1)),
        (
            "toSpot",
            "out",
            Action::ToSpot {
                market: MK,
                token: QUOTE,
                amount: 1,
            },
        ),
    ];
    for (kind, who, a) in acts {
        hands_over_first(&mut w, kind, who, a, cover[who])?;
    }
    check("the play", w.reference.settled(), || {
        "somebody is still behind".into()
    })
}

#[test]
fn every_action_that_reads_or_changes_a_position_hands_over_first() {
    red(
        "each action hands over",
        each_action_hands_over,
        &[
            (Fault::CaTakeUnhanded, "a margin take hands over first"),
            (Fault::CaPlaceUnhanded, "a margin order hands over first"),
            (Fault::CaClaimUnhanded, "a claim hands over first"),
            (Fault::CaCancelUnhanded, "a cancel hands over first"),
            (Fault::CaCancelAllUnhanded, "a cancelAll hands over first"),
            (Fault::CaInUnhanded, "toMargin hands over first"),
            (Fault::CaOutUnhanded, "toSpot hands over first"),
            (Fault::CvCollateralStays, "a margin take hands over first"),
            (
                Fault::CaReadStale,
                "the read says what the hand-over then writes",
            ),
            (
                Fault::CaEventAtCover,
                "his event carries the cover's own time and number",
            ),
        ],
    );
}

// ----- a group of many, many covers between hand-overs ------------------------------------

/// A pool so large that a loan does not move its price: borrowers with the same collateral
/// a unit stand on one step.
const WIDE: (u64, u64) = (1_000_000_000_000, 150_000_000_000_000);

/// Six on one step, of sizes with nothing round in them. The line is raised ten times: ten
/// covers in part. `m1` acts after every raise (a cover between two of his actions: the
/// member-by-member way's own figures, to the atom), `m2` after every second, `m3` after
/// the fifth and the tenth; `m4`, `m5` and `m6` do nothing. (Who acts puts collateral in:
/// his action files him again by the ladder, and with one atom more he would be filed
/// under his line and refused. He stands on a step of his own from then on.) Then the
/// rest is covered WHOLE; `m4` acts once (every one of those covers, one hand-over) and
/// `m5` and `m6` never do: the collection hands over for them. Every hand-over is held to
/// the reference (`World::adopt`).
fn a_group_of_many(f: Faults) -> Play {
    let people = names(&["m1", "m2", "m3", "m4", "m5", "m6"]);
    let sizes = [
        1_000_003u64,
        2_500_001,
        777_777,
        4_000_000,
        1_234_567,
        3_333_333,
    ];
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.sweep = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip(sizes) {
        w.lend(who, size, 18 * size)?;
    }
    let group = w.step_of("m1");
    check(
        "the play",
        people.iter().all(|who| w.step_of(who) == group),
        || "the six do not stand on one step".into(),
    )?;
    let mut quiet_covers = 0u32;
    for (i, ppm) in (0..10).map(|i| (i, 120_000 + 15_000 * i)) {
        w.now += 600;
        let out = w.line("the line is raised", ppm)?;
        let parts = out.more.cover_steps.iter().filter(|c| c.num > 0).count();
        check(
            "a raised line covers in part and writes no member",
            parts > 0 && parts == out.more.cover_steps.len() && out.more.handed.is_empty(),
            || {
                format!(
                    "at {ppm}: {:?}, handed {:?}",
                    out.more.cover_steps, out.more.handed
                )
            },
        )?;
        // (The covers of the group of the three who do nothing: a raise can make more
        // than one, a cover moves the average the next is tested at.)
        let quiet = w.step_of("m6");
        let covers = out.more.cover_steps.iter();
        let made = covers.filter(|c| Some((c.step, c.round)) == quiet).count() as u32;
        check("the play", made > 0, || {
            format!("the raise to {ppm} made no cover of the quiet group")
        })?;
        quiet_covers += made;
        let acts = [true, i % 2 == 1, i % 5 == 4];
        for ((who, acts), size) in ["m1", "m2", "m3"].into_iter().zip(acts).zip(sizes) {
            if acts {
                w.ok("his own action", who, to_margin(QUOTE, 6 * size))?;
            }
        }
    }
    // The three who did nothing: every cover of the ten raises behind, and their rows say
    // what they said.
    let behind = w.m.position("m4", MK).map_or(0, |n| n.covers);
    check(
        "the play",
        quiet_covers >= 10 && behind == quiet_covers && w.step_of("m5") == group,
        || format!("{quiet_covers} covers of the quiet group; m4 is {behind} behind"),
    )?;
    // The rest WHOLE: no part is small enough any more.
    w.now += 600;
    w.params("the least cover is raised", |p| {
        p.cover.cover_min = u32::MAX
    })?;
    let out = w.line("the line is raised", 300_000)?;
    check(
        "the play",
        out.more.cover_steps.iter().all(|c| c.num == 0) && !out.more.cover_steps.is_empty(),
        || format!("the last covers are {:?}", out.more.cover_steps),
    )?;
    // m4 acts once: all those covers and the whole one, ONE hand-over, and nothing is
    // owed.
    let all = w.m.position("m4", MK).map_or(0, |n| n.covers);
    let out = w.ok("his own action", "m4", to_margin(QUOTE, 1))?;
    check(
        "the play",
        matches!(&out.more.handed[..], [(MK, who, now)] if who == "m4" && now.covers == all)
            && all > quiet_covers
            && w.m.position("m4", MK).is_none(),
        || {
            format!(
                "m4's action handed over {:?} for {all} covers",
                out.more.handed
            )
        },
    )?;
    // m5 and m6 never act: anybody's action collects.
    w.params("the collection", |p| p.cover.sweep = 2)?;
    w.collect_all("the collection")?;
    let quiet = ["m4", "m5", "m6"];
    check(
        "the play",
        w.reference.settled()
            && w.m.s2.margin.closed.is_empty()
            && quiet.iter().all(|who| w.m.position(who, MK).is_none()),
        || format!("left: {:?}", w.reference.who),
    )
}

#[test]
fn a_hand_over_leaves_a_borrower_where_the_member_by_member_way_would() {
    red(
        "a group of many",
        a_group_of_many,
        &[
            (
                Fault::CaKeptForgotten,
                "his units are the member-by-member way's, rounded once",
            ),
            (
                Fault::CaUnitsRoundDown,
                "his units are the member-by-member way's, rounded once",
            ),
            (
                Fault::CaCountedAtLadder,
                "his row keeps what the member-by-member way leaves it, never more",
            ),
            (
                Fault::MgPartRoundsUp,
                "what his loan cost falls as at a payment of the units covered",
            ),
            (
                Fault::CaPartsNotKept,
                "his part of what the covers bought and charged",
            ),
            (Fault::CaKeptNotCut, "invariants"),
            (Fault::CaNoSpare, "invariants"),
            (Fault::CaOwedNotCounted, "invariants"),
            (
                Fault::CvSurplusTaken,
                "his row keeps what the member-by-member way leaves it, never more",
            ),
            (
                Fault::CvSurplusToFirst,
                "his row keeps what the member-by-member way leaves it, never more",
            ),
        ],
    );
}

// ----- a group of several covered again before all have handed over ----------------------

/// Three on one step, of the sizes given. NOBODY COLLECTS and the line is raised twice:
/// the second cover finds a group none of whose members has handed over. Then the
/// collection is set to `sweep` an action and the line is raised eight times more: after
/// each raise that many of the three are handed over for, so that every cover finds one
/// or two of them behind, and what the cover before left them under the tested design's
/// line is carried into the next start. THEN EVERYBODY IS HANDED OVER FOR, and the line is
/// raised once more: that cover starts from the members' sum, to the atom, and the carry
/// has ended. Every cover and every hand-over is held to the reference (`World::adopt`):
/// the start of each cover against the members' sum, each member against the tested
/// design's member-by-member line, the pool's rounding. Answers what the reference saw.
fn covered_again(f: Faults, sizes: [u64; 3], sweep: u32) -> Result<Seen, String> {
    let people = names(&["m1", "m2", "m3"]);
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.sweep = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip(sizes) {
        w.lend(who, size, 18 * size)?;
    }
    let group = w.step_of("m1");
    check(
        "the play",
        people.iter().all(|who| w.step_of(who) == group),
        || "the three do not stand on one step".into(),
    )?;
    for ppm in [120_000, 135_000] {
        w.now += 600;
        w.line("the line is raised", ppm)?;
    }
    w.params("the collection", |p| p.cover.sweep = sweep)?;
    for i in 0..8 {
        w.now += 600;
        w.line("the line is raised", 150_000 + 15_000 * i)?;
    }
    w.collect_all("the collection")?;
    let carried = w.reference.seen;
    check(
        "the play",
        w.reference.settled() && carried.again >= 8 && carried.rounding_held > 0,
        || format!("the play does not reach what it is there for: {carried:?}"),
    )?;
    // Everybody has handed over: the next cover of the group is not one that starts
    // under (the reference holds it to the members' sum, and each member to the atom).
    w.now += 600;
    w.line("the line is raised", 270_000)?;
    let seen = w.reference.seen;
    check(
        "the play",
        seen.parts - carried.parts > seen.again - carried.again && w.step_of("m1") == group,
        || format!("no cover of the group after everybody had handed over: {seen:?}"),
    )?;
    w.collect_all("the collection")?;
    Ok(w.reference.seen)
}

/// Three of nearly one size.
fn three_covered_again(f: Faults) -> Play {
    let seen = covered_again(f, [1_000_003, 1_100_001, 977_777], 2)?;
    check(
        "the play",
        seen.start_under > 0 && seen.under_most > 0,
        || format!("no cover started under the members' sum: {seen:?}"),
    )
}

/// One of the three holds four fifths of the group: his part of the atoms a cover starts
/// under the members' sum is more than one.
fn one_holds_most(f: Faults) -> Play {
    let seen = covered_again(f, [8_000_003, 1_000_001, 977_777], 1)?;
    check(
        "the play",
        seen.start_under > 0 && seen.under_most > 1,
        || format!("the largest member never stood two atoms under: {seen:?}"),
    )
}

#[test]
fn a_group_covered_again_before_all_handed_over_is_held_to_the_tested_designs_start() {
    let member = "a cover leaves each member what the tested design's would from the members' sum";
    let row = "his row keeps what the member-by-member way leaves it, never more";
    let faults = [
        // Two atoms taken from each member at a cover: the figure the cover writes.
        (Fault::CaStartTwoUnder, member),
        // An atom handed to a member; an atom, two atoms taken from one: the hand-over.
        (Fault::CaAtomBack, row),
        (Fault::CaAtomTaken, row),
        (Fault::CaTwoAtomsTaken, row),
        // The atoms booked anywhere but the pool's rounding.
        (
            Fault::CaDustElsewhere,
            "what a cover takes beyond what it sold and charged is the pool's rounding",
        ),
        // One atom more kept out of the next cover's start than one a member but one.
        (
            Fault::CaSlackOver,
            "a cover starts from the members' sum, or under it by the atoms kept for roundings",
        ),
    ];
    red("three covered again", three_covered_again, &faults);
    red("one holds most", one_holds_most, &faults[..1]);
}

/// THE MEASUREMENT (printed; run with `--ignored --nocapture`): how far under the tested
/// design's start the covers of a group of several come, and what it leaves its members,
/// for groups of three of several shapes; and for every stream and play of the vectors
/// with the allowance at nothing and at its defaults, with it how much earlier and larger
/// the covers came than from the members' sum.
#[test]
#[ignore = "prints the measurement"]
fn how_far_under_the_tested_designs_start_a_cover_comes() {
    let line = |name: &str, s: &Seen| {
        println!(
            "{name}: covers in part {}, of them {} of a group of several before all had handed \
             over; such a cover started at most {} atoms under the members' sum ({} times over \
             it, at most {}); a member stood at most {} atoms under the tested design's line \
             after a cover, the members of one group together {}; a hand-over wrote a row at \
             most {} under it ({} hand-overs did), for at most {} such covers; the pool's \
             rounding held in {} actions",
            s.parts,
            s.again,
            s.start_under,
            s.start_over_times,
            s.start_over,
            s.under_most,
            s.under_group,
            s.under_handed,
            s.under_times,
            s.again_most,
            s.rounding_held
        );
    };
    for sizes in [
        [1_000_003u64, 1_100_001, 977_777],
        [1_000_003, 2_500_001, 777_777],
        [5_000_003, 2_500_001, 2_477_777],
        [6_000_003, 2_000_001, 1_977_777],
        [8_000_003, 1_000_001, 977_777],
        [18_000_003, 1_000_001, 977_777],
        [977_777, 1_000_001, 8_000_003],
        [1_000_001, 8_000_003, 977_777],
    ] {
        for sweep in [1, 2] {
            match covered_again(Faults::NONE, sizes, sweep) {
                Ok(seen) => line(&format!("three of {sizes:?}, sweep {sweep}"), &seen),
                Err(t) => println!("three of {sizes:?}, sweep {sweep}: {t}"),
            }
        }
    }
    for (what, set) in [
        (
            "the allowance at nothing",
            &[("roundingAtoms", 0), ("roundingDebt", 0)][..],
        ),
        ("the allowance at its defaults", &[][..]),
    ] {
        for sweep in [1u64, 2, 0] {
            let mut set = set.to_vec();
            set.push(("sweep", sweep));
            let (mut all, mut far) = (Seen::default(), Ahead::default());
            for (name, world, ops) in the_streams() {
                match walked_far(&world, &ops, Faults::NONE, &set) {
                    Ok((seen, ahead, _)) => {
                        if seen.again > 0 {
                            line(&format!("{name}, {what}, sweep {sweep}"), &seen);
                            println!("    {ahead:?}");
                        }
                        all.add(&seen);
                        far.add(&ahead);
                    }
                    Err(t) => println!("{name}, {what}, sweep {sweep}: {t}"),
                }
            }
            line(&format!("IN ALL, {what}, sweep {sweep}"), &all);
            println!("    {far:?}");
        }
    }
}

// ----- what the roundings leave of a group's units ----------------------------------------

/// Three on one step, one cover in part, each handed over by his own action. Then each
/// leaves the step (more collateral: he is filed higher). What the three roundings left of
/// the units the cover kept spare leaves the token's units with the last of them.
fn the_spare_leaves_with_the_group(f: Faults) -> Play {
    let people = names(&["m1", "m2", "m3"]);
    let sizes = [1_000_003u64, 2_500_001, 777_777];
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.sweep = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip(sizes) {
        w.lend(who, size, 18 * size)?;
    }
    let group = w.step_of("m1").expect("filed");
    w.now += 600;
    w.line("the line is raised", 120_000)?;
    w.line("the line goes back", 55_000)?;
    let key = (MK, BASE, group.0);
    let spare = |w: &World| {
        let st = &w.m.s2.margin.steps[&key];
        let theirs: u128 = people
            .iter()
            .filter(|who| w.step_of(who) == Some(group))
            .map(|who| w.m.position(who, MK).map_or(0, |n| n.units))
            .sum();
        st.units - theirs
    };
    let left = spare(&w);
    check("the play", (1..3).contains(&left), || {
        format!("the cover left {left} units spare of the three's roundings")
    })?;
    // Each puts in half as much again and is filed higher: off this step.
    for (who, size) in people.iter().zip(sizes) {
        w.ok("more collateral", who, to_margin(QUOTE, 90 * size))?;
        check("the play", w.step_of(who) != Some(group), || {
            format!("{who} is still on the step")
        })?;
    }
    let debt = &w.m.s2.margin.debts[&(MK, BASE)];
    let theirs: u128 = people
        .iter()
        .map(|who| w.m.position(who, MK).map_or(0, |n| n.units))
        .sum();
    check(
        "the units nobody answers for leave with the group's last member",
        !w.m.s2.margin.steps.contains_key(&key) && debt.shares == theirs,
        || {
            format!(
                "the three owe {theirs} units; the token's units are {}",
                debt.shares
            )
        },
    )
}

#[test]
fn what_the_roundings_leave_of_a_groups_units_leaves_with_its_last_member() {
    red(
        "the spare",
        the_spare_leaves_with_the_group,
        &[(Fault::CaLeftoverKept, "invariants")],
    );
}

// ----- after a whole cover ----------------------------------------------------------------

/// Two on one step are covered WHOLE and nobody has handed over: the read says nothing is
/// owed and what the row has yet to hand over, and no forced-cover price is read.
fn after_a_whole_cover(f: Faults) -> Play {
    let people = names(&["m1", "m2"]);
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.sweep = 0;
        p.cover.cover_min = u32::MAX;
    });
    for (who, size) in people.iter().zip([1_000_003u64, 2_500_001]) {
        w.lend(who, size, 18 * size)?;
    }
    w.now += 600;
    let out = w.line("the line is raised", 120_000)?;
    check(
        "the play",
        out.more.cover_steps.len() == 1 && out.more.cover_steps[0].num == 0,
        || format!("the covers are {:?}", out.more.cover_steps),
    )?;
    for who in &people {
        let read = w.m.position(who, MK);
        check(
            "covered whole, the read says nothing is owed",
            read.as_ref()
                .is_some_and(|n| n.units == 0 && n.owes > 0 && n.covers == 1),
            || format!("{who}: the read says {read:?}"),
        )?;
        let line = w.m.cover_line(who, MK, w.now);
        check(
            "covered whole, no forced-cover price is read",
            line.is_none(),
            || format!("{who}: the read says {line:?}"),
        )?;
    }
    // Each one's own action hands over: what is left of his collateral is free.
    for who in &people {
        let before = w.held(who, QUOTE);
        let owes = w.m.position(who, MK).map_or(0, |n| n.owes);
        w.ok("his own action", who, to_margin(QUOTE, 1))?;
        check(
            "the play",
            w.held(who, QUOTE) == before - owes + 1 && w.m.position(who, MK).is_none(),
            || format!("{who}: his row held {before}, owed {owes}"),
        )?;
        w.ok(
            "what the cover left is free to leave",
            who,
            Action::ToSpot {
                market: MK,
                token: QUOTE,
                amount: before - owes + 1,
            },
        )?;
    }
    Ok(())
}

#[test]
fn after_a_whole_cover_nothing_is_owed_and_no_price_is_read() {
    red(
        "after a whole cover",
        after_a_whole_cover,
        &[
            (
                Fault::CaReadStale,
                "covered whole, the read says nothing is owed",
            ),
            (
                Fault::CaLineReadStale,
                "covered whole, no forced-cover price is read",
            ),
        ],
    );
}

// ----- the collection ---------------------------------------------------------------------

/// Two groups of three: `a1..a3` are covered WHOLE, then `b1..b3` in part; nobody collects
/// while that is done. Then `sweep` is 2: each action in the market hands over for two,
/// and those of the group covered whole come first.
fn the_closed_come_first(f: Faults) -> Play {
    let people = names(&["a1", "a2", "a3", "b1", "b2", "b3"]);
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.sweep = 0;
        p.cover.cover_min = 1;
    });
    let sizes = [1_000_003u64, 2_500_001, 777_777];
    // The a's near the line, the b's far above it.
    for (who, size) in people[..3].iter().zip(sizes) {
        w.lend(who, size, 18 * size)?;
    }
    for (who, size) in people[3..].iter().zip(sizes) {
        w.lend(who, size, 45 * size)?;
    }
    let (a, b) = (w.step_of("a1"), w.step_of("b1"));
    check(
        "the play",
        a != b
            && people[..3].iter().all(|who| w.step_of(who) == a)
            && people[3..].iter().all(|who| w.step_of(who) == b),
        || format!("the a's stand on {a:?}, the b's on {b:?}"),
    )?;
    let whose = |c: &ex_model::cover::StepCover| Some((c.step, c.round));
    // The a's WHOLE: the line passes them alone, and no part is small enough.
    w.now += 600;
    // (Two actions: a cover is made from the state as it stood, with the least cover of
    // before the action.)
    w.params("the least cover is raised", |p| {
        p.cover.cover_min = u32::MAX
    })?;
    let out = w.line("the a's are covered whole", 200_000)?;
    check(
        "the play",
        matches!(&out.more.cover_steps[..], [c] if whose(c) == a && c.num == 0),
        || format!("the covers are {:?}", out.more.cover_steps),
    )?;
    // The b's in part.
    w.params("the least cover is lowered", |p| p.cover.cover_min = 1)?;
    let out = w.line("the b's are covered in part", 400_000)?;
    check(
        "the play",
        matches!(&out.more.cover_steps[..], [c] if whose(c) == b && c.num > 0)
            && w.step_of("b1") == b
            && w.m.s2.margin.steps.len() == 1
            && out.more.handed.is_empty(),
        || format!("the covers are {:?}", out.more.cover_steps),
    )?;
    w.params("the collection", |p| p.cover.sweep = 2)?;
    // Anybody's action in the market: two, of the group covered whole.
    let mut handed = vec![];
    for _ in 0..3 {
        let out = w.poke("the collection")?;
        let who: Vec<String> = out.more.handed.iter().map(|h| h.1.clone()).collect();
        check("the play", who.len() == 2, || {
            format!("a poke handed over for {who:?}")
        })?;
        handed.extend(who);
        if handed.len() == 2 {
            check(
                "the groups covered whole come first",
                handed.iter().all(|who| who.starts_with('a')),
                || format!("the first two handed over for are {handed:?}"),
            )?;
        }
    }
    let mut all = handed.clone();
    all.sort();
    check(
        "the play",
        all == people && w.m.s2.margin.late(MK, Faults::NONE).is_none() && w.reference.settled(),
        || format!("three pokes handed over for {handed:?}"),
    )
}

/// Six on one step with `sweep` at its default, ONE: the action that makes the cover hands
/// over for one of them and no more, and so does each action in the market after it; six
/// actions, and nobody is behind.
fn the_collection_is_bounded(f: Faults) -> Play {
    six_on_one_step(f, None)
}

/// The same with the collection set to TWO an action: three actions. (An action that hands
/// over for two is where a row that forgot what it has seen is found a second time.)
fn the_collection_at_two(f: Faults) -> Play {
    six_on_one_step(f, Some(2))
}

fn six_on_one_step(f: Faults, sweep: Option<u32>) -> Play {
    let people = names(&["m1", "m2", "m3", "m4", "m5", "m6"]);
    let sizes = [
        1_000_003u64,
        2_500_001,
        777_777,
        4_000_000,
        1_234_567,
        3_333_333,
    ];
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
        if let Some(k) = sweep {
            p.cover.sweep = k;
        }
    });
    let each = w.m.s2.markets[&MK].params.cover.sweep as usize;
    check("the play", each == sweep.unwrap_or(1) as usize, || {
        format!("the collection is {each} an action")
    })?;
    for (who, size) in people.iter().zip(sizes) {
        w.lend(who, size, 18 * size)?;
    }
    w.now += 600;
    let mut handed = vec![];
    for i in 0..6 / each {
        let out = if i == 0 {
            w.line("the line is raised", 120_000)?
        } else {
            w.poke("the collection")?
        };
        let who: Vec<String> = out.more.handed.iter().map(|h| h.1.clone()).collect();
        check(
            "an action hands over for no more than `sweep`",
            who.len() == each && (i > 0) == out.more.cover_steps.is_empty(),
            || format!("action {i} handed over for {who:?}"),
        )?;
        handed.extend(who);
    }
    handed.sort();
    check(
        "the play",
        handed == people && w.m.s2.margin.late(MK, Faults::NONE).is_none(),
        || format!("{} actions handed over for {handed:?}", 6 / each),
    )
}

#[test]
fn the_collection_is_bounded_and_takes_the_groups_covered_whole_first() {
    red(
        "the collection is bounded",
        the_collection_is_bounded,
        &[(
            Fault::CaSweepUnbounded,
            "an action hands over for no more than `sweep`",
        )],
    );
    red(
        "the collection at two an action",
        the_collection_at_two,
        &[
            (
                Fault::CaSweepUnbounded,
                "an action hands over for no more than `sweep`",
            ),
            // (The collection finds the same one again: his row does not say it has seen
            // the cover.)
            (
                Fault::CaSeenNotWritten,
                "a hand-over answers once for every cover since the row was written",
            ),
        ],
    );
    red(
        "the closed come first",
        the_closed_come_first,
        &[(
            Fault::CaSweepLiveFirst,
            "the groups covered whole come first",
        )],
    );
}

// ----- the open point: a tiny pool beside a large book --------------------------------------

/// A plain order of `cyd`'s, resting: `amount` base at `quarters / 4`.
fn resting(side: u8, amount: u64, quarters: u64) -> Action {
    Action::PlaceLimit(OrderInput {
        market: MK,
        mode: 0,
        side,
        amount,
        limit: Ratio {
            quote: quarters,
            base: 4,
        },
        kind: 0,
    })
}

/// THE OPEN POINT, in the case made for it. A pool of 1,000,000 base and 150,000,000
/// quote, with no debt limit, beside orders fifty times its size a quarter either side of
/// its price. Four borrow half the pool's base and sell it to the bids; four borrow all
/// but a seventy-fifth of its quote and buy base from the asks. (A loan is tested against
/// the POOL alone, whatever the orders hold: who borrows half of a reserve needs four
/// times the collateral, who borrows all but a seventy-fifth 5,625 times. They have it.)
/// Then the line passes the four who owe base. Their cover buys from the ORDERS, and the
/// pool's row must pay the orders' owner at once out of what it holds, before the covered
/// have handed over: its quote is lent out.
///
/// THE OWNER'S CLAIM then collects from the covered what the orders' row is short of (a
/// hand-over pays that row first) and is paid in full, in the one action.
///
/// Answers (a measurement): the atoms the pool's row still owed the PAID row when the
/// covers' action ended, base and quote; and how many the owner's claim handed over for.
fn a_tiny_pool(f: Faults) -> Result<([u64; 2], u32), String> {
    let people = names(&["b1", "b2", "b3", "b4", "q1", "q2", "q3", "q4"]);
    let mut w = World::new(f, (1_000_000, 150_000_000), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.debt_limit_ppm = 0;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
    });
    let bid = placed(&w.ok("the book", "cyd", resting(BUY, 50_000_000, 599))?);
    let ask = placed(&w.ok("the book", "cyd", resting(SELL, 50_000_000, 601))?);
    for i in 0..4 {
        let (b, q) = (&people[i], &people[4 + i]);
        w.ok("a loan of base", b, to_margin(QUOTE, 66_000_000))?;
        w.ok("a loan of base", b, take(1, SELL, 125_000))?;
        w.ok("a loan of quote", q, to_margin(BASE, 4_000_000_000))?;
        w.ok("a loan of quote", q, take(1, BUY, 246_000))?;
    }
    let lent = |w: &World, token: u32| w.m.s2.margin.lent(MK, token);
    check(
        "the play",
        lent(&w, BASE) >= 490_000 && lent(&w, QUOTE) >= 145_000_000,
        || format!("lent: {} base, {} quote", lent(&w, BASE), lent(&w, QUOTE)),
    )?;
    // The owner collects what the loans' trades earned him: the covers' part is then all
    // that the PAID row is to hold for him.
    for id in [bid, ask] {
        w.ok("the owner's claim", "cyd", Action::Claim { order: id })?;
    }
    // THE COVERS.
    w.now += 600;
    let out = w.line("the line is raised", 400_000)?;
    let book = &w.m.s2.margin;
    let due = [book.paid_due(MK, BASE), book.paid_due(MK, QUOTE)];
    let mut short = [0u64; 2];
    let fills: u64 = out
        .transfers
        .iter()
        .filter(|t| t.to == Address::paid(MK))
        .count() as u64;
    check(
        "the play",
        !covers_made(&out).is_empty() && fills > 0 && out.more.paid_short > 0,
        || {
            format!(
                "the raised line made {:?}; the pool's row was short of {}",
                covers_made(&out),
                out.more.paid_short
            )
        },
    )?;
    println!(
        "a tiny pool beside a large book: at the cover the pool's row was short of {} atoms \
         of what the orders were owed ({} of the action's transfers reached PAID)",
        out.more.paid_short, fills
    );
    short[0] = due[0];
    short[1] = due[1];
    // THE OWNER CLAIMS (the cover bought base: from the asks). The row his order is paid
    // from holds less than he may claim: his claim's action collects what it needs, and
    // pays him all of it.
    let label = "the claim collects what it needs and is paid in full";
    let may = w.m.order_pays(ask).unwrap_or(0);
    let out = match w.act("cyd", Action::Claim { order: ask }) {
        Ok(out) => out,
        Err(t) if t.starts_with('[') => return Err(t),
        Err(t) => return Err(format!("[{label}] the owner's claim is refused: {t}")),
    };
    let handed = out.more.handed.len() as u32;
    let paid: u64 = out
        .transfers
        .iter()
        .filter(|t| t.from == Address::paid(MK) && t.token == QUOTE)
        .map(|t| t.amount)
        .sum();
    check(label, handed > 0 && paid == may && may > short[1], || {
        format!(
            "the claim handed over for {handed} and paid {paid} of {may}; the pool's row owed \
             the orders' row {}",
            short[1]
        )
    })?;
    w.collect_all("the collection")?;
    let book = &w.m.s2.margin;
    check(
        "the orders are paid once the covered have handed over",
        book.paid_due(MK, BASE) == 0 && book.paid_due(MK, QUOTE) == 0 && w.reference.settled(),
        || {
            format!(
                "everybody has handed over and the pool's row owes the PAID row {} base, {} quote",
                book.paid_due(MK, BASE),
                book.paid_due(MK, QUOTE)
            )
        },
    )?;
    Ok((short, handed))
}

#[test]
fn a_tiny_pool_beside_a_large_book_pays_the_orders_as_the_covered_hand_over() {
    let (short, handed) = a_tiny_pool(Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
    println!(
        "a tiny pool beside a large book: after the covers' action the pool's row still owed \
         the PAID row {} base and {} quote atoms; the owner's one claim handed over for \
         {handed} and was paid in full",
        short[0], short[1]
    );
    // (The first: the model's own alarm refuses the action that made the cover, E4: the
    // PAID row and what it is owed are not what the orders may claim.)
    for (f, label, says) in [
        (
            Fault::CaPaidDueForgotten,
            "[the line is raised]",
            "fault: paid",
        ),
        // (The claim collects from everybody and its row is no fuller: refused.)
        (
            Fault::CaPaidDueNotFirst,
            "[the claim collects what it needs and is paid in full]",
            "insufficient",
        ),
        (
            Fault::CaExecutesFirst,
            "[the claim collects what it needs and is paid in full]",
            "insufficient",
        ),
        (Fault::CvFillsUnpaid, "[invariants]", ""),
    ] {
        match a_tiny_pool(Faults::one(f)) {
            Ok(_) => panic!("{f:?} is planted and nothing is red"),
            Err(t) => assert!(
                t.starts_with(label) && t.contains(says),
                "{f:?} is planted and another check is red: {t}"
            ),
        }
    }
}

// ----- a forced cover and the level limit ---------------------------------------------------

/// How many resting orders an action's covers bought from: each fill is one transfer from
/// its level's row to the pool's row.
fn orders_a_cover_filled(out: &Outcome) -> usize {
    out.transfers
        .iter()
        .filter(|t| t.from.kind == ex_model::ledger::kind::LEVEL && t.to == Address::pool(MK))
        .count()
}

/// The covers an action made, every figure of each but its number on the tape: the token
/// owed, what was bought and sold, the fee, the charge, what the pool supplied, the part,
/// the accounts.
fn cover_figures(out: &Outcome) -> Vec<(u32, u64, u64, u64, u64, u64, u32, u32)> {
    let made = |e: &Event2| match e {
        Event2::Cover(CoverEvent::CoverMade {
            token,
            bought,
            sold,
            fee,
            charge,
            from_pool,
            part_ppm,
            accounts,
            ..
        }) => Some((
            *token, *bought, *sold, *fee, *charge, *from_pool, *part_ppm, *accounts,
        )),
        _ => None,
    };
    out.more.events.iter().filter_map(made).collect()
}

/// What each of cyd's small asks holds, base atoms.
const ASK: u64 = 2_000;

/// THE CASE: `a_tiny_pool`'s pool (a quarter of its price is some 835 base atoms), a large
/// bid a quarter under its price, which takes the borrower's sale, and `asks` small asks
/// over it, a quarter apart from 601. One borrows half the pool's base and sells it (what
/// `a_tiny_pool`'s four borrow and put in between them), and the least cover is above all
/// he owes: a cover of his is of the whole position, ONE purchase. `levels`: the level
/// limit set then (none: the 32 a chain begins with). Ten minutes later the line is raised
/// and he is covered: the cover's action (a refusal of it is `label`'s), and the world
/// after it.
fn covered_past_asks(
    f: Faults,
    levels: Option<u32>,
    asks: u64,
    label: &str,
) -> Result<(World, Outcome), String> {
    let people = names(&["b1"]);
    let mut w = World::new(f, (1_000_000, 150_000_000), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.debt_limit_ppm = 0;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1_000_000;
    });
    w.ok("the book", "cyd", resting(BUY, 50_000_000, 599))?;
    for i in 0..asks {
        w.ok("the book", "cyd", resting(SELL, ASK, 601 + i))?;
    }
    w.ok("a loan of base", "b1", to_margin(QUOTE, 264_000_000))?;
    w.ok("a loan of base", "b1", take(1, SELL, 500_000))?;
    if let Some(n) = levels {
        w.ok("the limit", "ex", Action::SetMaxLevels { n })?;
    }
    w.now += 600;
    let out = w.line(label, 400_000)?;
    Ok((w, out))
}

/// A FORCED COVER AND THE LEVEL LIMIT (settled 25 Dec). A cover's purchase buys from AT MOST
/// `max_levels` RESTING ORDERS' LEVELS, the top of an ordinary order's take; WHAT IS THEN
/// STILL TO BUY COMES FROM THE POOL ALONE, AT THE POOL'S PRICE, whatever rests further on.
/// So the work of one cover's purchase is bounded as a take's is.
///
/// 1. The play: at the 32 levels a chain begins with, the cover is ONE purchase and buys
///    from all four asks.
/// 2. With two levels it buys from the first two and no more.
/// 3. The rest is the pool's, at the pool's price: every figure of the cover (what it
///    bought, what it cost the covered, its fee and charge, what the pool supplied) and
///    the pool's book after it are those of the same cover, at the 32 levels, with ONLY
///    THE FIRST TWO ASKS in the book. The orders past the limit are as if they were not
///    there, and the cover buys all it was to buy.
fn a_cover_at_the_level_limit(f: Faults) -> Play {
    let (_, all) = covered_past_asks(f, None, 4, "the play")?;
    check(
        "the play",
        orders_a_cover_filled(&all) == 4 && cover_figures(&all).len() == 1,
        || {
            format!(
                "at 32 levels the raised line bought from {} of the four asks: {:?}",
                orders_a_cover_filled(&all),
                cover_figures(&all)
            )
        },
    )?;
    let rest = "the rest is the pool's, at the pool's price";
    // (A purchase that ended at the limit is not supplied: the model's alarm refuses the
    // action that made the cover.)
    let (w, out) = covered_past_asks(f, Some(2), 4, rest)?;
    let label = "a cover buys from as many orders as an ordinary order may, and no more";
    check(label, orders_a_cover_filled(&out) == 2, || {
        format!(
            "with two levels the cover bought from {}: {:?}",
            orders_a_cover_filled(&out),
            cover_figures(&out)
        )
    })?;
    // (The reference sets no limit: a fault at the limit does not reach it.)
    let (alone, two) = covered_past_asks(f, None, 2, "the play")?;
    let book = |w: &World| {
        let m = &w.m.markets[&MK];
        (m.x, m.y, m.k)
    };
    check(
        rest,
        cover_figures(&out).len() == 1
            && cover_figures(&out) == cover_figures(&two)
            && book(&w) == book(&alone),
        || {
            format!(
                "with four asks {:?}, the pool {:?}; with the first two alone {:?}, the pool {:?}",
                cover_figures(&out),
                book(&w),
                cover_figures(&two),
                book(&alone)
            )
        },
    )
}

#[test]
fn a_forced_cover_buys_from_as_many_orders_as_a_take_and_the_rest_from_the_pool() {
    red(
        "a cover at the level limit",
        a_cover_at_the_level_limit,
        &[
            (
                Fault::CvNoLevelLimit,
                "a cover buys from as many orders as an ordinary order may, and no more",
            ),
            (
                Fault::CvLimitStopsShort,
                "the rest is the pool's, at the pool's price",
            ),
        ],
    );
}

// ----- the open point: how long an order waits ---------------------------------------------

/// How many covered borrowers of the market have yet to hand over (the groups covered in
/// part and those covered whole).
fn behind(m: &Model) -> u32 {
    let book = &m.s2.margin;
    let live = book.steps.iter().filter(|(k, _)| k.0 == MK);
    let closed = book.closed.iter().filter(|(k, _)| k.0 == MK);
    live.map(|(_, s)| s.behind).sum::<u32>() + closed.map(|(_, c)| c.members).sum::<u32>()
}

/// THE CASE OF `a_tiny_pool` WITH `n` SMALL BORROWERS IN THE COVERED GROUP, as the cover's
/// action left it. `n` borrow half the pool's base between them, each the same with the
/// same collateral (one group); four borrow all but a seventy-fifth of its quote. Two asks
/// rest at the one price the cover buys at: cyd's, fifty times the pool, and sam's, 100,000
/// base, THE SMALLEST ORDER THE COVER BOUGHT FROM. Both owners have collected what the
/// loans' trades earned them, so what each may claim now is the cover's alone.
///
/// THE LEAST LOAN (`minBorrow`, 10,000 atoms) lets 50 borrow half of a pool of 1,000,000
/// base between them and no more. Up to 40 the pool is `a_tiny_pool`'s; for more the whole
/// case is made larger in proportion (12,500 base a borrower, as at 40): at 400 a pool of
/// 10,000,000 base and 1,500,000,000 quote beside orders of 500,000,000.
struct Covered {
    w: World,
    bid: u64,
    large: u64,
    small: u64,
    /// The members of the groups the cover touched.
    members: u32,
}

fn a_covered_group(f: Faults, n: usize, sweep: u32) -> Result<Covered, String> {
    a_covered_group_in(f, n, sweep, (n as u64).div_ceil(40), true)
}

/// The same with the case `scale` times `a_tiny_pool`'s; and, with `quote_lent` false,
/// without the four who borrow the pool's quote: the pool's row then holds its quote, and
/// what it pays the orders at the cover it ADVANCES out of plenty. (A spot purchase by
/// "lp" takes the pool's price to the asks in their place, so that the cover buys from the
/// asks alone, as there.)
fn a_covered_group_in(
    f: Faults,
    n: usize,
    sweep: u32,
    scale: u64,
    quote_lent: bool,
) -> Result<Covered, String> {
    let loan = 500_000 * scale / n as u64;
    let borrowers: Vec<String> = (0..n).map(|i| format!("b{i:03}")).collect();
    let lenders = names(&["q1", "q2", "q3", "q4"]);
    let mut people = borrowers.clone();
    people.extend(lenders.iter().cloned());
    people.push("sam".to_string());
    let mut w = World::new(f, (1_000_000 * scale, 150_000_000 * scale), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.debt_limit_ppm = 0;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
        p.cover.sweep = sweep;
    });
    let bid = placed(&w.ok("the book", "cyd", resting(BUY, 50_000_000 * scale, 599))?);
    let large = placed(&w.ok("the book", "cyd", resting(SELL, 50_000_000 * scale, 601))?);
    let small = placed(&w.ok("the book", "sam", resting(SELL, 100_000, 601))?);
    for (i, b) in borrowers.iter().enumerate() {
        w.ok("a loan of base", b, to_margin(QUOTE, 528 * loan))?;
        w.ok("a loan of base", b, take(1, SELL, loan))?;
        // (A quarter of them, then one who borrows quote: the price goes to and fro
        // between the two orders, as in `a_tiny_pool`.)
        if quote_lent && (i + 1) % (n / 4) == 0 {
            let q = &lenders[(i + 1) / (n / 4) - 1];
            w.ok("a loan of quote", q, to_margin(BASE, 4_000_000_000 * scale))?;
            w.ok("a loan of quote", q, take(1, BUY, 246_000 * scale))?;
        }
    }
    if !quote_lent {
        w.ok(
            "the pool goes to the asks",
            "lp",
            take(0, BUY, 20_000 * scale),
        )?;
    }
    let lent = |w: &World, token: u32| w.m.s2.margin.lent(MK, token);
    let groups: std::collections::BTreeSet<_> = borrowers.iter().map(|b| w.step_of(b)).collect();
    check(
        "the play",
        lent(&w, BASE) >= 490_000 * scale as i128
            && (lent(&w, QUOTE) >= 145_000_000 * scale as i128) == quote_lent
            && groups.len() == 1,
        || {
            format!(
                "lent: {} base, {} quote; the {n} borrowers stand in {} groups",
                lent(&w, BASE),
                lent(&w, QUOTE),
                groups.len()
            )
        },
    )?;
    for (who, id) in [("cyd", bid), ("cyd", large), ("sam", small)] {
        // (With no quote lent the asks keep what the one purchase earned them.)
        if quote_lent || id == bid {
            w.ok("the owners' claims", who, Action::Claim { order: id })?;
        }
    }
    // THE COVER.
    w.now += 600;
    let out = w.line("the line is raised", 400_000)?;
    let members: u32 = out.more.cover_steps.iter().map(|c| c.members).sum();
    check(
        "the play",
        !covers_made(&out).is_empty()
            && (out.more.paid_short > 0) == quote_lent
            && members as usize == n,
        || {
            format!(
                "the raised line made {:?} of {members} members; the pool's row was short of {}",
                covers_made(&out),
                out.more.paid_short
            )
        },
    )?;
    Ok(Covered {
        w,
        bid,
        large,
        small,
        members,
    })
}

/// HOW LONG ONE ORDER WAITS, counted from the state the cover's action left: NOBODY ELSE
/// ACTS, and the owner sends nothing but his claim, again and again.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Wait {
    /// What the order may claim, atoms of quote.
    claim: u64,
    /// What each of his claims paid him, in the order sent, until he is paid in full; and
    /// how many each handed over for.
    paid: Vec<u64>,
    handed: Vec<usize>,
}

fn wait_of(c: &Covered, who: &str, order: u64) -> Result<Wait, String> {
    let a = Action::Claim { order };
    let mut w = World {
        m: c.w.m.clone(),
        now: c.w.now,
        reference: c.w.reference.clone(),
    };
    let claim = w.m.order_pays(order).unwrap_or(0);
    let (mut paid, mut handed) = (vec![], vec![]);
    while w.m.order_pays(order) != Some(0) {
        check("the claim", paid.len() <= c.members as usize, || {
            format!(
                "{who} has claimed {} times, more than the {} covered, and is not paid",
                paid.len(),
                c.members
            )
        })?;
        let out = match w.act(who, a.clone()) {
            Ok(out) => out,
            Err(t) if t.starts_with('[') => return Err(t),
            Err(t) => {
                return Err(format!(
                    "[the claim] {who}'s claim of order {order} is refused: {t}"
                ))
            }
        };
        let from = out.transfers.iter().filter(|t| t.from == Address::paid(MK));
        paid.push(from.map(|t| t.amount).sum());
        handed.push(out.more.handed.len());
    }
    check("the claim", paid.iter().sum::<u64>() == claim, || {
        format!("{who} could claim {claim} and his claims paid {paid:?}")
    })?;
    Ok(Wait {
        claim,
        paid,
        handed,
    })
}

/// What the cover's action left of `n` covered borrowers with `sweep`: who has yet to hand
/// over, what the pool's row owes PAID (quote atoms), and how long the large order and the
/// smallest one wait.
fn the_wait(f: Faults, n: usize, sweep: u32) -> Result<(u32, u64, Wait, Wait), String> {
    let c = a_covered_group(f, n, sweep)?;
    let due = c.w.m.s2.margin.paid_due(MK, QUOTE);
    let large = wait_of(&c, "cyd", c.large)?;
    let small = wait_of(&c, "sam", c.small)?;
    Ok((behind(&c.w.m), due, large, small))
}

/// THE WAIT AS BUILT, FOR FOUR (`a_tiny_pool`'s case and figure): with `sweep` 2 the
/// cover's own action hands over for two of the four and the owner's first claim collects
/// the other two and is paid in full: no other action is needed. The smallest order the
/// same. Seen red: a hand-over that does not pay the PAID row first (the claim is then
/// refused though all four have handed over).
#[test]
fn four_covered_borrowers_keep_no_order_waiting() {
    let (behind, _, large, small) = the_wait(Faults::NONE, 4, 2).unwrap_or_else(|t| panic!("{t}"));
    assert_eq!(
        (behind, large.paid.len(), small.paid.len()),
        (2, 1, 1),
        "four covered, `sweep` 2: who is behind after the cover's action; the large order \
         paid in full by its first claim; the smallest the same"
    );
    let e = the_wait(Faults::one(Fault::CaPaidDueNotFirst), 4, 2)
        .expect_err("CaPaidDueNotFirst is planted and no order waits");
    assert!(e.starts_with("[the claim]"), "seen, but as: {e}");
}

// ----- an action collects for its own payment ---------------------------------------------

/// The market's parameters of the collection, to be set past what `setParams` allows (a
/// measurement, or a state a play needs at once).
fn cover_params(m: &mut Model) -> &mut ex_model::cover::CoverParams {
    &mut m.s2.markets.get_mut(&MK).expect("the market").params.cover
}

/// `m` with the most one action may collect at `most`.
fn with_most(m: &Model, most: u32) -> Model {
    let mut m = m.clone();
    cover_params(&mut m).collect_most = most;
    m
}

/// `a` by `who` on a copy of `m` with the most one action may collect at `most`.
fn tried(
    m: &Model,
    now: u32,
    most: u32,
    who: &str,
    a: &Action,
) -> Result<(Model, Outcome), String> {
    with_most(m, most).step(now, who, a)
}

/// The step was accepted AND DID WHAT WAS ASKED: not refused, and not a collection only
/// (`Answer::Collected`: collected, not done).
fn done(step: &Result<(Model, Outcome), String>) -> bool {
    matches!(step, Ok((_, out)) if !matches!(out.result, Answer::Collected(_)))
}

/// WHAT `a` NEEDS COLLECTED: the least `collectMost` at which it is done (at most all
/// who are behind); or what it is refused with when everybody may be collected. (0: it
/// needs no more than the one every action collects.)
fn fewest(m: &Model, now: u32, who: &str, a: &Action) -> Result<u32, String> {
    let all = behind(m);
    tried(m, now, all, who, a)?;
    let (mut lo, mut hi) = (0, all);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if done(&tried(m, now, mid, who, a)) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Ok(lo)
}

/// What a sale by "lp" was paid out of the pool's row, quote atoms.
fn from_the_pool(out: &Outcome) -> u64 {
    let (pool, lp) = (Address::pool(MK), Address::spot("lp"));
    let ours = out
        .transfers
        .iter()
        .filter(|t| t.token == QUOTE && t.from == pool && t.to == lp);
    ours.map(|t| t.amount).sum()
}

/// THE CASE OF THE PLAYS BELOW: forty covered in a pool ten times `a_tiny_pool`'s whose
/// quote is lent out, as the cover's action left it, and the large bid cancelled, so that
/// a sale of base is paid by the pool alone. The pool's row of quote holds nothing, is
/// owed what the cover cost by the thirty-eight still behind, and owes the orders' row
/// most of it. Two spot sales by "lp": the least a take may be (10,000 base) and ten times
/// that. Answered with what each NEEDS COLLECTED, measured with no fault planted.
struct Lent {
    m: Model,
    now: u32,
    small: Action,
    large: Action,
    few: u32,
    many: u32,
}

fn a_lent_pool_owed(f: Faults) -> Result<Lent, String> {
    let c = a_covered_group_in(f, 40, 1, 10, true)?;
    let mut w = c.w;
    w.ok(
        "the bid is cancelled",
        "cyd",
        Action::Cancel { order: c.bid },
    )?;
    let (m, now) = (w.m.clone(), w.now);
    let (small, large) = (take(0, SELL, 10_000), take(0, SELL, 100_000));
    let mut honest = m.clone();
    honest.faults = Faults::NONE;
    let needs = |a: &Action| {
        fewest(&honest, now, "lp", a)
            .map_err(|t| format!("[the play] refused with everybody collected: {t}"))
    };
    let (few, many) = (needs(&small)?, needs(&large)?);
    let all = behind(&m);
    let holds = m.ledger.balance(&Address::pool(MK), QUOTE);
    check(
        "the play",
        holds == 0 && 8 < few && few < many && many <= 64 && many < all,
        || {
            format!(
                "the pool's row holds {holds} quote; the sales need {few} and {many} of the \
                 {all} behind"
            )
        },
    )?;
    Ok(Lent {
        m,
        now,
        small,
        large,
        few,
        many,
    })
}

/// AN ACTION COLLECTS FOR ITS OWN PAYMENT (the owner's fourth condition, 22 Dec), in the
/// case of `a_lent_pool_owed`:
/// 1. A sale that needs the pool's row to pay more than it holds collects FIRST, from as
///    many as its payment needs and no more, and is then paid in full: the same amounts
///    as with nobody behind (held in `the_pools_price_is_its_books_whatever_its_row_holds`).
/// 2. AT THE MOST ONE ACTION MAY COLLECT (settled 25 Dec), set one under what the larger
///    sale needs, or to 8 for the smaller: the sale is ACCEPTED AS A COLLECTION ONLY. Its
///    answer is `Collected` with how many it handed over for, the most; nothing of what
///    was asked is done (no transfer reaches or leaves the seller's own row); and that
///    many fewer are behind.
/// 3. WHAT IT KEEPS is the market's clock step and those hand-overs, in the collection's
///    own order, and nothing else: ten minutes on, the state it leaves is the state a poke
///    leaves that hands over for as many.
/// 4. IT IS KEPT: the same sale sent again gets further each time and is done in the end,
///    having handed over in all for as many as it needs and no more.
/// 5. WITH NOBODY TO HAND OVER FOR (a market that collects nothing: `sweep` 0 and
///    `collectMost` 0) there is nothing to keep, and it is refused whole as before: with
///    `order too large to fill in one go right now: a smaller one will go` where the
///    pool's row holds something, else with `pool is still collecting from covered
///    borrowers: try again shortly`. So `Collected` always says at least one.
/// 6. A sale that all the covered owe the row would not pay (the rest is lent) is refused
///    `pool is lent out` at once, however few may be collected.
fn collects_for_its_payment(f: Faults) -> Play {
    let c = a_lent_pool_owed(f)?;
    let (m, now) = (&c.m, c.now);
    let label = "an action collects what its payment needs, and no more";
    for (a, need) in [(&c.small, c.few), (&c.large, c.many)] {
        let (_, out) = m
            .step(now, "lp", a)
            .map_err(|t| format!("[{label}] the sale is refused: {t}"))?;
        let handed = out.more.handed.len() as u32;
        check(label, handed == need && from_the_pool(&out) > 0, || {
            format!(
                "the sale needs {need} collected and handed over for {handed}; the pool's row \
                 paid it {}",
                from_the_pool(&out)
            )
        })?;
    }
    let lp = Address::spot("lp");
    let label = "at the most an action is accepted as a collection only";
    for (most, a) in [(c.many - 1, &c.large), (8, &c.small)] {
        let (next, out) = tried(m, now, most, "lp", a).map_err(|t| {
            format!("[{label}] with at most {most} collected the sale is refused: {t}")
        })?;
        let handed = out.more.handed.len() as u32;
        // Nothing of the sale: no transfer reaches or leaves the seller's own row.
        let his = out.transfers.iter().filter(|t| t.from == lp || t.to == lp);
        let his = his.count();
        check(
            label,
            out.result == Answer::Collected(most)
                && handed == most
                && his == 0
                && behind(&next) + most == behind(m),
            || {
                format!(
                    "with at most {most} collected the sale answers {:?}; it handed over for \
                     {handed}; {his} transfers of the seller's own; {} were behind, {} are",
                    out.result,
                    behind(m),
                    behind(&next)
                )
            },
        )?;
    }
    // THE READ of the line the sale would leave says that it would collect only, and for
    // how many: no line of a state where what was asked is not done.
    let read = with_most(m, 8).cover_line_after(now, "lp", MK, &c.small);
    check(
        "the read of the line after an action at the most says it would collect, and no line",
        read == Ok(ex_model::cover::LineAfter::Collects(8)),
        || format!("with at most 8 collected the read answers {read:?}"),
    )?;
    // THE CLOCK STEP IS KEPT, and nothing else is: ten minutes on, the state a sale at the
    // most leaves is the state a poke leaves that hands over for as many.
    let label = "a collection only is the market's clock step and its hand-overs, no more";
    let later = now + 600;
    let (next, out) = tried(m, later, 8, "lp", &c.small)
        .map_err(|t| format!("[the play] ten minutes on the sale at the most is refused: {t}"))?;
    let mut poked = with_most(m, 8);
    let sweep = std::mem::replace(&mut cover_params(&mut poked).sweep, 8);
    let poke = Action::Two(Action2::Poke { market: MK });
    let by_poke = poked
        .apply(later, "lp", &poke)
        .map_err(|t| format!("[the play] the poke: {t}"))?;
    cover_params(&mut poked).sweep = sweep;
    let who =
        |out: &Outcome| -> Vec<String> { out.more.handed.iter().map(|h| h.1.clone()).collect() };
    check(
        "the play",
        out.result == Answer::Collected(8) && who(&by_poke) == who(&out),
        || {
            format!(
                "ten minutes on the sale answers {:?}, handing over for {:?}; the poke for {:?}",
                out.result,
                who(&out),
                who(&by_poke)
            )
        },
    )?;
    check(
        label,
        next == poked && out.events == by_poke.events && out.more.events == by_poke.more.events,
        || {
            format!(
                "after the sale and after the poke: the margin book and the ledger are the \
                 same: {}; the market's clock and figures: {}; the events: {}, {}",
                books(&next) == books(&poked),
                next.s2.markets == poked.s2.markets,
                out.events == by_poke.events,
                out.more.events == by_poke.more.events
            )
        },
    )?;
    // KEPT: the same sale sent again gets further each time, and is done in the end.
    let label = "a collection is kept: sent again it gets further, and is done in the end";
    let mut kept = with_most(m, 8);
    let (mut sent, mut handed, mut paid) = (0u32, 0u32, 0u64);
    while paid == 0 {
        let were = behind(&kept);
        let out = kept
            .apply(now, "lp", &c.small)
            .map_err(|t| format!("[{label}] sending {}: refused: {t}", sent + 1))?;
        sent += 1;
        let by_it = out.more.handed.len() as u32;
        handed += by_it;
        paid = from_the_pool(&out);
        let collected = out.result == Answer::Collected(8) && by_it == 8 && paid == 0;
        check(
            label,
            (collected || paid > 0) && behind(&kept) + by_it == were && sent <= c.few,
            || {
                format!(
                    "sending {sent} answers {:?}, handed over for {by_it} and was paid {paid}; \
                     {were} were behind, {} are",
                    out.result,
                    behind(&kept)
                )
            },
        )?;
    }
    check(label, handed == c.few && sent == c.few.div_ceil(8), || {
        format!(
            "the sale needs {} collected: done at sending {sent}, {handed} handed over for \
             in all",
            c.few
        )
    })?;
    // NOBODY TO HAND OVER FOR: the market collects nothing (`sweep` 0 and `collectMost` 0).
    let label = "with nobody to hand over for it is refused whole, with its own text";
    let mut some = with_most(m, c.many - 1);
    some.apply(now, "lp", &c.large)
        .map_err(|t| format!("[the play] the larger sale at the most: {t}"))?;
    for (state, a, text) in [
        (m, &c.small, ex_model::cover::text::COLLECTING),
        (&some, &c.large, ex_model::cover::text::TOO_LARGE),
    ] {
        let mut none = with_most(state, 0);
        cover_params(&mut none).sweep = 0;
        let said = none.step(now, "lp", a).map(|(_, out)| out.result);
        // (And the read of the line it would leave answers the same refusal.)
        let read = none.cover_line_after(now, "lp", MK, a);
        let holds = state.ledger.balance(&Address::pool(MK), QUOTE);
        check(
            label,
            said == Err(text.to_string()) && read == Err(text.to_string()),
            || {
                format!(
                    "nothing may be collected and the pool's row holds {holds}: the sale is \
                     {said:?} and the read of its line {read:?}; expected `{text}`"
                )
            },
        )?;
    }
    let huge = take(0, SELL, 5_000_000);
    let all = behind(m);
    for most in [8, all] {
        let said = tried(m, now, most, "lp", &huge).map(|_| "accepted");
        check(
            "what all the covered owe would not pay is refused as lent out, at once",
            said == Err(ex_model::margin::text::LENT_OUT.to_string()),
            || format!("with at most {most} collected the sale of half the pool is {said:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn an_action_collects_for_its_own_payment_and_at_the_most_is_a_collection_only() {
    let c = a_lent_pool_owed(Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
    println!(
        "a lent pool that is owed: {} behind; the sale of 10,000 base needs {} collected, \
         the sale of 100,000 base {}; the read `payable` of quote: {:?}",
        behind(&c.m),
        c.few,
        c.many,
        c.m.payable(MK, QUOTE)
    );
    red(
        "an action collects for its payment",
        collects_for_its_payment,
        &[
            (
                Fault::CaExecutesFirst,
                "an action collects what its payment needs, and no more",
            ),
            (
                Fault::CaCollectsMore,
                "an action collects what its payment needs, and no more",
            ),
            (
                Fault::CaCollectsPastMost,
                "at the most an action is accepted as a collection only",
            ),
            (
                Fault::CaRefusedAtMost,
                "at the most an action is accepted as a collection only",
            ),
            (
                Fault::CaReadCollected,
                "the read of the line after an action at the most says it would collect, and no line",
            ),
            (
                Fault::CaCollectedNoClock,
                "a collection only is the market's clock step and its hand-overs, no more",
            ),
            (
                Fault::CaCollectedNotKept,
                "a collection is kept: sent again it gets further, and is done in the end",
            ),
            (
                Fault::CaCollectedNone,
                "with nobody to hand over for it is refused whole, with its own text",
            ),
            (
                Fault::CaOldRefusal,
                "with nobody to hand over for it is refused whole, with its own text",
            ),
            (
                Fault::CaLentNotAtOnce,
                "what all the covered owe would not pay is refused as lent out, at once",
            ),
        ],
    );
}

/// THE STEP CHECK'S OWN LINES for an action accepted as a collection only
/// (`check::collected_only`), each shown by an outcome or a state bent by hand: the count
/// it says, a collection of nothing, a transfer of the action's own, an order made or
/// removed, a market's parameters changed.
#[test]
fn the_step_check_holds_a_collection_only_to_its_word() {
    let c = a_lent_pool_owed(Faults::NONE).unwrap_or_else(|t| panic!("{t}"));
    let m = with_most(&c.m, 8);
    let (next, out) = m.step(c.now, "lp", &c.small).expect("the sale at the most");
    assert_eq!(out.result, Answer::Collected(8));
    check_invariants(&m, "lp", &c.small, &next, &out).expect("as the model leaves it");
    let reported = |after: &Model, out: &Outcome, text: &str| {
        let trouble = ex_model::check::check_step(&m, "lp", &c.small, after, out)
            .expect_err(&format!("nothing reported; expected `{text}`"));
        assert!(trouble.starts_with(text), "{trouble}; expected `{text}`");
    };
    let bent = |f: &dyn Fn(&mut Outcome)| {
        let mut o = out.clone();
        f(&mut o);
        o
    };
    let state = |f: &dyn Fn(&mut Model)| {
        let mut after = next.clone();
        f(&mut after);
        after
    };
    for (o, text) in [
        (
            bent(&|o| o.result = Answer::Collected(9)),
            "collected: answered 9 and handed over for 8",
        ),
        (
            bent(&|o| {
                o.result = Answer::Collected(0);
                o.more.handed.clear();
            }),
            "collected: answered 0 and handed over for 0",
        ),
        (
            bent(&|o| o.transfers[0].data.w = "exit"),
            "collected: a transfer of the action's own: exit",
        ),
    ] {
        reported(&next, &o, text);
    }
    for (after, text) in [
        (
            state(&|s| drop(s.orders.pop_first())),
            "collected: an order was made or removed",
        ),
        (
            state(&|s| s.next_order += 1),
            "collected: an order was made or removed",
        ),
        (
            state(&|s| cover_params(s).sweep += 1),
            "collected: a market's parameters changed",
        ),
    ] {
        reported(&after, &out, text);
    }
}

/// THE READ `payable`, in the same case with the most one action may collect one under
/// what the larger sale needs. `now` is what one action can have the pool's row pay: the
/// smaller sale is paid no more than that out of the row and goes; the larger one would
/// be paid more (its payment is the one it gets with nobody behind) and at the most is a
/// collection only; and it is what the row holds after an action that collects the most. `once_all`
/// is what the row holds once everybody has handed over, to the atoms the group keeps
/// for its members' roundings.
fn the_read_of_what_the_pool_can_pay(f: Faults) -> Play {
    let c = a_lent_pool_owed(Faults::NONE)?;
    let most = c.many - 1;
    let (mut m, now) = (with_most(&c.m, most), c.now);
    let honest = m.clone();
    m.faults = f;
    let p = m.payable(MK, QUOTE);
    let pool_row = |m: &Model| m.ledger.balance(&Address::pool(MK), QUOTE);
    // Everybody handed over for, and the two sales there.
    let mut back = honest.clone();
    cover_params(&mut back).sweep = behind(&honest);
    let poke = Action::Two(Action2::Poke { market: MK });
    back.apply(now, "lp", &poke)
        .map_err(|t| format!("[the play] the poke: {t}"))?;
    let paid = |a: &Action| {
        back.step(now, "lp", a)
            .map(|(_, out)| from_the_pool(&out))
            .map_err(|t| format!("[the play] with nobody behind the sale is refused: {t}"))
    };
    let (small, large) = (paid(&c.small)?, paid(&c.large)?);
    let goes = |a: &Action| done(&honest.step(now, "lp", a));
    // An action that collects the most, and what the row then holds.
    let mut after = honest.clone();
    cover_params(&mut after).sweep = most;
    after
        .apply(now, "lp", &poke)
        .map_err(|t| format!("[the play] the poke: {t}"))?;
    check(
        "the play",
        behind(&back) == 0 && goes(&c.small) && !goes(&c.large) && p.holds == pool_row(&honest),
        || {
            format!(
                "{} behind after the poke; the sales go: {}, {}",
                behind(&back),
                goes(&c.small),
                goes(&c.large)
            )
        },
    )?;
    check(
        "the read says what one action can have the pool pay",
        small <= p.now && p.now < large && p.now == pool_row(&after),
        || {
            format!(
                "the read: {p:?}; the smaller sale is paid {small} out of the row and goes, \
                 the larger {large} and is refused; after an action that collects {most} the \
                 row holds {}",
                pool_row(&after)
            )
        },
    )?;
    let all = pool_row(&back);
    check(
        "the read says what the pool holds once everybody has handed over",
        p.once_all <= all && all - p.once_all < 40 && p.now < p.once_all,
        || format!("the read: {p:?}; with everybody handed over the row holds {all}"),
    )
}

#[test]
fn the_read_says_what_the_pool_can_pay_in_one_action() {
    red(
        "what the pool can pay",
        the_read_of_what_the_pool_can_pay,
        &[
            (
                Fault::CaReadPastMost,
                "the read says what one action can have the pool pay",
            ),
            (
                Fault::CaReadForgetsPot,
                "the read says what the pool holds once everybody has handed over",
            ),
        ],
    );
}

/// `collectMost` is a parameter of the market, 0 to 256 (rule 21's `bad params` over it).
fn the_most_is_a_parameter(f: Faults) -> Play {
    let mut w = World::new(f, WIDE, &[], |_| {});
    let is = |w: &World| w.m.s2.markets[&MK].params.cover.collect_most;
    check("the play", is(&w) == 64, || {
        format!("the default is {}", is(&w))
    })?;
    w.params("the most a parameter may be", |p| {
        p.cover.collect_most = 256
    })?;
    let mut params = w.m.s2.markets[&MK].params;
    params.cover.collect_most = 257;
    let said =
        w.m.step(
            w.now,
            "ex",
            &Action::Two(Action2::SetParams { market: MK, params }),
        )
        .map(|_| "accepted");
    check(
        "`collectMost` over 256 is refused",
        said == Err("bad params".to_string()) && is(&w) == 256,
        || format!("`collectMost` 257: {said:?}; it is {}", is(&w)),
    )
}

#[test]
fn the_most_one_action_collects_is_a_parameter_of_the_market() {
    red(
        "the most is a parameter",
        the_most_is_a_parameter,
        &[(Fault::CaMostAnyNumber, "`collectMost` over 256 is refused")],
    );
}

/// MEASURED, not asserted (`--ignored --nocapture`): the wait as built for 4, 40 and 400
/// covered borrowers who never act again, with `sweep` 1, 2 and 16, at most 64 collected
/// by one action for its payment: how many claims of his own, nothing between, pay an
/// owner in full.
#[test]
#[ignore = "prints the measurement"]
fn how_long_an_order_waits_for_the_covered() {
    for n in [4usize, 40, 400] {
        for sweep in [1u32, 2, 16] {
            let (behind, due, large, small) =
                the_wait(Faults::NONE, n, sweep).unwrap_or_else(|t| panic!("{n}, {sweep}: {t}"));
            let says = |w: &Wait| {
                format!(
                    "may claim {} quote atoms; paid in full by {} of his own claims, nothing \
                     between (each paid {:?}, handing over for {:?})",
                    w.claim,
                    w.paid.len(),
                    w.paid,
                    w.handed
                )
            };
            println!(
                "{n} covered, sweep {sweep}: after the cover's action {behind} have yet to hand \
                 over and the pool's row owes PAID {due} quote atoms\n  the large order: {}\n  \
                 the smallest order: {}",
                says(&large),
                says(&small)
            );
        }
    }
}

// ----- a claim is paid as far as its row reaches -------------------------------------------

/// A CLAIM IS PAID AS FAR AS THE ROW THE ORDERS ARE PAID FROM REACHES, AND THE REST STAYS
/// CLAIMABLE ON THE ORDER (the owner, 22 Dec). The case of `a_covered_group` with forty,
/// ten times `a_tiny_pool`'s, as the cover's action left it, and the most one action may
/// collect set to 10: 39 are behind, and cyd's large order (which shares its generation
/// with sam's small one, so that it is paid by its shares) may claim more than ten
/// hand-overs bring.
/// 1. His claim is ACCEPTED: it hands over for ten, is paid all the row then holds, and
///    what it collected stays.
/// 2. The rest stays claimable on the order: the order's `unpaid`, and the read of what a
///    claim pays, say what he could claim less what he was paid; after every claim.
/// 3. His next claims pay it, each as far as the row reaches; in all he is paid what he
///    could claim at the start, to the atom, and then a claim is `nothing done`.
/// 4. A page that hears the events alone (the picture of live.md, event 18 with it) says
///    after every claim what the order may still claim.
/// A CANCEL of the same order is another matter: it is paid in full or, at the most, is a
/// collection only, as any payment (before the claims it hands over for ten and the order
/// stands, nothing paid; it goes after them).
fn a_claim_in_part(f: Faults) -> Play {
    const MOST: u32 = 10;
    let c = a_covered_group_in(f, 40, 1, 10, true)?;
    let (mut m, now) = (with_most(&c.w.m, MOST), c.w.now);
    let claim = Action::Claim { order: c.large };
    let paid_row = |m: &Model| m.ledger.balance(&Address::paid(MK), QUOTE);
    let may = m.order_pays(c.large).unwrap_or(0);
    let shares = m.levels.values().flat_map(|l| l.gens.values());
    check(
        "the play",
        behind(&m) == 39 && may > 0 && shares.clone().any(|g| g.n == 2),
        || format!("{} behind; the large order may claim {may}", behind(&m)),
    )?;
    let cancel = Action::Cancel { order: c.large };
    let label = "at the most a cancel is accepted as a collection only";
    let (next, out) = m
        .step(now, "cyd", &cancel)
        .map_err(|t| format!("[{label}] the cancel of the large order is refused: {t}"))?;
    let handed = out.more.handed.len() as u32;
    let from = out.transfers.iter().filter(|t| t.from == Address::paid(MK));
    let pays: u64 = from.map(|t| t.amount).sum();
    check(
        label,
        out.result == Answer::Collected(MOST)
            && handed == MOST
            && pays == 0
            && next.orders.get(&c.large) == m.orders.get(&c.large),
        || {
            format!(
                "the cancel of the large order, at most {MOST} collected, answers {:?}; it \
                 handed over for {handed} and the orders' row paid {pays}; the order is as it \
                 was: {}",
                out.result,
                next.orders.get(&c.large) == m.orders.get(&c.large)
            )
        },
    )?;
    let mut picture = picture::Picture::read(&m);
    let (mut paid, mut claims) = (0u64, 0u32);
    while paid < may {
        let before = m.clone();
        let label = "a claim at the most is paid as far as its row reaches, and keeps what it \
                     collected";
        let out = m
            .apply(now, "cyd", &claim)
            .map_err(|t| format!("[{label}] claim {}: refused: {t}", claims + 1))?;
        claims += 1;
        let from = out.transfers.iter().filter(|t| t.from == Address::paid(MK));
        let pays: u64 = from.map(|t| t.amount).sum();
        let handed = out.more.handed.len() as u32;
        paid += pays;
        // In full, or all the row held at the most.
        let reaches = paid == may || (handed == MOST && paid_row(&m) == 0 && pays > 0);
        check(
            label,
            reaches && behind(&m) + handed == behind(&before),
            || {
                format!(
                    "claim {claims} handed over for {handed} and paid {pays} ({paid} of {may} \
                     so far); the orders' row then holds {}; {} were behind, {} are",
                    paid_row(&m),
                    behind(&before),
                    behind(&m)
                )
            },
        )?;
        let left = (m.order_pays(c.large), m.orders[&c.large].unpaid);
        check(
            "the rest stays claimable on the order",
            left == (Some(may - paid), may - paid),
            || {
                format!(
                    "after claim {claims} he has been paid {paid} of {may}; (a claim would \
                     pay, the order's `unpaid`) is {left:?}"
                )
            },
        )?;
        picture
            .step("cyd", &claim, &out)
            .and_then(|_| picture.agrees(&m))
            .map_err(|t| format!("[the events say what a claim left unpaid] {t}"))?;
        check("the play", claims < 40, || "forty claims".into())?;
    }
    let said = m.apply(now, "cyd", &claim).map(|_| "accepted");
    let cancels = m.step(now, "cyd", &cancel);
    check(
        "the play",
        claims > 1 && said == Err("nothing done".to_string()) && done(&cancels),
        || {
            format!(
                "paid in full by {claims} claims; one more is {said:?}; the cancel then: {:?}",
                cancels.as_ref().map(|(_, out)| &out.result)
            )
        },
    )?;
    // The smallest order beside it is paid what it could claim, by its own claims.
    let small = m.order_pays(c.small).unwrap_or(0);
    let out = m
        .apply(now, "sam", &Action::Claim { order: c.small })
        .map_err(|t| format!("[the play] sam's claim: {t}"))?;
    let from = out.transfers.iter().filter(|t| t.from == Address::paid(MK));
    let got: u64 = from.map(|t| t.amount).sum();
    check("the play", small > 0 && got == small, || {
        format!("sam could claim {small} and was paid {got}")
    })?;
    ex_model::check::check_state(&m).map_err(|t| format!("[invariants] {t}"))
}

#[test]
fn a_claim_is_paid_as_far_as_its_row_reaches_and_the_rest_stays_claimable() {
    let c = a_covered_group_in(Faults::NONE, 40, 1, 10, true).unwrap_or_else(|t| panic!("{t}"));
    let mut most_ten = c.w.m.clone();
    cover_params(&mut most_ten).collect_most = 10;
    let at_ten = Covered {
        w: World {
            m: most_ten,
            now: c.w.now,
            reference: c.w.reference.clone(),
        },
        ..c
    };
    let wait = wait_of(&at_ten, "cyd", at_ten.large).unwrap_or_else(|t| panic!("{t}"));
    println!(
        "forty covered, at most 10 collected by one action: the large order may claim {} and \
         is paid in full by {} claims, nothing between: each paid {:?}, handing over for {:?}",
        wait.claim,
        wait.paid.len(),
        wait.paid,
        wait.handed
    );
    red(
        "a claim in part",
        a_claim_in_part,
        &[
            (
                Fault::CaClaimPaysPastPot,
                "a claim at the most is paid as far as its row reaches, and keeps what it \
                 collected",
            ),
            (
                Fault::CaRemainderLost,
                "the rest stays claimable on the order",
            ),
            (
                Fault::CaRemainderTwice,
                "the rest stays claimable on the order",
            ),
            (
                Fault::CaUnpaidUnsaid,
                "the events say what a claim left unpaid",
            ),
            (
                Fault::CaCollectsPastMost,
                "at the most a cancel is accepted as a collection only",
            ),
            (
                Fault::CaRefusedAtMost,
                "at the most a cancel is accepted as a collection only",
            ),
        ],
    );
}

// ----- a deposit after covers in part --------------------------------------------------------

/// THREE ON ONE STEP, COVERED IN PART `covers` TIMES (the play of the divergence pinned on
/// 22 Dec, 06:55): three borrow on one step and the line is raised once for each cover.
/// The figure the last cover wrote for the group is the line's own, between two steps of
/// the ladder. No fault is planted in it. `settled`: everybody is handed over for after it.
fn three_covered_in_part(covers: u32, settled: bool) -> Result<World, String> {
    let people = names(&["m1", "m2", "m3"]);
    let mut w = World::new(Faults::NONE, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip([1_000_003u64, 2_500_001, 777_777]) {
        w.lend(who, size, 18 * size)?;
    }
    let mut made = 0;
    for i in 0..covers {
        w.now += 600;
        let out = w.line("the line is raised", 120_000 + 15_000 * i)?;
        made += out.more.cover_steps.iter().filter(|c| c.num > 0).count();
    }
    check("the play", made as u32 == covers, || {
        format!("{covers} raises of the line made {made} covers in part")
    })?;
    if settled {
        w.collect_all("the collection")?;
    }
    Ok(w)
}

/// `m` with `f` planted.
fn planted(m: &Model, f: Faults) -> Model {
    let mut m = m.clone();
    m.faults = f;
    m
}

/// THE LEAST DEPOSIT THAT REACHES THE NEXT STEP OF THE LADDER for `who` in `m`, and what
/// one atom less is refused with BY THE RULE BEFORE 22 Dec, 08:30 (planted: `DpOff`, a
/// deposit filed by the ladder under the figure the cover wrote, and so under the line).
fn the_least_that_reaches_a_step(m: &Model, now: u32, who: &str) -> (u64, Option<String>) {
    let m = planted(m, Faults::one(Fault::DpOff));
    let puts = |amount: u64| m.step(now, who, &to_margin(QUOTE, amount)).map(|_| ());
    // (More collateral reaches a higher step: from the least that is accepted up, all are.)
    let (mut lo, mut hi) = (1u64, 1 << 30);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if puts(mid).is_ok() {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (lo, (lo > 1).then(|| puts(lo - 1).err()).flatten())
}

/// The margin book and the ledger of `m` alone (what an action leaves; the planted set and
/// the counters of the run aside).
fn books(m: &Model) -> (&ex_model::margin::Book, &Ledger) {
    (&m.s2.margin, &m.ledger)
}

/// A DEPOSIT THAT DOES NOT REACH THE NEXT STEP: `who` moves `x` atoms of his collateral
/// into his margin row, in `m` with `f` planted. Held:
/// - it is ACCEPTED (the tested design accepts every deposit);
/// - (a) HE STANDS WHERE HIS HAND-OVER ALONE LEAVES HIM: his position's row and its read
///   are what they are after actions that do nothing but collect (pokes: as many as hand
///   over for the same people the deposit's action handed over for);
/// - (b) NOBODY ELSE AND NOTHING OF HIS GROUP HAS MOVED: the whole margin book is the
///   pokes' (every position, every group's record and with it the start of its next
///   cover, the units of each token, the second key, what the pool's row is owed);
/// - WHAT HE PUT IN IS HIS OWN: the ledger is the pokes' but for `x` atoms moved from his
///   spot row to his margin row.
/// Answers the state the deposit left.
fn a_deposit_stays(m: &Model, now: u32, f: Faults, who: &str, x: u64) -> Result<Model, String> {
    let m = planted(m, f);
    let handed =
        |out: &Outcome| -> Vec<String> { out.more.handed.iter().map(|h| h.1.clone()).collect() };
    let (put, out) = m.step(now, who, &to_margin(QUOTE, x)).map_err(|t| {
        format!("[a deposit after covers in part is accepted] {who} puts in {x} atoms: {t}")
    })?;
    let (mut poked, mut collected) = (m.clone(), vec![]);
    for _ in 0..handed(&out).len().max(1) {
        let (next, out) = poked
            .step(now, "lp", &Action::Two(Action2::Poke { market: MK }))
            .map_err(|t| format!("[the play] a poke: {t}"))?;
        collected.extend(handed(&out));
        poked = next;
    }
    check("the play", handed(&out) == collected, || {
        format!(
            "the deposit of {who} handed over for {:?}, the pokes for {collected:?}",
            handed(&out)
        )
    })?;
    let key = (who.to_string(), MK);
    let rows = |m: &Model| {
        (
            m.s2.margin.positions.get(&key).cloned(),
            m.position(who, MK),
        )
    };
    check(
        "a deposit that reaches no higher step leaves him where the cover left him",
        rows(&put) == rows(&poked) && rows(&put).0.is_some(),
        || {
            // (The row's step, units and counted collateral; all of it is compared.)
            let short = |m: &Model| rows(m).0.map(|p| (p.step, p.units, p.held));
            format!(
                "{who} put in {x} atoms: his row (step, units, collateral counted) is {:?}; \
                 with nothing put in, {:?}",
                short(&put),
                short(&poked)
            )
        },
    )?;
    check(
        "a deposit moves nobody else and nothing of his group",
        put.s2.margin == poked.s2.margin,
        || {
            // (Each group's units, count and atoms kept for roundings, and each token's
            // units; all of the book is compared.)
            let short = |m: &Model| {
                let book = &m.s2.margin;
                let steps: Vec<_> = book
                    .steps
                    .iter()
                    .map(|(k, s)| (k.2, s.units, s.locked, s.slack))
                    .collect();
                let units: Vec<_> = book.debts.values().map(|d| d.shares).collect();
                (steps, units)
            };
            let (a, b) = (&put.s2.margin, &poked.s2.margin);
            format!(
                "{who} put in {x} atoms: the groups (step, units, count, kept for roundings) \
                 and the tokens' units are {:?}; with nothing put in, {:?} (positions the \
                 same: {}; the second key: {}; owed: {})",
                short(&put),
                short(&poked),
                a.positions == b.positions,
                a.filed == b.filed,
                a.owed == b.owed
            )
        },
    )?;
    let mut ledger = poked.ledger.clone();
    let (spot, row) = (Address::spot(who), Address::margin(who, MK));
    let moved = ledger
        .rows
        .get_mut(&(spot.clone(), QUOTE))
        .and_then(|r| r.amount.checked_sub(x).map(|left| r.amount = left))
        .is_some();
    ledger
        .rows
        .entry((row.clone(), QUOTE))
        .and_modify(|r| r.amount += x);
    check(
        "what he put in is his own, in his margin row",
        moved && put.ledger == ledger,
        || {
            let held = |m: &Model, a: &Address| m.ledger.balance(a, QUOTE);
            format!(
                "{who} put in {x} atoms: his margin row holds {} and his spot row {}; with \
                 nothing put in, {} and {}; the pool's row {} and {}",
                held(&put, &row),
                held(&put, &spot),
                held(&poked, &row),
                held(&poked, &spot),
                held(&put, &Address::pool(MK)),
                held(&poked, &Address::pool(MK))
            )
        },
    )?;
    Ok(put)
}

/// The same action by `who` from the same state under `f` and under the rule before the
/// deposit's own (planted: `DpOff`): what each answered, and whether the two left the same
/// margin book and ledger, or refused with the same words.
fn as_before(m: &Model, now: u32, f: Faults, who: &str, a: &Action) -> (String, String, bool) {
    let (here, there) = (
        planted(m, f).step(now, who, a),
        planted(m, Faults::one(Fault::DpOff)).step(now, who, a),
    );
    let says = |r: &Result<(Model, Outcome), String>| match r {
        Ok(_) => "accepted".to_string(),
        Err(t) => t.clone(),
    };
    let same = match (&here, &there) {
        (Ok((a, _)), Ok((b, _))) => books(a) == books(b),
        (Err(a), Err(b)) => a == b,
        _ => false,
    };
    (says(&here), says(&there), same)
}

/// The least deposit that reaches the next step after two covers in the play above, atoms
/// of quote: about half a hundredth of what his position counts. Until 22 Dec, 08:30 it
/// was the least deposit ACCEPTED (the known divergence pinned at 06:55): every smaller
/// one was refused `under the maintenance margin`.
const LEAST_AFTER_TWO: u64 = 665_608;

/// FILED NO LOWER THAN THE COVER LEFT HIM (the owner's ruling by the coordinator, 22 Dec;
/// the tested design accepts every deposit and a deposit files nothing there). After
/// covers in part the figure of his group is the raised line's own, between two steps of
/// the ladder. A deposit of collateral that does not reach the next step of the ladder
/// leaves him ON THE GROUP HE STOOD ON, AT THE FIGURE THE COVER WROTE, exactly as he
/// stood: what he put in lies in his margin row, his own, counted for nothing until it
/// reaches a step. One that reaches the next step files him there, as it always did.
///
/// THE STATES: (1) the play of the pin as it stood, two covers in part, two of the three
/// behind, `m1` deposits; (2) the same with everybody handed over for; (3) the last of
/// his group: the other two have put in more and stand higher, and the units their
/// roundings left spare are the group's still; (4) one cover only.
/// IN EACH, for 1, 10 and 10,000 atoms and for one atom less than reaches the next step:
/// `a_deposit_stays`. Then:
/// - A DEPOSIT THAT REACHES THE NEXT STEP FILES HIM THERE, AS BEFORE: one deposit of the
///   least that reaches it, and one atom more on top of the largest of those above (what
///   he put in counts once it reaches a step): each leaves the books the rule before left.
/// - (c) A WITHDRAWAL AND A NEW LOAN AFTER SUCH A DEPOSIT FILE AS THEY DID BEFORE
///   (`as_before`), and what they answer today is pinned.
fn a_deposit_after_covers(f: Faults) -> Play {
    let pin = three_covered_in_part(2, false)?;
    let settled = three_covered_in_part(2, true)?;
    let mut last = three_covered_in_part(2, true)?;
    for (who, size) in [("m2", 2_500_001u64), ("m3", 777_777)] {
        last.ok("more collateral", who, to_margin(QUOTE, 90 * size))?;
    }
    let once = three_covered_in_part(1, false)?;
    check(
        "the play",
        last.step_of("m2") != last.step_of("m1") && last.step_of("m3") != last.step_of("m1"),
        || "the other two still stand on the step".into(),
    )?;
    let mut least = vec![];
    for (name, w) in [
        ("as the pin stood", &pin),
        ("everybody handed over for", &settled),
        ("the last of his group", &last),
        ("one cover", &once),
    ] {
        let (reaches, refused) = the_least_that_reaches_a_step(&w.m, w.now, "m1");
        least.push(reaches);
        // (After one cover his row already holds what the next step counts, to an atom.)
        let amounts: Vec<u64> = [1, 10, 10_000, reaches - 1]
            .into_iter()
            .filter(|x| (1..reaches).contains(x))
            .collect();
        check(
            "the play",
            name == "one cover" || refused.as_deref() == Some("under the maintenance margin"),
            || format!("{name}: by the rule before, one atom under {reaches} is {refused:?}"),
        )?;
        let mut put = None;
        for x in amounts {
            let state = a_deposit_stays(&w.m, w.now, f, "m1", x)
                .map_err(|t| t.replacen("] ", &format!("] {name}: "), 1))?;
            put = Some((x, state));
        }
        // ONE DEPOSIT OF ALL THAT REACHES THE NEXT STEP files him there, as before.
        let whole = to_margin(QUOTE, reaches);
        let (here, there, same) = as_before(&w.m, w.now, f, "m1", &whole);
        check(
            "a deposit that reaches the next step files him there, as before",
            same && here == "accepted",
            || format!("{name}: {reaches} atoms: {here}; by the rule before: {there}"),
        )?;
        let Some((x, put)) = put else {
            continue;
        };
        // ... and so does THE REST ON TOP of what an earlier deposit left in his row,
        // counted for nothing: the filing counts all his row holds, as it did before.
        let rest = to_margin(QUOTE, reaches - x);
        let (here, there, same) = as_before(&put, w.now, f, "m1", &rest);
        check(
            "a deposit that reaches the next step files him there, as before",
            same && here == "accepted",
            || {
                format!(
                    "{name}: {x} atoms, then {} more: {here}; by the rule before: {there}",
                    reaches - x
                )
            },
        )?;
    }
    check("the play", least[0] == LEAST_AFTER_TWO, || {
        format!("the least that reaches the next step in each state: {least:?}")
    })?;
    // (c) AFTER SUCH A DEPOSIT: one atom more taken out than his row holds uncounted, and a
    // new loan, each as the rule before files it: at the raised line, and with the line
    // back where it was (the two are then accepted, and filed by the ladder). (What his row
    // holds uncounted, what he put in with it, goes back to his wallet since 11:30:
    // `what_no_group_counts`.)
    let put = a_deposit_stays(&pin.m, pin.now, Faults::NONE, "m1", 10_000)?;
    let mut params = put.s2.markets[&MK].params;
    params.pos.maint_margin_ppm = 55_000;
    let eased = put
        .step(
            pin.now,
            "ex",
            &Action::Two(Action2::SetParams { market: MK, params }),
        )
        .map_err(|t| format!("[the play] the line goes back: {t}"))?
        .0;
    let mut said = vec![];
    for (line, m) in [("the line raised", &put), ("the line back", &eased)] {
        for (what, a) in [
            (
                "takes out one atom more than his row holds uncounted",
                to_spot(not_counted(m, "m1") + 1),
            ),
            ("borrows more", take(1, SELL, 100_000)),
        ] {
            let (here, there, same) = as_before(m, pin.now, f, "m1", &a);
            check(
                "a withdrawal and a new loan after such a deposit file as they did before",
                same,
                || format!("{line}: m1 {what}: {here}; by the rule before: {there}"),
            )?;
            said.push(here);
        }
    }
    check("the play", said == AFTER_A_DEPOSIT, || {
        format!("after such a deposit a withdrawal and a new loan answer {said:?}")
    })
}

/// What `m1` is answered after his deposit of 10,000 atoms in the play of the pin: taking
/// out one atom more than his row holds uncounted, borrowing 100,000 base more; at the
/// raised line, and with the line back where it was. As the rule before the deposit's own
/// answered each. (Until 22 Dec, 11:30 what he had put in could not leave again while he
/// stood at the raised line; it can since: `what_no_group_counts`.)
const AFTER_A_DEPOSIT: [&str; 4] = [
    "collateral in use",
    "under the opening margin",
    "accepted",
    "accepted",
];

/// What `who`'s margin row holds of his collateral (the quote: the plays owe base) beyond
/// what his position counts, in `m`.
fn not_counted(m: &Model, who: &str) -> u64 {
    let p = &m.s2.margin.positions[&(who.to_string(), MK)];
    m.ledger.balance(&Address::margin(who, MK), QUOTE) - p.held
}

fn to_spot(amount: u64) -> Action {
    Action::ToSpot {
        market: MK,
        token: QUOTE,
        amount,
    }
}

#[test]
fn a_deposit_after_covers_in_part_leaves_him_on_the_group_he_stood_on() {
    red(
        "a deposit after covers in part",
        a_deposit_after_covers,
        &[
            (Fault::DpOff, "a deposit after covers in part is accepted"),
            (
                Fault::DpAtomCounted,
                "a deposit that reaches no higher step leaves him where the cover left him",
            ),
            (
                Fault::DpSlackDropped,
                "a deposit moves nobody else and nothing of his group",
            ),
            (
                Fault::DpSpareNotBack,
                "a deposit moves nobody else and nothing of his group",
            ),
            (
                Fault::DpNeverUp,
                "a deposit that reaches the next step files him there, as before",
            ),
            (
                Fault::DpAnyAction,
                "a withdrawal and a new loan after such a deposit file as they did before",
            ),
            (
                Fault::DpAtomGained,
                "what he put in is his own, in his margin row",
            ),
        ],
    );
}

/// THE MEASUREMENT (printed; `--ignored --nocapture`; it holds nothing): WHAT ELSE A
/// BORROWER COVERED IN PART IS ANSWERED AT THE RAISED LINE, by his own actions other than a
/// deposit of collateral. Each is sent from the state the covers left, on a copy.
/// - In the play of the pin (three on one step, two covers in part): `m1` pays back a
///   part of what he owes (the token owed into his margin row), in several sizes, and the
///   least payment that is accepted; he buys back by a margin take.
/// - In the play of `each_action_hands_over` with the line LEFT RAISED: the claim, the
///   cancel and the `cancelAll` of a borrower's own margin order.
#[test]
#[ignore = "prints the measurement"]
fn what_a_borrower_covered_in_part_is_answered_at_the_raised_line() {
    let w = three_covered_in_part(2, false).unwrap_or_else(|t| panic!("{t}"));
    let says = |m: &Model, now: u32, who: &str, a: &Action| match m.step(now, who, a) {
        Ok((next, _)) => format!(
            "ACCEPTED (he stands on step {:?})",
            next.s2
                .margin
                .positions
                .get(&(who.to_string(), MK))
                .map(|p| p.step)
        ),
        Err(t) => format!("REFUSED `{t}`"),
    };
    let read = w.m.position("m1", MK).expect("his position");
    let debt = &w.m.s2.margin.debts[&(MK, BASE)];
    let owes = ex_model::margin::owed(read.units, debt.sd, debt.shares);
    println!(
        "three on one step, two covers in part: m1 stands on step {}, owes {owes} base, his \
         position counts {} quote",
        read.step, read.keeps
    );
    for x in [1u64, 100, 10_000, owes / 100, owes / 10, owes / 2, owes] {
        println!(
            "  m1 pays back {x} base (toMargin of the token owed): {}",
            says(&w.m, w.now, "m1", &to_margin(BASE, x))
        );
    }
    let pays = |x: u64| w.m.step(w.now, "m1", &to_margin(BASE, x)).is_ok();
    let (mut lo, mut hi) = (1u64, owes);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if pays(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    println!(
        "  the least payment that is accepted: {lo} base of {owes} ({} parts in a million)",
        lo as u128 * 1_000_000 / owes as u128
    );
    for x in [10_000u64, 100_000] {
        println!(
            "  m1 buys back {x} base by a margin take: {}",
            says(&w.m, w.now, "m1", &take(1, BUY, x))
        );
    }
    // The borrowers by an order that rests, the line left raised.
    let people = names(&["clm", "cnl", "cal"]);
    let mut w = World::new(Faults::NONE, (X, Y), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.cover.cover_min = 1;
    });
    let mut ids = vec![];
    for (who, quarters) in [("clm", 601), ("cnl", 640), ("cal", 640)] {
        w.ok("a loan by an order", who, to_margin(QUOTE, 360_000_000))
            .unwrap_or_else(|t| panic!("{t}"));
        let out = w
            .ok("a loan by an order", who, order(SELL, 2_000_000, quarters))
            .unwrap_or_else(|t| panic!("{t}"));
        ids.push(placed(&out));
    }
    w.ok("the order is filled", "cyd", take(0, BUY, 4_000_000))
        .unwrap_or_else(|t| panic!("{t}"));
    for ppm in [150_000u32, 200_000, 250_000] {
        w.now += 60;
        let out = w
            .line("the line is raised", ppm)
            .unwrap_or_else(|t| panic!("{t}"));
        let parts = out.more.cover_steps.iter().filter(|c| c.num > 0).count();
        let whole = out.more.cover_steps.len() - parts;
        println!("borrowers by an order: the line at {ppm}: {parts} covers in part, {whole} whole");
        for (kind, who, a) in [
            ("claims his order", "clm", Action::Claim { order: ids[0] }),
            ("cancels his order", "cnl", Action::Cancel { order: ids[1] }),
            ("cancels all", "cal", Action::CancelAll { market: MK }),
            ("puts in 1 atom of collateral", "clm", to_margin(QUOTE, 1)),
        ] {
            println!(
                "  {who} {kind} (the read: {:?}): {}",
                w.m.position(who, MK).map(|n| (n.step, n.units, n.covers)),
                says(&w.m, w.now, who, &a)
            );
        }
    }
    // A CLAIM THAT BRINGS LITTLE: one borrower by a large order that rests, filled in
    // part; the line is raised (a cover in part); then a little more of his order is
    // bought, and he claims it.
    let people = names(&["clm"]);
    let mut w = World::new(Faults::NONE, (X, Y), &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.cover.cover_min = 1;
    });
    let go = |w: &mut World, label: &str, who: &str, a: Action| {
        w.ok(label, who, a).unwrap_or_else(|t| panic!("{t}"))
    };
    go(
        &mut w,
        "a loan by an order",
        "clm",
        to_margin(QUOTE, 3_600_000_000),
    );
    let id = placed(&go(
        &mut w,
        "a loan by an order",
        "clm",
        order(SELL, 20_000_000, 601),
    ));
    go(
        &mut w,
        "the order is filled in part",
        "cyd",
        take(0, BUY, 4_000_000),
    );
    go(&mut w, "he claims", "clm", Action::Claim { order: id });
    for ppm in (6..14).map(|i| 50_000u32 * i) {
        w.now += 60;
        let out = w
            .line("the line is raised", ppm)
            .unwrap_or_else(|t| panic!("{t}"));
        let parts = out.more.cover_steps.iter().filter(|c| c.num > 0).count();
        println!(
            "one borrower by a large order: the line at {ppm}: {parts} covers in part of {}",
            out.more.cover_steps.len()
        );
        if parts == 0 {
            continue;
        }
        for bought in [10_000u64, 100_000, 1_000_000] {
            let mut m = w.m.clone();
            let filled = m.apply(w.now, "cyd", &take(0, BUY, bought));
            let may = m.order_pays(id);
            println!(
                "  {bought} base more is bought ({:?}); his order may claim {may:?}; clm claims \
                 (the read: {:?}): {}",
                filled.map(|_| ()),
                m.position("clm", MK).map(|n| (n.step, n.units, n.covers)),
                says(&m, w.now, "clm", &Action::Claim { order: id })
            );
        }
    }
    // A CLAIM AND A CANCEL THAT BRING LESS THAN REACHES A STEP: three on one step, ten
    // times the pin's sizes; `m1` has two small margin asks besides, one filled before the
    // covers and not claimed, one resting far from the price.
    let people = names(&["m1", "m2", "m3"]);
    let mut w = World::new(Faults::NONE, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip([10_000_030u64, 25_000_010, 7_777_770]) {
        w.lend(who, size, 18 * size)
            .unwrap_or_else(|t| panic!("{t}"));
    }
    let filled = placed(&go(&mut w, "an order", "m1", order(SELL, 10_000, 600)));
    go(&mut w, "it is filled", "cyd", take(0, BUY, 10_000));
    let rests = placed(&go(&mut w, "an order", "m1", order(SELL, 10_000, 608)));
    println!(
        "three on one step with two small margin asks of m1: the filled one may claim {:?}, \
         the resting one {:?}; steps {:?}",
        w.m.order_pays(filled),
        w.m.order_figures(rests),
        people.iter().map(|who| w.step_of(who)).collect::<Vec<_>>()
    );
    for i in 0..2 {
        w.now += 600;
        let out = w
            .line("the line is raised", 120_000 + 15_000 * i)
            .unwrap_or_else(|t| panic!("{t}"));
        let parts = out.more.cover_steps.iter().filter(|c| c.num > 0).count();
        println!(
            "  the line at {}: {parts} covers in part of {}; the filled order may claim {:?}",
            120_000 + 15_000 * i,
            out.more.cover_steps.len(),
            w.m.order_pays(filled)
        );
        for (kind, a) in [
            ("claims the filled order", Action::Claim { order: filled }),
            ("cancels the resting order", Action::Cancel { order: rests }),
            ("cancels all", Action::CancelAll { market: MK }),
            ("puts in 1 atom of collateral", to_margin(QUOTE, 1)),
        ] {
            println!(
                "  m1 {kind} (the read: {:?}): {}",
                w.m.position("m1", MK).map(|n| (n.step, n.units, n.covers)),
                says(&w.m, w.now, "m1", &a)
            );
        }
    }
}

// ----- the pool's price is its book's ------------------------------------------------------

/// THE PRICE IS UNTOUCHED BY WHAT THE POOL'S ROW HOLDS (the owner, 22 Dec: the advance
/// "shouldn't impact the pools pricing algorithm"). The case of `a_covered_group` with
/// forty in a pool ten times `a_tiny_pool`'s whose quote nobody has borrowed: the cover
/// buys base from the asks, and the pool's row pays the asks' owners at once. ONE book,
/// and THREE states of the pool's row of the collateral token:
/// - ADVANCED, as the cover's action left it: the row holds less than before the cover by
///   what it paid the orders' pot, and is owed what the cover cost;
/// - OWED: some have handed over and the row holds more, others are behind;
/// - PAID BACK: everybody has handed over, and the row holds more than before the cover.
/// In each, on a copy, to the atom the same:
/// 0. the price the pool quotes: what the least sale is paid, all of it by the pool;
/// 1. the pool's leg of a trade: a sale of 1% of its base, through the pool and on into
///    the bid (the answer, what moved between the seller and the exchange, the reserves
///    after);
/// 2. the bands a trade is given either way (`Model::bands`) and the stops of the speed
///    limit (`State::limits`).
/// And, in the case of `a_lent_pool_owed` (the pool's row holds NOTHING and a sale must
/// collect before it is paid):
/// 3. a trade that collects first: each of the two sales there, sent as the cover's action
///    left the pool and sent with everybody handed over (the answer, what moved between
///    the seller and the exchange, the reserves after).
/// `only`: that one of the four alone (so that each is seen red by itself).
fn the_price_whatever_the_row_holds(f: Faults, only: Option<usize>) -> Play {
    let pool_row = |m: &Model| m.ledger.balance(&Address::pool(MK), QUOTE);
    let c = a_covered_group_in(f, 40, 1, 10, false)?;
    let mut w = c.w;
    let row = |m: &Model| (pool_row(m), m.s2.margin.owed(MK, QUOTE));
    let advanced = w.m.clone();
    for _ in 0..20 {
        w.poke("the collection")?;
    }
    let owed = w.m.clone();
    w.collect_all("the collection")?;
    let back = w.m.clone();
    let states = [&advanced, &owed, &back];
    let rows = states.map(row);
    let book = |m: &Model| (m.markets[&MK].clone(), m.s2.markets[&MK].clone());
    let one_book = states.iter().all(|m| book(m) == book(&back));
    check(
        "the play",
        rows[0].0 < rows[1].0
            && rows[1].0 < rows[2].0
            && rows[0].1 > rows[1].1
            && rows[1].1 > 0
            && rows[2].1 == 0
            && one_book,
        || {
            format!(
                "the pool's row (holds, is owed) in the three states: {rows:?}; the book the \
                 same in all: {one_book}"
            )
        },
    )?;
    let now = w.now;
    // A sale by "lp" on a copy: the answer, what moved between the seller and the
    // exchange (the token, from him or to him, the amount), the pool's reserves after.
    let sells = |m: &Model, size: u64| {
        let (next, out) = m.step(now, "lp", &take(0, SELL, size))?;
        let lp = Address::spot("lp");
        let moved: Vec<(u32, bool, u64)> = out
            .transfers
            .iter()
            .filter(|t| t.from == lp || t.to == lp)
            .map(|t| (t.token, t.from == lp, t.amount))
            .collect();
        let pool = &next.markets[&MK];
        Ok::<_, String>((out.result.clone(), moved, (pool.x, pool.y, pool.k)))
    };
    let x = back.markets[&MK].x;
    // The plays are plays: with the row paid back the least sale moves the pool alone, and
    // the larger one moves it further and goes on into the bid.
    let (least, leg) = (sells(&back, 10_000), sells(&back, x / 100));
    let after = |sale: &Result<(Answer, Vec<(u32, bool, u64)>, (u64, u64, u128)), String>| {
        sale.as_ref().ok().map(|s| s.2 .0)
    };
    let levels =
        |sale: &Result<(Answer, Vec<(u32, bool, u64)>, (u64, u64, u128)), String>| match sale {
            Ok((Answer::Take(t), _, _)) => Some(t.levels),
            _ => None,
        };
    check(
        "the play",
        after(&least) == Some(x + 10_000)
            && levels(&least) == Some(0)
            && after(&leg).is_some_and(|x1| x1 > x + 10_000 && x1 < x + x / 100)
            && levels(&leg) == Some(1),
        || format!("the sales with the row paid back, pool's base {x}: {least:?}; {leg:?}"),
    )?;
    let the_same = |label: &str, what: &dyn Fn(&Model) -> String| {
        let said = states.map(what);
        check(label, said[0] == said[2] && said[1] == said[2], || {
            format!(
                "advanced: {}\nowed: {}\npaid back: {}",
                said[0], said[1], said[2]
            )
        })
    };
    let wanted = |i: usize| only.map_or(true, |o| o == i);
    if wanted(0) {
        the_same(
            "the pool quotes the same price whatever its row holds",
            &|m| format!("{:?}", sells(m, 10_000)),
        )?;
    }
    if wanted(1) {
        the_same(
            "the pool's leg of a trade is the same whatever its row holds",
            &|m| format!("{:?}", sells(m, x / 100)),
        )?;
    }
    if wanted(2) {
        the_same(
            "the bands and the speed limit are the same whatever the pool's row holds",
            &|m| {
                format!(
                    "{:?}; {:?}; {:?}",
                    m.bands(MK, true, now),
                    m.bands(MK, false, now),
                    m.s2.limits(MK, m.markets[&MK].k),
                )
            },
        )?;
    }
    if wanted(3) {
        let c = a_lent_pool_owed(Faults::NONE)?;
        let now = c.now;
        // Everybody handed over for, by one action that names the market.
        let mut back = c.m.clone();
        cover_params(&mut back).sweep = behind(&c.m);
        back.apply(now, "lp", &Action::Two(Action2::Poke { market: MK }))
            .map_err(|t| format!("[the play] the poke: {t}"))?;
        cover_params(&mut back).sweep = 1;
        let mut owed = c.m.clone();
        (owed.faults, back.faults) = (f, f);
        // A sale: (the answer, what moved between the seller and the exchange, the
        // reserves after), and how many it handed over for.
        let sells = |m: &Model, a: &Action| {
            let (next, out) = m.step(now, "lp", a)?;
            let lp = Address::spot("lp");
            let moved: Vec<(u32, bool, u64)> = out
                .transfers
                .iter()
                .filter(|t| t.from == lp || t.to == lp)
                .map(|t| (t.token, t.from == lp, t.amount))
                .collect();
            let pool = &next.markets[&MK];
            let did = (out.result.clone(), moved, (pool.x, pool.y, pool.k));
            Ok::<_, String>((did, out.more.handed.len()))
        };
        for a in [&c.small, &c.large] {
            let (there, here) = (sells(&back, a), sells(&owed, a));
            check(
                "a trade that collects first is paid what it is with the row full",
                matches!((&there, &here), (Ok(t), Ok(h)) if t.0 == h.0),
                || format!("with nobody behind: {there:?}\ncollecting first: {here:?}"),
            )?;
            check(
                "the play",
                matches!((&there, &here), (Ok(t), Ok(h)) if t.1 == 0 && h.1 > 1),
                || format!("with nobody behind: {there:?}\ncollecting first: {here:?}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn the_pools_price_is_its_books_whatever_its_row_holds() {
    the_price_whatever_the_row_holds(Faults::NONE, None).unwrap_or_else(|t| panic!("{t}"));
    // No vanity: the price read from what the row holds turns each of the four red.
    for (i, label) in [
        "[the pool quotes the same price whatever its row holds]",
        "[the pool's leg of a trade is the same whatever its row holds]",
        "[the bands and the speed limit are the same whatever the pool's row holds]",
        "[a trade that collects first is paid what it is with the row full]",
    ]
    .into_iter()
    .enumerate()
    {
        match the_price_whatever_the_row_holds(Faults::one(Fault::CaPriceFromRow), Some(i)) {
            Ok(()) => panic!("CaPriceFromRow is planted and {label} is not red"),
            Err(t) => assert!(
                t.starts_with(label),
                "CaPriceFromRow is planted and another check is red: {t}"
            ),
        }
    }
}

// ----- what an action needs collected ------------------------------------------------------

/// MEASURED on the rule as built, not asserted (`--ignored --nocapture`): the owner's
/// fourth condition of 22 Dec (an action that needs the pool's row, or the row the orders
/// are paid from, to pay more than it holds while covered borrowers are behind collects
/// first, at most `collectMost` hand-overs, 64). The case of `a_covered_group` at 40 and
/// 400, as the cover's action left it with one collected an action. A spot sale of base
/// by "lp" sized at 1%, 10% and 50% of the pool's book reserve of base (worth as much of
/// its reserve of quote, the collateral token), with the large bid beside the pool and
/// with it cancelled; and the large order's claim. Each is SENT AS IT WOULD BE (what it
/// answers, how many it handed over for, its work); "needs" is the least `collectMost`
/// with which it is accepted.
#[test]
#[ignore = "prints the measurement"]
fn what_an_action_needs_collected() {
    // `m` with the collection at `sweep` an action and at most `most` for a payment.
    let set = |m: &Model, sweep: u32, most: u32| {
        let mut m = with_most(m, most);
        cover_params(&mut m).sweep = sweep;
        m
    };
    for n in [40usize, 400] {
        let c = a_covered_group(Faults::NONE, n, 1).unwrap_or_else(|t| panic!("{n}: {t}"));
        let (now, m) = (c.w.now, c.w.m.clone());
        let most = m.s2.markets[&MK].params.cover.collect_most;
        let pool_row = |m: &Model| m.ledger.balance(&Address::pool(MK), QUOTE);
        let figures = |m: &Model| {
            let book = &m.s2.margin;
            format!(
                "{} behind; the pool's book reserve {} base, {} quote; its row holds {} quote, \
                 is owed {} by the covered, owes the orders' row {}, has lent {} quote; the \
                 read `payable`: {:?}",
                behind(m),
                m.markets[&MK].x,
                m.markets[&MK].y,
                pool_row(m),
                book.owed(MK, QUOTE),
                book.paid_due(MK, QUOTE),
                book.lent(MK, QUOTE),
                m.payable(MK, QUOTE)
            )
        };
        println!(
            "{n} covered, after the cover's action (one collected an action, at most {most} \
             for a payment): {}",
            figures(&m)
        );
        // The work of one hand-over: a poke that collects one against one that collects none.
        let poke = Action::Two(Action2::Poke { market: MK });
        let work_at = |k: u32| {
            let at = set(&m, k, most);
            let (next, out) = at.step(now, "lp", &poke).expect("a poke");
            (work(&at, &next, &out), out.more.handed.len())
        };
        println!(
            "  a poke (transfers, events, rows written), hand-overs: none collected {:?}; one \
             {:?}; two {:?}; 64 {:?}",
            work_at(0),
            work_at(1),
            work_at(2),
            work_at(64)
        );
        // An action as it is sent: what it answers, the hand-overs it made, its work.
        let sent = |m: &Model, who: &str, a: &Action| match m.step(now, who, a) {
            Ok((next, out)) => format!(
                "ACCEPTED, handed over for {}, work (transfers, events, rows) {:?}",
                out.more.handed.len(),
                work(m, &next, &out)
            ),
            Err(t) => format!("REFUSED `{t}`"),
        };
        let needs = |m: &Model, who: &str, a: &Action| match fewest(m, now, who, a) {
            Ok(k) => format!("needs {k} collected"),
            Err(t) => format!("refused with everybody collected: `{t}`"),
        };
        // The large order's claim, and how many of them it takes with nothing between.
        let claim = Action::Claim { order: c.large };
        let wait = wait_of(&c, "cyd", c.large).unwrap_or_else(|t| panic!("{n}: {t}"));
        println!(
            "  the large order's claim: {}; paid in full ({}) by {} claims, nothing between: \
             each paid {:?}, handing over for {:?}",
            sent(&m, "cyd", &claim),
            wait.claim,
            wait.paid.len(),
            wait.paid,
            wait.handed
        );
        // The state his claims leave, and what the sale of 1% beside the bid needs then.
        let mut paid = m.clone();
        for _ in 0..wait.paid.len() {
            paid = paid.step(now, "cyd", &claim).expect("his claim").0;
        }
        let size = paid.markets[&MK].x / 100;
        println!(
            "  after those claims: {} behind, the pool's row owes the orders' row {}; a sale of \
             1% ({size} base), the bid beside the pool: {}; {}",
            behind(&paid),
            paid.s2.margin.paid_due(MK, QUOTE),
            sent(&paid, "lp", &take(0, SELL, size)),
            needs(&paid, "lp", &take(0, SELL, size))
        );
        for beside in [true, false] {
            let mut m = m.clone();
            if !beside {
                // (The bid is cancelled with nobody collected by it: like against like.)
                let cancel = Action::Cancel { order: c.bid };
                let quiet = set(&m, 0, 0);
                let next = quiet.step(now, "cyd", &cancel).expect("the cancel").0;
                m = set(&next, 1, most);
            }
            for pct in [1u64, 10, 50] {
                let size = m.markets[&MK].x * pct / 100;
                let sale = |size: u64| take(0, SELL, size);
                let mut line = format!(
                    "  a sale of {pct}% ({size} base), the bid {}: {}; {}",
                    if beside {
                        "beside the pool"
                    } else {
                        "cancelled"
                    },
                    sent(&m, "lp", &sale(size)),
                    needs(&m, "lp", &sale(size))
                );
                if let Ok((_, out)) = m.step(now, "lp", &sale(size)) {
                    println!("{line}; the pool's row paid {} quote", from_the_pool(&out));
                    continue;
                }
                // Smaller attempts as they would be sent, each the largest that goes.
                let largest = |m: &Model, most: u64| {
                    // (A take hands in ten thousand atoms at least: from there up, a
                    // smaller sale needs less of the pool's row.)
                    let least = 10_000.min(most);
                    if m.step(now, "lp", &sale(least)).is_err() {
                        return 0;
                    }
                    let (mut lo, mut hi) = (least, most);
                    while lo < hi {
                        let mid = lo + (hi - lo).div_ceil(2);
                        if m.step(now, "lp", &sale(mid)).is_ok() {
                            lo = mid;
                        } else {
                            hi = mid - 1;
                        }
                    }
                    lo
                };
                let (mut at, mut left, mut collected) = (m.clone(), size, 0);
                let mut sizes = vec![];
                while left > 0 && sizes.len() < 12 {
                    let s = largest(&at, left);
                    if s == 0 {
                        break;
                    }
                    let (next, out) = at.step(now, "lp", &sale(s)).expect("it goes");
                    collected += out.more.handed.len();
                    (at, left) = (next, left - s);
                    sizes.push(s);
                }
                line += &format!(
                    "; smaller attempts: {} went ({sizes:?} base, {collected} hand-overs), \
                     {left} base of it left",
                    sizes.len()
                );
                if left > 0 {
                    line += &format!(
                        "; the least sale then: {}; then {}",
                        sent(&at, "lp", &sale(10_000.min(left))),
                        figures(&at)
                    );
                }
                println!("{line}");
            }
        }
    }
}

// ----- the work of one cover ---------------------------------------------------------------

/// THE WORK OF ONE ACTION, counted: its transfers, its events, and the rows it wrote
/// (positions, steps, closed groups, debts, rows of the positions' second key, rows of the
/// ledger).
fn work(before: &Model, next: &Model, out: &Outcome) -> (usize, usize, usize) {
    fn changed<K: Ord, V: PartialEq>(
        a: &std::collections::BTreeMap<K, V>,
        b: &std::collections::BTreeMap<K, V>,
    ) -> usize {
        a.iter().filter(|(k, v)| b.get(k) != Some(v)).count()
            + b.keys().filter(|k| !a.contains_key(k)).count()
    }
    let (was, is) = (&before.s2.margin, &next.s2.margin);
    let rows = changed(&was.positions, &is.positions)
        + changed(&was.steps, &is.steps)
        + changed(&was.closed, &is.closed)
        + changed(&was.debts, &is.debts)
        + was.filed.symmetric_difference(&is.filed).count();
    (
        out.transfers.len(),
        out.events.len() + out.more.events.len(),
        rows,
    )
}

/// `n` borrowers on one step; one cover in part, then one whole. The work of each.
fn one_group_of(f: Faults, n: usize) -> Result<[(usize, usize, usize); 2], String> {
    let people: Vec<String> = (0..n).map(|i| format!("b{i:04}")).collect();
    // (`sweep` 1: each action hands over for one. The cover in part, the action that
    // raises the least cover and the whole cover each do, so the group of 3 still has a
    // member behind at its whole cover, as the group of 3,000 has: like against like.)
    let mut w = World::new(f, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.pos.debt_limit_ppm = 0;
        p.cover.cover_min = 1;
        p.cover.sweep = 1;
    });
    // (The setup is not held to the invariants action by action: they are read over the
    // whole state, and three thousand loans would read it six thousand times. The state
    // they leave is held to them below, with the covers' own actions.)
    for (i, who) in people.iter().enumerate() {
        let size = 20_000 + (i as u64 % 7);
        for a in [to_margin(QUOTE, 18 * size), take(1, SELL, size)] {
            w.m.apply(w.now, who, &a)
                .map_err(|t| format!("[the play] the loan of {who}: {t}"))?;
        }
    }
    w.reference = Reference::read(&w.m, MK);
    let group = w.step_of(&people[0]);
    let steps = &w.m.s2.margin.steps;
    check(
        "the play",
        steps.len() == 1 && steps.values().all(|st| st.members as usize == n) && group.is_some(),
        || format!("{n} borrowers stand on {} steps", steps.len()),
    )?;
    let mut counts = [(0, 0, 0); 2];
    for (i, (min, ppm)) in [(1, 120_000), (u32::MAX, 300_000)].into_iter().enumerate() {
        w.now += 600;
        w.params("the least cover", |p| p.cover.cover_min = min)?;
        let before = w.m.clone();
        let out = w.line("the line is raised", ppm)?;
        check(
            "the play",
            out.more.cover_steps.len() == 1
                && out.more.cover_steps[0].members as usize == n
                && (out.more.cover_steps[0].num == 0) == (i == 1),
            || format!("the covers are {:?}", out.more.cover_steps),
        )?;
        counts[i] = work(&before, &w.m, &out);
    }
    Ok(counts)
}

#[test]
fn the_work_of_one_cover_is_the_same_for_3_members_and_for_3000() {
    let few = one_group_of(Faults::NONE, 3).unwrap_or_else(|t| panic!("{t}"));
    let many = one_group_of(Faults::NONE, 3_000).unwrap_or_else(|t| panic!("{t}"));
    println!("one cover in part, one whole: (transfers, events, rows written) {few:?} for 3 members, {many:?} for 3,000");
    assert_eq!(
        few, many,
        "the work of a cover grows with its group: 3 members against 3,000"
    );
    // No vanity: an action that hands over for everybody who is behind does more for more.
    let f = Faults::one(Fault::CaSweepUnbounded);
    let (few, many) = (
        one_group_of(f, 3).unwrap_or_else(|t| panic!("{t}")),
        one_group_of(f, 40).unwrap_or_else(|t| panic!("{t}")),
    );
    assert_ne!(
        few, many,
        "CaSweepUnbounded is planted and the work is the same for 3 members and for 40"
    );
}

// ----- the streams and the plays of the vectors --------------------------------------------

/// One stream walked in its world with the reference beside it, every invariant, and each
/// covering action against the same action from the members' sum
/// (`per_borrower::walk_held`); then everybody is handed over for (pokes). The first check
/// that fails; or what was seen, how far ahead of the members' sum its covers came, and
/// how many actions were refused at the most one action may collect (measurements).
fn walked(
    world: &StreamWorld,
    stream: &[StreamOp],
    f: Faults,
    set: &[(&'static str, u64)],
) -> Result<(Seen, u64), String> {
    walked_far(world, stream, f, set).map(|(seen, _, owed)| (seen, owed))
}

fn walked_far(
    world: &StreamWorld,
    stream: &[StreamOp],
    f: Faults,
    set: &[(&'static str, u64)],
) -> Result<(Seen, Ahead, u64), String> {
    walked_whole(world, stream, f, set, &mut |_| Ok(()))
}

/// The same; `held` is shown what the stream's own steps left (before the end's pokes)
/// and may fail the walk.
fn walked_whole(
    world: &StreamWorld,
    stream: &[StreamOp],
    f: Faults,
    set: &[(&'static str, u64)],
    held: &mut dyn FnMut(&per_borrower::Walked) -> Play,
) -> Result<(Seen, Ahead, u64), String> {
    walked_on(world, stream, f, set, held, &mut |_, _, _| Ok(()))
}

/// The same; `on` goes on from what the stream's own steps left (the state, the second,
/// the reference), before the end's pokes, and may fail the walk.
fn walked_on(
    world: &StreamWorld,
    stream: &[StreamOp],
    f: Faults,
    set: &[(&'static str, u64)],
    held: &mut dyn FnMut(&per_borrower::Walked) -> Play,
    on: &mut dyn FnMut(&mut Model, &mut u32, &mut Reference) -> Play,
) -> Result<(Seen, Ahead, u64), String> {
    let done = per_borrower::walk_held(world, stream, f, set, MK)?;
    held(&done)?;
    let (mut m, mut now, mut r) = (done.m, done.now, done.reference);
    on(&mut m, &mut now, &mut r)?;
    // Everybody is handed over for at the end. (With `sweep` 0 nobody collects: it is set.)
    if m.s2.markets[&MK].params.cover.sweep == 0 {
        let mut params = m.s2.markets[&MK].params;
        params.cover.sweep = 2;
        let a = Action::Two(Action2::SetParams { market: MK, params });
        let (next, out) = m
            .step(now, "ex", &a)
            .map_err(|t| format!("[the end] {t}"))?;
        r.follow(&m, &next, "ex", &out)?;
        m = next;
    }
    for _ in 0..10_000 {
        if m.s2.margin.late(MK, Faults::NONE).is_none() {
            break;
        }
        let a = Action::Two(Action2::Poke { market: MK });
        let (next, out) = m
            .step(now, "lp", &a)
            .map_err(|t| format!("[the end] {t}"))?;
        r.follow(&m, &next, "lp", &out)?;
        check_invariants(&m, "lp", &a, &next, &out).map_err(|t| format!("[invariants] {t}"))?;
        m = next;
    }
    check(
        "everybody is handed over for at the end",
        r.settled(),
        || "the pokes ended and somebody is behind".into(),
    )?;
    Ok((r.seen, done.ahead, done.at_the_most))
}

/// Every stream and play of the vectors: (its name, its world, its steps).
fn the_streams() -> Vec<(String, StreamWorld, Vec<StreamOp>)> {
    let mut all = vec![];
    for (name, _, ops) in scenarios2::cover_streams() {
        all.push((format!("cover-stream-{name}"), scenarios2::COVER_WORLD, ops));
    }
    for (name, _, ops) in scenarios2::chase_streams() {
        all.push((format!("chase-{name}"), scenarios2::COVER_WORLD, ops));
    }
    for (name, _, ops) in scenarios2::play_streams() {
        all.push((format!("play-{name}"), scenarios2::PLAY_WORLD, ops.clone()));
    }
    all
}

/// The streams with the default `sweep` (1), with two collected an action, and with
/// nobody collecting until the end (`sweep` 0: every hand-over is the borrower's own
/// action, one an action collects for its payment, or the end's).
#[test]
fn the_streams_and_the_plays_end_where_the_member_by_member_way_ends() {
    for sweep in [1u64, 2, 0] {
        let (mut all, mut refused) = (Seen::default(), 0);
        for (name, world, ops) in the_streams() {
            let (seen, owed) = walked(&world, &ops, Faults::NONE, &[("sweep", sweep)])
                .unwrap_or_else(|t| panic!("{name} (sweep {sweep}): {t}"));
            all.add(&seen);
            refused += owed;
        }
        println!(
            "sweep {sweep}: {} actions, {} with a cover; covers of a group in part {}, whole {}; \
             hand-overs {}, the most covers one answered for {}; the most members of a covered \
             group {}",
            all.actions,
            all.covering,
            all.parts,
            all.wholes,
            all.hand_overs,
            all.covers_most,
            all.members_most
        );
        println!(
            "sweep {sweep}: against the member-by-member way: units fewer in {} hand-overs, at \
             most {}; collateral atoms fewer in {}, at most {}; that way would have handed \
             back {} times, at most {} atoms; principal or cost lower by at most {}",
            all.units_times,
            all.units_most,
            all.atoms_times,
            all.atoms_most,
            all.back_times,
            all.back_most,
            all.cost_most
        );
        println!(
            "sweep {sweep}: THE OPEN POINT: the pool's row could not pay the orders at once in \
             {} actions, {} atoms in all, at most {} in one; actions refused at the most one \
             action may collect: {refused}",
            all.short_times, all.short_atoms, all.short_most
        );
    }
    // No vanity: with a fault planted in the hand-over's arithmetic, or in a cover's, a
    // stream is red at the reference, by name. (The last three: the plays with three in a
    // group; the atoms kept for roundings are found by a cover only where nobody collects.)
    for (f, set, label) in [
        (
            Fault::CaUnitsRoundDown,
            &[][..],
            "[his units are the member-by-member way's, rounded once]",
        ),
        (
            Fault::CaCountedAtLadder,
            &[][..],
            "[his row keeps what the member-by-member way leaves it, never more]",
        ),
        (
            Fault::CaPartsNotKept,
            &[][..],
            "[his part of what the covers bought and charged]",
        ),
        (
            Fault::CaStartTwoUnder,
            &[][..],
            "[a cover leaves each member what the tested design's would from the members' sum]",
        ),
        (
            Fault::CaSlackOver,
            &[][..],
            "[a cover starts from the members' sum, or under it by the atoms kept for roundings]",
        ),
        (
            Fault::CaDustElsewhere,
            &[("sweep", 0)][..],
            "[what a cover takes beyond what it sold and charged is the pool's rounding]",
        ),
    ] {
        let found = the_streams()
            .into_iter()
            .find_map(|(_, world, ops)| walked(&world, &ops, Faults::one(f), set).err());
        let text = found.unwrap_or_else(|| panic!("{f:?} is planted and every stream is green"));
        assert!(
            text.starts_with(label),
            "{f:?} is planted and another check is red: {text}"
        );
    }
}

/// NO LATER, NO SMALLER, with a fault planted. A play in which a clock step every hour
/// finds the group of three covered again with one of them behind: each such action is
/// made from its own state by a model that covers LATER (a cover due inside the gap is
/// made at its end) and by one that covers SMALLER (one part of 2^20 less than the least
/// that holds), and held against the same action from the members' sum: red, by name.
#[test]
fn a_cover_later_or_smaller_than_from_the_members_sum_is_seen() {
    let label = "[a cover comes no later and is no smaller than from the members' sum]";
    let (_, world, ops) = the_streams()
        .into_iter()
        .find(|s| s.0 == "play-sale-3p6-hourly")
        .expect("the play");
    let done = per_borrower::walk_held(&world, &ops, Faults::NONE, &[], MK)
        .unwrap_or_else(|t| panic!("{t}"));
    assert!(
        !done.sent.is_empty() && done.ahead.covers > 0,
        "the play has no covering action to make a second time"
    );
    for fault in [Fault::CvGapIgnored, Fault::CaPartSmaller] {
        let said: Vec<String> = done
            .sent
            .iter()
            .map(|(m, time, who, a)| {
                let mut ahead = Ahead::default();
                let there = per_borrower::from_the_members_sum(m, MK, &mut ahead)
                    .expect("a group of several, not all handed over");
                let mut planted = m.clone();
                planted.faults = Faults::one(fault);
                match (planted.step(*time, who, a), there.step(*time, who, a)) {
                    (Ok((_, real)), Ok((_, there))) => {
                        per_borrower::no_later_no_smaller(&real, &there, MK, &mut ahead)
                            .err()
                            .unwrap_or_else(|| "green".into())
                    }
                    (real, there) => format!("refused: {:?}, {:?}", real.err(), there.err()),
                }
            })
            .collect();
        assert!(
            said.iter().any(|t| t.starts_with(label)),
            "{fault:?} is planted and no covering action is red: {said:?}"
        );
    }
}

// ----- deposits mixed into the hourly plays --------------------------------------------------

/// The hourly plays of the vectors (three who owe USD between them, the price falling, a
/// clock step every hour for twenty-five hours: a cover of their group nearly every hour).
const HOURLY: [&str; 4] = [
    "play-sale-1p5-hourly",
    "play-sale-3p6-hourly",
    "play-sale-10-hourly",
    "play-sale-limit-hourly",
];

/// What the deposits put in, atoms of BTC (the collateral of the plays; 10,000 atoms are a
/// ten-thousandth of a BTC): from 1 to 10,000, none of them near a step of the ladder.
const PUT_IN: [u64; 10] = [1, 10, 100, 1_000, 10_000, 2, 37, 512, 4_999, 9_999];

/// AN HOURLY PLAY WITH DEPOSITS MIXED IN: after the clock step of every `every`th of its
/// twenty-five hours one of the three borrowers, in turn, puts a little collateral into
/// his margin row (`PUT_IN`, in turn). Every one is a deposit by a borrower whose group was
/// covered in part: with a deposit every hour each is handed over for by his own action
/// one hour in three; with one every third hour most covers find somebody behind.
fn with_deposits(ops: &[StreamOp], every: usize) -> Vec<StreamOp> {
    let hours = 25;
    let (head, tail) = ops.split_at(ops.len() - 2 * hours);
    let hour = [StreamOp::Wait(3_600), StreamOp::Poke(4)];
    assert!(
        tail.chunks(2)
            .all(|c| matches!(c, [StreamOp::Wait(3_600), StreamOp::Poke(4)])),
        "the play does not end with twenty-five hourly clock steps"
    );
    let mut all = head.to_vec();
    let mut n = 0;
    for h in 0..hours {
        all.extend(hour);
        if h % every == 0 {
            // (maker, taker, lender: 1, 2, 3; base is token 0 of a stream.)
            all.push(StreamOp::Put(1 + n % 3, 0, PUT_IN[n % PUT_IN.len()]));
            n += 1;
        }
    }
    all
}

/// One hourly play with deposits mixed in, walked as every stream is (`walked_far`: the
/// reference at every cover and hand-over, every invariant, each covering action against
/// the same action from the members' sum; everybody handed over for at the end), and
/// EVERY DEPOSIT OF IT IS ACCEPTED. What the reference saw and how far ahead of the
/// members' sum the covers came (measurements).
fn mixed(
    name: &str,
    every: usize,
    f: Faults,
    set: &[(&'static str, u64)],
) -> Result<(Seen, Ahead), String> {
    let (_, world, ops) = the_streams()
        .into_iter()
        .find(|s| s.0 == name)
        .expect("the play");
    let ops = with_deposits(&ops, every);
    let mut accepted = |done: &per_borrower::Walked| {
        let refused = done.refused.iter().find(|(_, a, _)| {
            matches!(a, Action::ToMargin { token, amount, .. }
                if *token == BASE && *amount <= 10_000)
        });
        check("every deposit is accepted", refused.is_none(), || {
            let (who, a, said) = refused.expect("one");
            format!("{who} {a:?}: {said}")
        })
    };
    walked_whole(&world, &ops, f, set, &mut accepted).map(|(seen, ahead, _)| (seen, ahead))
}

/// The walks of the deposits: each hourly play, a deposit every hour and every third hour,
/// the allowance at nothing (as the judge runs) and at its defaults, the collection at 1
/// an action (the default) and nobody collecting.
fn the_mixed() -> Vec<(&'static str, usize, Vec<(&'static str, u64)>)> {
    let mut all = vec![];
    for name in HOURLY {
        for every in [1, 3] {
            for allowance in [&[("roundingAtoms", 0), ("roundingDebt", 0)][..], &[][..]] {
                for sweep in [1u64, 0] {
                    let mut set = allowance.to_vec();
                    set.push(("sweep", sweep));
                    all.push((name, every, set));
                }
            }
        }
    }
    all
}

/// (d) THE BOUNDS OF THE EARLIER FINDINGS HOLD WITH DEPOSITS MIXED INTO THE PLAYS. Every
/// walk of `the_mixed` is green: every deposit is accepted; no cover starts over its
/// members' sum, and none more than one atom a member but one under it (and what the
/// members behind stand under already); a member is left never more than the tested
/// design's member; a depositor's row counts never more than his units at his group's
/// figure; no cover comes later or is smaller than from the members' sum.
#[test]
fn deposits_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings() {
    let mut all = Seen::default();
    for (name, every, set) in the_mixed() {
        let (seen, _) = mixed(name, every, Faults::NONE, &set)
            .unwrap_or_else(|t| panic!("{name}, a deposit every {every} hours, {set:?}: {t}"));
        all.add(&seen);
    }
    // What the walks are there to reach: covers of a group of several with somebody
    // behind, started under the members' sum, with the deposits between them.
    assert!(
        all.again > 0 && all.start_under > 0 && all.under_most > 0,
        "the walks do not reach the finding: {all:?}"
    );
    // No vanity: each bound with its fault planted, red by name in one of the walks.
    for (fault, label) in [
        (Fault::DpOff, "[every deposit is accepted]"),
        (
            Fault::DpAtomCounted,
            "[his own action leaves his row counting never more than his units at his group's \
             figure]",
        ),
        (
            Fault::DpSlackDropped,
            "[a cover never starts over the members' sum]",
        ),
    ] {
        // (The walks of one play: a deposit every hour and every third, both allowances,
        // one collected an action and nobody collecting.)
        let said: Vec<String> = the_mixed()
            .into_iter()
            .filter(|(name, _, _)| *name == HOURLY[1])
            .filter_map(|(name, every, set)| mixed(name, every, Faults::one(fault), &set).err())
            .collect();
        assert!(
            !said.is_empty(),
            "{fault:?} is planted and every walk is green"
        );
        assert!(
            said.iter().all(|t| t.starts_with(label)),
            "{fault:?} is planted and another check is red: {said:?}"
        );
    }
}

/// THE TABLES WITH DEPOSITS MIXED IN (printed; `--ignored --nocapture`; it holds nothing):
/// for every walk of `the_mixed`, and with two collected an action, what the reference saw
/// (how far under the members' sum a cover started, how often over it, what a member and
/// a group stood under the tested design's line) and how far ahead of the members' sum
/// the covers came; and beside each the same play with no deposit.
#[test]
#[ignore = "prints the measurement"]
fn the_tables_with_deposits_mixed_into_the_hourly_plays() {
    let line = |name: &str, s: &Seen, far: &Ahead| {
        println!(
            "{name}: covers in part {}, of them {} of a group of several before all had handed \
             over; such a cover started at most {} atoms under the members' sum ({} times over \
             it, at most {}); a member stood at most {} atoms under the tested design's line \
             after a cover, the members of one group together {}; a hand-over wrote a row at \
             most {} under it ({} hand-overs did); hand-overs {}; covers earlier than from \
             the members' sum {} (at most {} s), larger {} (at most {} parts of 2^20, {} atoms \
             bought more), made only here {}",
            s.parts,
            s.again,
            s.start_under,
            s.start_over_times,
            s.start_over,
            s.under_most,
            s.under_group,
            s.under_handed,
            s.under_times,
            s.hand_overs,
            far.earlier,
            far.seconds_most,
            far.larger,
            far.parts_most,
            far.bought_most,
            far.only
        );
    };
    for (what, allowance) in [
        (
            "the allowance at nothing",
            &[("roundingAtoms", 0), ("roundingDebt", 0)][..],
        ),
        ("the allowance at its defaults", &[][..]),
    ] {
        for sweep in [1u64, 2, 0] {
            let mut set = allowance.to_vec();
            set.push(("sweep", sweep));
            for every in [0usize, 1, 3] {
                let (mut all, mut far) = (Seen::default(), Ahead::default());
                let with = match every {
                    0 => "no deposit".to_string(),
                    n => format!("a deposit every {n} hours"),
                };
                for name in HOURLY {
                    let done = if every == 0 {
                        let (_, world, ops) = the_streams()
                            .into_iter()
                            .find(|s| s.0 == name)
                            .expect("the play");
                        walked_far(&world, &ops, Faults::NONE, &set).map(|(s, a, _)| (s, a))
                    } else {
                        mixed(name, every, Faults::NONE, &set)
                    };
                    match done {
                        Ok((seen, ahead)) => {
                            line(
                                &format!("{name}, {what}, sweep {sweep}, {with}"),
                                &seen,
                                &ahead,
                            );
                            all.add(&seen);
                            far.add(&ahead);
                        }
                        Err(t) => println!("{name}, {what}, sweep {sweep}, {with}: {t}"),
                    }
                }
                line(
                    &format!("IN ALL, {what}, sweep {sweep}, {with}"),
                    &all,
                    &far,
                );
            }
        }
    }
}

/// THE RED LINES (printed; `--ignored --nocapture`; it holds nothing): what the play of
/// the deposit and the walks with deposits mixed in say with each fault of the deposit
/// planted. (That each is red, and by which check, is held by the two tests above.)
#[test]
#[ignore = "prints the measurement"]
fn what_each_fault_of_the_deposit_says() {
    for f in [
        Fault::DpOff,
        Fault::DpAtomCounted,
        Fault::DpSlackDropped,
        Fault::DpSpareNotBack,
        Fault::DpNeverUp,
        Fault::DpAnyAction,
        Fault::DpAtomGained,
    ] {
        let said = a_deposit_after_covers(Faults::one(f)).err();
        println!(
            "{f:?}, the play of the deposit: {}",
            said.unwrap_or("green".into())
        );
    }
    for f in [Fault::DpOff, Fault::DpAtomCounted, Fault::DpSlackDropped] {
        let said = the_mixed()
            .into_iter()
            .filter(|(name, _, _)| *name == HOURLY[1])
            .find_map(|(name, every, set)| mixed(name, every, Faults::one(f), &set).err());
        println!(
            "{f:?}, the walks with deposits: {}",
            said.unwrap_or("green".into())
        );
    }
}

// ----- his other actions after covers in part ------------------------------------------------

/// The same action by `who` from the same state under `f` and under `rule` (a rule as it
/// stood before, planted): what each answered, and whether the two left the same margin
/// book and ledger, or refused with the same words.
fn as_under(
    m: &Model,
    now: u32,
    f: Faults,
    rule: Fault,
    who: &str,
    a: &Action,
) -> (String, String, bool) {
    let (here, there) = (
        planted(m, f).step(now, who, a),
        planted(m, Faults::one(rule)).step(now, who, a),
    );
    let says = |r: &Result<(Model, Outcome), String>| match r {
        Ok(_) => "accepted".to_string(),
        Err(t) => t.clone(),
    };
    let same = match (&here, &there) {
        (Ok((a, _)), Ok((b, _))) => books(a) == books(b),
        (Err(a), Err(b)) => a == b,
        _ => false,
    };
    (says(&here), says(&there), same)
}

/// THE LEAST `x` (up to `most`) for which `a(x)` by `who` is accepted BY THE RULE OF 22
/// Dec, 08:30 (planted: `RpOff`, only a deposit of collateral leaves him on his group),
/// and what one less is refused with. (A larger payment reaches a higher step: from the
/// least that is accepted up, all are.)
fn the_least_accepted(
    m: &Model,
    now: u32,
    who: &str,
    most: u64,
    a: &dyn Fn(u64) -> Action,
) -> (u64, Option<String>) {
    let m = planted(m, Faults::one(Fault::RpOff));
    let goes = |x: u64| m.step(now, who, &a(x)).map(|_| ());
    let (mut lo, mut hi) = (1u64, most);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if goes(mid).is_ok() {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (lo, (lo > 1).then(|| goes(lo - 1).err()).flatten())
}

/// AN ACTION OF HIS OWN THAT MAKES HIM NO WEAKER AND REACHES NO HIGHER STEP, after covers
/// in part: `who` sends `a` in `m` with `f` planted. Held, against the same state after
/// actions that do nothing but collect (pokes handing over for the same people):
/// - it is ACCEPTED (the tested design accepts every payment back and leaves its member
///   on his level);
/// - (a) HE STANDS ON THE GROUP HE STOOD ON, COUNTED FOR EXACTLY THE UNITS HE HAS LEFT:
///   with the units he had, his row is to the atom the row his hand-over wrote; with
///   fewer, it counts those units at the group's figure and not an atom more;
/// - THE UNITS HE PAID BACK LEAVE THE TOKEN'S UNITS, and nothing else does;
/// - (c) NOBODY ELSE MOVES, AND HIS GROUP CHANGES BY EXACTLY HIS CHANGE: the whole margin
///   book is the pokes' but for his own row, the debt rows of the payment, and his
///   group's units and count less what he had and plus what he has (its figure, the atoms
///   it keeps for roundings, its covers, and so the start of its next cover otherwise
///   untouched);
/// - (b) NO ATOM COMES TO HIM THAT HIS ACTION DID NOT BRING: a move, a cancel and a claim
///   leave the pool's row of his collateral as the pokes do (a take trades with the pool:
///   the judge holds his balances against the tested model's for it).
/// Answers the state the action left.
fn he_stays(
    m: &Model,
    now: u32,
    f: Faults,
    who: &str,
    what: &str,
    a: &Action,
) -> Result<Model, String> {
    let m = planted(m, f);
    let handed =
        |out: &Outcome| -> Vec<String> { out.more.handed.iter().map(|h| h.1.clone()).collect() };
    let (put, out) = m.step(now, who, a).map_err(|t| {
        format!("[an action that makes him no weaker is accepted after covers in part] {who} {what}: {t}")
    })?;
    let (mut poked, mut collected) = (m.clone(), vec![]);
    for _ in 0..handed(&out).len().max(1) {
        let (next, out) = poked
            .step(now, "lp", &Action::Two(Action2::Poke { market: MK }))
            .map_err(|t| format!("[the play] a poke: {t}"))?;
        collected.extend(handed(&out));
        poked = next;
    }
    check("the play", handed(&out) == collected, || {
        format!(
            "the action of {who} handed over for {:?}, the pokes for {collected:?}",
            handed(&out)
        )
    })?;
    let key = (who.to_string(), MK);
    let row = |m: &Model| m.s2.margin.positions.get(&key).cloned();
    let (Some(was), Some(is)) = (row(&poked), row(&put)) else {
        return Err(format!("[the play] {who} {what}: he has no position"));
    };
    let figure = put.s2.margin.ratio(MK, is.token, is.step, Faults::NONE);
    let counts = ex_model::margin::counted(is.units + is.extra, figure).map(|c| c + is.allow);
    let stood = (is.step, is.round, is.seen, is.kept, is.bought, is.charged)
        == (
            was.step,
            was.round,
            was.seen,
            was.kept,
            was.bought,
            was.charged,
        )
        && is.units <= was.units;
    let exact = if is.units == was.units {
        is == was
    } else {
        Some(is.held) == counts
    };
    check(
        "he stays on the group he stood on, counted for exactly the units he has left",
        stood && exact,
        || {
            format!(
                "{who} {what}: his row (step, units, collateral counted) is {:?}, was {:?}; \
                 the group's figure counts {counts:?} for the units he has left",
                (is.step, is.units, is.held),
                (was.step, was.units, was.held)
            )
        },
    )?;
    let token = |m: &Model| {
        let d = &m.s2.margin.debts[&(MK, is.token)];
        (d.shares, d.steps)
    };
    let paid = was.units.saturating_sub(is.units);
    check(
        "the units he paid back leave the token's units, and nothing else does",
        token(&put) == (token(&poked).0 - paid, token(&poked).1),
        || {
            format!(
                "{who} {what}: he paid back {paid} units; the token's units and steps in use \
                 are {:?}, were {:?}",
                token(&put),
                token(&poked)
            )
        },
    )?;
    let mut expected = poked.s2.margin.clone();
    expected.debts = put.s2.margin.debts.clone();
    expected.positions.insert(key.clone(), is.clone());
    if let Some(g) = expected.steps.get_mut(&(MK, was.token, was.step)) {
        g.units = g.units - was.units + is.units;
        g.locked = g.locked - was.held + is.held;
        g.held = g.held - was.held + is.held;
        g.extra = g.extra - was.extra + is.extra;
        g.allow = g.allow - was.allow + is.allow;
    }
    check(
        "nobody else moves, and his group changes by exactly his change",
        put.s2.margin == expected,
        || {
            let short = |b: &ex_model::margin::Book| {
                b.steps
                    .iter()
                    .map(|(k, s)| (k.2, s.units, s.locked, s.slack, s.members))
                    .collect::<Vec<_>>()
            };
            format!(
                "{who} {what}: the groups (step, units, count, kept for roundings, members) \
                 are {:?}; by his change alone, {:?} (positions the same: {}; the second key: \
                 {}; owed: {})",
                short(&put.s2.margin),
                short(&expected),
                put.s2.margin.positions == expected.positions,
                put.s2.margin.filed == expected.filed,
                put.s2.margin.owed == expected.owed
            )
        },
    )?;
    // (b) NO ATOM COMES TO HIM THAT HIS ACTION DID NOT BRING: where the action is no trade
    // with the pool, the pool's row of his collateral is the pokes'.
    let collateral = if is.token == BASE { QUOTE } else { BASE };
    let pool = |m: &Model| m.ledger.balance(&Address::pool(MK), collateral);
    check(
        "no atom comes to him that his action did not bring",
        matches!(a, Action::Take { .. }) || pool(&put) == pool(&poked),
        || {
            format!(
                "{who} {what}: the pool's row of his collateral holds {}; after the pokes \
                 alone, {}",
                pool(&put),
                pool(&poked)
            )
        },
    )?;
    Ok(put)
}

/// THREE ON ONE STEP WITH TWO SMALL MARGIN ASKS OF `m1`, covered in part twice: ten times
/// the pin's sizes; one ask of 10,000 base was filled before the covers and is not
/// claimed (what it earned is less than reaches a step), one rests far from the price.
/// Everybody is handed over for. Answers the orders: the filled one, the resting one.
fn three_with_orders() -> Result<(World, u64, u64), String> {
    let people = names(&["m1", "m2", "m3"]);
    let mut w = World::new(Faults::NONE, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip([10_000_030u64, 25_000_010, 7_777_770]) {
        w.lend(who, size, 18 * size)?;
    }
    let filled = placed(&w.ok("an order", "m1", order(SELL, 10_000, 600))?);
    // (The three sold the price down: a purchase brings it back up through the ask.)
    w.ok("it is filled", "cyd", take(0, BUY, 60_000_000))?;
    let rests = placed(&w.ok("an order", "m1", order(SELL, 10_000, 640))?);
    for i in 0..2 {
        w.now += 600;
        w.line("the line is raised", 120_000 + 15_000 * i)?;
    }
    w.collect_all("the collection")?;
    // (His group was covered in part, by each raise at the least.)
    let covers = w.step_of("m1").and_then(|(step, _)| {
        let st = w.m.s2.margin.steps.get(&(MK, BASE, step))?;
        Some(st.covers)
    });
    check("the play", covers.is_some_and(|n| n >= 2), || {
        format!("m1's group was covered in part {covers:?} times")
    })?;
    check(
        "the play",
        w.m.order_pays(filled).is_some_and(|x| x > 0),
        || format!("the filled order may claim {:?}", w.m.order_pays(filled)),
    )?;
    Ok((w, filled, rests))
}

/// HIS OTHER ACTIONS AFTER COVERS IN PART (the ruling of 22 Dec by the coordinator: the
/// model is brought to the tested design, which accepts every payment back and leaves
/// its member on his level with fewer units). A payment back of a part of what he owes,
/// by a move of the token owed and by a margin take that buys it; the cancel and the
/// `cancelAll` of his own resting margin order (what comes back pays back); a claim that
/// brings little: where the action reaches no higher step he stays on the group he stood
/// on (`he_stays`); where it reaches one he is filed there as before.
///
/// THE STATES: the pin's play after two covers in part (as it stood, two of the three
/// behind; everybody handed over for; the last of his group), and the three with `m1`'s
/// two small margin asks. Then:
/// - (d) WHAT MAKES HIM WEAKER IS JUDGED AS BEFORE: after such a payment, one atom more
///   taken out than his row holds uncounted, a loan, and a margin order that needs a
///   loan, each against the rule of 08:30, action for action;
/// - AFTER ONE COVER IN PART, with nothing in his row that his step did not count, the
///   same (there the rule before left him on his group too: the figure was still under
///   the ladder's next step);
/// - WHERE HIS ROW DOES NOT HOLD WHAT HIS GROUP WOULD COUNT FOR HIM the ladder's answer
///   stands, as before: a margin take that spends collateral his group counts and pays
///   nothing back; a payment that frees less than the rounding allowance was raised by
///   since he was filed.
fn his_other_actions_after_covers(f: Faults) -> Play {
    let pin = three_covered_in_part(2, false)?;
    let settled = three_covered_in_part(2, true)?;
    let mut last = three_covered_in_part(2, true)?;
    for (who, size) in [("m2", 2_500_001u64), ("m3", 777_777)] {
        last.ok("more collateral", who, to_margin(QUOTE, 90 * size))?;
    }
    let pays = |x: u64| to_margin(BASE, x);
    let buys = |x: u64| take(1, BUY, x);
    // (The search for the least the rule before accepted ends under what he owes.)
    let kinds: [(&str, &dyn Fn(u64) -> Action, [u64; 2], u64); 2] = [
        ("pays back", &pays, [1, 100], 1 << 19),
        ("buys back", &buys, [1_000, 5_000], 400_000),
    ];
    let mut least_of = vec![];
    for (name, w) in [
        ("as the pin stood", &pin),
        ("everybody handed over for", &settled),
        ("the last of his group", &last),
    ] {
        for (kind, a, small, most) in kinds {
            let (least, refused) = the_least_accepted(&w.m, w.now, "m1", most, a);
            least_of.push(least);
            check(
                "the play",
                refused.as_deref() == Some("under the maintenance margin"),
                || {
                    format!(
                        "{name}: by the rule before, m1 {kind} {} base: {refused:?}",
                        least - 1
                    )
                },
            )?;
            for x in small.into_iter().chain([least - 1]) {
                he_stays(&w.m, w.now, f, "m1", &format!("{kind} {x} base"), &a(x))
                    .map_err(|t| t.replacen("] ", &format!("] {name}: "), 1))?;
            }
            // WHERE IT REACHES A HIGHER STEP he is filed there, as before.
            let (here, there, same) = as_under(&w.m, w.now, f, Fault::RpOff, "m1", &a(least));
            check(
                "an action that reaches a higher step files him there, as before",
                same && here == "accepted",
                || format!("{name}: m1 {kind} {least} base: {here}; by the rule before: {there}"),
            )?;
        }
    }
    check("the play", least_of[0] == LEAST_PAID_BACK, || {
        format!("the least payment and purchase the rule before accepted: {least_of:?}")
    })?;
    // THE ORDERS: a claim that brings little; the cancel of his resting ask; `cancelAll`
    // (the resting ask and what the filled one earned).
    let (w, filled, rests) = three_with_orders()?;
    for (what, a) in [
        ("claims his filled order", Action::Claim { order: filled }),
        ("cancels his resting order", Action::Cancel { order: rests }),
        ("cancels all his orders", Action::CancelAll { market: MK }),
    ] {
        let before = planted(&w.m, Faults::one(Fault::RpOff)).step(w.now, "m1", &a);
        check(
            "the play",
            before.as_ref().err().map(|t| t.as_str()) == Some("under the maintenance margin"),
            || {
                format!(
                    "by the rule before, m1 {what}: {:?}",
                    before.as_ref().map(|_| ())
                )
            },
        )?;
        he_stays(&w.m, w.now, f, "m1", what, &a)?;
    }
    // (d) AFTER SUCH A PAYMENT, what makes him weaker: as the rule of 08:30 answers it.
    let paid = he_stays(
        &pin.m,
        pin.now,
        Faults::NONE,
        "m1",
        "pays back 100 base",
        &pays(100),
    )?;
    let mut said = vec![];
    for (what, a) in [
        (
            "takes out one atom more than his row holds uncounted",
            to_spot(not_counted(&paid, "m1") + 1),
        ),
        ("borrows more", take(1, SELL, 100_000)),
        ("places a margin ask", order(SELL, 100_000, 640)),
    ] {
        let (here, there, same) = as_under(&paid, pin.now, f, Fault::RpOff, "m1", &a);
        check("what makes him weaker is judged as before", same, || {
            format!("after a payment, m1 {what}: {here}; by the rule before: {there}")
        })?;
        said.push(here);
    }
    check("the play", said == AFTER_A_PAYMENT, || {
        format!("after such a payment, what makes him weaker answers {said:?}")
    })?;
    // AFTER ONE COVER IN PART, with nothing in his row that his step did not count: the
    // figure the cover wrote is still under the ladder's next step, and he stays the same.
    let once = nothing_spare(&["m1"], 1)?;
    for (kind, a, small, _) in kinds {
        for x in small {
            he_stays(
                &once.m,
                once.now,
                f,
                "m1",
                &format!("{kind} {x} base"),
                &a(x),
            )
            .map_err(|t| t.replacen("] ", "] after one cover: ", 1))?;
        }
    }
    // HIS ROW SHORT OF WHAT HIS GROUP COUNTS. `m2` and `m3` take out, before the covers,
    // all their rows hold beyond what their step counts. After the covers:
    // - a margin take of `m2` buys one atom of the token owed with his collateral (the
    //   least take is set to one atom): less than one part in a million of what he owes,
    //   so nothing is paid back, and his row holds less than his group counts for him;
    // - the rounding allowance is raised to its most, and `m3` pays back one atom: what
    //   that frees is less than the raise.
    // Each as the rule of 08:30 answered it.
    let mut w = nothing_spare(&["m2", "m3"], 2)?;
    let his = |m: &Model, who: &str| {
        let p = &m.s2.margin.positions[&(who.to_string(), MK)];
        (m.ledger.balance(&Address::margin(who, MK), QUOTE), p.held)
    };
    w.ok(
        "the least take is one atom",
        "ex",
        Action::SetMinTake { n: 1 },
    )?;
    let (holds, counted) = his(&w.m, "m2");
    let (here, there, same) = as_under(&w.m, w.now, f, Fault::RpOff, "m2", &buys(1));
    check(
        "the play",
        holds == counted && there == "under the maintenance margin",
        || format!("m2's row holds {holds}, his group counts {counted}; the rule before: {there}"),
    )?;
    check(
        "a take that spends collateral his group counts and pays nothing back is judged as before",
        same,
        || format!("m2 buys 1 base with his collateral: {here}; by the rule before: {there}"),
    )?;
    let most = ex_model::cover::ROUNDING_MOST;
    w.params("the rounding allowance is raised", |p| {
        p.cover.rounding_atoms = most
    })?;
    let (holds, counted) = his(&w.m, "m3");
    let (here, there, same) = as_under(&w.m, w.now, f, Fault::RpOff, "m3", &pays(1));
    check(
        "the play",
        holds == counted && there == "under the maintenance margin",
        || format!("m3's row holds {holds}, his group counts {counted}; the rule before: {there}"),
    )?;
    check(
        "a payment that frees less than his row is short of is judged as before",
        same,
        || {
            format!(
                "m3 pays back 1 base after the allowance was raised to {most}: {here}; by the \
                 rule before: {there}"
            )
        },
    )
}

/// THE THREE OF THE PIN, where each of `bare` took out, before the covers, all his row
/// held beyond what his step counts; then `covers` raises of the line, and everybody is
/// handed over for.
fn nothing_spare(bare: &[&str], covers: u32) -> Result<World, String> {
    let people = names(&["m1", "m2", "m3"]);
    let mut w = World::new(Faults::NONE, WIDE, &people, |p| {
        p.pos.open_margin_ppm = 1_000_000;
        p.pos.step_cap_ppm = 0;
        p.cover.cover_min = 1;
    });
    for (who, size) in people.iter().zip([1_000_003u64, 2_500_001, 777_777]) {
        w.lend(who, size, 18 * size)?;
    }
    for who in bare {
        let counted = w.m.s2.margin.positions[&(who.to_string(), MK)].held;
        let spare = w.held(who, QUOTE) - counted;
        w.ok("all his step does not count", who, to_spot(spare))?;
    }
    for i in 0..covers {
        w.now += 600;
        w.line("the line is raised", 120_000 + 15_000 * i)?;
    }
    w.collect_all("the collection")?;
    for who in bare {
        let key = (who.to_string(), MK);
        let covered = w.m.s2.margin.positions.get(&key).and_then(|p| {
            let st = w.m.s2.margin.steps.get(&(MK, p.token, p.step))?;
            Some((st.covers, w.held(who, QUOTE) - p.held))
        });
        check(
            "the play",
            covered.is_some_and(|(n, spare)| n >= covers && spare == 0),
            || format!("{who}'s group (covers in part, atoms it does not count): {covered:?}"),
        )?;
    }
    Ok(w)
}

/// In the pin's play as it stood, by the rule of 22 Dec, 08:30: the least payment back
/// by a move that was accepted (every smaller one was `under the maintenance margin`).
const LEAST_PAID_BACK: u64 = 3_844;

/// What `m1` is answered after paying back 100 base in the pin's play, at the raised
/// line: taking out one atom more than his row then holds uncounted, borrowing 100,000
/// base more, placing a margin ask of 100,000 base. As the rule of 08:30 answered each.
const AFTER_A_PAYMENT: [&str; 3] = [
    "collateral in use",
    "under the opening margin",
    "under the opening margin",
];

#[test]
fn his_other_actions_after_covers_in_part_leave_him_on_the_group_he_stood_on() {
    red(
        "his other actions after covers in part",
        his_other_actions_after_covers,
        &[
            (
                Fault::RpOff,
                "an action that makes him no weaker is accepted after covers in part",
            ),
            (
                Fault::RpAtomKept,
                "he stays on the group he stood on, counted for exactly the units he has left",
            ),
            (
                Fault::RpUnitsStay,
                "nobody else moves, and his group changes by exactly his change",
            ),
            (
                Fault::RpSpareNotBack,
                "the units he paid back leave the token's units, and nothing else does",
            ),
            (
                Fault::DpNeverUp,
                "an action that reaches a higher step files him there, as before",
            ),
            (
                Fault::DpAnyAction,
                "what makes him weaker is judged as before",
            ),
            (
                Fault::DpAtomGained,
                "no atom comes to him that his action did not bring",
            ),
            (
                Fault::RpShortStands,
                "a take that spends collateral his group counts and pays nothing back is judged as before",
            ),
            (
                Fault::RpShortStays,
                "a payment that frees less than his row is short of is judged as before",
            ),
        ],
    );
}

/// THE RED LINES (printed; `--ignored --nocapture`; it holds nothing): what the play of
/// his other actions says with each fault planted.
#[test]
#[ignore = "prints the measurement"]
fn what_each_fault_of_his_other_actions_says() {
    for f in [
        Fault::RpOff,
        Fault::RpAtomKept,
        Fault::RpUnitsStay,
        Fault::RpSpareNotBack,
        Fault::DpNeverUp,
        Fault::DpAnyAction,
        Fault::RpShortStands,
        Fault::RpShortStays,
        Fault::DpAtomGained,
    ] {
        let said = his_other_actions_after_covers(Faults::one(f)).err();
        println!(
            "{f:?}, his other actions: {}",
            said.unwrap_or("green".into())
        );
    }
    println!("clean: {:?}", his_other_actions_after_covers(Faults::NONE));
}

// ----- his other actions mixed into the hourly plays -----------------------------------------

/// What the payments back put in, atoms of USD (the token owed in the hourly plays): from
/// one atom, which pays nothing back yet and lies in his row until more comes, to 2,000
/// USD. What the buy-backs sell, atoms of BTC (his collateral), by a margin take.
const PAID_BACK: [u64; 5] = [1, 1_000, 100_000, 5_000_000, 20_000_000];
const SOLD_BACK: [u64; 3] = [1_000, 50_000, 1_000_000];
/// What the moves out take, atoms of BTC (his collateral): where his row holds that much
/// uncounted (what his payments freed) it goes; where it does not, the ladder answers.
const TAKEN_OUT: [u64; 4] = [1, 300, 20_000, 7];

/// AN HOURLY PLAY WITH HIS OTHER ACTIONS MIXED IN: after the clock step of every `every`th
/// of its twenty-five hours one of the three borrowers, in turn, pays back a little by a
/// move of the token owed (`PAID_BACK`), or buys a little of it back by a margin take
/// (`SOLD_BACK`), or puts in a little collateral (`PUT_IN`): three of each kind, then the
/// next kind, so that each of the three does each.
fn with_his_actions(ops: &[StreamOp], every: usize) -> Vec<StreamOp> {
    with_actions_of(ops, every, &[Mixed::Pays, Mixed::Buys, Mixed::Puts])
}

/// What one of the three does after an hour's clock step in a mixed play.
#[derive(Clone, Copy)]
enum Mixed {
    /// Pays back by a move of the token owed (`PAID_BACK`).
    Pays,
    /// Buys a little of it back by a margin take (`SOLD_BACK`).
    Buys,
    /// Puts in a little collateral (`PUT_IN`).
    Puts,
    /// Takes out again what he put in three actions before (the same atoms of `PUT_IN`).
    TakesBack,
    /// Takes out a little collateral (`TAKEN_OUT`): what his payments freed, where it is
    /// that much.
    Takes,
}

/// The play with one action of `kinds` after the clock step of every `every`th of its
/// twenty-five hours: three of each kind, one by each of the three borrowers in turn, then
/// the next kind.
fn with_actions_of(ops: &[StreamOp], every: usize, kinds: &[Mixed]) -> Vec<StreamOp> {
    let hours = 25;
    let (head, tail) = ops.split_at(ops.len() - 2 * hours);
    let hour = [StreamOp::Wait(3_600), StreamOp::Poke(4)];
    assert!(
        tail.chunks(2)
            .all(|c| matches!(c, [StreamOp::Wait(3_600), StreamOp::Poke(4)])),
        "the play does not end with twenty-five hourly clock steps"
    );
    let mut all = head.to_vec();
    let mut n = 0;
    for h in 0..hours {
        all.extend(hour);
        if h % every == 0 {
            // (maker, taker, lender: 1, 2, 3; base is token 0 of a stream, quote 1.)
            let who = 1 + n % 3;
            all.push(match kinds[(n / 3) % kinds.len()] {
                Mixed::Pays => StreamOp::Put(who, 1, PAID_BACK[n % PAID_BACK.len()]),
                Mixed::Buys => StreamOp::Sell(who, SOLD_BACK[n % SOLD_BACK.len()]),
                Mixed::Puts => StreamOp::Put(who, 0, PUT_IN[n % PUT_IN.len()]),
                Mixed::TakesBack => StreamOp::Out(who, 0, PUT_IN[(n - 3) % PUT_IN.len()]),
                Mixed::Takes => StreamOp::Out(who, 0, TAKEN_OUT[n % TAKEN_OUT.len()]),
            });
            n += 1;
        }
    }
    all
}

/// One hourly play with his other actions mixed in, walked as every stream is
/// (`walked_far`), and NO ACTION OF IT IS REFUSED `under the maintenance margin`. What
/// the reference saw and how far ahead of the members' sum the covers came.
fn mixed_actions(
    name: &str,
    every: usize,
    f: Faults,
    set: &[(&'static str, u64)],
) -> Result<(Seen, Ahead), String> {
    let (_, world, ops) = the_streams()
        .into_iter()
        .find(|s| s.0 == name)
        .expect("the play");
    let ops = with_his_actions(&ops, every);
    let mut accepted = |done: &per_borrower::Walked| {
        let refused = done
            .refused
            .iter()
            .find(|(_, _, said)| said == "under the maintenance margin");
        check(
            "every action of his own that makes him no weaker is accepted",
            refused.is_none(),
            || {
                let (who, a, said) = refused.expect("one");
                format!("{who} {a:?}: {said}")
            },
        )
    };
    walked_whole(&world, &ops, f, set, &mut accepted).map(|(seen, ahead, _)| (seen, ahead))
}

/// (e) THE BOUNDS OF THE EARLIER FINDINGS HOLD WITH HIS OTHER ACTIONS MIXED INTO THE PLAYS.
/// Every walk of `the_mixed` (each hourly play; an action every hour and every third; the
/// allowance at nothing and at its defaults; one collected an action and nobody
/// collecting), with payments back, buy-backs and deposits in turn, is green: none is
/// refused under the line; no cover starts over its members' sum, and none more than one
/// atom a member but one under it (and what the members behind stand under already); a
/// member is left never more than the tested design's member; his own action leaves his
/// row counting never more than his units at his group's figure; no cover comes later or
/// is smaller than from the members' sum.
#[test]
fn his_other_actions_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings() {
    let mut all = Seen::default();
    for (name, every, set) in the_mixed() {
        let (seen, _) = mixed_actions(name, every, Faults::NONE, &set)
            .unwrap_or_else(|t| panic!("{name}, an action every {every} hours, {set:?}: {t}"));
        all.add(&seen);
    }
    assert!(
        all.again > 0 && all.start_under > 0 && all.under_most > 0,
        "the walks do not reach the finding: {all:?}"
    );
    // No vanity: each with its fault planted, red by name in the walks of one play.
    for (fault, label) in [
        (
            Fault::RpOff,
            "[every action of his own that makes him no weaker is accepted]",
        ),
        (
            Fault::RpAtomKept,
            "[his own action leaves his row counting never more than his units at his group's \
             figure]",
        ),
    ] {
        let said: Vec<String> = the_mixed()
            .into_iter()
            .filter(|(name, _, _)| *name == HOURLY[1])
            .filter_map(|(name, every, set)| {
                mixed_actions(name, every, Faults::one(fault), &set).err()
            })
            .collect();
        assert!(
            !said.is_empty(),
            "{fault:?} is planted and every walk is green"
        );
        assert!(
            said.iter().all(|t| t.starts_with(label)),
            "{fault:?} is planted and another check is red: {said:?}"
        );
    }
}

/// THE TABLE WITH HIS OTHER ACTIONS MIXED IN (printed; `--ignored --nocapture`; it holds
/// nothing): the four hourly plays together, for every setting of `the_mixed` and with two
/// collected an action; and what each planted fault says in the walks.
#[test]
#[ignore = "prints the measurement"]
fn the_table_with_his_other_actions_mixed_into_the_hourly_plays() {
    for (what, allowance) in [
        (
            "the allowance at nothing",
            &[("roundingAtoms", 0), ("roundingDebt", 0)][..],
        ),
        ("the allowance at its defaults", &[][..]),
    ] {
        for sweep in [1u64, 2, 0] {
            let mut set = allowance.to_vec();
            set.push(("sweep", sweep));
            for every in [1usize, 3] {
                let (mut s, mut far) = (Seen::default(), Ahead::default());
                let mut failed = vec![];
                for name in HOURLY {
                    match mixed_actions(name, every, Faults::NONE, &set) {
                        Ok((seen, ahead)) => {
                            s.add(&seen);
                            far.add(&ahead);
                        }
                        Err(t) => failed.push(format!("{name}: {t}")),
                    }
                }
                println!(
                    "HIS ACTIONS, {what}, sweep {sweep}, an action every {every} hours: covers \
                     in part {}, of them {} before all had handed over; start at most {} \
                     under the members' sum ({} times over it); a member at most {} under the \
                     tested design's line, a group {}; hand-overs {}; covers earlier {}, \
                     larger {} (at most {} parts of 2^20, {} atoms more), only here {}; \
                     failed {failed:?}",
                    s.parts,
                    s.again,
                    s.start_under,
                    s.start_over_times,
                    s.under_most,
                    s.under_group,
                    s.hand_overs,
                    far.earlier,
                    far.larger,
                    far.parts_most,
                    far.bought_most,
                    far.only
                );
            }
        }
    }
    for f in [Fault::RpOff, Fault::RpAtomKept] {
        let said = the_mixed()
            .into_iter()
            .filter(|(name, _, _)| *name == HOURLY[1])
            .find_map(|(name, every, set)| mixed_actions(name, every, Faults::one(f), &set).err());
        println!(
            "{f:?}, the walks with his actions: {}",
            said.unwrap_or("green".into())
        );
    }
}

// ----- what no group counts goes back to his wallet ------------------------------------------

/// `m` after pokes alone have handed over for everybody a cover has touched.
fn all_collected(m: &Model, now: u32) -> Result<Model, String> {
    let mut m = m.clone();
    for _ in 0..10_000 {
        if m.s2.margin.late(MK, Faults::NONE).is_none() {
            return Ok(m);
        }
        m = m
            .step(now, "lp", &Action::Two(Action2::Poke { market: MK }))
            .map_err(|t| format!("[the play] a poke: {t}"))?
            .0;
    }
    Err("[the play] ten thousand pokes and somebody is behind".into())
}

/// `m` after pokes that hand over for the people the action of `out` handed over for (one
/// poke where it handed over for nobody).
fn the_same_hand_overs(m: &Model, now: u32, out: &Outcome) -> Result<Model, String> {
    let handed =
        |out: &Outcome| -> Vec<String> { out.more.handed.iter().map(|h| h.1.clone()).collect() };
    let (mut poked, mut collected) = (m.clone(), vec![]);
    for _ in 0..handed(out).len().max(1) {
        let (next, out) = poked
            .step(now, "lp", &Action::Two(Action2::Poke { market: MK }))
            .map_err(|t| format!("[the play] a poke: {t}"))?;
        collected.extend(handed(&out));
        poked = next;
    }
    check("the play", handed(out) == collected, || {
        format!(
            "the action handed over for {:?}, the pokes for {collected:?}",
            handed(out)
        )
    })?;
    Ok(poked)
}

/// Every row of the ledger that holds something: its address, the token, the atoms.
fn rows_held(m: &Model) -> std::collections::BTreeMap<(Address, u32), u64> {
    let held = m.ledger.rows.iter().filter(|(_, r)| r.amount != 0);
    held.map(|(k, r)| (k.clone(), r.amount)).collect()
}

/// The second of the two steps to his wallet: his own transfer of `x` atoms out of his spot
/// row (the first is the move out of his margin row, `to_spot`).
fn spot_to_wallet(who: &str, x: u64) -> Action {
    Action::TokensTransfer {
        token: QUOTE,
        from: Address::spot(who),
        to: Address::wallet(who),
        amount: x,
    }
}

/// The margin book in short: `who`'s row (step, units, counted, covers seen), and every
/// group (step, units, count, kept for roundings, members).
type Short = (
    Option<(i32, u128, u64, u32)>,
    Vec<(i32, u128, u64, u64, u32)>,
);

fn in_short(m: &Model, who: &str) -> Short {
    let p = m.s2.margin.positions.get(&(who.to_string(), MK));
    let groups = m.s2.margin.steps.iter();
    (
        p.map(|p| (p.step, p.units, p.held, p.seen)),
        groups
            .map(|(k, s)| (k.2, s.units, s.locked, s.slack, s.members))
            .collect(),
    )
}

/// A MOVE OUT OF WHAT NO GROUP COUNTS (the owner, 18 Dec: "margin to wallet is also allowed
/// on same invariants"; the ruling of 22 Dec by the coordinator: in the tested design those
/// atoms never left his wallet). `who` moves `x` atoms of his collateral out of his margin
/// row, in `m` with `f` planted: to his spot row, and (`wallet`) from there to his own
/// balance by his own transfer, the two steps of the way out. Held, against the same state
/// after pokes that hand over for the same people:
/// - it is ACCEPTED;
/// - `label`, what the state is there to show: AFTER THE MOVE HE STANDS AS HE STOOD, AND
///   SO DOES EVERYBODY ELSE: the whole margin book is the pokes' (what is counted for him,
///   his step and units; his group's figure, units and the atoms it keeps for roundings;
///   every other position, group and debt row);
/// - WHAT LEFT IS IN HIS OWN ROW, AND NO OTHER ROW MOVED: the ledger is the pokes' but for
///   the `x` atoms.
fn out_stays(
    m: &Model,
    now: u32,
    f: Faults,
    who: &str,
    (x, wallet): (u64, bool),
    label: &str,
) -> Play {
    let m = planted(m, f);
    let (mut put, done) = m.step(now, who, &to_spot(x)).map_err(|t| {
        format!("[what no group counts goes back to his wallet] {who} takes out {x}: {t}")
    })?;
    if wallet {
        put = put
            .step(now, who, &spot_to_wallet(who, x))
            .map_err(|t| {
                format!(
                    "[what no group counts goes back to his wallet] {who} sends the {x} on to \
                     his wallet: {t}"
                )
            })?
            .0;
    }
    let poked = the_same_hand_overs(&m, now, &done)?;
    check(label, put.s2.margin == poked.s2.margin, || {
        format!(
            "{who} takes out {x}: his row (step, units, counted, covers seen) and the groups \
             (step, units, count, kept for roundings, members) are {:?}; after the pokes alone, \
             {:?}",
            in_short(&put, who),
            in_short(&poked, who)
        )
    })?;
    let to = if wallet {
        Address::wallet(who)
    } else {
        Address::spot(who)
    };
    let mut expected = rows_held(&poked);
    *expected
        .entry((Address::margin(who, MK), QUOTE))
        .or_default() -= x;
    *expected.entry((to, QUOTE)).or_default() += x;
    expected.retain(|_, a| *a != 0);
    check(
        "what left is in his own row, and no other row moved",
        rows_held(&put) == expected,
        || {
            let differ: Vec<_> = rows_held(&put)
                .into_iter()
                .filter(|(k, a)| expected.get(k) != Some(a))
                .collect();
            format!(
                "{who} takes out {x}: these rows are not the pokes' with his {x} atoms moved: \
                 {differ:?}"
            )
        },
    )
}

/// WHAT NO GROUP COUNTS GOES BACK TO HIS WALLET, ALSO WHILE HE STANDS AT THE RAISED LINE
/// (the ruling of 22 Dec, 11:30). The play of the pin after two covers in part:
/// - EVERYBODY HANDED OVER FOR: one atom, half and all of what `m1`'s row holds beyond what
///   his position counts, to his spot row, and all of it to his own balance: `out_stays`.
///   ONE ATOM MORE is judged as before: `collateral in use`, as the rule before answers.
/// - WHAT HE PUT IN UNDER A STEP (10,000 atoms, and with them all his row held), and WHAT
///   A PAYMENT FREED (after paying back 100 base): the same.
/// - THE LAST OF HIS GROUP: the same (the group's row and the units nobody answers for are
///   back as they were).
/// - A HAND-OVER HE OWES IS SETTLED FIRST: as the pin stood `m1` is behind; he takes out
///   all his row holds uncounted ONCE HE IS HANDED OVER FOR, and is left as the collection
///   alone leaves him, with those atoms out. The others of his group are still behind
///   then, and the group keeps atoms for their roundings: `out_stays` there too.
/// - WITH THE LINE BACK WHERE IT WAS (the ladder's own step for what his row holds is then
///   not past the line): he is filed on no other step.
/// - WHERE WHAT HIS ROW HOLDS REACHES A HIGHER STEP (after one cover in part, as the pin
///   leaves him): one atom, half and all of what is not counted leave, and he is filed on
///   no other step either. (Any other action of his files him higher there, as before.)
fn what_no_group_counts(f: Faults) -> Play {
    const STANDS: &str = "after the move he stands as he stood, and so does everybody else";
    const MORE: &str = "one atom more than what no group counts is refused as before";
    let named = |name: &'static str| move |t: String| t.replacen("] ", &format!("] {name}: "), 1);
    let pin = three_covered_in_part(2, false)?;
    let settled = three_covered_in_part(2, true)?;
    let (m, now) = (&settled.m, settled.now);
    let free = not_counted(m, "m1");
    check("the play", free > 2, || {
        format!("m1's row holds {free} atoms that his position does not count")
    })?;
    for out in [(1, false), (free / 2, false), (free, false), (free, true)] {
        out_stays(m, now, f, "m1", out, STANDS).map_err(named("everybody handed over for"))?;
    }
    let (here, there, same) = as_under(m, now, f, Fault::OutOff, "m1", &to_spot(free + 1));
    check(MORE, same && here == "collateral in use", || {
        format!(
            "m1 takes out {} where {free} are not counted: {here}; by the rule before: {there}",
            free + 1
        )
    })?;
    let put = a_deposit_stays(m, now, Faults::NONE, "m1", 10_000)?;
    for x in [10_000, free + 10_000] {
        out_stays(&put, now, f, "m1", (x, false), STANDS).map_err(named("what he put in"))?;
    }
    let pays = to_margin(BASE, 100);
    let paid = he_stays(m, now, Faults::NONE, "m1", "pays back 100 base", &pays)?;
    let freed = not_counted(&paid, "m1");
    check("the play", freed > free, || {
        format!("after the payment m1's row holds {freed} atoms not counted; before, {free}")
    })?;
    out_stays(&paid, now, f, "m1", (freed, false), STANDS)
        .map_err(named("what a payment freed"))?;
    let (here, there, same) = as_under(&paid, now, f, Fault::OutOff, "m1", &to_spot(freed + 1));
    check(MORE, same && here == "collateral in use", || {
        format!(
            "after a payment, m1 takes out {} where {freed} are not counted: {here}; by the \
             rule before: {there}",
            freed + 1
        )
    })?;
    // THE LAST OF HIS GROUP.
    let mut last = three_covered_in_part(2, true)?;
    for (who, size) in [("m2", 2_500_001u64), ("m3", 777_777)] {
        last.ok("more collateral", who, to_margin(QUOTE, 90 * size))?;
    }
    let alone = not_counted(&last.m, "m1");
    out_stays(&last.m, last.now, f, "m1", (alone, false), STANDS)
        .map_err(named("the last of his group"))?;
    // A HAND-OVER HE OWES IS SETTLED FIRST.
    let after = all_collected(&pin.m, pin.now)?;
    let his = |m: &Model| {
        let p = m.s2.margin.positions.get(&("m1".to_string(), MK));
        (
            p.map(|p| (p.step, p.units, p.held, p.seen)),
            m.ledger.balance(&Address::margin("m1", MK), QUOTE),
        )
    };
    check("the play", his(&pin.m) != his(&after), || {
        "as the pin stood m1 is not behind".into()
    })?;
    let free = not_counted(&after, "m1");
    let sent = planted(&pin.m, f).step(pin.now, "m1", &to_spot(free));
    let left = sent.as_ref().map(|(m, _)| his(m));
    check(
        "a hand-over he owes is settled first, and what is left uncounted after it may leave",
        left == Ok((his(&after).0, his(&after).1 - free)),
        || {
            format!(
                "as the pin stood, m1 takes out the {free} atoms his row holds uncounted once he \
                 is handed over for: his row (step, units, counted, covers seen) and what his \
                 margin row holds are {left:?}; handed over for, {:?}",
                his(&after)
            )
        },
    )?;
    // ... and with the others of his group still behind (the group keeps atoms for their
    // roundings): he stands as his hand-over leaves him, and so does the group.
    out_stays(&pin.m, pin.now, f, "m1", (free, false), STANDS)
        .map_err(named("as the pin stood"))?;
    // WITH THE LINE BACK WHERE IT WAS.
    let mut params = m.s2.markets[&MK].params;
    params.pos.maint_margin_ppm = 55_000;
    let eased = m
        .step(
            now,
            "ex",
            &Action::Two(Action2::SetParams { market: MK, params }),
        )
        .map_err(|t| format!("[the play] the line goes back: {t}"))?
        .0;
    let free = not_counted(&eased, "m1");
    out_stays(
        &eased,
        now,
        f,
        "m1",
        (free, false),
        "with the line back he is filed on no other step",
    )?;
    // WHERE WHAT HIS ROW HOLDS REACHES A HIGHER STEP: after one cover in part the pin
    // leaves `m1`'s row holding what the ladder's next step counts (a deposit of one atom
    // files him there).
    let once = three_covered_in_part(1, true)?;
    let step_of = |m: &Model| m.s2.margin.positions[&("m1".to_string(), MK)].step;
    let up = once
        .m
        .step(once.now, "m1", &to_margin(QUOTE, 1))
        .map_err(|t| format!("[the play] a deposit after one cover: {t}"))?
        .0;
    check("the play", step_of(&up) > step_of(&once.m), || {
        format!(
            "after one cover a deposit of one atom leaves m1 on step {}",
            step_of(&up)
        )
    })?;
    let free = not_counted(&once.m, "m1");
    for x in [1, free / 2, free] {
        out_stays(
            &once.m,
            once.now,
            f,
            "m1",
            (x, false),
            "where his row reaches a higher step he is filed on no other step either",
        )
        .map_err(named("after one cover"))?;
    }
    Ok(())
}

#[test]
fn what_no_group_counts_goes_back_to_his_wallet_at_the_raised_line() {
    red(
        "what no group counts goes back to his wallet",
        what_no_group_counts,
        &[
            (
                Fault::OutOff,
                "what no group counts goes back to his wallet",
            ),
            (
                Fault::OutSlackDropped,
                "after the move he stands as he stood, and so does everybody else",
            ),
            (
                Fault::DpAtomGained,
                "what left is in his own row, and no other row moved",
            ),
            (
                Fault::OutCountedAtom,
                "one atom more than what no group counts is refused as before",
            ),
            (
                Fault::CaOutUnhanded,
                "a hand-over he owes is settled first, and what is left uncounted after it may leave",
            ),
            (
                Fault::OutLadderFirst,
                "with the line back he is filed on no other step",
            ),
            (
                Fault::OutUp,
                "where his row reaches a higher step he is filed on no other step either",
            ),
        ],
    );
}

/// THE RED LINES (printed; `--ignored --nocapture`; it holds nothing): what the play says
/// with each fault planted, and what `m1`'s row holds uncounted in each state.
#[test]
#[ignore = "prints the measurement"]
fn what_each_fault_of_a_move_out_says() {
    for f in [
        Fault::OutOff,
        Fault::OutSlackDropped,
        Fault::DpAtomGained,
        Fault::OutCountedAtom,
        Fault::CaOutUnhanded,
        Fault::OutLadderFirst,
        Fault::OutUp,
    ] {
        let said = what_no_group_counts(Faults::one(f)).err();
        println!("{f:?}, a move out: {}", said.unwrap_or("green".into()));
    }
    println!("clean: {:?}", what_no_group_counts(Faults::NONE));
    let settled = three_covered_in_part(2, true).expect("the play");
    let pin = three_covered_in_part(2, false).expect("the play");
    let after = all_collected(&pin.m, pin.now).expect("the collection");
    println!(
        "not counted in m1's row: everybody handed over for {}; as the pin stood, once he is \
         handed over for {}; his position counts {:?}",
        not_counted(&settled.m, "m1"),
        not_counted(&after, "m1"),
        in_short(&settled.m, "m1").0
    );
}

// ----- moves out mixed into the hourly plays --------------------------------------------------

/// One hourly play with moves out mixed in beside his other actions (a deposit, the same
/// atoms taken out again, a payment back, a little collateral taken out, a buy-back: three
/// of each in turn), walked as every stream is. No action of it that makes him no weaker
/// is refused `under the maintenance margin`. What the reference saw, how far ahead of the
/// members' sum the covers came, and the moves out: how many were sent, how many refused.
/// THEN THE END (`with_the_end`; `all_out_then_the_line_raised`): everything that no group
/// counts leaves, and the line is raised, three times; and what that saw.
fn mixed_out(
    name: &str,
    every: usize,
    f: Faults,
    set: &[(&'static str, u64)],
    with_the_end: Option<(bool, bool)>,
) -> Result<(Seen, Ahead, (usize, usize), AllOut), String> {
    let (_, world, ops) = the_streams()
        .into_iter()
        .find(|s| s.0 == name)
        .expect("the play");
    let kinds = [
        Mixed::Puts,
        Mixed::TakesBack,
        Mixed::Pays,
        Mixed::Takes,
        Mixed::Buys,
    ];
    let ops = with_actions_of(&ops, every, &kinds);
    let sent = ops
        .iter()
        .filter(|op| matches!(op, StreamOp::Out(..)))
        .count();
    let mut refused_out = 0;
    let mut accepted = |done: &per_borrower::Walked| {
        let out = |a: &Action| matches!(a, Action::ToSpot { .. });
        refused_out = done.refused.iter().filter(|(_, a, _)| out(a)).count();
        let refused = done
            .refused
            .iter()
            .find(|(_, a, said)| !out(a) && said == "under the maintenance margin");
        check(
            "every action of his own that makes him no weaker is accepted",
            refused.is_none(),
            || {
                let (who, a, said) = refused.expect("one");
                format!("{who} {a:?}: {said}")
            },
        )
    };
    let mut end = AllOut::default();
    let mut on = |m: &mut Model, now: &mut u32, r: &mut Reference| {
        let Some(moves) = with_the_end else {
            return Ok(());
        };
        all_out_then_the_line_raised(m, now, r, moves).map(|out| end = out)
    };
    let (seen, ahead, _) = walked_on(&world, &ops, f, set, &mut accepted, &mut on)?;
    Ok((seen, ahead, (sent, refused_out), end))
}

/// What the end of a walk with moves out saw: the atoms that left, the covers in part and
/// whole that the raises of the line made, and of the covers in part those made while one
/// of the group was behind.
#[derive(Clone, Copy, Debug, Default)]
struct AllOut {
    left: u64,
    parts: u64,
    wholes: u64,
    again: u64,
}

/// THE END OF A WALK WITH MOVES OUT, from what the play's own steps left. Each of the three
/// borrowers in turn: he moves one atom of his collateral out of his margin row (his own
/// action hands over for him first), then ALL THE REST THAT HIS ROW HOLDS AND HIS POSITION
/// DOES NOT COUNT: each is ACCEPTED (held here). Then one atom more, an atom his position
/// counts: judged as before whatever it is answered (refused at a figure a cover wrote; a
/// step down the ladder where the opening margin allows it). Ten minutes on the line is
/// raised by a twentieth: the groups that stand at it are covered again, with nothing left
/// in his row that no group counts. After every action the reference (every cover member
/// by member, every hand-over) and every invariant of the model, as in the walk.
fn all_out_then_the_line_raised(
    m: &mut Model,
    now: &mut u32,
    r: &mut Reference,
    (moves, more): (bool, bool),
) -> Result<AllOut, String> {
    const LEAVES: &str = "what no group counts goes back to his wallet";
    // The action through the model, the reference and the invariants: what it was refused
    // with, where it was.
    fn go(
        m: &mut Model,
        now: u32,
        r: &mut Reference,
        who: &str,
        a: &Action,
    ) -> Result<Option<String>, String> {
        match m.step(now, who, a) {
            Ok((next, out)) => {
                r.follow(m, &next, who, &out)
                    .and_then(|_| {
                        check_invariants(m, who, a, &next, &out)
                            .map_err(|t| format!("[invariants] {t}"))
                    })
                    .map_err(|t| format!("{t} (at the end, {now}: {who} {a:?})"))?;
                *m = next;
                Ok(None)
            }
            Err(t) if t.starts_with("fault:") => {
                Err(format!("[an alarm] {t} (at the end, {now}: {who} {a:?})"))
            }
            Err(t) => Ok(Some(t)),
        }
    }
    // His collateral, and what his margin row holds of it beyond what his position counts.
    let free = |m: &Model, who: &str| -> Option<(u32, u64)> {
        let p = m.s2.margin.positions.get(&(who.to_string(), MK))?;
        let market = &m.markets[&MK];
        let c = if p.token == market.base {
            market.quote
        } else {
            market.base
        };
        let row = m.ledger.balance(&Address::margin(who, MK), c);
        Some((c, row.saturating_sub(p.held)))
    };
    let out = |token: u32, amount: u64| Action::ToSpot {
        market: MK,
        token,
        amount,
    };
    let before = r.seen;
    let mut left = 0;
    for who in ["maker", "taker", "lender"] {
        for all in [false, true] {
            let Some((c, n)) = free(m, who).filter(|(_, n)| moves && *n > 0) else {
                continue;
            };
            let amount = if all { n } else { 1 };
            let said = go(m, *now, r, who, &out(c, amount))?;
            check(LEAVES, said.is_none(), || {
                format!(
                    "at the end {who} takes out {amount} of the {n} atoms his row holds \
                     uncounted: {}",
                    said.clone().unwrap_or_default()
                )
            })?;
            left += amount;
        }
        if let (true, Some((c, _))) = (more, free(m, who)) {
            go(m, *now, r, who, &out(c, 1))?;
        }
        *now += 600;
        let mut params = m.s2.markets[&MK].params;
        params.pos.maint_margin_ppm += params.pos.maint_margin_ppm / 20;
        let a = Action::Two(Action2::SetParams { market: MK, params });
        let said = go(m, *now, r, "ex", &a)?;
        check("the play", said.is_none(), || {
            format!("at the end the line is not raised: {said:?}")
        })?;
    }
    Ok(AllOut {
        left,
        parts: r.seen.parts - before.parts,
        wholes: r.seen.wholes - before.wholes,
        again: r.seen.again - before.again,
    })
}

/// KNOWN, NOT MENDED, AND NOT OF THE MOVES OUT (found by the ends of these walks, 22 Dec;
/// told to the coordinator; no bound is widened and nothing of the model is changed for
/// it). In the first hourly play with an action every third hour and nobody collecting,
/// the three borrowers stand on one group, all three behind, and the group keeps two atoms
/// for their roundings (one a member but one). At the play's last hour one of them pays
/// back 5,000,000 atoms: his hand-over is made first, the payment reaches a higher step,
/// and he is filed there (such a payment was always accepted). The group is left with two
/// members, both behind, and the two atoms. The end's first raise of the line covers it:
/// the cover starts ONE ATOM FURTHER UNDER the members' sum than the bound of the finding
/// of 05:50 (one atom a member but one, and what the members behind stand under already),
/// which counts the members as they are now, not as the cover before left them. Never
/// over it. What the reference says of that cover, up to the members' count (which the
/// end's own moves change by an atom or two).
const A_MEMBER_GONE: &str = "[a cover starts from the members' sum, or under it by the atoms \
                             kept for roundings] the cover of step -138 starts from \
                             828307364; its 2 members count ";

/// THE BOUNDS OF THE EARLIER FINDINGS HOLD WITH MOVES OUT MIXED INTO THE PLAYS. Every walk
/// of `the_mixed` with deposits, the same atoms taken out again, payments back, a little
/// collateral taken out and buy-backs in turn, and then THE END (each borrower takes out
/// everything his row holds that no group counts, and the line is raised) is green: every
/// move out of what no group counts is accepted; no cover starts over its members' sum,
/// and none more than one atom a member but one under it (and what the members behind
/// stand under already); a member is left never more than the tested design's member; his
/// own action leaves his row counting never more than his units at his group's figure; no
/// cover of the play comes later or is smaller than from the members' sum; every
/// invariant of the model holds after every action (his margin row holds what his
/// position counts).
///
/// BUT FOR TWO WALKS, PINNED AS THEY ARE (`A_MEMBER_GONE`: the first hourly play, an action
/// every third hour, nobody collecting, at either allowance): the end's first raise covers
/// a group that a member left while the others were behind, one atom further under the
/// members' sum than the bound. Held of them: the walk is red by exactly that line; it is
/// red by the same line with the rule before planted and no move out at its end (it is
/// not of the moves out); and without the end it is green.
#[test]
fn moves_out_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings() {
    let (mut all, mut went, mut end) = (Seen::default(), 0, AllOut::default());
    for (name, every, set) in the_mixed() {
        let walked = mixed_out(name, every, Faults::NONE, &set, Some((true, true)));
        if name == HOURLY[0] && every == 3 && set.contains(&("sweep", 0)) {
            let said = walked.err().unwrap_or_else(|| {
                panic!(
                    "{name}, an action every {every} hours, {set:?}: the walk is green: the \
                     pin of the member gone is to be taken out"
                )
            });
            assert!(
                said.starts_with(A_MEMBER_GONE),
                "{name}, an action every {every} hours, {set:?}: another check is red: {said}"
            );
            let before = Faults::one(Fault::OutOff);
            let said = mixed_out(name, every, before, &set, Some((false, false))).err();
            assert!(
                said.as_ref().is_some_and(|t| t.starts_with(A_MEMBER_GONE)),
                "{name}, an action every {every} hours, {set:?}: with the rule before and no \
                 move out at the end the walk says {said:?}"
            );
            let (seen, _, (sent, refused), _) = mixed_out(name, every, Faults::NONE, &set, None)
                .unwrap_or_else(|t| panic!("{name}, every {every} hours, {set:?}, no end: {t}"));
            all.add(&seen);
            went += sent - refused;
            continue;
        }
        let (seen, _, (sent, refused), out) = walked
            .unwrap_or_else(|t| panic!("{name}, an action every {every} hours, {set:?}: {t}"));
        all.add(&seen);
        went += sent - refused;
        end.left += out.left;
        end.parts += out.parts;
        end.wholes += out.wholes;
        end.again += out.again;
    }
    // What the walks are there to reach: covers of a group of several with somebody
    // behind, started under the members' sum, with moves out that were accepted between;
    // and at the end atoms that left, and covers in part after they had left, some of
    // them with one of the group behind.
    assert!(
        all.again > 0 && all.start_under > 0 && all.under_most > 0 && went > 0,
        "the walks do not reach the finding: {all:?}; moves out accepted: {went}"
    );
    assert!(
        end.left > 0 && end.parts > 0 && end.again > 0,
        "the ends of the walks do not reach a cover after everything uncounted left: {end:?}"
    );
    // No vanity: with its fault planted, red by name in the walks of one play.
    for (fault, label) in [
        (
            Fault::OutOff,
            "[what no group counts goes back to his wallet]",
        ),
        (
            Fault::OutSlackDropped,
            "[a cover never starts over the members' sum]",
        ),
        (Fault::OutCountedAtom, "[invariants] margin: custody:"),
    ] {
        let said: Vec<String> = the_mixed()
            .into_iter()
            .filter(|(name, _, _)| *name == HOURLY[1])
            .filter_map(|(name, every, set)| {
                mixed_out(name, every, Faults::one(fault), &set, Some((true, true))).err()
            })
            .collect();
        assert!(
            !said.is_empty(),
            "{fault:?} is planted and every walk is green"
        );
        assert!(
            said.iter().all(|t| t.starts_with(label)),
            "{fault:?} is planted and another check is red: {said:?}"
        );
    }
}

/// THE ENDS APART (printed; `--ignored --nocapture`; it holds nothing): every walk of
/// `the_mixed` with each end: the raises of the line alone; the moves out of what no group
/// counts and the raises; those and the one atom more; and with the rule before planted,
/// the raises alone.
#[test]
#[ignore = "prints the measurement"]
fn the_ends_of_the_walks_with_moves_out_apart() {
    for (what, f, end) in [
        ("the raises alone", Faults::NONE, (false, false)),
        (
            "all that is not counted out, then the raise",
            Faults::NONE,
            (true, false),
        ),
        ("one atom more, then the raise", Faults::NONE, (false, true)),
        (
            "all out, one atom more, then the raise",
            Faults::NONE,
            (true, true),
        ),
        (
            "the rule before, the raises alone",
            Faults::one(Fault::OutOff),
            (false, false),
        ),
        (
            "the rule before, one atom more, then the raise",
            Faults::one(Fault::OutOff),
            (false, true),
        ),
    ] {
        let (mut green, mut sum) = (0, AllOut::default());
        for (name, every, set) in the_mixed() {
            match mixed_out(name, every, f, &set, Some(end)) {
                Ok((_, _, _, out)) => {
                    green += 1;
                    sum.left += out.left;
                    sum.parts += out.parts;
                    sum.wholes += out.wholes;
                    sum.again += out.again;
                }
                Err(said) => println!(
                    "THE END, {what}: {name}, an action every {every} hours, {set:?}: {}",
                    said.chars().take(330).collect::<String>()
                ),
            }
        }
        println!("THE END, {what}: {green} walks green; {sum:?}");
    }
}

/// HOW THE GROUP OF THE TWO RED WALKS CAME TO TWO MEMBERS (printed; `--ignored
/// --nocapture`; it holds nothing): the play of the first hourly sale with an action every
/// third hour and nobody collecting; every action after which a group has other members
/// than before, with each group's members, the atoms it keeps for roundings, how many of
/// its members are behind, its count and the sum of its members' counts.
#[test]
#[ignore = "prints the measurement"]
fn how_the_group_of_the_red_walks_came_to_two_members() {
    type Group = (i32, u32, u32, u64, u32, u64, u64);
    let groups = |m: &Model| -> Vec<Group> {
        let steps = m.s2.margin.steps.iter();
        steps
            .map(|(k, s)| (k.2, s.round, s.members, s.slack, s.behind, s.locked, s.held))
            .collect()
    };
    let members =
        |g: &[Group]| -> Vec<(i32, u32, u32)> { g.iter().map(|g| (g.0, g.1, g.2)).collect() };
    for (what, f) in [
        ("as built", Faults::NONE),
        ("the rule before 11:30", Faults::one(Fault::OutOff)),
        ("the rule before 10:00", Faults::one(Fault::RpOff)),
        ("the rule before 08:30", Faults::one(Fault::DpOff)),
    ] {
        let set = [("roundingAtoms", 0), ("roundingDebt", 0), ("sweep", 0)];
        let (_, world, ops) = the_streams()
            .into_iter()
            .find(|s| s.0 == HOURLY[0])
            .expect("the play");
        let kinds = [
            Mixed::Puts,
            Mixed::TakesBack,
            Mixed::Pays,
            Mixed::Takes,
            Mixed::Buys,
        ];
        let ops = with_actions_of(&ops, 3, &kinds);
        let (m, now) = scenarios2::walk(&world, &ops, f, &set, &mut |m, time, who, a, done| {
            let Ok((next, out)) = done else {
                return;
            };
            let (was, is) = (groups(m), groups(next));
            if members(&was) != members(&is) {
                let a: String = format!("{a:?}").chars().take(70).collect();
                println!(
                    "{what}, {time}: {who} {a} ({} covers): the groups (step, round, members, \
                     kept for roundings, behind, count, members' sum) were {was:?} and are {is:?}",
                    out.more.cover_steps.len()
                );
            }
        });
        println!(
            "{what}: the play ends at {now} with the groups {:?}",
            groups(&m)
        );
        let said = mixed_out(HOURLY[0], 3, f, &set, Some((false, false))).err();
        println!(
            "{what}: with the raises alone at the end: {}",
            said.map_or("green".into(), |t| t.chars().take(260).collect::<String>())
        );
    }
}

/// THE TABLE WITH MOVES OUT MIXED IN (printed; `--ignored --nocapture`; it holds nothing):
/// the four hourly plays together, for every setting of `the_mixed` and with two collected
/// an action: what the reference saw, the moves out sent and refused (and refused by the
/// rule before); and what each planted fault says in the walks.
#[test]
#[ignore = "prints the measurement"]
fn the_table_with_moves_out_mixed_into_the_hourly_plays() {
    for (what, allowance) in [
        (
            "the allowance at nothing",
            &[("roundingAtoms", 0), ("roundingDebt", 0)][..],
        ),
        ("the allowance at its defaults", &[][..]),
    ] {
        for sweep in [1u64, 2, 0] {
            let mut set = allowance.to_vec();
            set.push(("sweep", sweep));
            for every in [1usize, 3] {
                let (mut s, mut far) = (Seen::default(), Ahead::default());
                let (mut sent, mut refused, mut before) = (0, 0, 0);
                let mut end = AllOut::default();
                let mut failed = vec![];
                for name in HOURLY {
                    match mixed_out(name, every, Faults::NONE, &set, Some((true, true))) {
                        Ok((seen, ahead, out, at_the_end)) => {
                            s.add(&seen);
                            far.add(&ahead);
                            sent += out.0;
                            refused += out.1;
                            end.left += at_the_end.left;
                            end.parts += at_the_end.parts;
                            end.wholes += at_the_end.wholes;
                            end.again += at_the_end.again;
                        }
                        Err(t) => failed.push(format!(
                            "{name}: {}",
                            t.chars().take(230).collect::<String>()
                        )),
                    }
                    match mixed_out(name, every, Faults::one(Fault::OutOff), &set, None) {
                        Ok((_, _, out, _)) => before += out.1,
                        Err(t) => failed.push(format!("{name}, the rule before: {t}")),
                    }
                }
                println!(
                    "MOVES OUT, {what}, sweep {sweep}, an action every {every} hours: covers in \
                     part {}, of them {} before all had handed over; start at most {} under \
                     the members' sum ({} times over it); a member at most {} under the tested \
                     design's line, a group {}; hand-overs {}; covers earlier {}, larger {} \
                     (at most {} parts of 2^20, {} atoms more), only here {}; moves out {sent}, \
                     refused {refused} (by the rule before {before}); at the end {end:?}; \
                     failed {failed:?}",
                    s.parts,
                    s.again,
                    s.start_under,
                    s.start_over_times,
                    s.under_most,
                    s.under_group,
                    s.hand_overs,
                    far.earlier,
                    far.larger,
                    far.parts_most,
                    far.bought_most,
                    far.only
                );
            }
        }
    }
    for f in [
        Fault::OutOff,
        Fault::OutSlackDropped,
        Fault::OutCountedAtom,
        Fault::OutLadderFirst,
        Fault::OutUp,
        Fault::DpAtomGained,
    ] {
        let mut green = 0;
        for (name, every, set) in the_mixed() {
            match mixed_out(name, every, Faults::one(f), &set, Some((true, true))) {
                Ok(_) => green += 1,
                Err(said) => println!(
                    "{f:?}, the walk of {name} with an action every {every} hours, {set:?}: {}",
                    said.chars().take(330).collect::<String>()
                ),
            }
        }
        println!("{f:?}, the walks with moves out: {green} green");
    }
}
