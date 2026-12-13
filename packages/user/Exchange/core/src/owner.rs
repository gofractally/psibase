//! One account's picture of its orders, kept from events alone.
//!
//! `positionChanged` (to the owner) gives an order's shares and debt when
//! its row is written or erased; `levelsChanged` (to everybody) gives each
//! touched level's offer, shares and index. From the two an owner knows
//! what each of its orders still offers and has earned, after any number
//! of fills it was never told of one by one.

use crate::claims;
use crate::events::Level;
use std::collections::BTreeMap;

/// An order as its owner's row has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub generation: u64,
    pub shares: u64,
    pub debt: u128,
}

/// What an order is worth now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Worth {
    /// Still offered, in the order's outgoing token.
    pub remaining: u64,
    /// Earned and unpaid, in its incoming token.
    pub proceeds: u64,
    /// Whether the level still takes fills.
    pub active: bool,
}

/// Orders by (market, bid, price), and the levels they are at by number.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Orders {
    pub orders: BTreeMap<(u64, bool, u64), Order>,
    pub levels: BTreeMap<u64, Level>,
}

impl Orders {
    /// A level as an event or a read gave it. Kept only while an order is
    /// at it.
    pub fn level(&mut self, level: Level) {
        if self
            .orders
            .values()
            .any(|o| o.generation == level.generation)
        {
            self.levels.insert(level.generation, level);
        }
    }

    /// An order's row was written (`gone` false) or erased.
    pub fn order(&mut self, market: u64, bid: bool, price: u64, order: Order, gone: bool) {
        let key = (market, bid, price);
        let before = self.orders.get(&key).map(|o| o.generation);
        if gone {
            self.orders.remove(&key);
        } else {
            self.orders.insert(key, order);
        }
        // A level nobody of ours is at any more is forgotten.
        if let Some(generation) = before {
            if !self.orders.values().any(|o| o.generation == generation) {
                self.levels.remove(&generation);
            }
        }
    }

    /// What an order is worth, where its level is known. `None`: the
    /// level's state has not been seen yet (read it), or the figures are
    /// not of one position.
    pub fn worth(&self, market: u64, bid: bool, price: u64) -> Option<Worth> {
        let order = self.orders.get(&(market, bid, price))?;
        let level = self.levels.get(&order.generation)?;
        Some(Worth {
            remaining: claims::remaining(order.shares, level.outgoing, level.shares),
            proceeds: claims::proceeds(order.shares, level.index(), order.debt)?,
            active: level.active,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Q;

    fn level(generation: u64, outgoing: u64, shares: u64, index: u128, active: bool) -> Level {
        Level {
            bid: true,
            price: 90,
            generation,
            outgoing,
            shares,
            index_lo: index as u64,
            index_hi: (index >> 64) as u64,
            active,
        }
    }

    #[test]
    fn an_order_follows_its_level_through_fills_it_is_never_told_of() {
        let mut mine = Orders::default();
        // The order's event and the level's event of the same action: in
        // either order the level is known once both have come.
        mine.level(level(7, 9000, 9000, 0, true));
        assert!(
            mine.levels.is_empty(),
            "a level nobody of ours is at is not kept"
        );
        mine.order(
            1,
            true,
            90,
            Order {
                generation: 7,
                shares: 9000,
                debt: 0,
            },
            false,
        );
        assert_eq!(mine.worth(1, true, 90), None);
        mine.level(level(7, 9000, 9000, 0, true));
        assert_eq!(
            mine.worth(1, true, 90),
            Some(Worth {
                remaining: 9000,
                proceeds: 0,
                active: true
            })
        );
        // Somebody else joins the level, then a taker fills a third of it.
        mine.level(level(7, 18000, 18000, 0, true));
        mine.level(level(7, 12000, 18000, 66 * Q / 18000 * 1, true));
        let worth = mine.worth(1, true, 90).unwrap();
        assert_eq!(worth.remaining, 6000);
        assert_eq!(worth.proceeds, 32, "half of 66, rounded down");
        // Settled: the row's debt takes what was paid; nothing is owed.
        mine.order(
            1,
            true,
            90,
            Order {
                generation: 7,
                shares: 9000,
                debt: 32 * Q,
            },
            false,
        );
        assert_eq!(mine.worth(1, true, 90).unwrap().proceeds, 0);
        // Cancelled: the row is gone and the level is forgotten.
        mine.order(
            1,
            true,
            90,
            Order {
                generation: 7,
                shares: 0,
                debt: 0,
            },
            true,
        );
        assert!(mine.orders.is_empty() && mine.levels.is_empty());
    }
}

impl Orders {
    /// Applies one event to the picture: an order's row (the owner's own
    /// event) or the levels an action touched (everybody's).
    pub fn apply(&mut self, event: &crate::events::Event) {
        use crate::events::{position, Event};
        match event {
            Event::PositionChanged(p) if p.kind == position::ORDER => self.order(
                p.market,
                p.side,
                p.key,
                Order {
                    generation: p.generation,
                    shares: p.a,
                    debt: p.b(),
                },
                p.gone,
            ),
            Event::LevelsChanged(l) => {
                for level in &l.levels {
                    self.level(*level);
                }
            }
            _ => {}
        }
    }
}
