//! Following the opened market: one subscription, its events folded into
//! what the plugin holds.
//!
//! The query is the one `open` reads (the market and both sides of its
//! book at one block); the node then sends the exchange's events block by
//! block: everybody's (`marketChanged`, `levelsChanged`, executions) and
//! the signed-in user's own (`positionChanged`, `fundsMoved`). They are
//! unpacked with the records the service packs them with (exchange-core).
//!
//! When the stream ends the state says so (`live` false) and the plugin
//! subscribes again at once: the HOST decides when the node is asked.

use crate::{emit, levels, logic, query, Balance, BookLevel, BookSide, Held, BOOK_ROWS, STATE};
use exchange_core::events::{Event, FundsMoved, Level, MarketChanged};
use psibase_client_plugin::{self as pcp, host, kind, stamp, Batch, Result, Table};

fn current(market: u64, epoch: u64) -> bool {
    STATE.with(|s| {
        let s = s.borrow();
        s.market == market && s.epoch == epoch
    })
}

fn at(block: u32) -> Option<stamp::Stamp> {
    Some(stamp::Stamp {
        number: block,
        id: String::new(),
    })
}

/// The exchange's account as a number is not known to this crate (it has
/// no chain types): an event's body is taken for the exchange's when the
/// subscription is the exchange's, which is the only one this plugin has.
fn unpack(body: &[u8]) -> Option<Event> {
    let service = u64::from_le_bytes(body.get(2..10)?.try_into().ok()?);
    Event::from_body(service, body)
}

async fn market_changed(e: &MarketChanged, block: u32) -> Result<()> {
    let table = Table::<Held>::new();
    let Some(held) = table.get(&e.market).await? else {
        return Ok(());
    };
    if held.stamp.as_ref().is_some_and(|s| s.number > block) {
        return Ok(());
    }
    let k = e.k_lo as u128 | ((e.k_hi as u128) << 64);
    let (spread, spread_percent) = (
        held.market.spread.clone(),
        held.market.spread_percent.clone(),
    );
    let mut market = logic::finish(api_market(&held, e, k, block));
    logic::set_spread(&mut market, spread, spread_percent);
    table
        .put(&Held {
            market,
            stamp: at(block),
        })
        .await?;
    Ok(())
}

fn api_market(held: &Held, e: &MarketChanged, k: u128, block: u32) -> crate::api::Market {
    crate::api::Market {
        x: e.x,
        y: e.y,
        k: k.to_string(),
        lp_supply: e.lp_supply,
        vault_base: e.vault_base,
        vault_quote: e.vault_quote,
        debt_base: e.debt_base,
        debt_quote: e.debt_quote,
        lending_base: e.lending_base,
        lending_quote: e.lending_quote,
        maturity: e.maturity,
        block,
        ..held.market.clone()
    }
}

/// The levels an action touched, into the side of the book that is held:
/// a level that still offers something takes its place by price, one that
/// does not leaves. A level past what was read of a side that has more is
/// not held and stays so.
pub fn merge(rows: &mut Vec<logic::RawLevel>, bid: bool, more: bool, changed: &[Level]) -> bool {
    let mut any = false;
    for level in changed.iter().filter(|l| l.bid == bid) {
        let offers = level.active && level.outgoing > 0;
        match (rows.iter().position(|r| r.price == level.price), offers) {
            (Some(i), true) => {
                any |= rows[i].outgoing != level.outgoing || !rows[i].active;
                rows[i].outgoing = level.outgoing;
                rows[i].active = true;
            }
            (Some(i), false) => {
                rows.remove(i);
                any = true;
            }
            (None, true) => {
                // Best first: a bid's higher price, an ask's lower.
                let better = |held: u64| {
                    if bid {
                        level.price > held
                    } else {
                        level.price < held
                    }
                };
                let place = rows
                    .iter()
                    .position(|r| better(r.price))
                    .unwrap_or(rows.len());
                if place == rows.len() && more {
                    continue;
                }
                rows.insert(
                    place,
                    logic::RawLevel {
                        price: level.price,
                        outgoing: level.outgoing,
                        active: true,
                    },
                );
                any = true;
            }
            (None, false) => {}
        }
    }
    any
}

