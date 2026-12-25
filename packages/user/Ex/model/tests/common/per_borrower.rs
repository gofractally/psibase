//! THE PER-BORROWER WAY, kept as the tests' reference (22 Dec).
//!
//! Until 22 Dec a forced cover went through its group member by member: each one's units,
//! what its loan cost and its counted collateral were worked and written at the cover, and
//! each one's row paid at the cover. The model does that no more (`cover_part`,
//! `cover_whole`: the group's record alone). These are the lines it had, for one member:
//!
//! - a cover of `num / GRAIN` of a group: `covered = floor(units * num / GRAIN)`; the units
//!   left count `counted(units - covered, the ratio the cover wrote)`, and the row pays the
//!   difference to what it counted before; `principal` and `cost` fall by
//!   `paid_part(v, covered, units)`;
//! - a whole cover: the row keeps `floor(surplus * units / the group's units)` and owes
//!   nothing.
//!
//! `Reference` holds every borrower as those lines have him: it applies each cover of an
//! action to each member of the group covered (the cover's own figures come from
//! `More::cover_steps`: the SAME cover, the part taken, the ratio written, what it bought
//! and charged), and at every hand-over (`More::handed`) it holds what the model wrote
//! against what the member-by-member way has for him by then.
//!
//! WHAT IS HELD AT A HAND-OVER that answers for `k` covers (the bounds are exact; what
//! each means is said where it is checked):
//!
//! - units: never more than the member-by-member way's, by at most `k - 1` units (that way
//!   rounds him up at each cover, this once), and never fewer than had every cover rounded
//!   him down;
//! - collateral his row keeps: never more than the member-by-member way's; fewer by no
//!   more than the collateral of the units he holds fewer (and by what that way's rounding
//!   would have handed him BACK, which is never handed back now);
//! - `principal`, `cost`: never more, fewer by at most `k - 1` and the part of the units he
//!   holds fewer;
//! - his part of what the covers bought and of their charge (the event's figures): within
//!   `k - 1` atoms, and the same for one cover.
//!
//! One cover between two hand-overs (`k = 1`): every figure is the member-by-member way's
//! own, to the atom.
//!
//! THE TESTED DESIGN'S START (22 Dec, the judge's finding). The lines above take the
//! collateral a unit a cover WROTE as given. The tested design works a cover in part from
//! what its level counts, and its level counts the SUM OF ITS MEMBERS; this model's cover
//! starts from what the group holds for certain: its count less the atoms the cover before
//! kept in it for its members' roundings (`StepCover::slack`, one a member but one). The
//! two are the same atom for a group of one and for a group all of whose members have
//! handed over. For a group of SEVERAL covered AGAIN BEFORE ALL OF ITS MEMBERS HAVE HANDED
//! OVER this model's start is the lower, by at most `members - 1` atoms (and by what its
//! members still behind stand under the tested design's line already), and each member is
//! left his part of those atoms fewer, rounded up.
//!
//! So the reference holds a second line for every member, `tested`: what the tested
//! design's member-by-member cover leaves him, each cover started from the members' sum
//! (all else as the cover has it: the units kept, the allowance aside, the hair). Held at
//! every cover (`Reference::cover`: the start, then each member) and at every hand-over
//! (`handed`). Where the atoms go: `Reference::rounding`.

#![allow(dead_code)]

use ex_model::check::check_invariants;
use ex_model::cover::{CoverEvent, StepCover, GRAIN};
use ex_model::fault::Faults;
use ex_model::margin::{counted, fp, paid_part, Now, Position, FINE, LADDER_TICKS};
use ex_model::model::Action;
use ex_model::scenarios2::{self, StreamOp, StreamWorld};
use ex_model::stage2::Event2;
use ex_model::wide::{w, W};
use ex_model::{Model, Outcome};
use std::collections::BTreeMap;

fn floor(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b))
        .div_floor(w(d.max(1)))
        .to_u128()
        .expect("it fits")
}
fn ceil(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b))
        .div_ceil(w(d.max(1)))
        .to_u128()
        .expect("it fits")
}

