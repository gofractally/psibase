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
    let people = names(&["tak", "plc", "clm", "cnl", "cal", "inn", "out", "wdr"]);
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
    // Five borrow by a sale.
    for who in ["tak", "plc", "inn", "out", "wdr"] {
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
        (
            "withdrawMargin",
            "wdr",
            Action::WithdrawMargin {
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
            (Fault::CaWithdrawUnhanded, "withdrawMargin hands over first"),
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

/// WHAT `a` NEEDS COLLECTED: the least `collectMost` at which it is accepted (at most all
/// who are behind); or what it is refused with when everybody may be collected. (0: it
/// needs no more than the one every action collects.)
fn fewest(m: &Model, now: u32, who: &str, a: &Action) -> Result<u32, String> {
    let all = behind(m);
    tried(m, now, all, who, a)?;
    let (mut lo, mut hi) = (0, all);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if tried(m, now, mid, who, a).is_ok() {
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
/// 2. The most one action may collect set one under what the larger sale needs: it is
///    refused whole with `order too large to fill in one go right now: a smaller one will
///    go` (the pool's row holds something after that many); set to 8, with
///    `pool is still collecting from covered borrowers: try again shortly` (every one of
///    the eight hand-overs went to the orders' row first).
/// 3. The refused action leaves nothing: the kept state is as it was, the hand-overs it
///    made among it.
/// 4. A smaller attempt then goes, and what it collected stays.
/// 5. A sale that all the covered owe the row would not pay (the rest is lent) is refused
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
    let label = "at the most an action is refused whole, with its own text";
    for (most, a, text) in [
        (c.many - 1, &c.large, ex_model::cover::text::TOO_LARGE),
        (8, &c.small, ex_model::cover::text::COLLECTING),
    ] {
        let said = tried(m, now, most, "lp", a).map(|_| "accepted");
        check(label, said == Err(text.to_string()), || {
            format!("with at most {most} collected the sale is {said:?}; expected `{text}`")
        })?;
    }
    let mut kept = with_most(m, c.many - 1);
    let before = kept.clone();
    let said = kept.apply(now, "lp", &c.large).map(|_| "accepted");
    check(
        "a refused action leaves nothing of its collection",
        said.is_err() && kept == before,
        || {
            format!(
                "the sale: {said:?}; {} were behind and {} are after it",
                behind(&before),
                behind(&kept)
            )
        },
    )?;
    let out = kept
        .apply(now, "lp", &c.small)
        .map_err(|t| format!("[a smaller attempt goes and keeps what it collected] {t}"))?;
    let handed = out.more.handed.len() as u32;
    check(
        "a smaller attempt goes and keeps what it collected",
        handed == c.few && behind(&kept) + c.few == behind(&before),
        || {
            format!(
                "it handed over for {handed} (it needs {}); {} were behind, {} are",
                c.few,
                behind(&before),
                behind(&kept)
            )
        },
    )?;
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
fn an_action_collects_for_its_own_payment_and_is_refused_whole_at_the_most() {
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
                "at the most an action is refused whole, with its own text",
            ),
            (
                Fault::CaOldRefusal,
                "at the most an action is refused whole, with its own text",
            ),
            (
                Fault::CaRefusalCollects,
                "a refused action leaves nothing of its collection",
            ),
            (
                Fault::CaLentNotAtOnce,
                "what all the covered owe would not pay is refused as lent out, at once",
            ),
        ],
    );
}

/// THE READ `payable`, in the same case with the most one action may collect one under
/// what the larger sale needs. `now` is what one action can have the pool's row pay: the
/// smaller sale is paid no more than that out of the row and goes; the larger one would
/// be paid more (its payment is the one it gets with nobody behind) and is refused at the
/// most; and it is what the row holds after an action that collects the most. `once_all`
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
    let goes = |a: &Action| honest.step(now, "lp", a).is_ok();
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
/// A CANCEL of the same order is another matter: it is paid in full or refused whole, as
/// any payment (`pool is still collecting from covered borrowers: try again shortly`
/// before the claims; it goes after them).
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
    let said = m.step(now, "cyd", &cancel).map(|_| "accepted");
    check(
        "at the most a cancel is refused whole",
        said == Err(ex_model::cover::text::COLLECTING.to_string()),
        || format!("the cancel of the large order, at most {MOST} collected: {said:?}"),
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
    let cancels = m.step(now, "cyd", &cancel).map(|_| "accepted");
    check(
        "the play",
        claims > 1 && said == Err("nothing done".to_string()) && cancels.is_ok(),
        || {
            format!(
                "paid in full by {claims} claims; one more is {said:?}; the cancel then: \
                 {cancels:?}"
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
                "at the most a cancel is refused whole",
            ),
            (Fault::CaOldRefusal, "at the most a cancel is refused whole"),
        ],
    );
}

// ----- a known divergence from the tested design -------------------------------------------

/// A KNOWN DIVERGENCE FROM THE TESTED DESIGN, older than the covers by the group's record
/// (found 22 Dec; the owner's to rule, as a job of its own). PINNED AS IT IS TODAY, NOT
/// MENDED: AFTER COVERS IN PART, ADDING A LITTLE COLLATERAL IS REFUSED AND ADDING ENOUGH
/// IS ACCEPTED. Three borrow on one step; the line is raised once, or twice (covers in
/// part: the figure the last one wrote for the group is the line's own). Then `m1` moves
/// quote into his margin row. Answered: the least amount that is accepted after `covers`
/// covers, and what one atom less is refused with. (`f`: planted for the deposit alone.)
///
/// WHY: his own action files him again by the ladder, and where the ladder's step under
/// the figure the cover wrote counts LESS collateral a unit than the cover left him at,
/// that step is under the raised line. He must add enough to reach the next step of the
/// ladder. The tested design accepts every deposit: it has no margin row, and a deposit
/// files nothing there.
fn a_little_collateral_after_covers(
    f: Faults,
    covers: u32,
) -> Result<(u64, Option<String>), String> {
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
    let mut m = w.m.clone();
    m.faults = f;
    let puts = |amount: u64| m.step(w.now, "m1", &to_margin(QUOTE, amount)).map(|_| ());
    check("the play", puts(1 << 30).is_ok(), || {
        format!("a large deposit is refused: {:?}", puts(1 << 30))
    })?;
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
    Ok((lo, (lo > 1).then(|| puts(lo - 1).err()).flatten()))
}

#[test]
fn known_divergence_a_little_collateral_after_two_covers_in_part_is_refused() {
    let after = |f: Faults, covers: u32| {
        a_little_collateral_after_covers(f, covers).unwrap_or_else(|t| panic!("{t}"))
    };
    assert_eq!(
        after(Faults::NONE, 1),
        (1, None),
        "after ONE cover in part one atom of collateral is accepted"
    );
    assert_eq!(
        after(Faults::NONE, 2),
        (
            LEAST_AFTER_TWO,
            Some("under the maintenance margin".to_string())
        ),
        "after TWO covers in part: the least deposit that is accepted, and what one atom \
         less is refused with (AS IT IS TODAY; the tested design accepts one atom)"
    );
    // No vanity: filed one step higher than his collateral reaches, one atom is enough.
    assert_eq!(
        after(Faults::one(Fault::MgFiledAbove), 2).0,
        1,
        "MgFiledAbove is planted and the least deposit is the same"
    );
}

/// The least deposit accepted after two covers in the play above, atoms of quote: about
/// half a hundredth of what his position counts. (With the collection at 2 an action it
/// was 665,607: at 1 one more of his group is behind at the second cover, and he keeps an
/// atom fewer: the finding of 22 Dec, 05:50.)
const LEAST_AFTER_TWO: u64 = 665_608;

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
    let done = per_borrower::walk_held(world, stream, f, set, MK)?;
    let (mut m, now, mut r) = (done.m, done.now, done.reference);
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
