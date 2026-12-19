//! live-2.md: a plugin's picture of what stage 2 adds, built from ONE read
//! and then kept by events 7, 8, 10, 12, 14, 16 and 17 alone (a market made
//! after the read starts, by event 0, with nothing owed, the rate its
//! parameters start at and `stepped` its clock's time); and derivation 7
//! (a person's exit from events 12 and 14). It reads the model's state only
//! in `read`; `agrees` compares it with a fresh read.

#![allow(dead_code)]
use ex_model::params::MarginParams;
use ex_model::stage2::{Event2, Exit, Position};
use ex_model::{Model, Outcome};
use std::collections::BTreeMap;

/// What event 12 carries of one generation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gen {
    pub qr: u64,
    pub qs: u128,
    /// 256 bits, least limb first.
    pub acc: [[u64; 4]; 2],
    pub open: bool,
}

/// The low 256 bits of a figure the service states in 256 bits.
pub fn limbs(v: ex_model::wide::W) -> [u64; 4] {
    assert!(v.0[4..].iter().all(|l| *l == 0), "more than 256 bits");
    [v.0[0], v.0[1], v.0[2], v.0[3]]
}

/// `floor(stake * (acc - acc0) / 2^160)`: the plugin's own arithmetic, limb
/// by limb. Nothing when it does not fit an amount or `acc < acc0`.
pub fn earned160(stake: u128, acc: [u64; 4], acc0: [u64; 4]) -> Option<u64> {
    let mut d = [0u64; 4];
    let mut borrow = false;
    for i in 0..4 {
        let (a, b1) = acc[i].overflowing_sub(acc0[i]);
        let (b, b2) = a.overflowing_sub(borrow as u64);
        d[i] = b;
        borrow = b1 || b2;
    }
    if borrow {
        return None;
    }
    let s = [stake as u64, (stake >> 64) as u64];
    let mut p = [0u64; 6];
    for i in 0..2 {
        let mut carry = 0u128;
        for j in 0..4 {
            let t = s[i] as u128 * d[j] as u128 + p[i + j] as u128 + carry;
            p[i + j] = t as u64;
            carry = t >> 64;
        }
        p[i + 4] = carry as u64;
    }
    // 160 bits down: two limbs and 32 bits.
    (p[3] >> 32 == 0 && p[4] == 0 && p[5] == 0).then_some(p[2] >> 32 | p[3] << 32)
}

/// What event 7 carries of one token of a market.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DebtPic {
    pub debt: u64,
    pub shares: u128,
    pub rate_ppm: u32,
    pub stepped: u32,
    pub notice_until: u32,
    pub acc: u128,
    pub lend_in: u64,
    pub owed: u64,
    pub earn: (u16, i8),
    /// `held[c]` and `ds[t]` of the weakest position; both 0: none.
    pub weak: (u64, u128),
    /// `LOST[t]`: the read's, and what each event 15 said went to it since (run 5).
    pub lost: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture2 {
    pub open: u32,
    pub built: u32,
    pub borrow_since: u32,
    pub defaults: MarginParams,
    pub params: BTreeMap<u32, MarginParams>,
    /// `(slow, time, K1's turn)`.
    pub clock: BTreeMap<u32, (i64, u32, u8)>,
    /// By (market, generation).
    pub gens: BTreeMap<(u32, u32), Gen>,
    /// By market: `(newest generation, retired, paidAt)`.
    pub queue: BTreeMap<u32, (u32, u64, u32)>,
    pub positions: BTreeMap<(String, u32), Position>,
    pub exits: BTreeMap<(String, u32), Exit>,
    /// By (market, token): what event 7 carries.
    pub debts: BTreeMap<(u32, u32), DebtPic>,
    /// Events applied, by number.
    pub applied: BTreeMap<u8, u32>,
    /// Exits whose `waiting` and `claimable` were derived and compared: in
    /// an open generation, in a closed one.
    pub derived: [u32; 2],
    /// The trades of cover steps (event 13's 3), by `seq`.
    pub cover_tape: BTreeMap<u64, (u32, u8, u64, u64)>,
    /// Event 9, by (market, side, price, generation): `SL`, `SN`, `E`, `gacc`, `snapA`.
    pub lend: BTreeMap<(u32, u8, (u16, i8), u32), LendPic>,
    /// Event 11, by order: the account, `sl`, `gacc0`, `ifix`, `itaken`, `noticeEnds`.
    pub lend_orders: BTreeMap<u64, (String, u128, u128, u64, u64, u32)>,
}

pub type LendPic = (
    u128,
    u128,
    ex_model::wide::W,
    u128,
    u32,
    u128,
    ex_model::wide::W,
    u32,
    u128,
    u128,
);

