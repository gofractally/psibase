//! What is the user's own, kept from events.
//!
//! While a market is followed the plugin has the exchange's events: the
//! owner's (`positionChanged`) and everybody's (`levelsChanged`,
//! `stopBatch`, `liquidated`). The first rows of the user's five lists
//! are read once, at one block, and from then on:
//!
//! - an ORDER is folded entirely (`exchange_core::owner::Orders`, the
//!   crate the service's own tests hold to its rows): its row from
//!   `positionChanged`, and what it still offers and has earned from its
//!   level's figures in `levelsChanged`, so a fill by somebody else, of
//!   which the owner is told nothing, changes what is shown with no read;
//! - LENDING and LIQUIDITY shares are the event's own figure, and what
//!   they are worth follows the market (`marketChanged`);
//! - a STOP that is cancelled or claimed leaves by its event, and one
//!   that triggers takes its part of the batch (`stopBatch`,
//!   `claims::stop_claim`);
//! - a LOAN that is repaid or claimed changes or leaves by its event.
//!
//! Three things no event carries, and for them the lists are read again
//! (once, at the event's block): a NEW stop (its trigger is the pool's,
//! not in `positionChanged`), a NEW loan (its cohort's units of
//! collateral and debt), and a loan whose cohort was LIQUIDATED (its part
//! of the surplus is of the cohort's row). A list with more rows than are
//! held (over a hundred) is not kept at all: its pages are read from the
//! node, as before.

