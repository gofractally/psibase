//! The service `ex`, its query service (`ex+1`) and its index (`ex+2`) for
//! tests on the host: the rules are the MODEL's (`ex-model`), the queries
//! are answered in the shapes of `service.schema`, the events are packed as
//! a subscriber is sent them (`actions.md` section 5), and the index is
//! read one block late (`live.md` 2).

use crate::gql::{self, Arg, Field};
use crate::tokens::MockTokens;
use event_wire::Audience;
use ex_model::math::{min_base, Px, ASK, BID};
use ex_model::{Action, Address, Event, Ledger, Model, Outcome, Price};
use psibase::AccountNumber;
use psio::PsszPack;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

pub const SERVICE: &str = "ex";
/// The trades of a market the index keeps: its ring, one row of at most
/// 8,192 bytes (`ex_index::tape::TAPE`; actions.md list (16)).
pub const TAPE_KEPT: usize = 240;
/// Candles and pool points kept per interval.
pub const SERIES_KEPT: usize = 1440;
/// The lines of one account the index keeps (`ex_index::person::LINES`).
pub const LINES_KEPT: usize = 148;
/// `ex::index::LINE_TOOK`, `LINE_PAID`, `LINE_ENTERED`, `LINE_EXITED`.
pub const LINE_TOOK: u8 = 1;
pub const LINE_PAID: u8 = 2;
pub const LINE_ENTERED: u8 = 3;
pub const LINE_EXITED: u8 = 4;
pub const INTERVALS: [(&str, u32); 6] = [
    ("M1", 60),
    ("M5", 300),
    ("M15", 900),
    ("H1", 3600),
    ("H4", 14_400),
    ("D1", 86_400),
];
const DAY: u32 = 86_400;

// The UI events' records, fields in the order of actions.md section 5.
#[derive(PsszPack)]
struct MarketCreated {
    market: u32,
    base: u32,
    quote: u32,
    fee_ppm: u32,
    share_token: u32,
    base_precision: u8,
    side_pool_of: u32,
    quote_precision: u8,
}
#[derive(PsszPack)]
struct PoolChanged {
    market: u32,
    x: u64,
    y: u64,
    t: u64,
    fx: u64,
    fy: u64,
    /// The block's time (contract list 11).
    time: u32,
}
#[derive(PsszPack)]
struct LevelChanged {
    market: u32,
    side: u8,
    m: u16,
    x: i8,
    generation: u32,
    r: u64,
    s: u128,
    acc: u128,
    open: bool,
    due: u64,
    n: u32,
}
#[derive(PsszPack)]
struct Traded {
    market: u32,
    side: u8,
    base: u64,
    quote: u64,
    fee: u64,
    pool_base: u64,
    levels: u32,
    px: PxW,
    time: u32,
    seq: u64,
}
/// List 14: a printed price, 5 bytes.
#[derive(PsszPack)]
struct PxW {
    m: u32,
    x: i8,
}
#[derive(PsszPack)]
struct OrderChanged {
    account: AccountNumber,
    order: u64,
    market: u32,
    side: u8,
    m: u16,
    x: i8,
    generation: u32,
    s: u128,
    acc0: u128,
    kind: u8,
    open: bool,
}
#[derive(PsszPack)]
struct ConfigChanged {
    max_levels: u32,
    min_take: u64,
}

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap_or_else(|_| panic!("{name} is no account name"))
}

/// An event's number, who is sent it (none: everybody), and its data.
fn record(e: &Event) -> (u8, Option<String>, Vec<u8>) {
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
            // Point (e): the two short names are not sent on until the service's event
            // has them.
            ..
        } => (
            0,
            None,
            psio::to_pssz(&MarketCreated {
                market: *market,
                base: *base,
                quote: *quote,
                fee_ppm: *fee_ppm,
                share_token: *share_token,
                base_precision: *base_precision,
                side_pool_of: *side_pool_of,
                quote_precision: *quote_precision,
            }),
        ),
        Event::PoolChanged {
            market,
            x,
            y,
            t,
            fx,
            fy,
            time,
        } => (
            1,
            None,
            psio::to_pssz(&PoolChanged {
                market: *market,
                x: *x,
                y: *y,
                t: *t,
                fx: *fx,
                fy: *fy,
                time: *time,
            }),
        ),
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
        } => (
            2,
            None,
            psio::to_pssz(&LevelChanged {
                market: *market,
                side: *side,
                m: *m,
                x: *x,
                generation: *generation,
                r: *r,
                s: *s,
                acc: *acc,
                open: *open,
                due: *due,
                n: *n,
            }),
        ),
        Event::Traded {
            market,
            side,
            base,
            quote,
            fee,
            pool_base,
            levels,
            px,
            time,
            seq,
        } => (
            3,
            None,
            psio::to_pssz(&Traded {
                market: *market,
                side: *side,
                base: *base,
                quote: *quote,
                fee: *fee,
                pool_base: *pool_base,
                levels: *levels,
                px: PxW { m: px.m, x: px.x },
                time: *time,
                seq: *seq,
            }),
        ),
        Event::OrderChanged {
            account: of,
            order,
            market,
            side,
            m,
            x,
            generation,
            s,
            acc0,
            kind,
            open,
        } => (
            4,
            Some(of.clone()),
            psio::to_pssz(&OrderChanged {
                account: account(of),
                order: *order,
                market: *market,
                side: *side,
                m: *m,
                x: *x,
                generation: *generation,
                s: *s,
                acc0: *acc0,
                kind: *kind,
                open: *open,
            }),
        ),
        // (Number 5 was `balanceChanged`: it is gone and is not used again.)
        Event::ConfigChanged {
            max_levels,
            min_take,
        } => (
            6,
            None,
            psio::to_pssz(&ConfigChanged {
                max_levels: *max_levels,
                min_take: *min_take,
            }),
        ),
    }
}

