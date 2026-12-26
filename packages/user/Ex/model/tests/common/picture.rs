//! live.md: a picture built from ONE read and then only the UI events of
//! the following actions, as a plugin holds it. `agrees` compares it with a
//! fresh read of the model, field by field of live.md's completeness table.
//! The maker's figures are derived as live.md section 3 writes them, with
//! this file's own arithmetic.

use ex_model::model::{Action, Answer, Event, Outcome};
use ex_model::wide::w;
use ex_model::{Model, Price};
use std::collections::BTreeMap;

type GenKey = (u32, u8, u16, i8, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct MyOrder {
    pub account: String,
    pub at: GenKey,
    pub s: u128,
    pub acc0: u128,
}

#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub pools: BTreeMap<u32, (u64, u64, u64, u64, u64)>,
    /// (market, side, m, x, generation) -> (R, S, acc, open)
    pub gens: BTreeMap<GenKey, (u64, u128, u128, bool)>,
    /// (market, side, m, x, generation) -> (due, n): what the generation
    /// is still due and how many orders it has, from its `levelChanged`.
    /// An order ALONE in its generation goes by `due`. Every action that
    /// moves either says so (a claim in an open generation too), so this
    /// is compared with a fresh read like every other figure.
    pub dues: BTreeMap<GenKey, (u64, u32)>,
    pub orders: BTreeMap<u64, MyOrder>,
    /// By order: what a claim left unpaid on it, as event 18 said (stage 2, covers by
    /// the group's record). No entry: nothing.
    pub unpaid: BTreeMap<u64, u64>,
    pub max_levels: u32,
    pub min_take: u64,
    pub tape: BTreeMap<u64, (u32, u8, u64, u64)>,
    /// (base, quote, fee, share token, base precision, side pool of, quote precision)
    pub markets: BTreeMap<u32, (u32, u32, u32, u32, u8, u32, u8)>,
}

fn gen_key(key: &(u32, u8, u32), g: u32) -> GenKey {
    let p = Price::from_rank(key.2);
    (key.0, key.1, p.m, p.x, g)
}

/// live.md section 3: (remaining, claimable) of an order from the public
/// figures of its generation. SHOWN = PAID: an order ALONE in its
/// generation (`n == 1`) can collect ALL the generation is due, which is
/// what a claim or a cancel pays it; one that shares it, the figure by its
/// shares.
pub fn derive(o: &MyOrder, gen: (u64, u128, u128, bool), (due, n): (u64, u32)) -> (u64, u64) {
    let (r, s_all, acc, _) = gen;
    let remaining = if s_all == 0 {
        0
    } else {
        w(o.s)
            .mul(w(r))
            .div_floor(w(s_all))
            .to_u64()
            .expect("remaining fits")
    };
    let by_shares = w(o.s)
        .mul(w(acc - o.acc0))
        .shr(64)
        .to_u64()
        .expect("earned fits");
    (remaining, if n == 1 { due } else { by_shares })
}

impl Picture {
    /// The one read (the answer of the subscription's query).
    pub fn read(m: &Model) -> Picture {
        let mut p = Picture {
            max_levels: m.max_levels,
            min_take: m.min_take,
            ..Picture::default()
        };
        for (id, mk) in &m.markets {
            p.pools.insert(*id, (mk.x, mk.y, mk.t, mk.fx, mk.fy));
            p.markets.insert(
                *id,
                (
                    mk.base,
                    mk.quote,
                    mk.fee_ppm,
                    mk.share_token,
                    mk.bp,
                    m.share_of(mk.base).or(m.share_of(mk.quote)).unwrap_or(0),
                    mk.qp,
                ),
            );
        }
        for (key, level) in &m.levels {
            for (g, gen) in &level.gens {
                let figures = if gen.open {
                    (gen.r, gen.s, gen.acc, true)
                } else {
                    (gen.final_r, gen.final_s, gen.acc, false)
                };
                p.gens.insert(gen_key(key, *g), figures);
                p.dues.insert(gen_key(key, *g), (gen.due, gen.n));
            }
        }
        for (id, o) in &m.orders {
            p.orders.insert(
                *id,
                MyOrder {
                    account: o.owner.clone(),
                    at: (o.market, o.side, o.price.m, o.price.x, o.g),
                    s: o.s,
                    acc0: o.acc0,
                },
            );
            if o.unpaid > 0 {
                p.unpaid.insert(*id, o.unpaid);
            }
        }
        p
    }

