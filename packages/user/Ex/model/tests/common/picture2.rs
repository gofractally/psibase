//! live-2.md: a plugin's picture of what stage 2 adds, built from ONE read
//! and then kept by events 8, 10, 11, 12, 14, 16 and 17 alone (a market made
//! after the read starts by event 0); and derivation 7 (a person's exit from
//! events 12 and 14). It reads the model's state only in `read`; `agrees`
//! compares it with a fresh read.
//!
//! THE TAPE (21 Dec): the read `trades`, then a row for each event 3 and each
//! event 13 (a forced cover is a row of the tape), by their `seq`.

#![allow(dead_code)]
use ex_model::ledger::Address;
use ex_model::margin::{Debt, MarginEvent, Position};
use ex_model::params::MarginParams;
use ex_model::stage2::{Event2, Exit};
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
/// The ratio written on the group a position stands in (0: none is).
fn written(m: &Model, market: u32, p: Option<&Position>) -> ex_model::wide::W {
    p.and_then(|p| m.s2.margin.group(market, p))
        .map_or(ex_model::wide::W::default(), |s| s.ratio)
}

/// A position as event 10 says it, and as the read `position` answers it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pictured {
    pub token: u32,
    pub step: i32,
    pub units: u128,
    pub principal: u64,
    pub cost: u64,
}

/// THE READ of one account's position as it truly is now (`Model::position`), with its
/// margin rows and the ratio written on its group: what a page loads, and what it reads
/// again when it hears event 13 for a market and token it owes in.
fn read_position(
    m: &Model,
    account: &str,
    market: u32,
) -> (Option<Pictured>, [u64; 2], ex_model::wide::W) {
    let row = m.s2.margin.positions.get(&(account.to_string(), market));
    let now = m
        .position(account, market)
        .filter(|n| n.units != 0)
        .map(|n| Pictured {
            token: n.token,
            step: n.step,
            units: n.units,
            principal: n.principal,
            cost: n.cost,
        });
    let ratio = match now {
        Some(_) => written(m, market, row),
        None => ex_model::wide::W::default(),
    };
    (now, held(m, account, market), ratio)
}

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

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture2 {
    pub open: u32,
    pub built: u32,
    pub defaults: MarginParams,
    pub params: BTreeMap<u32, MarginParams>,
    /// `(slow, time, the deviation's figures)`.
    pub clock: BTreeMap<u32, (i64, u32, ex_model::clock::Deviation)>,
    /// The surcharge pots a market has been said to hold, `[base, quote]`.
    pub surcharge: BTreeMap<u32, [u64; 2]>,
    /// By (market, generation).
    pub gens: BTreeMap<(u32, u32), Gen>,
    /// By market: `(newest generation, retired, paidAt)`.
    pub queue: BTreeMap<u32, (u32, u64, u32)>,
    pub exits: BTreeMap<(String, u32), Exit>,
    /// By (market, token): the debt's row as event 11 said it.
    pub debts: BTreeMap<(u32, u32), Debt>,
    /// By (market, token): the chase row as event 7 said it, `(top, low, since)`.
    pub chases: BTreeMap<(u32, u32), (i64, i64, u32)>,
    /// By (account, market): the position (none: nothing is owed) and the
    /// margin rows [base, quote], as event 10 said them. A person who owes
    /// nothing is pictured from their first event 10 after the read.
    /// (Part 3: and the ratio a cover wrote on the group it stands in; 0: none.)
    /// (Covers by the group's record: a cover writes no position and sends its members
    /// nothing; one who hears event 13 for a market and token it owes in reads its
    /// position again, `reread`.)
    pub positions: BTreeMap<(String, u32), (Option<Pictured>, [u64; 2], ex_model::wide::W)>,
    /// The (market, token owed) of the events 13 heard since the last `agrees`.
    pub reread: Vec<(u32, u32)>,
    /// By market: the tape, by `seq`: the rows the read answered, then one for each
    /// event 3 and each event 13 (a repeat changes nothing).
    pub tape: BTreeMap<u32, BTreeMap<u64, ex_model::tape::Row>>,
    /// By market: its base token (the market's read; event 0 for one made after it).
    pub base_token: BTreeMap<u32, u32>,
    /// Events applied, by number.
    pub applied: BTreeMap<u8, u32>,
    /// Exits whose `waiting` and `claimable` were derived and compared: in
    /// an open generation, in a closed one.
    pub derived: [u32; 2],
}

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