/// The kind bits the node writes into the top byte of a UI event's type
/// (`psinode-native`, `ui_events`: `UI = 1 << 56`).
const KIND_UI: u8 = 1;

fn audience(of: &Option<String>) -> Audience {
    match of {
        None => Audience::Public,
        Some(name) => Audience::of(&[account(name).value]),
    }
}

/// The whole packed event (audience and body) as the node holds it once
/// its block is the head: packed as the service packs it, with the emitting
/// service and the kind bits written into the body as the node writes
/// them. What a tester's `take_events` gives for the real service, to be
/// compared byte for byte.
pub fn packed(e: &Event) -> Vec<u8> {
    let (index, of, data) = record(e);
    let mut packed = event_wire::pack(&audience(&of), index, &data);
    // (The body is the packing's tail: u16 18, u64 service, u64 type, ...)
    let at = packed.len() - event_wire::unpack(&packed).expect("a packed event").1.len();
    packed[at + 2..at + 10].copy_from_slice(&account(SERVICE).value.to_le_bytes());
    packed[at + 17] = KIND_UI;
    packed
}

/// The body a subscriber is sent for `e` if `reader` may read it.
pub fn body(e: &Event, reader: Option<&str>) -> Option<Vec<u8>> {
    let (_, of, _) = record(e);
    if !audience(&of).includes(reader.map(|r| account(r).value)) {
        return None;
    }
    let packed = packed(e);
    let (_, body) = event_wire::unpack(&packed).expect("a packed event");
    Some(body.to_vec())
}

/// A record of the ring: event 3 without its fee (and without `poolBase`
/// and `levels`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeRow {
    pub seq: u64,
    pub market: u32,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub px: Px,
    pub time: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandleRow {
    pub start: u32,
    pub open: Px,
    pub high: Px,
    pub low: Px,
    pub close: Px,
    pub base: u64,
    pub quote: u64,
    pub trades: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointRow {
    pub start: u32,
    pub base: u64,
    pub quote: u64,
    pub shares: u64,
    pub fee_base: u64,
    pub fee_quote: u64,
}

/// What `ex+2` keeps of one market.
#[derive(Debug, Clone, Default)]
pub struct MarketIndex {
    pub tape: VecDeque<TradeRow>,
    pub candles: BTreeMap<u32, BTreeMap<u32, CandleRow>>,
    pub points: BTreeMap<u32, BTreeMap<u32, PointRow>>,
    /// The price the newest trade reached (list 13).
    pub last: Option<Px>,
}

impl MarketIndex {
    /// A trade, and the fee it took (the fee is in the open points' sums and in no record of the ring).
    fn trade(&mut self, t: TradeRow, fee: u64) {
        self.tape.push_back(t);
        while self.tape.len() > TAPE_KEPT {
            self.tape.pop_front();
        }
        self.last = Some(t.px);
        let p = t.px;
        for (_, interval) in INTERVALS {
            let start = t.time - t.time % interval;
            let series = self.candles.entry(interval).or_default();
            let c = series.entry(start).or_insert(CandleRow {
                start,
                open: p,
                high: p,
                low: p,
                close: p,
                base: 0,
                quote: 0,
                trades: 0,
            });
            c.high = c.high.max(p);
            c.low = c.low.min(p);
            c.close = p;
            c.base += t.base;
            c.quote += t.quote;
            c.trades += 1;
            while series.len() > SERIES_KEPT {
                series.pop_first();
            }
            // The fees of an interval in which the pool did not change are in no point.
            if let Some(point) = self
                .points
                .get_mut(&interval)
                .and_then(|s| s.get_mut(&start))
            {
                match t.side {
                    BID => point.fee_quote += fee,
                    _ => point.fee_base += fee,
                }
            }
        }
    }

    fn pool(&mut self, time: u32, x: u64, y: u64, t: u64, fx: u64, fy: u64) {
        for (_, interval) in INTERVALS {
            let start = time - time % interval;
            let series = self.points.entry(interval).or_default();
            let point = series.entry(start).or_insert(PointRow {
                start,
                ..PointRow::default()
            });
            (point.base, point.quote, point.shares) = (x + fx, y + fy, t);
            while series.len() > SERIES_KEPT {
                series.pop_first();
            }
        }
    }
}

/// A line's kind as `ex+1` answers it (`LineKind`).
fn kind_word(kind: u8) -> &'static str {
    match kind {
        LINE_TOOK => "TOOK",
        LINE_ENTERED => "ENTERED",
        LINE_EXITED => "EXITED",
        _ => "PAID",
    }
}

