//! The events of one action, gathered while it runs and emitted once at
//! its end.
//!
//! Why gathered: an action touches the same things many times (a market
//! order writes its market's reserves at every step and a level at every
//! fill), and a client needs each thing's state AFTER the action, once. So
//! an action emits at most one `marketChanged`, each level it touched once
//! with its final state (`levelsChanged`, at most 36 levels a record), each
//! position row it wrote or erased once (`positionChanged`, to its owner
//! alone), and what it moved in the ledger for the account, net per token
//! (`fundsMoved`, to that account alone). Executions are told one by one,
//! in the order they happened.
//!
//! NOTHING PUBLIC NAMES AN ACCOUNT: who traded, whose order was filled and
//! whose loan was liquidated are in no event that everybody is sent.
//!
//! Every streamed event has its audience as its FIRST ARGUMENT: that
//! argument, not the declaration's `public`, is what makes the node send
//! it (`public` says only who may query the stored copy).
use crate::tables::tables::*;
use exchange_core::events::{position, FundsMove, Level, MAX_LEVELS};
use psibase::{AccountNumber, Audience, ServiceWrapper};
use std::cell::RefCell;
use std::collections::BTreeMap;

enum Execution {
    Traded {
        market: u64,
        sell_base: bool,
        input: u64,
        output: u64,
    },
    Liquidated {
        market: u64,
        long: bool,
        price: u64,
        collateral: u64,
        debt: u64,
        surplus: u64,
        units: u64,
    },
    StopTraded {
        market: u64,
        sell_base: bool,
        input: u64,
        output: u64,
        batch: u64,
        margin_first: bool,
        work_steps: u64,
    },
    StopBatch {
        market: u64,
        generation: u64,
        batch: u64,
        input_total: u64,
        output_total: u64,
        refund_total: u64,
    },
}

struct Position {
    a: u64,
    b: u128,
    generation: u64,
    gone: bool,
}

#[derive(Default)]
struct Outbox {
    /// The block's time in seconds, asked once an action.
    now: Option<u64>,
    created: Option<Market>,
    market: Option<Market>,
    /// Levels by their number: the last state written wins.
    levels: BTreeMap<u64, Pool>,
    executions: Vec<Execution>,
    /// Position rows by (owner, kind, market, side, key): the last state
    /// written wins.
    positions: BTreeMap<(u64, u8, u64, bool, u64), Position>,
    /// What the action did for an account, in the order it did it: the
    /// record (`activity`).
    done: Vec<Done>,
}

struct Done {
    owner: AccountNumber,
    kind: u8,
    market: u64,
    side: bool,
    price: u64,
    amount: u64,
    other: u64,
    key: u64,
}

thread_local! {
    static OUTBOX: RefCell<Outbox> = RefCell::new(Outbox::default());
}

fn block_time() -> u64 {
    psibase::services::transact::Wrapper::call()
        .currentBlock()
        .time
        .floor::<psibase::psio::time::Seconds>()
        .ticks() as u64
}

/// The block's time, in seconds: one call to `transact` an action.
pub fn now() -> u64 {
    if let Some(now) = OUTBOX.with(|o| o.borrow().now) {
        return now;
    }
    let now = block_time();
    OUTBOX.with(|o| o.borrow_mut().now = Some(now));
    now
}

/// The market's row was written.
pub fn market(m: &Market) {
    OUTBOX.with(|o| o.borrow_mut().market = Some(m.clone()));
}

pub fn created(m: &Market) {
    OUTBOX.with(|o| o.borrow_mut().created = Some(m.clone()));
}

/// A level's row was written with a change a reader of the book or a
/// maker at the level can see (its offer, shares, index or activity).
pub fn level(p: &Pool) {
    OUTBOX.with(|o| o.borrow_mut().levels.insert(p.id, p.clone()));
}

fn execution(e: Execution) {
    OUTBOX.with(|o| o.borrow_mut().executions.push(e));
}