/// The margin rows of `account` in `market`: base, quote.
fn held(m: &Model, account: &str, market: u32) -> [u64; 2] {
    let row = Address::margin(account, market);
    m.markets.get(&market).map_or([0, 0], |mk| {
        [
            m.ledger.balance(&row, mk.base),
            m.ledger.balance(&row, mk.quote),
        ]
    })
}

impl Picture2 {
    pub fn read(m: &Model) -> Picture2 {
        let s = &m.s2;
        let mut p = Picture2 {
            open: s.open,
            built: s.built,
            defaults: s.defaults,
            params: BTreeMap::new(),
            clock: BTreeMap::new(),
            surcharge: BTreeMap::new(),
            gens: BTreeMap::new(),
            queue: BTreeMap::new(),
            exits: s.exits.clone(),
            debts: s.margin.debts.clone(),
            // (The market's read, `chase { token top low since }`.)
            chases: s
                .markets
                .keys()
                .flat_map(|market| {
                    ex_model::cover::chase_rows(m, *market)
                        .into_iter()
                        .map(|(token, c)| ((*market, token), (c.top, c.low, c.since)))
                })
                .collect(),
            positions: BTreeMap::new(),
            reread: vec![],
            // (The read `trades(market, last: 100)`: the newest rows of the ring.)
            tape: m
                .markets
                .keys()
                .map(|id| {
                    let rows = m.trades(*id, None, None);
                    (*id, rows.into_iter().map(|r| (r.seq, r)).collect())
                })
                .collect(),
            base_token: m.markets.iter().map(|(id, mk)| (*id, mk.base)).collect(),
            applied: BTreeMap::new(),
            derived: [0, 0],
        };
        for key in s.margin.positions.keys() {
            p.positions
                .insert(key.clone(), read_position(m, &key.0, key.1));
        }
        for (id, m2) in &s.markets {
            p.params.insert(*id, m2.params);
            p.clock.insert(*id, (m2.slow, m2.time, m2.dev));
            // A pot that never held anything was never said.
            let pot = [m.markets[id].sx, m.markets[id].sy];
            if pot != [0, 0] {
                p.surcharge.insert(*id, pot);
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
        // 0 and 3: a market's base token; a trade's row of the tape.
        for e in &out.events {
            match e {
                ex_model::Event::MarketCreated { market, base, .. } => {
                    self.base_token.insert(*market, *base);
                }
                ex_model::Event::Traded {
                    market,
                    side,
                    base,
                    quote,
                    px,
                    time,
                    seq,
                    ..
                } => {
                    let row = ex_model::tape::Row::of_trade(*seq, *side, *base, *quote, *px, *time);
                    self.tape.entry(*market).or_default().insert(*seq, row);
                }
                _ => {}
            }
        }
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
                    variance,
                    sample,
                    sum,
                } => {
                    let dev = ex_model::clock::Deviation {
                        variance,
                        sample,
                        sum,
                    };
                    self.clock.insert(market, (slow, time, dev));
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
                Event2::SurchargeChanged {
                    market,
                    base,
                    quote,
                } => {
                    self.surcharge.insert(market, [base, quote]);
                }
                Event2::OpenChanged { open, built } => (self.open, self.built) = (open, built),
                Event2::Margin(MarginEvent::DebtChanged {
                    market,
                    token,
                    sd,
                    shares,
                    rate,
                    rate_time,
                    time,
                    earned,
                    residual,
                    steps,
                }) => {
                    self.debts.insert(
                        (market, token),
                        Debt {
                            sd,
                            shares,
                            rate,
                            rate_time,
                            time,
                            earned,
                            residual,
                            steps,
                        },
                    );
                }
                Event2::Margin(MarginEvent::PositionChanged {
                    account,
                    market,
                    held,
                    token,
                    units,
                    step,
                    principal,
                    cost,
                    ratio,
                }) => {
                    let position = (units != 0).then_some(Pictured {
                        token,
                        step,
                        units,
                        principal,
                        cost,
                    });
                    self.positions
                        .insert((account, market), (position, held, ratio));
                }
                // 7: the chase row, whole.
                Event2::Cover(ex_model::cover::CoverEvent::ChaseChanged {
                    market,
                    token,
                    top,
                    low,
                    since,
                }) => {
                    self.chases.insert((market, token), (top, low, since));
                }
                // 13: a forced cover is a row of the tape, from the event's own fields.
                Event2::Cover(ex_model::cover::CoverEvent::CoverMade {
                    market,
                    token,
                    time,
                    bought,
                    sold,
                    seq,
                    ..
                }) => {
                    self.reread.push((market, token));
                    // (No row where either amount is 0.)
                    let row = ex_model::tape::Row::of_cover(
                        self.base_token[&market],
                        token,
                        time,
                        bought,
                        sold,
                        seq,
                        ex_model::Faults::NONE,
                    );
                    self.tape
                        .entry(market)
                        .or_default()
                        .extend(row.map(|r| (seq, r)));
                }
                // 15 says what happened; the rows 13 and 15 changed are in 8, 11 and 10.
                Event2::Cover(_) => {}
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
        if (self.open, self.built) != (fresh.open, fresh.built) {
            return Err(format!(
                "config: pictured {:?}, read {:?}",
                (self.open, self.built),
                (fresh.open, fresh.built)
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
        if self.exits != fresh.exits {
            return Err(format!(
                "exit: pictured {:?}, read {:?}",
                self.exits, fresh.exits
            ));
        }
        // The tape: the rows the picture holds are the read's, covers among them (all of
        // them while the read is not a full page; its newest page after that).
        for id in m.markets.keys() {
            let read = m.trades(*id, None, None);
            let page = if read.len() < ex_model::tape::PAGE {
                usize::MAX
            } else {
                ex_model::tape::PAGE
            };
            let pictured: Vec<ex_model::tape::Row> = self
                .tape
                .get(id)
                .map(|rows| rows.values().rev().take(page).copied().collect())
                .unwrap_or_default();
            if pictured != read {
                return Err(format!(
                    "the tape of market {id}: pictured {pictured:?}, read {read:?}"
                ));
            }
        }
        if self.chases != fresh.chases {
            return Err(format!(
                "chase (event 7): pictured {:?}, read {:?}",
                self.chases, fresh.chases
            ));
        }
        if self.debts != fresh.debts {
            return Err(format!(
                "debt (event 11): pictured {:?}, read {:?}",
                self.debts, fresh.debts
            ));
        }
        // Whoever owes a token a cover bought reads its position again.
        for (market, token) in std::mem::take(&mut self.reread) {
            for (key, pictured) in self.positions.iter_mut() {
                if key.1 == market && pictured.0.as_ref().is_some_and(|p| p.token == token) {
                    *pictured = read_position(m, &key.0, key.1);
                }
            }
        }
        for (key, read) in &fresh.positions {
            if self.positions.get(key) != Some(read) {
                return Err(format!(
                    "position (event 10) of {key:?}: pictured {:?}, read {read:?}",
                    self.positions.get(key)
                ));
            }
        }
        for (key, pictured) in &self.positions {
            let read = read_position(m, &key.0, key.1);
            if *pictured != read {
                return Err(format!(
                    "position (event 10) of {key:?}: pictured {pictured:?}, read {read:?}"
                ));
            }
        }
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