    /// Applies one event blind (R-A): absolute values, no reading back.
    pub fn apply(&mut self, e: &Event) {
        match e {
            Event::MarketCreated {
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
                quote_precision,
                ..
            } => {
                self.markets.insert(
                    *market,
                    (
                        *base,
                        *quote,
                        *fee_ppm,
                        *share_token,
                        *base_precision,
                        *side_pool_of,
                        *quote_precision,
                    ),
                );
            }
            Event::PoolChanged {
                market,
                x,
                y,
                t,
                fx,
                fy,
                ..
            } => {
                self.pools.insert(*market, (*x, *y, *t, *fx, *fy));
            }
            Event::LevelChanged {
                market,
                side,
                m,
                x,
                generation,
                r,
                s,
                acc,
                open,
                due,
                n,
            } => {
                let at = (*market, *side, *m, *x, *generation);
                self.gens.insert(at, (*r, *s, *acc, *open));
                self.dues.insert(at, (*due, *n));
            }
            Event::OrderChanged {
                account,
                order,
                market,
                side,
                m,
                x,
                generation,
                s,
                acc0,
                open,
                ..
            } => {
                if *open {
                    let at = (*market, *side, *m, *x, *generation);
                    self.orders.insert(
                        *order,
                        MyOrder {
                            account: account.clone(),
                            at,
                            s: *s,
                            acc0: *acc0,
                        },
                    );
                } else {
                    self.orders.remove(order);
                    self.unpaid.remove(order);
                }
            }
            Event::Traded {
                market,
                side,
                base,
                quote,
                seq,
                ..
            } => {
                // Keyed by `seq`: a repeat is dropped.
                self.tape
                    .entry(*seq)
                    .or_insert((*market, *side, *base, *quote));
            }
            Event::ConfigChanged {
                max_levels,
                min_take,
            } => {
                self.max_levels = *max_levels;
                self.min_take = *min_take;
            }
        }
    }

    /// One accepted step: its events, twice over (applying an event again
    /// changes nothing), and what the tape must have gained. (A balance is
    /// no part of this picture: `ex` says none; the token service does.)
    pub fn step(&mut self, sender: &str, action: &Action, out: &Outcome) -> Result<(), String> {
        let had = self.tape.len();
        for e in out.events.iter().chain(out.events.iter()) {
            self.apply(e);
        }
        // Event 18 (stage 2): what a claim left unpaid on an order, the absolute value.
        for e in &out.more.events {
            use ex_model::cover::CoverEvent::OrderUnpaid;
            if let ex_model::stage2::Event2::Cover(OrderUnpaid { order, unpaid, .. }) = e {
                match *unpaid {
                    0 => self.unpaid.remove(order),
                    left => self.unpaid.insert(*order, left),
                };
            }
        }
        let traded = match &out.result {
            Answer::Enter(r) => r.sold.base + r.bought.base > 0,
            _ => out.transfers.iter().any(|t| t.data.w == "fill"),
        };
        if self.tape.len() != had + traded as usize {
            return Err(format!(
                "the tape: {sender} {action:?} traded = {traded}, and the tape grew by {}",
                self.tape.len() - had
            ));
        }
        // R-D: at most max_levels + 6 events an action. `cancelAll` is the
        // exception the text does not name: up to 32 orders, each with its
        // generation and its own event.
        let most = if matches!(action, Action::CancelAll { .. }) {
            2 * 32 + 3
        } else {
            self.max_levels as usize + 6
        };
        if out.events.len() > most {
            return Err(format!(
                "{} events in one action ({action:?}); at most {most}",
                out.events.len()
            ));
        }
        Ok(())
    }

