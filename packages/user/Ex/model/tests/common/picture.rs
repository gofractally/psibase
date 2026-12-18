//! live.md: a picture built from ONE read and then only the UI events of
//! the following actions, as a plugin holds it. `agrees` compares it with a
//! fresh read of the model, field by field of live.md's completeness table.
//! The maker's figures are derived as live.md section 3 writes them, with
//! this file's own arithmetic.

use ex_model::model::{Action, Answer, Event, Outcome};
use ex_model::wide::w;
use ex_model::{Address, Model, Price};
use std::collections::BTreeMap;

type GenKey = (u32, u8, u16, i8, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct MyOrder {
    pub account: String,
    pub at: GenKey,
    pub s: u128,
    pub acc0: u128,
    pub taken: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub pools: BTreeMap<u32, (u64, u64, u64, u64, u64)>,
    /// (market, side, m, x, generation) -> (R, S, acc, open)
    pub gens: BTreeMap<GenKey, (u64, u128, u128, bool)>,
    pub orders: BTreeMap<u64, MyOrder>,
    pub balances: BTreeMap<(String, u32), u64>,
    pub max_levels: u32,
    pub tape: BTreeMap<u64, (u32, u8, u64, u64)>,
    pub markets: BTreeMap<u32, (u32, u32, u32, u32, u8, u32)>,
}

fn gen_key(key: &(u32, u8, u32), g: u32) -> GenKey {
    let p = Price::from_rank(key.2);
    (key.0, key.1, p.m, p.x, g)
}

/// live.md section 3: (remaining, claimable) of an order from the public
/// figures of its generation.
pub fn derive(o: &MyOrder, gen: (u64, u128, u128, bool)) -> (u64, u64) {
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
    let earned = w(o.s)
        .mul(w(acc - o.acc0))
        .shr(64)
        .to_u64()
        .expect("earned fits");
    (remaining, earned - o.taken)
}

impl Picture {
    /// The one read (the answer of the subscription's query).
    pub fn read(m: &Model) -> Picture {
        let mut p = Picture {
            max_levels: m.max_levels,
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
                    taken: o.taken,
                },
            );
        }
        for ((a, token), row) in &m.ledger.rows {
            if a.is_spot() {
                p.balances
                    .insert((a.beneficiary.clone(), *token), row.amount);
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
            } => {
                self.gens
                    .insert((*market, *side, *m, *x, *generation), (*r, *s, *acc, *open));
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
                taken,
                open,
                ..
            } => {
                if *open {
                    self.orders.insert(
                        *order,
                        MyOrder {
                            account: account.clone(),
                            at: (*market, *side, *m, *x, *generation),
                            s: *s,
                            acc0: *acc0,
                            taken: *taken,
                        },
                    );
                } else {
                    self.orders.remove(order);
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
            Event::BalanceChanged {
                account,
                token,
                amount,
            } => {
                self.balances.insert((account.clone(), *token), *amount);
            }
            Event::ConfigChanged { max_levels } => self.max_levels = *max_levels,
        }
    }

    /// One accepted step: its events, twice over (applying an event again
    /// changes nothing), and what the tape must have gained. A person's own
    /// Tokens transfer is not an action of `ex`: that balance is stale until
    /// a `report` (live.md G2), so it leaves the picture.
    pub fn step(&mut self, sender: &str, action: &Action, out: &Outcome) -> Result<(), String> {
        if let Action::TokensTransfer {
            token, from, to, ..
        } = action
        {
            for a in [from, to] {
                if a.is_spot() {
                    self.balances.remove(&(a.beneficiary.clone(), *token));
                }
            }
        }
        let had = self.tape.len();
        for e in out.events.iter().chain(out.events.iter()) {
            self.apply(e);
        }
        let traded = match &out.result {
            Answer::Enter(r) => r.sold.base + r.bought.base > 0,
            // A `payBack` (stage 2) is a trade of the borrower's collateral: its legs are marked "pay".
            _ => out
                .transfers
                .iter()
                .any(|t| t.data.w == "fill" || t.data.w == "pay"),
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
        if self.max_levels != m.max_levels {
            return Err(format!(
                "config: pictured {}, is {}",
                self.max_levels, m.max_levels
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
        for (key, figures) in &self.gens {
            if figures.3 && figures.0 > 0 && !fresh.gens.contains_key(key) {
                return Err(format!(
                    "generation {key:?} is pictured in the book and is not there"
                ));
            }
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
            let derived = derive(o, gen);
            let (remaining, claimable) = m.order_figures(*id).unwrap();
            if derived != (remaining, claimable.unwrap()) {
                return Err(format!("order {id} of {}: derived (remaining, claimable) {derived:?}, the model has ({remaining}, {claimable:?})", o.account));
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
        // Every pictured balance is the row's.
        for ((account, token), amount) in &self.balances {
            let is = m.ledger.balance(&Address::spot(account), *token);
            if *amount != is {
                return Err(format!(
                    "balance of {account}, token {token}: pictured {amount}, is {is}"
                ));
            }
        }
        Ok(())
    }
}