/// A line of a person's own history as `ex+2` keeps it
/// (`ex_index::person::Line`): they traded as the taker (`LINE_TOOK`: the
/// trade's own figures; `order`: the order the placing left resting, 0:
/// none), or proceeds of their orders were paid to them (`LINE_PAID`:
/// `base`, `quote` paid; `order`: the one order, 0: a `cancelAll`'s sums),
/// or they entered or left a pool (`LINE_ENTERED`, `LINE_EXITED`: `base`,
/// `quote` paid into it for the shares, or out of it for them; nothing
/// else).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRow {
    pub kind: u8,
    pub seq: u64,
    pub time: u32,
    pub market: u32,
    pub side: u8,
    pub px: Px,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: u64,
}

/// What `ex+2` keeps of one account: its newest [`LINES_KEPT`] lines,
/// oldest first, and how many were ever written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonIndex {
    pub written: u64,
    pub lines: VecDeque<LineRow>,
}

/// What ONE action hands the index (`ex::index::Record`): its market, and
/// the SENDER's own line where the action leaves one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    pub market: u32,
    pub line: Option<(String, LineRow)>,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub number: u32,
    pub time: u32,
    pub events: Vec<Event>,
    /// The records its actions handed the index, in order.
    pub handed: Vec<Handed>,
}

/// The mock service. Blocks are opened by the test (`next_block`), actions
/// run in the block that is open, and the index holds every block before
/// the open one: every block that is finished, as a query on a node finds
/// it.
#[derive(Debug, Clone)]
pub struct MockEx {
    pub model: Model,
    pub tokens: MockTokens,
    pub block: u32,
    pub time: u32,
    pub blocks: Vec<Block>,
    pub index: BTreeMap<u32, MarketIndex>,
    /// The people's own lines, by the name they are signed in under.
    pub people: BTreeMap<String, PersonIndex>,
    /// The records of each market the index has taken (`indexed.done`).
    pub done: BTreeMap<u32, u64>,
    /// The last block the index has looked at for records.
    index_block: u32,
    /// THE INDEX STANDS STILL: it takes no record (its writer does not
    /// run), so what `ex` hands over waits. Off again: the next block
    /// takes everything that waited.
    pub index_stopped: bool,
    /// A service the query called refused it (the token service, asked
    /// for a pair's transfers): its words. On a node the whole request
    /// ends there, with no response of the query's: [`MockEx::answered`].
    aborted: Option<String>,
}

fn ratio(p: (u64, u64)) -> Value {
    json!({ "quote": p.0, "base": p.1 })
}

fn price(p: Price) -> Value {
    json!({ "m": p.m, "x": p.x })
}

fn side_word(side: u8) -> &'static str {
    if side == BID {
        "BUY"
    } else {
        "SELL"
    }
}

/// An account as the query service writes one: the text of its NUMBER (the
/// name where the number gives it back, `#...` where the name is hashed).
fn written(name: &str) -> String {
    account(name).to_string()
}

fn address(a: &Address) -> Value {
    json!({ "trustee": written(&a.trustee), "beneficiary": written(&a.beneficiary), "kind": a.kind, "tag": a.tag.to_string() })
}

fn page_size(field: &Field, name: &str, most: usize) -> usize {
    field.number(name).map_or(most, |n| (n as usize).min(most))
}

fn connection(rows: Vec<(String, Value)>, more: bool, after: bool) -> Value {
    json!({
        "pageInfo": { "hasPreviousPage": after, "hasNextPage": more, "startCursor": rows.first().map(|r| r.0.clone()), "endCursor": rows.last().map(|r| r.0.clone()) },
        "edges": rows.into_iter().map(|(cursor, node)| json!({ "cursor": cursor, "node": node })).collect::<Vec<_>>(),
    })
}

fn side_arg(field: &Field) -> Result<u8, String> {
    match field.args.get("side").and_then(Arg::word) {
        Some("BUY") => Ok(BID),
        Some("SELL") => Ok(ASK),
        other => Err(format!("{other:?} is no side")),
    }
}