pub fn traded(market: u64, sell_base: bool, input: u64, output: u64) {
    execution(Execution::Traded {
        market,
        sell_base,
        input,
        output,
    });
}

#[allow(clippy::too_many_arguments)]
pub fn liquidated(
    market: u64,
    long: bool,
    price: u64,
    collateral: u64,
    debt: u64,
    surplus: u64,
    units: u64,
) {
    execution(Execution::Liquidated {
        market,
        long,
        price,
        collateral,
        debt,
        surplus,
        units,
    });
}

#[allow(clippy::too_many_arguments)]
pub fn stop_traded(
    market: u64,
    sell_base: bool,
    input: u64,
    output: u64,
    batch: u64,
    margin_first: bool,
    work_steps: u64,
) {
    execution(Execution::StopTraded {
        market,
        sell_base,
        input,
        output,
        batch,
        margin_first,
        work_steps,
    });
}

/// A stop generation triggered into a batch: every position of it now
/// claims its part of the batch's totals.
pub fn stop_batch(
    market: u64,
    generation: u64,
    batch: u64,
    input_total: u64,
    output_total: u64,
    refund_total: u64,
) {
    execution(Execution::StopBatch {
        market,
        generation,
        batch,
        input_total,
        output_total,
        refund_total,
    });
}

#[allow(clippy::too_many_arguments)]
fn position(
    owner: AccountNumber,
    kind: u8,
    market: u64,
    side: bool,
    key: u64,
    a: u64,
    b: u128,
    generation: u64,
    gone: bool,
) {
    // (The one permanently locked relay share belongs to no account.)
    if owner.value != 0 {
        OUTBOX.with(|o| {
            o.borrow_mut().positions.insert(
                (owner.value, kind, market, side, key),
                Position {
                    a,
                    b,
                    generation,
                    gone,
                },
            )
        });
    }
}

pub fn order(p: &Maker, gone: bool) {
    position(
        p.owner,
        position::ORDER,
        p.market,
        p.bid,
        p.price,
        p.shares,
        p.debt.get(),
        p.generation,
        gone,
    );
}
pub fn loan(p: &Borrower, gone: bool) {
    position(
        p.owner,
        position::LOAN,
        p.market,
        p.long,
        p.price,
        p.units,
        0,
        p.generation,
        gone,
    );
}
pub fn lender(p: &Lender) {
    position(
        p.owner,
        position::LENDER,
        p.market,
        p.base,
        0,
        p.shares,
        0,
        0,
        p.shares == 0,
    );
}
pub fn liquidity(p: &Liquidity) {
    position(
        p.owner,
        position::LIQUIDITY,
        p.market,
        false,
        0,
        p.shares,
        0,
        0,
        p.shares == 0,
    );
}
pub fn stop(p: &StopPosition, pool: &StopPool, gone: bool) {
    position(
        p.owner,
        position::STOP,
        pool.market,
        pool.sell_base,
        p.generation,
        p.shares,
        0,
        p.generation,
        gone,
    );
}

/// One thing `owner` did, for its record. Nothing is recorded of a step
/// that moved nothing (a market order that executed nothing, proceeds
/// collected where there were none).
#[allow(clippy::too_many_arguments)]
pub fn did(
    owner: AccountNumber,
    kind: u8,
    market: u64,
    side: bool,
    price: u64,
    amount: u64,
    other: u64,
    key: u64,
) {
    use exchange_core::events::activity::*;
    if amount == 0 && other == 0 && matches!(kind, TRADE | ORDER_PROCEEDS) {
        return;
    }
    OUTBOX.with(|o| {
        o.borrow_mut().done.push(Done {
            owner,
            kind,
            market,
            side,
            price,
            amount,
            other,
            key,
        })
    });
}

fn level_of(p: &Pool) -> Level {
    let index = p.index.get();
    Level {
        bid: p.bid,
        price: p.price,
        generation: p.id,
        outgoing: p.outgoing,
        shares: p.shares,
        index_lo: index as u64,
        index_hi: (index >> 64) as u64,
        active: p.active,
    }
}