/// One borrower as the member-by-member way has him.
#[derive(Clone, Debug)]
pub struct Member {
    pub token: u32,
    pub step: i32,
    pub round: u32,
    pub units: u128,
    /// The counted collateral his row keeps.
    pub held: u64,
    /// His rounding allowance: the units his collateral is counted for besides his own,
    /// and the atoms no test counted. A cover in part leaves him both.
    pub extra: u128,
    pub allow: u64,
    pub principal: u64,
    pub cost: u64,
    /// AS HIS ROW WAS LAST WRITTEN: its units, what it counted, and what the loan cost.
    pub units_then: u128,
    pub held_then: u64,
    pub cost_then: (u64, u64),
    /// SINCE THEN: his units had every cover rounded them down; the covers of his group;
    /// his part of what they bought and of their charges; the collateral a unit the last
    /// of them wrote.
    pub low: u128,
    pub covers: u32,
    pub repaid: u64,
    pub charge: u64,
    pub ratio: W,
    /// Covered whole: the units he stood at, and the group's units and what the cover left
    /// of its collateral.
    pub whole: Option<(u128, u128, u64)>,
    /// THE TESTED DESIGN'S LINE since his row was written: the counted collateral its
    /// member-by-member cover leaves him, each cover started from the members' sum.
    pub tested: u64,
    /// The covers since that came before all of his group had handed over; and the most
    /// atoms the last cover can have left him under that line, or over it (his part,
    /// rounded up, of the atoms the two starts were apart).
    pub again: u32,
    pub most: u64,
    pub more: u64,
}

impl Member {
    pub fn of(p: &Position) -> Member {
        Member {
            token: p.token,
            step: p.step,
            round: p.round,
            units: p.units,
            held: p.held,
            extra: p.extra,
            allow: p.allow,
            principal: p.principal,
            cost: p.cost,
            units_then: p.units,
            held_then: p.held,
            cost_then: (p.principal, p.cost),
            low: p.units,
            covers: 0,
            repaid: 0,
            charge: 0,
            ratio: W::default(),
            whole: None,
            tested: p.held,
            again: 0,
            most: 0,
            more: 0,
        }
    }

    /// The row as a hand-over wrote it.
    fn written(&mut self, now: &Now) {
        (self.units, self.principal, self.cost) = (now.units, now.principal, now.cost);
        (self.held, self.held_then) = (now.keeps, now.keeps);
        (self.units_then, self.low) = (now.units, now.units);
        self.cost_then = (now.principal, now.cost);
        (self.covers, self.repaid, self.charge) = (0, 0, 0);
        (self.tested, self.again) = (now.keeps, 0);
        (self.most, self.more) = (0, 0);
    }

    /// THE MEMBER-BY-MEMBER LINES of one cover of his group.
    fn cover(&mut self, c: &StepCover) {
        // His part of what the cover bought and of its charge: by his units of the group's.
        self.repaid += floor(c.bought as u128, self.units, c.units) as u64;
        self.charge += floor(c.charge as u128, self.units, c.units) as u64;
        self.covers += 1;
        if c.num == 0 {
            self.whole = Some((self.units, c.units, c.surplus));
            self.held = floor(c.surplus as u128, self.units, c.units) as u64;
            (self.units, self.principal, self.cost, self.low) = (0, 0, 0, 0);
            // (A whole cover leaves what it leaves: one figure for the group in both.)
            (self.tested, self.most, self.more) = (self.held, 0, 0);
            return;
        }
        let covered = floor(self.units, c.num as u128, GRAIN as u128);
        self.principal -= paid_part(self.principal, covered, self.units, Faults::NONE);
        self.cost -= paid_part(self.cost, covered, self.units, Faults::NONE);
        self.units -= covered;
        self.low -= ceil(self.low, c.num as u128, GRAIN as u128);
        self.held = counted(self.units + self.extra, c.written).expect("it fits") + self.allow;
        self.ratio = c.written;
    }
}

/// What the runs have seen: MEASUREMENTS, read by the tests that print them. No test
/// holds a count for assurance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Covers of a group, in part and whole; hand-overs; the most covers one hand-over
    /// answered for; the most members a covered group had.
    pub parts: u64,
    pub wholes: u64,
    pub hand_overs: u64,
    pub covers_most: u32,
    pub members_most: u32,
    /// The most units a hand-over left a borrower FEWER than the member-by-member way, and
    /// the hand-overs that did; the most atoms of collateral his row kept fewer, and those.
    pub units_most: u128,
    pub units_times: u64,
    pub atoms_most: u64,
    pub atoms_times: u64,
    /// The member-by-member way's rounding would have handed collateral back: how often,
    /// and the most atoms.
    pub back_times: u64,
    pub back_most: u64,
    /// The most `principal` or `cost` came out lower, atoms.
    pub cost_most: u64,
    /// THE OPEN POINT: actions whose covers the pool's row could not pay the orders for at
    /// once, the atoms it was short in all, and the most in one action.
    pub short_times: u64,
    pub short_atoms: u128,
    pub short_most: u64,
    /// Actions accepted, and those with a cover.
    pub actions: u64,
    pub covering: u64,
    /// THE TESTED DESIGN'S START. Covers in part of a group of several made before all of
    /// its members had handed over; the most atoms such a cover started under the members'
    /// sum, and over it (and how often over); the most atoms one member stood under the
    /// tested design's line after a cover, and the most the members of one group together;
    /// the most a hand-over wrote a row under it, and the hand-overs that did; the most
    /// such covers one hand-over answered for.
    pub again: u64,
    pub start_under: u64,
    pub start_over: u64,
    pub start_over_times: u64,
    pub under_most: u64,
    pub under_group: u64,
    pub under_handed: u64,
    pub under_times: u64,
    pub again_most: u32,
    /// Actions in which the pool's rounding was held against what its covers took.
    pub rounding_held: u64,
}

