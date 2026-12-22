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

#![allow(dead_code)]

use ex_model::cover::{StepCover, GRAIN};
use ex_model::fault::Faults;
use ex_model::margin::{counted, paid_part, Now, Position};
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
        }
    }

    /// The row as a hand-over wrote it.
    fn written(&mut self, now: &Now) {
        (self.units, self.principal, self.cost) = (now.units, now.principal, now.cost);
        (self.held, self.held_then) = (now.keeps, now.keeps);
        (self.units_then, self.low) = (now.units, now.units);
        self.cost_then = (now.principal, now.cost);
        (self.covers, self.repaid, self.charge) = (0, 0, 0);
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
        }
    }

    /// One cover of one group, member by member.
    fn cover(&mut self, c: &StepCover) -> Result<(), String> {
        if c.market != self.market {
            return Ok(());
        }
        let mut members = 0u32;
        for r in self.who.values_mut() {
            if r.whole.is_none() && (r.token, r.step, r.round) == (c.token, c.step, c.round) {
                r.cover(c);
                members += 1;
            }
        }
        if c.num == 0 {
            self.seen.wholes += 1;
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
        })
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
        // THE COLLATERAL HIS ROW KEEPS: never more than the member-by-member way leaves
        // him; fewer by no more than the collateral of the units he holds fewer, and by
        // what that way's rounding would have handed BACK to him (nothing is ever handed
        // back to a covered row).
        let back = r.held.saturating_sub(r.held_then);
        let for_fewer = match r.whole {
            Some((_, all, surplus)) => ceil(surplus as u128, fewer, all) as u64,
            None if fewer == 0 => 0,
            None => counted(fewer, r.ratio).expect("it fits"),
        };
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

    /// Whether every row is up to date: nobody has anything to hand over.
    pub fn settled(&self) -> bool {
        self.who.values().all(|r| r.covers == 0)
    }
}