/// floor(a * b / den) with a product of up to 256 bits, for den <= 2^127:
/// the plugin's own arithmetic, bit by bit of `b` (value = value * 2 +
/// bit * a, kept as a quotient and a remainder under `den`).
pub fn muldiv(a: u128, b: u128, den: u128) -> u128 {
    assert!(den > 0 && den <= 1u128 << 127);
    let (aq, ar) = (a / den, a % den);
    let (mut q, mut r) = (0u128, 0u128);
    for bit in (0..128).rev() {
        q *= 2;
        r *= 2;
        if r >= den {
            r -= den;
            q += 1;
        }
        if (b >> bit) & 1 == 1 {
            q += aq;
            r += ar;
            if r >= den {
                r -= den;
                q += 1;
            }
        }
    }
    q
}

impl Picture2 {
    pub fn read(m: &Model) -> Picture2 {
        let s = &m.s2;
        let mut p = Picture2 {
            open: s.open,
            built: s.built,
            borrow_since: s.borrow_since,
            defaults: s.defaults,
            params: BTreeMap::new(),
            clock: BTreeMap::new(),
            gens: BTreeMap::new(),
            queue: BTreeMap::new(),
            positions: s.positions.clone(),
            exits: s.exits.clone(),
            debts: BTreeMap::new(),
            applied: BTreeMap::new(),
            derived: [0, 0],
            cover_tape: BTreeMap::new(),
            lend: s
                .lend
                .iter()
                .map(|((key, g), lg)| {
                    let price = ex_model::Price::from_rank(key.2);
                    (
                        (key.0, key.1, (price.m, price.x), *g),
                        (
                            lg.sl, lg.sn, lg.e, lg.due, lg.base, lg.sn0, lg.e0, lg.base0, lg.gacc,
                            lg.snap_a,
                        ),
                    )
                })
                .collect(),
            lend_orders: s
                .lend_orders
                .iter()
                .map(|(id, lo)| {
                    (
                        *id,
                        (
                            lo.owner.clone(),
                            lo.sl,
                            lo.gacc0,
                            lo.ifix,
                            lo.itaken,
                            lo.notice_ends,
                        ),
                    )
                })
                .collect(),
        };
        for (id, m2) in &s.markets {
            p.params.insert(*id, m2.params);
            p.clock.insert(*id, (m2.slow, m2.time, m2.cover_turn));
            let mk = &m.markets[id];
            for (t, token) in [mk.base, mk.quote].into_iter().enumerate() {
                let d = &m2.debt[t];
                let earn = if d.earn_edge == 0 {
                    (0, 0)
                } else {
                    (
                        ex_model::Price::from_rank(d.earn_edge).m,
                        ex_model::Price::from_rank(d.earn_edge).x,
                    )
                };
                p.debts.insert(
                    (*id, token),
                    DebtPic {
                        debt: d.sd,
                        shares: d.ds,
                        rate_ppm: d.rate,
                        stepped: d.stepped,
                        notice_until: d.notice_until,
                        acc: d.a,
                        lend_in: d.lin,
                        owed: d.owed,
                        earn,
                        weak: s.weak_figures(*id, t),
                        lost: d.lost,
                    },
                );
            }
            // A market nobody ever asked to leave has no queue to picture.
            if (m2.queue.qg, m2.queue.retired, m2.queue.paid_at) != (0, 0, 0) {
                p.queue
                    .insert(*id, (m2.queue.qg, m2.queue.retired, m2.queue.paid_at));
            }
            for (g, gen) in &m2.queue.gens {
                p.gens.insert(
                    (*id, *g),
                    Gen {
                        qr: gen.qr,
                        qs: gen.qs,
                        acc: gen.acc.map(limbs),
                        open: gen.open,
                    },
                );
            }
        }
        p
    }