async fn levels_changed(market: u64, changed: &[Level], block: u32) -> Result<bool> {
    let mut any = false;
    for bid in [true, false] {
        let Some(side) = Table::<BookSide>::new().get(&(bid as u8)).await? else {
            continue;
        };
        if side.market != market || side.stamp.as_ref().is_some_and(|s| s.number > block) {
            continue;
        }
        let mut rows = levels(bid).await?;
        if !merge(&mut rows, bid, side.more, changed) {
            continue;
        }
        let mut batch = Batch::new();
        for at in rows.len() as u32..side.rows {
            batch = batch.erase::<BookLevel>(&(bid as u8, at));
        }
        for (i, row) in rows.iter().enumerate() {
            batch = batch.put(&BookLevel {
                bid,
                at: i as u32,
                price: row.price,
                outgoing: row.outgoing,
                active: row.active,
            });
        }
        batch = batch.put(&BookSide {
            rows: rows.len() as u32,
            stamp: at(block),
            ..side
        });
        batch.commit().await?;
        any = true;
    }
    if any {
        // The spread is of the best of each side as they now are.
        if let Some(held) = Table::<Held>::new().get(&market).await? {
            let best = |rows: Vec<logic::RawLevel>| {
                rows.into_iter()
                    .find(|l| l.active && l.outgoing > 0)
                    .map(|l| l.price)
            };
            let mut details = held.market.clone();
            let (spread, percent) = logic::spread(
                best(levels(true).await?),
                best(levels(false).await?),
                &details,
            );
            logic::set_spread(&mut details, spread, percent);
            Table::<Held>::new()
                .put(&Held {
                    market: details,
                    stamp: held.stamp,
                })
                .await?;
        }
    }
    Ok(any)
}

async fn funds_moved(e: &FundsMoved, block: u32) -> Result<Vec<u32>> {
    let mut changed = Vec::new();
    let table = Table::<Balance>::new();
    for m in &e.moves {
        // Only what was read is kept; what was not is read when asked for.
        let Some(known) = table.get(&m.token).await? else {
            continue;
        };
        if known.block >= block {
            continue;
        }
        let held = known.held.saturating_add(m.added).saturating_sub(m.taken);
        // (What the exchange paid in opened the trading balance, if
        // there was none.)
        let opened = known.opened || m.added > 0;
        table
            .put(&Balance {
                held,
                block,
                opened,
                ..known
            })
            .await?;
        changed.push(m.token);
    }
    Ok(changed)
}

/// One block's events, folded in; what to tell the views.
async fn apply(market: u64, block: u32, bodies: &[Vec<u8>]) -> Result<()> {
    let (mut market_moved, mut book_moved, mut executed) = (false, false, false);
    let mut funds = Vec::new();
    let events: Vec<Event> = bodies.iter().filter_map(|body| unpack(body)).collect();
    // What is the user's own, kept from these events (`own`).
    let positions = crate::own::OWN.with(|o| o.borrow_mut().fold(&events, block));
    for event in events {
        match &event {
            Event::MarketChanged(e) => {
                market_changed(e, block).await?;
                market_moved |= e.market == market;
            }
            Event::LevelsChanged(e) if e.market == market => {
                book_moved |= levels_changed(market, &e.levels, block).await?
            }
            Event::Traded(e) => executed |= e.market == market,
            Event::Liquidated(e) => executed |= e.market == market,
            Event::StopTraded(e) => executed |= e.market == market,
            Event::FundsMoved(e) => funds.extend(funds_moved(e, block).await?),
            // The user's own record (it is sent to nobody else): the new
            // row of their history, whole. (Its number among the stored
            // events is not in what is streamed: it has no cursor, and
            // needs none, being newer than every row that was read.)
            Event::Activity(e) => {
                let details = crate::market_of(e.market).await?;
                let raw = logic::RawActivity {
                    id: String::new(),
                    kind: e.kind,
                    side: e.side,
                    price: e.price,
                    amount: e.amount,
                    other: e.other,
                    item: e.item,
                    time: e.time,
                    block,
                };
                emit().history_added(logic::history_row(&details, &raw));
            }
            _ => {}
        }
    }
    if market_moved || book_moved || executed || positions || !funds.is_empty() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.floor = s.floor.max(block);
            if market_moved || book_moved {
                s.block = block;
            }
        });
    }
    if market_moved {
        emit().market_changed(market);
    }
    if book_moved {
        emit().book_changed(market);
        // (The spread is the market's to say.)
        emit().market_changed(market);
    }
    if executed {
        emit().executed(market);
    }
    if positions {
        emit().positions_changed();
    }
    for token in funds {
        emit().funds_changed(token);
    }
    Ok(())
}