impl Seen {
    pub fn add(&mut self, o: &Seen) {
        self.parts += o.parts;
        self.wholes += o.wholes;
        self.hand_overs += o.hand_overs;
        self.covers_most = self.covers_most.max(o.covers_most);
        self.members_most = self.members_most.max(o.members_most);
        self.units_most = self.units_most.max(o.units_most);
        self.units_times += o.units_times;
        self.atoms_most = self.atoms_most.max(o.atoms_most);
        self.atoms_times += o.atoms_times;
        self.back_times += o.back_times;
        self.back_most = self.back_most.max(o.back_most);
        self.cost_most = self.cost_most.max(o.cost_most);
        self.short_times += o.short_times;
        self.short_atoms += o.short_atoms;
        self.short_most = self.short_most.max(o.short_most);
        self.actions += o.actions;
        self.covering += o.covering;
        self.again += o.again;
        self.start_under = self.start_under.max(o.start_under);
        self.start_over = self.start_over.max(o.start_over);
        self.start_over_times += o.start_over_times;
        self.under_most = self.under_most.max(o.under_most);
        self.under_group = self.under_group.max(o.under_group);
        self.under_handed = self.under_handed.max(o.under_handed);
        self.under_times += o.under_times;
        self.again_most = self.again_most.max(o.again_most);
        self.rounding_held += o.rounding_held;
    }
}

fn check(label: &str, ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("[{label}] {}", what()))
    }
}

/// Every borrower of one market as the member-by-member way has him.
#[derive(Clone, Debug)]
pub struct Reference {
    pub market: u32,
    pub who: BTreeMap<String, Member>,
    pub seen: Seen,
    /// What the counts of the groups covered in part fell by in the action being followed,
    /// less the covers' charges, atoms; and whether every cover of it was in part.
    taken: u64,
    parts_only: bool,
}

impl Reference {
    /// From a state in which every row is up to date.
    pub fn read(m: &Model, market: u32) -> Reference {
        let who =
            m.s2.margin
                .positions
                .iter()
                .filter(|((_, mk), _)| *mk == market)
                .map(|((who, _), p)| (who.clone(), Member::of(p)))
                .collect();
        Reference {
            market,
            who,
            seen: Seen::default(),
            taken: 0,
            parts_only: true,
        }
    }