    /// Applies the stage 2 events of one accepted action. Absolute values:
    /// applying an event twice changes nothing.
    pub fn step(&mut self, out: &Outcome) {
        for e in &out.more.events {
            *self.applied.entry(e.number()).or_default() += 1;
            match e.clone() {
                Event2::ParamsChanged { market: 0, params } => self.defaults = params,
                Event2::ParamsChanged { market, params } => {
                    self.params.insert(market, params);
                }
                Event2::ClockChanged {
                    market,
                    slow,
                    time,
                    turn,
                } => {
                    self.clock.insert(market, (slow, time, turn));
                }
                Event2::DebtChanged {
                    market,
                    token,
                    debt,
                    shares,
                    rate_ppm,
                    stepped,
                    notice_until,
                    acc,
                    lend_in,
                    owed,
                    earn,
                    weak,
                    time: _,
                } => {
                    // Event 7 says nothing of LOST: the picture keeps what event 15 said.
                    let lost = self.debts.get(&(market, token)).map_or(0, |d| d.lost);
                    self.debts.insert(
                        (market, token),
                        DebtPic {
                            debt,
                            shares,
                            rate_ppm,
                            stepped,
                            notice_until,
                            acc,
                            lend_in,
                            owed,
                            earn,
                            weak,
                            lost,
                        },
                    );
                }
                Event2::QueueChanged {
                    market,
                    generation,
                    qr,
                    qs,
                    acc,
                    retired,
                    paid_at,
                    open,
                } => {
                    let newest = self.queue.get(&market).map_or(0, |q| q.0).max(generation);
                    self.queue.insert(market, (newest, retired, paid_at));
                    if qs == 0 {
                        // No units: its last row went.
                        self.gens.remove(&(market, generation));
                    } else {
                        self.gens.insert(
                            (market, generation),
                            Gen {
                                qr,
                                qs,
                                acc: acc.map(limbs),
                                open,
                            },
                        );
                    }
                }
                Event2::PositionChanged {
                    account,
                    market,
                    held,
                    shares,
                    lend_orders,
                } => {
                    let p = Position {
                        held,
                        ds: shares,
                        lend_orders,
                    };
                    if p == Position::default() {
                        self.positions.remove(&(account, market));
                    } else {
                        self.positions.insert((account, market), p);
                    }
                }
                Event2::ExitChanged {
                    account,
                    market,
                    generation,
                    stake,
                    acc0,
                    taken,
                    owed,
                    shares_in,
                    burnt,
                } => {
                    if stake == 0 && owed == [0, 0] {
                        self.exits.remove(&(account, market));
                    } else {
                        self.exits.insert(
                            (account, market),
                            Exit {
                                g: generation,
                                stake,
                                acc0,
                                taken,
                                owed,
                                shares_in,
                                burnt,
                            },
                        );
                    }
                }
                // 18 (E of 22:30): a notice to the sender alone: his action moved nothing,
                // covers come first. No pictured field follows it (live-2.md).
                Event2::CoversFirst { .. } => {}
                // 19: a notice too (H of 22:30); it changes no pictured figure.
                Event2::CoverShort { .. } => {}
                Event2::OpenChanged {
                    open,
                    built,
                    borrow_since,
                } => (self.open, self.built, self.borrow_since) = (open, built, borrow_since),
                // 15 carries what of the loss went to `LOST` (run 5, the
                // coordinator's (xv): no longer the total): the one figure of
                // a `DebtPool` event 7 leaves out is the read's, and each
                // event 15 ADDS to it. Not absolute: an event 15 applied
                // twice would count twice (live-2.md, the run 5 line).
                Event2::LossBooked {
                    market,
                    token,
                    to_lost,
                    ..
                } => {
                    self.debts.entry((market, token)).or_default().lost += to_lost;
                }
                Event2::LendChanged {
                    market,
                    side,
                    price,
                    generation,
                    sl,
                    sn,
                    e,
                    due,
                    base,
                    sn0,
                    e0,
                    base0,
                    gacc,
                    snap_a,
                } => {
                    self.lend.insert(
                        (market, side, price, generation),
                        (sl, sn, e, due, base, sn0, e0, base0, gacc, snap_a),
                    );
                }
                Event2::LendOrderChanged {
                    account,
                    order,
                    sl,
                    gacc0,
                    ifix,
                    itaken,
                    notice_ends,
                } => {
                    self.lend_orders
                        .insert(order, (account, sl, gacc0, ifix, itaken, notice_ends));
                }
                // 13 is a history, not a state: counted; a cover's trade is
                // on the tape by its `seq` (a repeat is dropped).
                Event2::Covered { .. } => {}
                Event2::CoverTraded(ex_model::Event::Traded {
                    market,
                    side,
                    base,
                    quote,
                    seq,
                    ..
                }) => {
                    self.cover_tape
                        .entry(seq)
                        .or_insert((market, side, base, quote));
                }
                Event2::CoverTraded(_) => unreachable!("a cover's event 3 is a trade"),
            }
        }
        // A market made by this action (event 0): nothing is owed, the rate
        // is what its parameters start at (event 16) and `stepped` its
        // clock's time (event 8). No event 7 is sent for it.
        for e in &out.events {
            if let ex_model::Event::MarketCreated {
                market,
                base,
                quote,
                ..
            } = e
            {
                let (rate_ppm, stepped) =
                    (self.params[market].rate_initial_ppm, self.clock[market].1);
                for token in [*base, *quote] {
                    self.debts.insert(
                        (*market, token),
                        DebtPic {
                            rate_ppm,
                            stepped,
                            ..DebtPic::default()
                        },
                    );
                }
            }
        }
    }