/// One subscription, from its answer to its end: why it ended.
async fn follow(market: u64, epoch: u64) -> Result<String> {
    let mut updates = host::subscribe(query::open(market, BOOK_ROWS));
    while let Some(update) = updates.next().await {
        if !current(market, epoch) {
            return Ok(String::new());
        }
        let update = match update {
            Ok(update) => update,
            Err(error) => return Ok(error.kind().to_string()),
        };
        // Every block is told, with or without events of it: what is
        // held is as of this one.
        crate::heard(update.block, true);
        match &update.answer {
            Some(answer) => {
                let text = std::str::from_utf8(answer)
                    .map_err(|_| pcp::Error::new("the exchange's answer is not text"))?;
                let data = query::data(text).map_err(|e| pcp::Error::of(kind::REFUSED, e))?;
                let (_, taken) = crate::take_open(market, &data, &at(update.block)).await?;
                STATE.with(|s| s.borrow_mut().live = true);
                emit().market_changed(market);
                if taken {
                    emit().book_changed(market);
                }
            }
            None => apply(market, update.block, &update.events).await?,
        }
    }
    Ok("ended".to_string())
}

/// Keeps the opened market followed for as long as it is the one open.
pub async fn keep_following(market: u64, epoch: u64) -> Result<()> {
    while current(market, epoch) {
        let ended = follow(market, epoch).await;
        if !current(market, epoch) {
            break;
        }
        STATE.with(|s| s.borrow_mut().live = false);
        // Events were missed from here on: what was kept from them is
        // read again when asked for.
        crate::own::OWN.with(|o| o.borrow_mut().held = false);
        emit().market_changed(market);
        match ended {
            // A guest's subscription is not sent by the host: public reads
            // still work, and nothing is followed.
            Ok(reason) if reason == kind::NOT_SIGNED_IN => break,
            Ok(_) => {}
            Err(error) => pcp::log(&format!("the exchange's subscription: {error}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(bid: bool, price: u64, outgoing: u64, active: bool) -> Level {
        Level {
            bid,
            price,
            generation: price,
            outgoing,
            shares: outgoing,
            index_lo: 0,
            index_hi: 0,
            active,
        }
    }

    fn held(prices: &[(u64, u64)]) -> Vec<logic::RawLevel> {
        prices
            .iter()
            .map(|(price, outgoing)| logic::RawLevel {
                price: *price,
                outgoing: *outgoing,
                active: true,
            })
            .collect()
    }

    fn prices(rows: &[logic::RawLevel]) -> Vec<(u64, u64)> {
        rows.iter().map(|r| (r.price, r.outgoing)).collect()
    }

    #[test]
    fn a_changed_level_takes_its_place_by_price_and_an_emptied_one_leaves() {
        // Bids, the best (highest) first.
        let mut bids = held(&[(90, 500), (88, 300)]);
        let changed = [
            level(true, 90, 200, true),
            level(true, 89, 700, true),
            level(true, 88, 0, false),
            level(false, 95, 10, true),
        ];
        assert!(merge(&mut bids, true, false, &changed));
        assert_eq!(prices(&bids), [(90, 200), (89, 700)]);
        // Asks, the best (lowest) first; the other side's levels are not theirs.
        let mut asks = held(&[(101, 5)]);
        assert!(merge(
            &mut asks,
            false,
            false,
            &[level(false, 100, 9, true), level(true, 99, 1, true)]
        ));
        assert_eq!(prices(&asks), [(100, 9), (101, 5)]);
        // Nothing of this side changed: nothing to write.
        assert!(!merge(
            &mut asks,
            false,
            false,
            &[level(false, 100, 9, true), level(false, 77, 0, false)]
        ));
    }

    #[test]
    fn a_level_past_what_was_read_of_a_longer_side_is_not_held() {
        let mut bids = held(&[(90, 500), (88, 300)]);
        // The side has more rows at the node below 88: a new level at 80
        // is among them, not among what is held.
        assert!(!merge(&mut bids, true, true, &[level(true, 80, 100, true)]));
        assert_eq!(prices(&bids), [(90, 500), (88, 300)]);
        // With the whole side held it is the new last row.
        assert!(merge(&mut bids, true, false, &[level(true, 80, 100, true)]));
        assert_eq!(prices(&bids), [(90, 500), (88, 300), (80, 100)]);
        // Inside what is held it is taken either way.
        assert!(merge(&mut bids, true, true, &[level(true, 89, 1, true)]));
        assert_eq!(prices(&bids)[1], (89, 1));
    }
}