fn interval_arg(field: &Field) -> Result<u32, String> {
    let word = field
        .args
        .get("interval")
        .and_then(Arg::word)
        .ok_or("interval is missing")?;
    INTERVALS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, seconds)| *seconds)
        .ok_or_else(|| format!("{word} is no interval"))
}

/// How the real query service types an argument: a connection's cursor
/// (`after` of `markets`, `book`, `orders`) is a string, everything else
/// that is a number is a plain literal, a u64 too. The other way round is
/// refused, in the real one's words.
fn typed(field: &Field) -> Result<(), String> {
    for (name, arg) in &field.args {
        let cursor =
            name == "after" && matches!(field.name.as_str(), "markets" | "book" | "orders");
        match arg {
            Arg::Str(_) if !cursor => {
                return Err(format!(
                    "Invalid value for argument \"{name}\", expected type \"Int\""
                ))
            }
            Arg::Int(_) if cursor => {
                return Err(format!(
                    "Invalid value for argument \"{name}\", expected type \"String\""
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

impl MockEx {
    pub fn new(ledger: Ledger) -> MockEx {
        MockEx {
            model: Model::new(ledger),
            tokens: MockTokens::new(),
            block: 0,
            time: 0,
            blocks: Vec::new(),
            index: BTreeMap::new(),
            people: BTreeMap::new(),
            done: BTreeMap::new(),
            index_block: 0,
            index_stopped: false,
            aborted: None,
        }
    }

    /// The next block is open, at `time` (seconds; never earlier than the
    /// last). The index now holds every block before it.
    pub fn next_block(&mut self, time: u32) -> u32 {
        assert!(time >= self.time, "time went back");
        if !self.index_stopped {
            self.index_through(self.block);
        }
        self.block += 1;
        self.time = time;
        self.model.at_block(self.block);
        self.blocks.push(Block {
            number: self.block,
            time,
            events: Vec::new(),
            handed: Vec::new(),
        });
        self.block
    }

    fn index_through(&mut self, block: u32) {
        let from = self.index_block;
        for b in self
            .blocks
            .iter()
            .filter(|b| b.number > from && b.number <= block)
        {
            for e in &b.events {
                match *e {
                    Event::Traded {
                        market,
                        side,
                        base,
                        quote,
                        fee,
                        px,
                        time,
                        seq,
                        ..
                    } => {
                        self.index.entry(market).or_default().trade(
                            TradeRow {
                                seq,
                                market,
                                side,
                                base,
                                quote,
                                px,
                                time,
                            },
                            fee,
                        );
                    }
                    Event::PoolChanged {
                        market,
                        x,
                        y,
                        t,
                        fx,
                        fy,
                        time,
                    } => self
                        .index
                        .entry(market)
                        .or_default()
                        .pool(time, x, y, t, fx, fy),
                    _ => {}
                }
            }
            // Each record is counted, and the sender's own line is added to
            // the sender's lines and to nobody else's.
            for h in &b.handed {
                *self.done.entry(h.market).or_default() += 1;
                if let Some((who, line)) = &h.line {
                    let person = self.people.entry(who.clone()).or_default();
                    person.lines.push_back(*line);
                    person.written += 1;
                    while person.lines.len() > LINES_KEPT {
                        person.lines.pop_front();
                    }
                }
            }
        }
        self.index_block = block.max(from);
    }

    /// The block a read is as of: the open block once something happened
    /// in it, else the one before it.
    pub fn head(&self) -> u32 {
        match self.blocks.last() {
            Some(open) if open.events.is_empty() => self.block - 1,
            _ => self.block,
        }
    }

    /// One action of `sender` in the open block: refused (nothing changed),
    /// or done: its events are the block's, its transfers are in Tokens' log.
    pub fn act(&mut self, sender: &str, action: &Action) -> Result<Outcome, String> {
        assert!(self.block > 0, "no block is open");
        let out = self.model.apply(self.time, sender, action)?;
        for t in &out.transfers {
            self.tokens.record(
                self.time,
                t.token,
                &t.from,
                &t.to,
                t.amount,
                SERVICE,
                &t.memo,
                &ex_model::vector::data(&t.data).to_string(),
            );
        }
        if let Action::TokensTransfer {
            token,
            from,
            to,
            amount,
        } = action
        {
            self.tokens
                .record(self.time, *token, from, to, *amount, sender, "", "");
        }
        let handed = self.handed(sender, action, &out);
        let open = self.blocks.last_mut().expect("an open block");
        open.events.extend(out.events.iter().cloned());
        open.handed.extend(handed);
        Ok(out)
    }

    /// What the action hands the index, as `ex` does (`ex::rules`,
    /// `Act::done`): ONE record where it traded, changed the pool's
    /// figures, or paid the sender proceeds of their orders; none else.
    /// THE SENDER'S LINE: a take, or a placing, that traded (the order it
    /// left resting with it); or the proceeds a claim, a cancel or a
    /// `cancelAll` paid from the level's proceeds row, summed by token
    /// (never what a cancel gives back unfilled); or what an entry paid
    /// into the pool for its shares (a market's creation is its pool's
    /// first entry) and what an exit was paid out of it: nothing of the
    /// trade an entry's conversion made. No fill leaves a line of its
    /// makers.
    fn handed(&self, sender: &str, action: &Action, out: &Outcome) -> Option<Handed> {
        let traded = out.events.iter().find_map(|e| match *e {
            Event::Traded {
                market,
                side,
                base,
                quote,
                fee,
                px,
                time,
                seq,
                ..
            } => Some(LineRow {
                kind: LINE_TOOK,
                seq,
                time,
                market,
                side,
                px,
                base,
                quote,
                fee,
                order: 0,
            }),
            _ => None,
        });
        let pool = out.events.iter().find_map(|e| match e {
            Event::PoolChanged { market, .. } => Some(*market),
            _ => None,
        });
        let line = match action {
            Action::Take { .. } => traded,
            Action::PlaceLimit(_) => traded.map(|line| LineRow {
                order: match &out.result {
                    ex_model::Answer::Place(placed) if placed.rests_at.is_some() => placed.order,
                    _ => 0,
                },
                ..line
            }),
            Action::Cancel { .. } | Action::Claim { .. } | Action::CancelAll { .. } => {
                let proceeds: Vec<&ex_model::Transfer> = out
                    .transfers
                    .iter()
                    .filter(|t| {
                        // (What a sweep moves from that row to the pool is nobody's proceeds.)
                        t.from.kind == ex_model::ledger::kind::PAID
                            && t.to.kind == ex_model::ledger::kind::SPOT
                            && t.to.beneficiary == sender
                            && t.amount != 0
                    })
                    .collect();
                proceeds.first().map(|first| {
                    let market = first.data.mk;
                    let m = &self.model.markets[&market];
                    let of = |token: u32| -> u64 {
                        proceeds
                            .iter()
                            .filter(|t| t.token == token)
                            .map(|t| t.amount)
                            .sum()
                    };
                    LineRow {
                        kind: LINE_PAID,
                        seq: 0,
                        time: self.time,
                        market,
                        side: 0,
                        px: Px { m: 0, x: 0 },
                        base: of(m.base),
                        quote: of(m.quote),
                        fee: 0,
                        order: match action {
                            Action::Cancel { order } | Action::Claim { order } => *order,
                            _ => 0,
                        },
                    }
                })
            }
            Action::CreateMarket {
                base_amount,
                quote_amount,
                ..
            } => {
                pool.map(|market| self.pool_line(LINE_ENTERED, market, *base_amount, *quote_amount))
            }
            Action::EnterPool { market, .. } | Action::EnterInProportion { market, .. } => {
                match &out.result {
                    ex_model::Answer::Enter(e) => {
                        Some(self.pool_line(LINE_ENTERED, *market, e.paid_in.base, e.paid_in.quote))
                    }
                    _ => None,
                }
            }
            Action::ExitPool { market, .. } => {
                // What the pool paid the leaver, of each token.
                let m = &self.model.markets[market];
                let of = |token: u32| -> u64 {
                    out.transfers
                        .iter()
                        .filter(|t| {
                            t.token == token
                                && t.data.w == "exit"
                                && t.to.kind == ex_model::ledger::kind::SPOT
                                && t.to.beneficiary == sender
                        })
                        .map(|t| t.amount)
                        .sum()
                };
                Some(self.pool_line(LINE_EXITED, *market, of(m.base), of(m.quote)))
            }
            _ => None,
        };
        let market = traded
            .map(|t| t.market)
            .or(pool)
            .or(line.map(|l| l.market))?;
        Some(Handed {
            market,
            line: line.map(|l| (sender.to_string(), l)),
        })
    }

    /// The line of a pool entered or left: what was pooled, and nothing else.
    fn pool_line(&self, kind: u8, market: u32, base: u64, quote: u64) -> LineRow {
        LineRow {
            kind,
            seq: 0,
            time: self.time,
            market,
            side: 0,
            px: Px { m: 0, x: 0 },
            base,
            quote,
            fee: 0,
            order: 0,
        }
    }

    /// The person's own `tokens.transfer` with a memo (a deposit, a withdrawal).
    pub fn transfer(
        &mut self,
        sender: &str,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        memo: &str,
    ) -> Result<(), String> {
        self.model.apply(
            self.time,
            sender,
            &Action::TokensTransfer {
                token,
                from: from.clone(),
                to: to.clone(),
                amount,
            },
        )?;
        self.tokens
            .record(self.time, token, from, to, amount, sender, memo, "");
        Ok(())
    }

    /// The events of `block` as `reader` is sent them, in order.
    pub fn events(&self, block: u32, reader: Option<&str>) -> Vec<Vec<u8>> {
        self.blocks
            .iter()
            .filter(|b| b.number == block)
            .flat_map(|b| b.events.iter().filter_map(|e| body(e, reader)))
            .collect()
    }

    /// `me.history`: the person's own lines as the index holds them now,
    /// newest first, each with its number and its market's tokens: those
    /// with a number under `before`, at most `last`.
    fn history(&self, user: &str, last: usize, before: u64) -> Value {
        let Some(person) = self.people.get(user) else {
            return json!([]);
        };
        let lines: Vec<Value> = person
            .lines
            .iter()
            .rev()
            .zip((0..person.written).rev())
            .filter(|(_, n)| *n < before)
            .take(last)
            .map(|(l, n)| {
                let m = &self.model.markets[&l.market];
                json!({
                    "n": n, "kind": kind_word(l.kind), "time": l.time, "market": l.market,
                    "baseToken": m.base, "quoteToken": m.quote, "side": side_word(l.side), "base": l.base, "quote": l.quote,
                    "fee": l.fee, "px": px(l.px), "order": (l.order != 0).then_some(l.order), "seq": l.seq,
                })
            })
            .collect();
        json!(lines)
    }

    fn market(&self, id: u32, index: &BTreeMap<u32, MarketIndex>) -> Option<Value> {
        let m = self.model.markets.get(&id)?;
        let kept = index.get(&id);
        let today = self.time - self.time % DAY;
        let days = kept.and_then(|k| k.candles.get(&DAY));
        let best = |side: u8| {
            self.model
                .best(id, side)
                .map(|(key, _)| Price::from_rank(key.2))
        };
        let minimum = |side: u8| {
            best(side).map(|p| json!(u64::try_from(min_base(p, m.bp)).unwrap_or(u64::MAX)))
        };
        let side_pool_of = [m.base, m.quote]
            .iter()
            .find_map(|t| self.model.share_of(*t));
        Some(json!({
            "id": id,
            "base": m.base,
            "quote": m.quote,
            "basePrecision": m.bp,
            "quotePrecision": m.qp,
            "feePpm": m.fee_ppm,
            "shareToken": m.share_token,
            "sidePoolOf": side_pool_of,
            "pool": {
                "base": m.x, "quote": m.y, "feeBase": m.fx, "feeQuote": m.fy, "shares": m.t,
                "product": m.k.to_string(),
                "perShareBase": ratio((m.x + m.fx, m.t)), "perShareQuote": ratio((m.y + m.fy, m.t)),
            },
            "last": kept.and_then(|k| k.last).map(px),
            "prevClose": days.and_then(|d| d.range(..today).next_back()).map(|(_, c)| px(c.close)),
            "day": days.and_then(|d| d.get(&today)).map(candle),
            "bestBid": best(BID).map(price),
            "bestAsk": best(ASK).map(price),
            "minimumAtBid": minimum(BID),
            "minimumAtAsk": minimum(ASK),
        }))
    }

    fn markets(&self, field: &Field, index: &BTreeMap<u32, MarketIndex>) -> Result<Value, String> {
        let size = page_size(field, "first", 100);
        let after = field.number("after").map(|a| a as u32);
        let mut ids: Vec<u32> = self
            .model
            .markets
            .keys()
            .copied()
            .filter(|id| after.is_none_or(|a| *id > a))
            .take(size + 1)
            .collect();
        let more = ids.len() > size;
        ids.truncate(size);
        Ok(connection(
            ids.into_iter()
                .map(|id| (id.to_string(), self.market(id, index).expect("a market")))
                .collect(),
            more,
            after.is_some(),
        ))
    }

    /// Open generations with something left, best first; the cursor is the rank.
    fn book(&self, field: &Field) -> Result<Value, String> {
        let (market, side) = (field.need("market")? as u32, side_arg(field)?);
        let size = page_size(field, "first", 100);
        let after = field.number("after").map(|a| a as u32);
        let levels = self.model.levels.range((market, side, 0)..=(market, side, u32::MAX)).filter_map(|(key, level)| {
            let g = level.open()?;
            let gen = &level.gens[&g];
            (gen.r > 0).then(|| (key.2, json!({ "side": side_word(side), "price": price(Price::from_rank(key.2)), "generation": g, "remaining": gen.r, "shares": gen.s.to_string(), "acc": gen.acc.to_string() })))
        });
        let mut rows: Vec<(u32, Value)> = match side {
            BID => levels
                .rev()
                .filter(|(rank, _)| after.is_none_or(|a| *rank < a))
                .take(size + 1)
                .collect(),
            _ => levels
                .filter(|(rank, _)| after.is_none_or(|a| *rank > a))
                .take(size + 1)
                .collect(),
        };
        let more = rows.len() > size;
        rows.truncate(size);
        Ok(connection(
            rows.into_iter()
                .map(|(rank, level)| (rank.to_string(), level))
                .collect(),
            more,
            after.is_some(),
        ))
    }

    fn public(&self, field: &Field) -> Result<Value, String> {
        typed(field)?;
        let index = &self.index;
        let market_of = |f: &Field| f.need("market").map(|m| m as u32);
        Ok(match field.name.as_str() {
            "config" => {
                json!({ "gridBits": 10, "maxLevels": self.model.max_levels, "minTake": self.model.min_take, "marginOpen": false })
            }
            // A market's records: handed by `ex` (the chain's own count, the open block's too), and taken
            // by the index (the finished blocks').
            "indexed" => {
                let market = market_of(field)?;
                let handed = self
                    .blocks
                    .iter()
                    .flat_map(|b| &b.handed)
                    .filter(|h| h.market == market)
                    .count();
                json!({ "handed": handed, "done": self.done.get(&market).copied().unwrap_or(0) })
            }
            "market" => self
                .market(field.need("id")? as u32, index)
                .unwrap_or(Value::Null),
            "markets" => self.markets(field, index)?,
            "book" => self.book(field)?,
            "trades" => {
                let size = page_size(field, "last", 100);
                let before = field.number("before").unwrap_or(u64::MAX);
                let rows = index.get(&market_of(field)?).map(|k| {
                    k.tape
                        .iter()
                        .rev()
                        .filter(|t| t.seq < before)
                        .take(size)
                        .map(trade)
                        .collect::<Vec<_>>()
                });
                json!(rows.unwrap_or_default())
            }
            "candles" => {
                let (interval, size) = (interval_arg(field)?, page_size(field, "last", 500));
                let before = field.number("before").map_or(u32::MAX, |b| b as u32);
                let rows = index
                    .get(&market_of(field)?)
                    .and_then(|k| k.candles.get(&interval))
                    .map(|s| {
                        s.range(..before)
                            .rev()
                            .take(size)
                            .map(|(_, c)| candle(c))
                            .collect::<Vec<_>>()
                    });
                json!(rows.unwrap_or_default())
            }
            "poolPoints" => {
                let (interval, size) = (interval_arg(field)?, page_size(field, "last", 500));
                let before = field.number("before").map_or(u32::MAX, |b| b as u32);
                let rows = index.get(&market_of(field)?).and_then(|k| k.points.get(&interval)).map(|s| {
                    s.range(..before).rev().take(size).map(|(_, p)| json!({ "start": p.start, "base": p.base, "quote": p.quote, "shares": p.shares, "feeBase": p.fee_base, "feeQuote": p.fee_quote })).collect::<Vec<_>>()
                });
                json!(rows.unwrap_or_default())
            }
            "ratePoints" => json!([]),
            other => return Err(format!("the mock does not answer public.{other}")),
        })
    }

    fn order(&self, id: u64) -> Value {
        let o = &self.model.orders[&id];
        let (remaining, _) = self.model.order_figures(id).expect("an order");
        // (To collect: what a claim PAYS, as the query service says it. An order alone in its generation is
        // paid all the generation is due, which the figure by its shares may be an atom under.)
        let claimable = self.model.order_pays(id);
        let gen = &self.model.levels[&(o.market, o.side, o.price.rank())].gens[&o.g];
        let kind = ["STANDARD", "POST_ONLY", "LEND"][o.kind as usize];
        json!({
            "id": id, "market": o.market, "side": side_word(o.side), "kind": kind,
            "price": price(o.price), "generation": o.g, "shares": o.s.to_string(), "acc0": o.acc0.to_string(),
            "remaining": remaining, "claimable": claimable.unwrap_or(u64::MAX), "open": gen.open,
        })
    }

    fn me(&mut self, user: &str, field: &Field) -> Result<Value, String> {
        typed(field)?;
        Ok(match field.name.as_str() {
            "orders" => {
                let size = page_size(field, "first", 100);
                let (after, market) = (
                    field.number("after"),
                    field.number("market").map(|m| m as u32),
                );
                let mut ids: Vec<u64> = self
                    .model
                    .orders
                    .iter()
                    .filter(|(id, o)| {
                        o.owner == user
                            && after.is_none_or(|a| **id > a)
                            && market.is_none_or(|m| o.market == m)
                    })
                    .map(|(id, _)| *id)
                    .take(size + 1)
                    .collect();
                let more = ids.len() > size;
                ids.truncate(size);
                connection(
                    ids.into_iter()
                        .map(|id| (id.to_string(), self.order(id)))
                        .collect(),
                    more,
                    after.is_some(),
                )
            }
            "order" => match self
                .model
                .orders
                .get(&field.need("id")?)
                .filter(|o| o.owner == user)
            {
                Some(_) => self.order(field.need("id")?),
                None => Value::Null,
            },
            "transfers" => {
                let limit = field.number("limit").unwrap_or(100) as u32;
                let said = self.tokens.transfers_in(
                    SERVICE,
                    field.number("token").map(|t| t as u32),
                    Some(user),
                    field.number("before").unwrap_or(0),
                    limit,
                );
                // (The token service's refusal ends the request: the call is `ex+1`'s into another service.)
                let page = said.inspect_err(|why| self.aborted = Some(why.clone()))?;
                let rows: Vec<Value> = page
                    .transfers
                    .iter()
                    .map(|r| json!({ "seq": r.seq, "time": r.time(), "tokenId": r.token, "from": address(&r.from), "to": address(&r.to), "amount": r.amount, "flags": r.flags, "by": written(&r.by), "memo": r.memo, "data": r.data }))
                    .collect();
                json!({ "rows": rows, "upTo": page.last, "more": page.more })
            }
            "history" => self.history(
                user,
                page_size(field, "last", 100),
                field.number("before").unwrap_or(u64::MAX),
            ),
            "margin" => json!([]),
            other => return Err(format!("the mock does not answer me.{other}")),
        })
    }

    fn resolve(&mut self, reader: Option<&str>, text: &str) -> Result<Value, String> {
        let mut data = serde_json::Map::new();
        for root in gql::parse(text)? {
            let mut out = serde_json::Map::new();
            match root.name.as_str() {
                "public" => {
                    for field in &root.fields {
                        let whole = self.public(field)?;
                        out.insert(field.key.clone(), gql::select(&whole, &field.fields)?);
                    }
                }
                "me" => {
                    // `user` is an ACCOUNT, read from a spelling or from the `#` text of a number alike.
                    let asked = root
                        .args
                        .get("user")
                        .and_then(Arg::word)
                        .ok_or("me: user is missing")?;
                    let user = AccountNumber::from_exact(asked)
                        .map_err(|_| format!("me: {asked} is no account"))?;
                    // A personal answer is given only when the request's user is `user`: the reader's
                    // NUMBER is the account's. (The model knows the person by the name the reader is
                    // signed in under.)
                    let Some(reader) = reader.filter(|reader| account(reader) == user) else {
                        return Err(format!(
                            "permission denied: this is answered to '{user}' only, signed in to ex"
                        ));
                    };
                    for field in &root.fields {
                        let whole = self.me(reader, field)?;
                        out.insert(field.key.clone(), gql::select(&whole, &field.fields)?);
                    }
                }
                other => return Err(format!("no field {other}")),
            }
            data.insert(root.key.clone(), Value::Object(out));
        }
        Ok(Value::Object(data))
    }

    /// A query of `reader` (none: nobody is signed in), AS A NODE ANSWERS
    /// IT NOW: the status and the body. 200: the GraphQL response's JSON (a
    /// refusal of the query's own is its `errors`). 500: a service the
    /// query called refused, and the node says so in its own form
    /// (doc/consensus/host-api.md, section 16): `cause`, `error` with the
    /// words' bytes, `text`. A host gives a plugin no body of such an
    /// answer: it fails the call.
    pub fn answered(&mut self, reader: Option<&str>, text: &str) -> (u16, String) {
        self.aborted = None;
        let said = self.resolve(reader, text);
        if let Some(why) = self.aborted.take() {
            let bytes: String = why.bytes().map(|b| format!("{b:02x}")).collect();
            return (500, json!({ "cause": "service", "error": { "trxId": "", "bytes": bytes }, "text": why }).to_string());
        }
        match said {
            Ok(data) => (200, json!({ "data": data }).to_string()),
            Err(why) => (
                200,
                json!({ "data": null, "errors": [{ "message": why }] }).to_string(),
            ),
        }
    }

    /// The body alone of [`MockEx::answered`].
    pub fn answer(&mut self, reader: Option<&str>, text: &str) -> String {
        self.answered(reader, text).1
    }
}

fn trade(t: &TradeRow) -> Value {
    json!({ "seq": t.seq, "market": t.market, "side": side_word(t.side), "base": t.base, "quote": t.quote, "px": px(t.px), "time": t.time })
}

/// A printed price: two JSON numbers.
fn px(p: Px) -> Value {
    json!({ "m": p.m, "x": p.x })
}

fn candle(c: &CandleRow) -> Value {
    json!({ "start": c.start, "open": px(c.open), "high": px(c.high), "low": px(c.low), "close": px(c.close), "base": c.base, "quote": c.quote, "trades": c.trades })
}