    /// live-2.md derivation 7, from the pictured events 12 and 14 only.
    pub fn exit(&self, account: &str, market: u32) -> Option<(u64, [u64; 2])> {
        let e = self.exits.get(&(account.to_string(), market))?;
        let gen = self.gens.get(&(market, e.g))?;
        let waiting = if gen.open {
            u64::try_from(muldiv(e.stake, gen.qr as u128, gen.qs)).ok()?
        } else {
            0
        };
        let mut claimable = [0u64; 2];
        for t in 0..2 {
            let earned = earned160(e.stake, gen.acc[t], limbs(e.acc0[t]))?;
            claimable[t] = earned.checked_sub(e.taken[t])?.checked_add(e.owed[t])?;
        }
        Some((waiting, claimable))
    }

    /// The first thing in which the picture and a fresh read differ.
    pub fn agrees(&mut self, m: &Model) -> Result<(), String> {
        let fresh = Picture2::read(m);
        if (self.open, self.built, self.borrow_since)
            != (fresh.open, fresh.built, fresh.borrow_since)
        {
            return Err(format!(
                "config: pictured {:?}, read {:?}",
                (self.open, self.built, self.borrow_since),
                (fresh.open, fresh.built, fresh.borrow_since)
            ));
        }
        if self.defaults != fresh.defaults || self.params != fresh.params {
            return Err("params: the picture and a read differ".into());
        }
        if self.clock != fresh.clock {
            return Err(format!(
                "clock: pictured {:?}, read {:?}",
                self.clock, fresh.clock
            ));
        }
        if self.gens != fresh.gens {
            return Err(format!(
                "queue generations: pictured {:?}, read {:?}",
                self.gens, fresh.gens
            ));
        }
        if self.queue != fresh.queue {
            return Err(format!(
                "queue (newest, retired, paidAt): pictured {:?}, read {:?}",
                self.queue, fresh.queue
            ));
        }
        if self.debts != fresh.debts {
            let at = self
                .debts
                .iter()
                .find(|(k, d)| fresh.debts.get(*k) != Some(*d))
                .map(|(k, d)| format!("{k:?}: pictured {d:?}, read {:?}", fresh.debts.get(k)));
            return Err(format!(
                "debt (event 7): {}",
                at.unwrap_or_else(|| "a market the picture does not hold".into())
            ));
        }
        if self.positions != fresh.positions {
            return Err(format!(
                "position: pictured {:?}, read {:?}",
                self.positions, fresh.positions
            ));
        }
        if self.exits != fresh.exits {
            return Err(format!(
                "exit: pictured {:?}, read {:?}",
                self.exits, fresh.exits
            ));
        }
        // Events 9 and 11: what the service keeps is pictured; what it has
        // dropped (a generation or an order that went) was said with `SL` / `sl` 0.
        for (k, read) in &fresh.lend {
            if self.lend.get(k) != Some(read) {
                return Err(format!(
                    "lend generation {k:?} (event 9): pictured {:?}, read {read:?}",
                    self.lend.get(k)
                ));
            }
        }
        if let Some((k, pic)) = self
            .lend
            .iter()
            .find(|(k, pic)| !fresh.lend.contains_key(*k) && (pic.0, pic.1) != (0, 0))
        {
            return Err(format!(
                "lend generation {k:?} (event 9): pictured {pic:?}, and the service keeps none"
            ));
        }
        self.lend.retain(|k, _| fresh.lend.contains_key(k));
        for (k, read) in &fresh.lend_orders {
            if self.lend_orders.get(k) != Some(read) {
                return Err(format!(
                    "lend order {k} (event 11): pictured {:?}, read {read:?}",
                    self.lend_orders.get(k)
                ));
            }
        }
        if let Some((k, pic)) = self
            .lend_orders
            .iter()
            .find(|(k, pic)| !fresh.lend_orders.contains_key(*k) && pic.1 != 0)
        {
            return Err(format!(
                "lend order {k} (event 11): pictured {pic:?}, and the service keeps none"
            ));
        }
        self.lend_orders
            .retain(|k, _| fresh.lend_orders.contains_key(k));
        for (account, market) in self.exits.keys() {
            let (ours, theirs) = (
                self.exit(account, *market),
                m.s2.exit_figures(account, *market),
            );
            if ours != theirs {
                return Err(format!("derivation 7 for {account} in market {market}: derived {ours:?}, the service's {theirs:?}"));
            }
            let open = self
                .gens
                .get(&(*market, self.exits[&(account.clone(), *market)].g))
                .is_some_and(|g| g.open);
            self.derived[if open { 0 } else { 1 }] += 1;
        }
        Ok(())
    }
}