use crate::api::{Loan, Market, Order, Share, Stop};
use crate::{logic, query};
use exchange_core::claims;
use exchange_core::events::{position, Event, Level};
use exchange_core::owner::{self, Orders};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// How many rows of each list are read and then kept.
pub const HELD_ROWS: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopRow {
    pub market: u64,
    pub sell: bool,
    pub trigger: u64,
    pub shares: u64,
    /// Once it triggered: what a claim returns of its input, and pays.
    pub done: Option<(u64, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoanRow {
    pub units: u64,
    pub collateral_unit: u64,
    pub face_unit: u64,
    pub active: bool,
    pub surplus: u64,
}

pub const KINDS: [&str; 5] = ["orders", "stops", "loans", "lenders", "liquidity"];

#[derive(Debug, Default)]
pub struct Own {
    /// The lists are held, as of `block`, and events after it are folded in.
    pub held: bool,
    pub block: u32,
    /// The block of the last event folded in (or of the read).
    pub as_of: u32,
    /// Which lists were read whole (by `KINDS`): only those are served.
    pub whole: [bool; 5],
    /// Counts every event that is, or would have been, folded: a read that
    /// was on its way while one arrived is asked again.
    pub seen: u64,
    /// Something happened that no event carries: read again.
    pub stale: bool,
    pub orders: Orders,
    pub stops: BTreeMap<u64, StopRow>,
    pub loans: BTreeMap<(u64, bool, u64), LoanRow>,
    pub lenders: BTreeMap<(u64, bool), u64>,
    pub liquidity: BTreeMap<u64, u64>,
}

thread_local! {
    pub static OWN: RefCell<Own> = RefCell::new(Own::default());
}

impl Own {
    /// The answer of `query::own_all`, in place of what was held.
    pub fn take(&mut self, data: &Value, block: u32) {
        let seen = self.seen;
        *self = Own {
            held: true,
            block,
            as_of: block,
            seen,
            ..Own::default()
        };
        for (i, kind) in KINDS.iter().enumerate() {
            self.whole[i] = data[*kind]["pageInfo"]["hasNextPage"] != true;
        }
        let n = |v: &Value| query::n64(v);
        for (_, node) in query::rows(&data["orders"]).rows {
            let (market, bid, price, generation) = (
                n(&node["market"]),
                node["bid"] == true,
                n(&node["price"]),
                n(&node["generation"]),
            );
            self.orders.orders.insert(
                (market, bid, price),
                owner::Order {
                    generation,
                    shares: n(&node["shares"]),
                    debt: query::num(&node["debt"]),
                },
            );
            let index = query::num(&node["levelIndex"]);
            self.orders.levels.insert(
                generation,
                Level {
                    bid,
                    price,
                    generation,
                    outgoing: n(&node["levelOutgoing"]),
                    shares: n(&node["levelShares"]),
                    index_lo: index as u64,
                    index_hi: (index >> 64) as u64,
                    active: node["active"] == true,
                },
            );
        }
        for (_, node) in query::rows(&data["stops"]).rows {
            let armed = node["status"] == "armed";
            self.stops.insert(
                n(&node["generation"]),
                StopRow {
                    market: n(&node["market"]),
                    sell: node["sellBase"] == true,
                    trigger: n(&node["trigger"]),
                    shares: n(&node["originalInput"]),
                    done: (!armed)
                        .then(|| (n(&node["claimableInput"]), n(&node["claimableOutput"]))),
                },
            );
        }
        for (_, node) in query::rows(&data["loans"]).rows {
            self.loans.insert(
                (n(&node["market"]), node["long"] == true, n(&node["price"])),
                LoanRow {
                    units: n(&node["units"]),
                    collateral_unit: n(&node["collateralUnit"]),
                    face_unit: n(&node["faceUnit"]),
                    active: node["active"] == true,
                    surplus: n(&node["claimableSurplus"]),
                },
            );
        }
        for (_, node) in query::rows(&data["lenders"]).rows {
            self.lenders.insert(
                (n(&node["market"]), node["base"] == true),
                n(&node["shares"]),
            );
        }
        for (_, node) in query::rows(&data["liquidity"]).rows {
            self.liquidity
                .insert(n(&node["market"]), n(&node["shares"]));
        }
    }

    /// One block's events, folded in: whether anything of the user's own
    /// changed (its lists are to be shown again).
    pub fn fold(&mut self, events: &[Event], block: u32) -> bool {
        let mut changed = false;
        // An owner's rows before the levels they are at (the service emits
        // them so; held to it here whatever the order they came in).
        for event in events {
            let Event::PositionChanged(p) = event else {
                continue;
            };
            self.seen += 1;
            changed = true;
            if !self.held || block <= self.block {
                continue;
            }
            match p.kind {
                position::ORDER => self.orders.apply(event),
                position::LENDER => {
                    if p.gone || p.a == 0 {
                        self.lenders.remove(&(p.market, p.side));
                    } else {
                        self.lenders.insert((p.market, p.side), p.a);
                    }
                }
                position::LIQUIDITY => {
                    if p.gone || p.a == 0 {
                        self.liquidity.remove(&p.market);
                    } else {
                        self.liquidity.insert(p.market, p.a);
                    }
                }
                position::STOP => match (p.gone, self.stops.get_mut(&p.generation)) {
                    (true, _) => {
                        self.stops.remove(&p.generation);
                    }
                    (false, Some(stop)) => stop.shares = p.a,
                    // A new stop: its trigger is its pool's, which no event says.
                    (false, None) => self.stale = true,
                },
                position::LOAN => match (p.gone, self.loans.get_mut(&(p.market, p.side, p.key))) {
                    (true, _) => {
                        self.loans.remove(&(p.market, p.side, p.key));
                    }
                    (false, Some(loan)) => loan.units = p.a,
                    // A new loan: its cohort's units are the cohort's row.
                    (false, None) => self.stale = true,
                },
                _ => self.stale = true,
            }
        }
        for event in events {
            match event {
                Event::LevelsChanged(l) => {
                    let mine = l.levels.iter().any(|level| {
                        self.orders
                            .orders
                            .values()
                            .any(|o| o.generation == level.generation)
                    });
                    if mine {
                        self.seen += 1;
                        changed = true;
                        if self.held && block > self.block {
                            self.orders.apply(event);
                        }
                    }
                }
                Event::StopBatch(b) => {
                    if let Some(stop) = self.stops.get_mut(&b.generation) {
                        self.seen += 1;
                        changed = true;
                        if self.held && block > self.block {
                            if b.input_total == 0 {
                                self.stale = true;
                            } else {
                                stop.done = Some(claims::stop_claim(
                                    stop.shares,
                                    b.refund_total,
                                    b.output_total,
                                    b.input_total,
                                ));
                            }
                        }
                    }
                }
                Event::Liquidated(l) => {
                    // The cohort's surplus is its row's: read again.
                    if self
                        .loans
                        .keys()
                        .any(|(market, long, _)| *market == l.market && *long == l.long)
                    {
                        self.seen += 1;
                        changed = true;
                        self.stale = true;
                    }
                }
                _ => {}
            }
        }
        if changed && self.held && block > self.block {
            self.as_of = block;
        }
        changed
    }

    /// The user has an armed stop at this market, side and trigger.
    pub fn joins_a_stop(&self, market: u64, sell: bool, trigger: u64) -> bool {
        self.held
            && self.stops.values().any(|s| {
                s.done.is_none()
                    && s.shares > 0
                    && s.market == market
                    && s.sell == sell
                    && s.trigger == trigger
            })
    }

    /// The markets the held rows of a list name.
    pub fn markets(&self, kind: usize) -> Vec<u64> {
        match kind {
            0 => self.orders.orders.keys().map(|k| k.0).collect(),
            1 => self.stops.values().map(|s| s.market).collect(),
            2 => self.loans.keys().map(|k| k.0).collect(),
            3 => self.lenders.keys().map(|k| k.0).collect(),
            _ => self.liquidity.keys().copied().collect(),
        }
    }

    /// The held orders as rows, each with its cursor; `None` where an
    /// order's level is not known (the list is then read again).
    pub fn order_rows(&self, markets: &BTreeMap<u64, Market>) -> Option<Vec<(String, Order)>> {
        let mut rows = Vec::new();
        for ((market, bid, price), _) in &self.orders.orders {
            let worth = self.orders.worth(*market, *bid, *price)?;
            let level = self
                .orders
                .levels
                .get(&self.orders.orders[&(*market, *bid, *price)].generation)?;
            let Some(details) = markets.get(market) else {
                continue;
            };
            if level.shares == 0 {
                continue;
            }
            let (base, _) = claims::remaining_both(
                *bid,
                worth.remaining,
                *price,
                details.base_lot,
                details.quote_tick,
            );
            let status = if worth.active {
                "open"
            } else if level.outgoing == 0 {
                "filled"
            } else {
                "remainder"
            };
            rows.push((
                format!("{market}/{}/{price}", *bid as u8),
                logic::order(
                    details,
                    *bid,
                    *price,
                    worth.remaining as u128,
                    base,
                    worth.proceeds as u128,
                    status,
                ),
            ));
        }
        Some(rows)
    }

    /// The newest first.
    pub fn stop_rows(&self, markets: &BTreeMap<u64, Market>) -> Vec<(String, Stop)> {
        self.stops
            .iter()
            .rev()
            .filter_map(|(generation, stop)| {
                let (status, remaining, refund, output) = match stop.done {
                    None => ("armed", stop.shares, 0, 0),
                    Some((0, output)) => ("filled", 0, 0, output),
                    Some((refund, 0)) => ("unfilled", 0, refund, 0),
                    Some((refund, output)) => ("partially_filled", 0, refund, output),
                };
                Some((
                    generation.to_string(),
                    logic::stop(
                        markets.get(&stop.market)?,
                        *generation,
                        stop.sell,
                        stop.trigger,
                        status,
                        remaining as u128,
                        refund as u128,
                        output as u128,
                    ),
                ))
            })
            .collect()
    }

    pub fn loan_rows(&self, markets: &BTreeMap<u64, Market>) -> Vec<(String, Loan)> {
        self.loans
            .iter()
            .filter_map(|((market, long, price), loan)| {
                Some((
                    format!("{market}/{}/{price}", *long as u8),
                    logic::loan(
                        markets.get(market)?,
                        *long,
                        *price,
                        loan.units,
                        loan.collateral_unit,
                        loan.face_unit,
                        loan.active,
                        loan.surplus as u128,
                    ),
                ))
            })
            .collect()
    }

    pub fn lender_rows(&self, markets: &BTreeMap<u64, Market>) -> Vec<(String, Share)> {
        self.lenders
            .iter()
            .filter_map(|((market, base), shares)| {
                Some((
                    format!("{market}/{}", *base as u8),
                    logic::lending(markets.get(market)?, *base, *shares),
                ))
            })
            .collect()
    }

    pub fn liquidity_rows(&self, markets: &BTreeMap<u64, Market>) -> Vec<(String, Share)> {
        self.liquidity
            .iter()
            .filter_map(|(market, shares)| {
                Some((
                    market.to_string(),
                    logic::liquidity(markets.get(market)?, *shares),
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exchange_core::events::{Audience, LevelsChanged, Liquidated, PositionChanged, StopBatch};
    use exchange_core::Q;

    fn market() -> BTreeMap<u64, Market> {
        let m = logic::finish(Market {
            id: 7,
            base: crate::api::Token {
                id: 2,
                symbol: "BTC".to_string(),
                precision: 8,
                ..Default::default()
            },
            quote: crate::api::Token {
                id: 3,
                symbol: "USD".to_string(),
                precision: 4,
                ..Default::default()
            },
            base_lot: 10_000,
            quote_tick: 1,
            x: 200_000_000,
            y: 1_300_000_000,
            lp_supply: 1000,
            lending_quote: 100,
            vault_quote: 200,
            ..Market::default()
        });
        BTreeMap::from([(7, m)])
    }

    /// What the node answers for an account with one bid of 5 lots at
    /// 64,000, one armed sell stop, one loan and some lending.
    fn answer() -> Value {
        serde_json::json!({
            "orders": {"edges": [{"node": {"market": "7", "bid": true, "price": "64000", "generation": "11", "shares": "320000", "debt": "0",
                "levelOutgoing": "640000", "levelShares": "640000", "levelIndex": "0", "active": true}}], "pageInfo": {"hasNextPage": false}},
            "stops": {"edges": [{"node": {"generation": "21", "market": "7", "sellBase": true, "trigger": "60000", "status": "armed",
                "claimableInput": "0", "claimableOutput": "0", "originalInput": "30000"}}], "pageInfo": {"hasNextPage": false}},
            "loans": {"edges": [{"node": {"market": "7", "long": true, "price": "50000", "generation": "31", "units": "3", "collateralUnit": "20000",
                "faceUnit": "50000", "active": true, "claimableSurplus": "0"}}], "pageInfo": {"hasNextPage": false}},
            "lenders": {"edges": [{"node": {"market": "7", "base": false, "shares": "10"}}], "pageInfo": {"hasNextPage": false}},
            "liquidity": {"edges": [], "pageInfo": {"hasNextPage": true}},
        })
    }

    fn position(
        kind: u8,
        side: bool,
        key: u64,
        a: u64,
        b: u128,
        generation: u64,
        gone: bool,
    ) -> Event {
        Event::PositionChanged(PositionChanged {
            who: Audience::default(),
            kind,
            market: 7,
            side,
            key,
            a,
            b_lo: b as u64,
            b_hi: (b >> 64) as u64,
            generation,
            gone,
        })
    }

    fn levels(levels: Vec<Level>) -> Event {
        Event::LevelsChanged(LevelsChanged {
            who: Audience::default(),
            market: 7,
            levels,
        })
    }

    fn level(
        generation: u64,
        price: u64,
        outgoing: u64,
        shares: u64,
        index: u128,
        active: bool,
    ) -> Level {
        Level {
            bid: true,
            price,
            generation,
            outgoing,
            shares,
            index_lo: index as u64,
            index_hi: (index >> 64) as u64,
            active,
        }
    }

    #[test]
    fn the_lists_are_read_once_and_then_follow_the_events() {
        let markets = market();
        let mut own = Own::default();
        own.take(&answer(), 40);
        assert!(own.held && own.whole == [true, true, true, true, false]);
        let orders = own.order_rows(&markets).unwrap();
        assert_eq!(
            (
                orders[0].0.as_str(),
                orders[0].1.remaining.as_str(),
                orders[0].1.proceeds.as_str(),
                orders[0].1.status.as_str()
            ),
            ("7/1/64000", "0.0005 BTC", "", "open")
        );
        // Somebody sells into the level: half of it is filled. The owner is
        // told nothing of its own; the level's figures say what it earned.
        assert!(own.fold(
            &[levels(vec![level(
                11,
                64_000,
                320_000,
                640_000,
                50_000 * Q / 640_000,
                true
            )])],
            41
        ));
        let orders = own.order_rows(&markets).unwrap();
        assert_eq!(
            (
                orders[0].1.remaining.as_str(),
                orders[0].1.proceeds.as_str()
            ),
            ("0.00025 BTC", "0.00025 BTC")
        );
        // A level nobody of ours is at changes nothing of ours.
        assert!(!own.fold(&[levels(vec![level(99, 63_000, 5, 5, 0, true)])], 42));
        // A second order, its row before its level (as the service emits them).
        assert!(own.fold(
            &[
                position(position::ORDER, true, 63_000, 63_000, 0, 12, false),
                levels(vec![level(12, 63_000, 63_000, 63_000, 0, true)])
            ],
            43
        ));
        assert_eq!(own.order_rows(&markets).unwrap().len(), 2);
        // Cancelled: gone by its event.
        assert!(own.fold(
            &[position(position::ORDER, true, 63_000, 0, 0, 12, true)],
            44
        ));
        assert_eq!(own.order_rows(&markets).unwrap().len(), 1);
        assert!(!own.stale);
        // An event of a block the read already had changes nothing.
        own.fold(
            &[position(position::ORDER, true, 64_000, 0, 0, 11, true)],
            40,
        );
        assert_eq!(own.order_rows(&markets).unwrap().len(), 1);
    }

    #[test]
    fn a_stop_takes_its_part_of_its_batch_and_lending_is_the_events_figure() {
        let markets = market();
        let mut own = Own::default();
        own.take(&answer(), 40);
        assert!(own.joins_a_stop(7, true, 60_000) && !own.joins_a_stop(7, false, 60_000));
        assert_eq!(own.stop_rows(&markets)[0].1.status, "armed");
        // Its pool triggered: 30,000 of a batch of 90,000 that sold two thirds.
        let batch = Event::StopBatch(StopBatch {
            who: Audience::default(),
            market: 7,
            generation: 21,
            batch: 5,
            input_total: 90_000,
            output_total: 3_600_000,
            refund_total: 30_000,
        });
        assert!(own.fold(&[batch], 41));
        let stop = &own.stop_rows(&markets)[0].1;
        assert_eq!(
            (
                stop.status.as_str(),
                stop.received.as_str(),
                stop.returned.as_str(),
                stop.remaining.as_str()
            ),
            ("partially_filled", "120 USD", "0.0001 BTC", "")
        );
        assert!(!own.joins_a_stop(7, true, 60_000));
        // Claimed: gone.
        assert!(own.fold(&[position(position::STOP, true, 21, 0, 0, 21, true)], 42));
        assert!(own.stop_rows(&markets).is_empty() && !own.stale);
        // Lending: the shares are the event's; none left is no row.
        assert_eq!(own.lender_rows(&markets)[0].1.worth, "0.002 USD");
        own.fold(&[position(position::LENDER, false, 0, 50, 0, 0, false)], 43);
        assert_eq!(own.lender_rows(&markets)[0].1.worth, "0.01 USD");
        own.fold(
            &[
                position(position::LENDER, false, 0, 0, 0, 0, true),
                position(position::LIQUIDITY, false, 0, 500, 0, 0, false),
            ],
            44,
        );
        assert!(own.lender_rows(&markets).is_empty());
        assert_eq!(
            own.liquidity_rows(&markets)[0].1.worth,
            "1 BTC + 65,000 USD"
        );
        // A loan repaid in part is its event's units; repaid whole, gone.
        own.fold(
            &[position(position::LOAN, true, 50_000, 2, 0, 31, false)],
            45,
        );
        assert_eq!(own.loan_rows(&markets)[0].1.owed, "10 USD");
        assert!(!own.stale);
    }

    #[test]
    fn what_no_event_carries_is_read_again() {
        let mut own = Own::default();
        own.take(&answer(), 40);
        // A new stop: its trigger is not in its event.
        own.fold(
            &[position(position::STOP, false, 22, 700_000, 0, 22, false)],
            41,
        );
        assert!(own.stale);
        own.take(&answer(), 41);
        assert!(!own.stale);
        // A new loan: its cohort's units.
        own.fold(
            &[position(position::LOAN, false, 80_000, 1, 0, 32, false)],
            42,
        );
        assert!(own.stale);
        own.take(&answer(), 42);
        // A liquidation on the side the user has a loan on.
        let liquidated = Event::Liquidated(Liquidated {
            who: Audience::default(),
            market: 7,
            long: true,
            price: 50_000,
            collateral: 1,
            debt: 1,
            surplus: 1,
            units: 1,
            time: 0,
        });
        assert!(own.fold(&[liquidated], 43) && own.stale);
        // An event that came while nothing was held is counted: a read on
        // its way then is asked again.
        let mut own = Own::default();
        own.fold(&[position(position::ORDER, true, 1, 1, 0, 1, false)], 50);
        assert_eq!((own.seen, own.held), (1, false));
    }
}