    /// One cover of one group, member by member.
    ///
    /// THE TESTED DESIGN'S LINE (a cover in part). Its start is the sum of what its members
    /// count (`tested`, less each one's allowance, which stays aside); what is left of it
    /// after the cover's cost and charge, a hair down, over the units the cover keeps, is
    /// its collateral a unit; each member counts his units at it, rounded up.
    ///
    /// THE START. This model's is the group's count less the atoms the cover before kept
    /// in it for roundings (`slack`) and the allowance. A group of one, and a group all of
    /// whose members had handed over: the members' sum, to the atom. A group of several
    /// covered again before that: never more than `members - 1` atoms under it, and what
    /// its members stood under the tested design's line already.
    ///
    /// EACH MEMBER. The same start: the same atom. This model's start the lower by `d`
    /// atoms: never more than the tested design's line, and fewer by at most his part of
    /// `d`, rounded up (`most`). (The higher: the other way round, `more`. The units no
    /// member answers for count collateral too, under an atom of it in every run here.)
    fn cover(&mut self, c: &StepCover) -> Result<(), String> {
        if c.market != self.market {
            return Ok(());
        }
        let of = |r: &Member| {
            r.whole.is_none() && (r.token, r.step, r.round) == (c.token, c.step, c.round)
        };
        // Before the cover: the members' sum, their allowances, the atoms they stand
        // under the tested design's line, and whether any has not handed over.
        let (mut members, mut sum, mut aside, mut extra) = (0u32, 0u64, 0u64, 0u128);
        let (mut under, mut behind) = (0u64, false);
        for r in self.who.values().filter(|r| of(r)) {
            members += 1;
            sum += r.tested - r.allow;
            aside += r.allow;
            extra += r.extra;
            under += r.tested.saturating_sub(r.held);
            behind |= r.covers > 0;
        }
        for r in self.who.values_mut().filter(|r| of(r)) {
            r.cover(c);
        }
        if c.num == 0 {
            self.seen.wholes += 1;
            self.parts_only = false;
        } else {
            self.seen.parts += 1;
        }
        self.seen.members_most = self.seen.members_most.max(members);
        // (The reference itself: it knows the group the cover names.)
        check("the reference", members == c.members, || {
            format!(
                "{c:?} names {} members, the reference has {members}",
                c.members
            )
        })?;
        if c.num == 0 {
            return Ok(());
        }
        let n = members as u64;
        let answers = c.units - c.covered + extra;
        // What the group's count falls by, less the charge.
        let after = counted(answers, c.written).expect("it fits") + (n - 1) + aside;
        self.taken += (c.locked - c.charge).saturating_sub(after);
        // THE START.
        let again = behind && members > 1;
        let apart = sum as i128 - (c.locked as i128 - c.slack as i128 - aside as i128);
        let most = if again { (n - 1 + under) as i128 } else { 0 };
        // NEVER OVER IT: what a group holds for certain is never more than its members
        // count between them (a cover from more would be later or smaller than the tested
        // design's).
        check(
            "a cover never starts over the members' sum",
            apart >= 0,
            || {
                format!(
                    "the cover of step {} starts from {}; its {members} members count {sum} \
                     (any of them behind: {behind})",
                    c.step,
                    c.locked as i128 - c.slack as i128 - aside as i128
                )
            },
        )?;
        check(
            "a cover starts from the members' sum, or under it by the atoms kept for roundings",
            apart <= most && (again || apart == 0),
            || {
                format!(
                    "the cover of step {} starts from {}; its {members} members count {sum} \
                     (under it by at most {most}; any of them behind: {behind})",
                    c.step,
                    c.locked as i128 - c.slack as i128 - aside as i128
                )
            },
        )?;
        let s = &mut self.seen;
        s.again += again as u64;
        s.start_under = s.start_under.max(apart.max(0) as u64);
        s.start_over = s.start_over.max((-apart).max(0) as u64);
        s.start_over_times += (apart < 0) as u64;
        // EACH MEMBER, by the tested design's figure from the members' sum.
        let rest = sum - c.cost - c.charge - n;
        let ratio = if c.step >= -LADDER_TICKS {
            w((rest as u128) << 64).div_floor(w(answers)).shl(FINE)
        } else {
            w(rest).shl(64 + FINE).div_floor(w(answers))
        };
        let (mut worst, mut group) = (None, 0u64);
        for (who, r) in self.who.iter_mut().filter(|(_, r)| of(r)) {
            r.tested = counted(r.units + r.extra, ratio).expect("it fits") + r.allow;
            r.again += again as u32;
            // His part of the atoms the starts are apart, rounded up (and the last bit
            // of the figure a unit).
            let part = match apart.unsigned_abs() {
                0 => 0,
                d => {
                    let part = w(r.units + r.extra)
                        .mul(w((d << 64) + answers))
                        .div_floor(w(answers).shl(64));
                    part.to_u128().expect("it fits") as u64 + 1
                }
            };
            (r.most, r.more) = if apart > 0 { (part, 0) } else { (0, part) };
            if r.tested > r.held + r.most || r.held > r.tested + r.more {
                worst = worst.or(Some((who.clone(), r.held, r.tested, r.most, r.more)));
            }
            let d = r.tested.saturating_sub(r.held);
            self.seen.under_most = self.seen.under_most.max(d);
            group += d;
        }
        self.seen.under_group = self.seen.under_group.max(group);
        check(
            "a cover leaves each member what the tested design's would from the members' sum",
            worst.is_none(),
            || {
                let (who, held, tested, most, more) = worst.clone().expect("one");
                format!(
                    "{who}: the cover of step {} leaves him {held}; the tested design's, from \
                     the members' sum, {tested} (more by at most {more}; fewer by at most \
                     {most}; the starts are {apart} apart)",
                    c.step
                )
            },
        )
    }