/// Emits what the action gathered, and forgets it. `moved` is what the
/// action's ledger transfers were (`ledger::settle`).
pub fn flush(moved: crate::ledger::Moved) {
    let out = OUTBOX.with(|o| core::mem::take(&mut *o.borrow_mut()));
    let emit = crate::Wrapper::emit().history();
    let everybody = Audience::public;
    if let Some(m) = &out.created {
        emit.marketCreated(
            everybody(),
            m.id,
            m.base,
            m.quote,
            m.base_lot,
            m.quote_tick,
            m.margin_enabled == Some(true),
        );
    }
    // An owner's rows before the levels they are at: a client that keeps
    // only the levels its user has orders at then keeps these.
    for ((owner, kind, market, side, key), p) in &out.positions {
        emit.positionChanged(
            Audience::of(&[AccountNumber::new(*owner)]),
            *kind,
            *market,
            *side,
            *key,
            p.a,
            p.b as u64,
            (p.b >> 64) as u64,
            p.generation,
            p.gone,
        );
    }
    let mut funds: BTreeMap<u64, Vec<FundsMove>> = BTreeMap::new();
    for (user, token, net) in moved {
        let amount = net.unsigned_abs() as u64;
        funds.entry(user.value).or_default().push(FundsMove {
            token,
            added: if net < 0 { amount } else { 0 },
            taken: if net > 0 { amount } else { 0 },
        });
    }
    for (user, moves) in funds {
        emit.fundsMoved(Audience::of(&[AccountNumber::new(user)]), moves);
    }
    if out.done.is_empty()
        && out.executions.is_empty()
        && out.levels.is_empty()
        && out.market.is_none()
    {
        return;
    }
    let time = out.now.unwrap_or_else(block_time);
    for e in &out.executions {
        match *e {
            Execution::Traded {
                market,
                sell_base,
                input,
                output,
            } => {
                emit.traded(everybody(), market, sell_base, input, output, time);
            }
            Execution::Liquidated {
                market,
                long,
                price,
                collateral,
                debt,
                surplus,
                units,
            } => {
                emit.liquidated(
                    everybody(),
                    market,
                    long,
                    price,
                    collateral,
                    debt,
                    surplus,
                    units,
                    time,
                );
            }
            Execution::StopTraded {
                market,
                sell_base,
                input,
                output,
                batch,
                margin_first,
                work_steps,
            } => {
                emit.stoptraded(
                    everybody(),
                    market,
                    sell_base,
                    input,
                    output,
                    batch,
                    margin_first,
                    work_steps,
                    time,
                );
            }
            Execution::StopBatch {
                market,
                generation,
                batch,
                input_total,
                output_total,
                refund_total,
            } => {
                emit.stopBatch(
                    everybody(),
                    market,
                    generation,
                    batch,
                    input_total,
                    output_total,
                    refund_total,
                );
            }
        }
    }
    // Levels are of one market an action; grouped by market all the same.
    let mut by_market: BTreeMap<u64, Vec<Level>> = BTreeMap::new();
    for p in out.levels.values() {
        by_market.entry(p.market).or_default().push(level_of(p));
    }
    for (market, levels) in by_market {
        for part in levels.chunks(MAX_LEVELS) {
            emit.levelsChanged(everybody(), market, part.to_vec());
        }
    }
    if let Some(m) = &out.market {
        let k = m.k.get();
        emit.marketChanged(
            everybody(),
            m.id,
            m.x,
            m.y,
            k as u64,
            (k >> 64) as u64,
            m.lp_supply,
            m.vault_base,
            m.vault_quote,
            m.debt_base,
            m.debt_quote,
            m.lending_base,
            m.lending_quote,
            m.maturity,
            time,
        );
    }
    // The record last: what the account did, after what it changed.
    for d in &out.done {
        emit.activity(
            Audience::of(&[d.owner]),
            d.owner,
            d.market,
            d.kind,
            d.side,
            d.price,
            d.amount,
            d.other,
            d.key,
            time,
        );
    }
}