    /// The picture against a fresh read.
    pub fn agrees(&self, m: &Model) -> Result<(), String> {
        if (self.max_levels, self.min_take) != (m.max_levels, m.min_take) {
            return Err(format!(
                "config: pictured {:?}, is {:?}",
                (self.max_levels, self.min_take),
                (m.max_levels, m.min_take)
            ));
        }
        let fresh = Picture::read(m);
        if self.markets != fresh.markets {
            return Err("the markets differ".into());
        }
        if self.pools != fresh.pools {
            return Err(format!(
                "the pools differ: pictured {:?}, are {:?}",
                self.pools, fresh.pools
            ));
        }
        // Every generation there is, is pictured as it is; and the pictured
        // book (open generations with R > 0) has no level that is not there.
        for (key, figures) in &fresh.gens {
            if self.gens.get(key) != Some(figures) {
                return Err(format!(
                    "generation {key:?}: pictured {:?}, is {figures:?}",
                    self.gens.get(key)
                ));
            }
        }
        for (key, kept) in &fresh.dues {
            if self.dues.get(key) != Some(kept) {
                return Err(format!(
                    "generation {key:?}: pictured (due, n) {:?}, is {kept:?}",
                    self.dues.get(key)
                ));
            }
        }
        for (key, figures) in &self.gens {
            if figures.3 && figures.0 > 0 && !fresh.gens.contains_key(key) {
                return Err(format!(
                    "generation {key:?} is pictured in the book and is not there"
                ));
            }
        }
        if self.unpaid != fresh.unpaid {
            return Err(format!(
                "what claims left unpaid: pictured {:?}, is {:?}",
                self.unpaid, fresh.unpaid
            ));
        }
        // The orders, and each maker's figures derived from PUBLIC events only.
        if self.orders != fresh.orders {
            let odd = self
                .orders
                .keys()
                .chain(fresh.orders.keys())
                .find(|id| self.orders.get(id) != fresh.orders.get(id));
            return Err(format!(
                "order {odd:?}: pictured {:?}, is {:?}",
                odd.and_then(|id| self.orders.get(id)),
                odd.and_then(|id| fresh.orders.get(id))
            ));
        }
        for (id, o) in &self.orders {
            let gen = *self
                .gens
                .get(&o.at)
                .ok_or(format!("order {id}: its generation is not pictured"))?;
            let kept = *self.dues.get(&o.at).ok_or(format!(
                "order {id}: what its generation is due is not pictured"
            ))?;
            let derived = derive(o, gen, kept);
            // (What a claim left unpaid of the order's part by its shares is claimable
            // too; an order alone in its generation goes by all the generation is due.)
            let left = self.unpaid.get(id).copied().unwrap_or(0);
            let derived = (derived.0, derived.1 + if kept.1 == 1 { 0 } else { left });
            // SHOWN = PAID: what the picture says an order can collect is what a claim PAYS it.
            let (remaining, _) = m.order_figures(*id).unwrap();
            let pays = m.order_pays(*id);
            if (Some(derived.0), Some(derived.1)) != (Some(remaining), pays) {
                return Err(format!("order {id} of {}: derived (remaining, claimable) {derived:?} by {kept:?}, the model has {remaining} and pays {pays:?}", o.account));
            }
            let open = m.levels[&(
                o.at.0,
                o.at.1,
                Price {
                    m: o.at.2,
                    x: o.at.3,
                }
                .rank(),
            )]
                .gens[&o.at.4]
                .open;
            if gen.3 != open {
                return Err(format!("order {id}: pictured open = {}, is {open}", gen.3));
            }
        }
        Ok(())
    }
}