    /// A HAND-OVER: what the model wrote for `who` against the member-by-member way.
    fn handed(&mut self, who: &str, now: &Now) -> Result<(), String> {
        let Some(r) = self.who.get(who).cloned() else {
            return Err(format!(
                "[the reference] a hand-over for {who}, who has no position: {now:?}"
            ));
        };
        let k = r.covers;
        check(
            "a hand-over answers once for every cover since the row was written",
            now.covers == k && k > 0,
            || format!("{who}: {k} covers since, the hand-over says {}", now.covers),
        )?;
        // THE UNITS. The member-by-member way rounds him up at each cover; here he is
        // rounded up once: never more units than that way, at most `k - 1` fewer, and
        // never fewer than had every cover rounded him DOWN.
        let (units, most) = match r.whole {
            Some((stood, _, _)) => (now.answers, stood),
            None => (now.units, r.units),
        };
        let fewer = most.checked_sub(units);
        check(
            "his units are the member-by-member way's, rounded once",
            fewer.is_some_and(|d| d < k as u128)
                && (r.whole.is_some() || units >= r.low)
                && (r.whole.is_none() || now.units == 0),
            || {
                format!(
                    "{who}: {units} units after {k} covers; the member-by-member way has {most}, \
                     and {} had every cover rounded him down",
                    r.low
                )
            },
        )?;
        let fewer = fewer.expect("checked");
        // (AGAINST THE TESTED DESIGN'S LINE, the members' sum as each cover's start: the
        // member-by-member way's figure was held to it at each cover, `Reference::cover`,
        // and his row is held to that figure here. How far under it the row is written is
        // measured.)
        let under = r.tested.saturating_sub(now.keeps);
        let back = r.held.saturating_sub(r.held_then);
        let for_fewer = match r.whole {
            Some((_, all, surplus)) => ceil(surplus as u128, fewer, all) as u64,
            None if fewer == 0 => 0,
            None => counted(fewer, r.ratio).expect("it fits"),
        };
        // THE COLLATERAL HIS ROW KEEPS: never more than the member-by-member way leaves
        // him; fewer by no more than the collateral of the units he holds fewer, and by
        // what that way's rounding would have handed BACK to him (nothing is ever handed
        // back to a covered row).
        let less = r.held.checked_sub(now.keeps);
        check(
            "his row keeps what the member-by-member way leaves it, never more",
            less.is_some_and(|d| d <= for_fewer + back)
                && r.held_then.checked_sub(now.keeps) == Some(now.owes),
            || {
                format!(
                    "{who}: his row keeps {} of {} and hands over {}; the member-by-member way \
                     leaves it {} ({fewer} units fewer count {for_fewer}; handed back {back})",
                    now.keeps, r.held_then, now.owes, r.held
                )
            },
        )?;
        let less = less.expect("checked");
        // WHAT HIS LOAN COST: as at a payment of the units covered, once.
        let cut = |was: u64, is: u64, then: u64| {
            was.checked_sub(is).is_some_and(|d| {
                d as u128 <= (k as u128 - 1) + ceil(then as u128, fewer, r.units_then)
            })
        };
        check(
            "what his loan cost falls as at a payment of the units covered",
            cut(r.principal, now.principal, r.cost_then.0) && cut(r.cost, now.cost, r.cost_then.1),
            || {
                format!(
                    "{who}: principal {} and cost {} after {k} covers; the member-by-member way \
                     has {} and {}",
                    now.principal, now.cost, r.principal, r.cost
                )
            },
        )?;
        // HIS PART OF WHAT THE COVERS BOUGHT AND CHARGED (the event's figures).
        let part = |is: u64, was: u64| is + (k > 1) as u64 >= was && is <= was + (k as u64 - 1);
        check(
            "his part of what the covers bought and charged",
            part(now.repaid, r.repaid) && part(now.charge, r.charge),
            || {
                format!(
                    "{who}: the hand-over says {} bought and {} charged for {k} covers; member \
                     by member they are {} and {}",
                    now.repaid, now.charge, r.repaid, r.charge
                )
            },
        )?;
        let s = &mut self.seen;
        s.hand_overs += 1;
        s.covers_most = s.covers_most.max(k);
        s.units_most = s.units_most.max(fewer);
        s.units_times += (fewer > 0) as u64;
        s.atoms_most = s.atoms_most.max(less);
        s.atoms_times += (less > 0) as u64;
        s.back_times += (back > 0) as u64;
        s.back_most = s.back_most.max(back);
        s.cost_most = s
            .cost_most
            .max(r.principal - now.principal)
            .max(r.cost - now.cost);
        s.under_handed = s.under_handed.max(under);
        s.under_times += (under > 0) as u64;
        s.again_most = s.again_most.max(r.again);
        if now.units == 0 {
            self.who.remove(who);
        } else {
            self.who.get_mut(who).expect("known").written(now);
        }
        Ok(())
    }

    /// AN ACCEPTED ACTION: its covers member by member, its hand-overs held, and the rows
    /// it wrote of its own taken as they stand.
    pub fn follow(
        &mut self,
        before: &Model,
        next: &Model,
        sender: &str,
        out: &Outcome,
    ) -> Result<(), String> {
        let mk = self.market;
        // (An action's covers are all of the one market it names.)
        let here = out.more.cover_steps.iter().any(|c| c.market == mk);
        self.seen.actions += 1;
        self.seen.covering += here as u64;
        if here && out.more.paid_short > 0 {
            self.seen.short_times += 1;
            self.seen.short_atoms += out.more.paid_short as u128;
            self.seen.short_most = self.seen.short_most.max(out.more.paid_short);
        }
        (self.taken, self.parts_only) = (0, true);
        // In the order made: a hand-over answers for the covers up to its own number.
        let mut covers = out.more.cover_steps.iter().peekable();
        for (market, who, now) in &out.more.handed {
            if *market != mk {
                continue;
            }
            while let Some(c) = covers.next_if(|c| c.seq <= now.seq) {
                self.cover(c)?;
            }
            self.handed(who, now)?;
        }
        for c in covers {
            self.cover(c)?;
        }
        self.rounding(before, next, out)?;
        // THE ROWS WRITTEN: a cover writes no member's row. A row that changed is the
        // sender's own, or one a hand-over of this action wrote.
        let (was, is) = (&before.s2.margin, &next.s2.margin);
        let names: std::collections::BTreeSet<&String> = was
            .positions
            .keys()
            .chain(is.positions.keys())
            .filter(|(_, m)| *m == mk)
            .map(|(who, _)| who)
            .collect();
        for who in names {
            let key = (who.clone(), mk);
            let (a, b) = (was.positions.get(&key), is.positions.get(&key));
            if a == b {
                continue;
            }
            let handed = out
                .more
                .handed
                .iter()
                .rev()
                .find(|(m, h, _)| *m == mk && h == who);
            check(
                "a cover writes no member's row",
                who == sender || handed.is_some(),
                || format!("the row of {who} was {a:?} and is {b:?} after {sender}'s action"),
            )?;
            // Up to date as it stands: the sender's own action filed it; or the action's
            // last hand-over for it wrote it, and the reference has it from there.
            let fresh = b.is_some_and(|p| is.group(mk, p).is_some_and(|st| st.covers == p.seen));
            match (b, handed) {
                (Some(p), _) if who == sender && fresh => {
                    // HIS OWN ACTION leaves his row counting never more than the tested
                    // design's member counts: his units at his group's figure (and his
                    // allowance aside). A filing writes exactly that; a hand-over never
                    // more; an action that leaves him on the group he stood on (a deposit
                    // that reaches no higher step) leaves the row as it was.
                    let ratio = is.ratio(mk, p.token, p.step, Faults::NONE);
                    let most = counted(p.units + p.extra, ratio).map(|c| c + p.allow);
                    check(
                        "his own action leaves his row counting never more than his units at \
                         his group's figure",
                        most.is_some_and(|most| p.held <= most),
                        || {
                            format!(
                                "{who}: his row counts {} for {} units on step {}; his group's \
                                 figure counts {most:?} for them",
                                p.held, p.units, p.step
                            )
                        },
                    )?;
                    self.who.insert(who.clone(), Member::of(p));
                }
                (None, _) if who == sender => {
                    self.who.remove(who);
                }
                (b, Some((_, _, now))) => {
                    let says = b.map(|p| (p.units, p.principal, p.cost, p.held));
                    let wrote =
                        (now.units != 0).then_some((now.units, now.principal, now.cost, now.keeps));
                    check("the reference", says == wrote, || {
                        format!("the row of {who} says {says:?}, its hand-over wrote {wrote:?}")
                    })?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// WHERE THE ATOMS GO. What the covers in part take of their groups (what the groups'
    /// counts fall by) beyond what they sold and what they charged is the POOL'S ROUNDING,
    /// all of it: the rounding of the figure each writes, the atoms the cover before kept
    /// in the group for its members' roundings, and the rounding of each group's part of
    /// what was sold. It is booked on the debt row of the collateral token, nowhere else.
    ///
    /// Held for an action whose covers are all in part and all of one token owed, in which
    /// nobody is handed over for (a hand-over books roundings of its own), and while nobody
    /// owes the collateral token (its debt row then moves by nothing else).
    fn rounding(&mut self, before: &Model, next: &Model, out: &Outcome) -> Result<(), String> {
        let mk = self.market;
        let mut covers = out.more.cover_steps.iter().filter(|c| c.market == mk);
        let Some(first) = covers.next() else {
            return Ok(());
        };
        let handed = out.more.handed.iter().any(|(m, _, _)| *m == mk);
        if !self.parts_only || handed || covers.any(|c| c.token != first.token) {
            return Ok(());
        }
        let market = &next.markets[&mk];
        let collateral = if first.token == market.base {
            market.quote
        } else {
            market.base
        };
        let row = |m: &Model| {
            m.s2.margin
                .debts
                .get(&(mk, collateral))
                .map_or((0, 0), |d| (d.residual, d.shares))
        };
        let ((was, owed), (is, owes)) = (row(before), row(next));
        if owed != 0 || owes != 0 {
            return Ok(());
        }
        let sold: u64 = out
            .more
            .events
            .iter()
            .map(|e| match e {
                Event2::Cover(CoverEvent::CoverMade { market, sold, .. }) if *market == mk => *sold,
                _ => 0,
            })
            .sum();
        self.seen.rounding_held += 1;
        check(
            "what a cover takes beyond what it sold and charged is the pool's rounding",
            self.taken >= sold && is == was + fp(self.taken - sold),
            || {
                format!(
                    "the groups' counts fell by {} atoms beyond the covers' charges, and {sold} \
                     were sold; the pool's rounding went from {was} to {is} (2^-32 atoms)",
                    self.taken
                )
            },
        )
    }

    /// Whether every row is up to date: nobody has anything to hand over.
    pub fn settled(&self) -> bool {
        self.who.values().all(|r| r.covers == 0)
    }
}

// ----- from the members' sum ----------------------------------------------------------------

/// HOW FAR AHEAD OF THE TESTED DESIGN'S START the covers come: MEASUREMENTS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ahead {
    /// Covering actions made a second time from the members' sum, and the covers compared.
    pub actions: u64,
    pub covers: u64,
    /// Covers that came EARLIER than from the members' sum, and the most seconds; covers
    /// that were LARGER, the most parts of 2^20 and the most atoms bought more; covers
    /// made that the members' sum would not have made in that action at all.
    pub earlier: u64,
    pub seconds_most: u32,
    pub larger: u64,
    pub parts_most: u64,
    pub bought_most: u64,
    pub only: u64,
    /// Groups whose members counted fewer than the group holds for certain (the units no
    /// member answers for count too): left as they stand.
    pub over: u64,
}

impl Ahead {
    pub fn add(&mut self, o: &Ahead) {
        self.actions += o.actions;
        self.covers += o.covers;
        self.earlier += o.earlier;
        self.seconds_most = self.seconds_most.max(o.seconds_most);
        self.larger += o.larger;
        self.parts_most = self.parts_most.max(o.parts_most);
        self.bought_most = self.bought_most.max(o.bought_most);
        self.only += o.only;
        self.over += o.over;
    }
}

/// THE SAME STATE WITH EVERY GROUP'S START AT ITS MEMBERS' SUM, as the tested design's
/// cover would start from it: for each group of several of which somebody has not handed
/// over, the atoms kept for roundings are set to what its count holds beyond what its
/// members keep (the read, for each). No fault is planted in it. `None`: no such group.
///
/// (This is THIS model's cover rule run a second time from the tested design's start, not
/// a run of the tested model: that model cannot be set to a state of this one. The rule
/// itself is held to the tested model step for step by the judge.)
pub fn from_the_members_sum(m: &Model, market: u32, ahead: &mut Ahead) -> Option<Model> {
    let book = &m.s2.margin;
    let mut set = vec![];
    for (key, st) in book
        .steps
        .range((market, 0, i32::MIN)..=(market, u32::MAX, i32::MAX))
    {
        if st.members < 2 || st.behind == 0 {
            continue;
        }
        let mut keeps = 0u64;
        for ((_, mk), p) in &book.positions {
            if *mk == market && (p.token, p.step, p.round) == (key.1, key.2, st.round) {
                keeps += book.now(market, p, Faults::NONE).ok()?.keeps;
            }
        }
        let slack = st.locked.saturating_sub(keeps);
        ahead.over += (slack > st.slack) as u64;
        set.push((*key, slack.min(st.slack)));
    }
    if set.is_empty() {
        return None;
    }
    let mut copy = m.clone();
    copy.faults = Faults::NONE;
    for (key, slack) in set {
        copy.s2
            .margin
            .steps
            .get_mut(&key)
            .expect("it is there")
            .slack = slack;
    }
    Some(copy)
}

/// The covers of one action in the order made: (the token owed, the step, its round), the
/// part of 2^20 (a whole cover: all of it), the atoms bought, the second.
fn covers_of(out: &Outcome, market: u32) -> Vec<((u32, i32, u32), u64, u64, u32)> {
    let time = |seq: u64| {
        let made = |e: &Event2| match e {
            Event2::Cover(CoverEvent::CoverMade { seq: s, time, .. }) if *s == seq => Some(*time),
            _ => None,
        };
        out.more.events.iter().find_map(made).unwrap_or(0)
    };
    let steps = out.more.cover_steps.iter().filter(|c| c.market == market);
    steps
        .map(|c| {
            let part = if c.num == 0 { GRAIN } else { c.num };
            ((c.token, c.step, c.round), part, c.bought, time(c.seq))
        })
        .collect()
}

/// NO LATER AND NO SMALLER: the covers an action made (`real`) against those the same
/// action makes from the members' sum (`there`), in order, up to the first that differs.
/// EARLIER or LARGER is the direction this model's start gives (it is the lower): counted.
/// A cover that comes LATER, is SMALLER, or is not made at all is the failure.
pub fn no_later_no_smaller(
    real: &Outcome,
    there: &Outcome,
    market: u32,
    ahead: &mut Ahead,
) -> Result<(), String> {
    let (ours, theirs) = (covers_of(real, market), covers_of(there, market));
    ahead.actions += 1;
    let label = "a cover comes no later and is no smaller than from the members' sum";
    for i in 0..ours.len().max(theirs.len()) {
        match (ours.get(i), theirs.get(i)) {
            (Some(_), None) => {
                ahead.only += (ours.len() - i) as u64;
                break;
            }
            (None, Some(t)) => {
                return Err(format!(
                    "[{label}] the cover of step {} at second {} is not made; from the members' \
                     sum it is",
                    t.0 .1, t.3
                ));
            }
            (Some(o), Some(t)) => {
                ahead.covers += 1;
                check(label, o.3 <= t.3, || {
                    format!(
                        "the cover of step {} comes at second {}; from the members' sum, the \
                         cover of step {} at {}",
                        o.0 .1, o.3, t.0 .1, t.3
                    )
                })?;
                if o.3 < t.3 {
                    ahead.earlier += 1;
                    ahead.seconds_most = ahead.seconds_most.max(t.3 - o.3);
                    break;
                }
                if o.0 != t.0 {
                    break;
                }
                check(label, o.1 >= t.1, || {
                    format!(
                        "the cover of step {} at second {} takes {} parts of 2^20; from the \
                         members' sum, {}",
                        o.0 .1, o.3, o.1, t.1
                    )
                })?;
                if o.1 > t.1 {
                    ahead.larger += 1;
                    ahead.parts_most = ahead.parts_most.max(o.1 - t.1);
                    ahead.bought_most = ahead.bought_most.max(o.2.saturating_sub(t.2));
                    break;
                }
            }
            (None, None) => unreachable!(),
        }
    }
    Ok(())
}

/// A covering action as it was sent: the state before it, the second, who, what.
pub type Sent = (Model, u32, String, Action);

/// What a walk leaves: the state, the second, the reference, how far ahead its covers
/// came, the actions at the most one action may collect (accepted as a collection only,
/// or refused where there was nobody to hand over for), the covering actions
/// that were made a second time from the members' sum (the first few), and every action
/// that was refused (who, what, the words).
pub struct Walked {
    pub m: Model,
    pub now: u32,
    pub reference: Reference,
    pub ahead: Ahead,
    pub at_the_most: u64,
    pub sent: Vec<Sent>,
    pub refused: Vec<(String, Action, String)>,
}

/// ONE STREAM WALKED in its world, and after every accepted action: the reference (every
/// cover member by member, every hand-over), then every invariant of the model, then the
/// action's covers against the same action from the members' sum. The first that fails.
pub fn walk_held(
    world: &StreamWorld,
    stream: &[StreamOp],
    f: Faults,
    set: &[(&'static str, u64)],
    market: u32,
) -> Result<Walked, String> {
    let mut reference: Option<Reference> = None;
    let mut failed: Option<String> = None;
    let (mut at_the_most, mut ahead, mut sent) = (0u64, Ahead::default(), vec![]);
    let mut refused = vec![];
    let (m, now) = scenarios2::walk(world, stream, f, set, &mut |m, time, who, a, done| {
        if failed.is_some() {
            return;
        }
        let r = reference.get_or_insert_with(|| Reference::read(m, market));
        match done {
            Ok((next, out)) => {
                // (Accepted as a collection only: collected, not done.)
                at_the_most += matches!(out.result, ex_model::model::Answer::Collected(_)) as u64;
                let mut held = r.follow(m, next, who, out).and_then(|_| {
                    check_invariants(m, who, a, next, out).map_err(|t| format!("[invariants] {t}"))
                });
                let covers = out.more.cover_steps.iter().any(|c| c.market == market);
                if let (true, Ok(()), Some(copy)) =
                    (covers, &held, from_the_members_sum(m, market, &mut ahead))
                {
                    held = match copy.step(time, who, a) {
                        Ok((_, there)) => no_later_no_smaller(out, &there, market, &mut ahead),
                        Err(t) => Err(format!("[from the members' sum] refused: {t}")),
                    };
                    if sent.len() < 6 {
                        sent.push((m.clone(), time, who.to_string(), a.clone()));
                    }
                }
                if let Err(t) = held {
                    failed = Some(format!("{t} (at {time}: {who} {a:?})"));
                }
            }
            Err(t) if t.starts_with("fault:") => {
                failed = Some(format!("[an alarm] {t} (at {time}: {who} {a:?})"));
            }
            Err(t) => {
                use ex_model::cover::text::{COLLECTING, TOO_LARGE};
                at_the_most += (t == TOO_LARGE || t == COLLECTING) as u64;
                refused.push((who.to_string(), a.clone(), t.clone()));
            }
        }
    });
    if let Some(t) = failed {
        return Err(t);
    }
    Ok(Walked {
        reference: reference.unwrap_or_else(|| Reference::read(&m, market)),
        m,
        now,
        ahead,
        at_the_most,
        sent,
        refused,
    })
}
