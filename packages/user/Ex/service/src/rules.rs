//! THE RULES of `ex`, stage 1 (`actions.md`), over a [`World`]: the
//! service's rows, the token service, the clock and the sender. On the
//! chain the world is `chain::OnChain`; the query service runs the same
//! rules over a copy to say what an action would do.
//!
//! A rule answers `Err(text)` with the refusal's exact text; the service
//! aborts with it, so whatever the rule had already written is undone.
//!
//! CUSTODY (`tokens-contract.md` A): every amount is in a row of the token
//! service. [`debit_spot`] is the ONE function that takes from a person's
//! spot row (rule S1).
//!
//! STAGE 2 (`actions-2.md`), what this file gains for it:
//! - C1, the clock step, is ONE function, [`Act::clock_step`], and it is
//!   the first thing [`Act::new`] does once the market is known. The
//!   actions C1's own list leaves out make their `Act` with [`Act::quiet`].
//! - The market's `MarginParams` are read once an action, there.
//! - [`debit_margin`] is the ONE function that takes from a margin row
//!   (rule S2, the wall I10).
//! - 9b, the band, bounds every pool leg ([`Act::band`]).
//! - 18, the exit queue, is in [`queue`]. Its slice is a step of C1
//!   (18s) and of `enterPool` (4n); behind the bit QUEUE `exitPool` joins
//!   the queue in place of rule 5.
//! - 2e, lend orders, is in [`lend`]: what stage 1's own code does for
//!   it is to take a generation in hand before it changes it
//!   ([`Act::lend_at`]), to ask K2 before a level leg, and to send an
//!   order of kind LEND through 6L and 7L.
//! Stage 2's own actions are in [`two`].

pub mod debt;
pub mod lend;
pub mod queue;
pub mod trial;
pub mod two;

use crate::math::{self, Band, Bound, Price, Ratio, ASK, BID};
use crate::params::part;
use crate::tables::*;
use crate::MarginParams;
use core::cmp::Ordering;
use psibase::services::tokens::{Address, Kind, Tag};
use psibase::AccountNumber;

pub type R<T> = Result<T, &'static str>;

pub const OVERFLOW: &str = "overflow";
pub const NO_FUNDS: &str = "insufficient funds";
pub const TOO_SMALL: &str = "order too small";
pub const CROSS: &str = "would cross";
pub const NOTHING: &str = "nothing done";
pub const NO_MARKET: &str = "no market";
pub const NOT_ITS_TOKEN: &str = "not this market's token";
/// Rule 4c: the other token's amount is over the sender's bound.
pub const TOO_MUCH: &str = "too much";
/// Rule 4c's own promise: its entry would have traded.
pub const LEG: &str = "fault: leg";
pub const MARGIN: &str = "margin not open";
pub const BORROWING: &str = "borrowing not open";
/// A closed part other than MARGIN, BORROW and LEND (`actions-2.md` section 4).
pub const NOT_OPEN: &str = "not open";
/// The POOL row does not hold a payment that is the action's purpose:
/// a `claim` of a lend order with nothing else to do (rule 8), `claimExit`
/// (18b), `claimDue` (rule 24), a margin take's borrow (9m step 3).
pub const LENT_OUT: &str = "pool is lent out";

/// The kinds of `ex`'s rows in the token service, and their terms.
pub const KIND_SPOT: u8 = 16;
pub const KIND_MARGIN: u8 = 17;
pub const KIND_POOL: u8 = 18;
pub const KIND_LEVEL: u8 = 19;
/// QUEUE(M), of a market's share token (rule 18, I5').
pub const KIND_QUEUE: u8 = 21;
pub const KIND_PAID: u8 = 22;
pub const TERMS_SPOT: u8 = 0x23;
/// D14: only the trustee withdraws, anybody deposits, the row is kept at zero.
pub const TERMS_MARGIN: u8 = 0x25;
pub const TERMS_POOL: u8 = 0x21;
pub const TERMS_LEVEL: u8 = 0x01;
pub const TERMS_PAID: u8 = 0x21;
pub const TERMS_QUEUE: u8 = 0x21;
/// The issuer's own balance states no terms.
pub const TERMS_OWN: u8 = 0;

pub fn spot(ex: AccountNumber, a: AccountNumber) -> Address {
    Address {
        trustee: ex,
        beneficiary: a,
        kind: Kind(KIND_SPOT),
        tag: Tag(0),
    }
}
/// MARGIN(a, M): a person's margin account of a market, a row per token of the pair.
pub fn margin_row(ex: AccountNumber, a: AccountNumber, market: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: a,
        kind: Kind(KIND_MARGIN),
        tag: Tag(market as u64),
    }
}
pub fn pool_row(ex: AccountNumber, market: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: ex,
        kind: Kind(KIND_POOL),
        tag: Tag(market as u64),
    }
}
pub fn level_row(ex: AccountNumber, market: u32, side: u8, rank: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: ex,
        kind: Kind(KIND_LEVEL),
        tag: Tag((market as u64) << 32 | (side as u64) << 24 | rank as u64),
    }
}
pub fn paid_row(ex: AccountNumber, market: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: ex,
        kind: Kind(KIND_PAID),
        tag: Tag(market as u64),
    }
}
/// QUEUE(M): the shares waiting to leave a market's pool, and those a
/// slice retired that are not yet burnt.
pub fn queue_row(ex: AccountNumber, market: u32) -> Address {
    Address {
        trustee: ex,
        beneficiary: ex,
        kind: Kind(KIND_QUEUE),
        tag: Tag(market as u64),
    }
}

/// What a row of the token service holds, as `ex` reads it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Look {
    pub amount: u64,
    pub exists: bool,
    pub frozen: bool,
}

/// A token, as far as `createMarket` asks.
#[derive(Clone, Copy, Debug)]
pub struct TokenInfo {
    pub precision: u8,
    pub listable: bool,
}

/// The `data` of one of `ex`'s transfers (`tokens-contract.md` M). The
/// world packs it as pjson; absent members are not written.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Leg {
    pub w: &'static str,
    pub mk: u32,
    pub s: Option<u8>,
    pub p: Option<Price>,
    pub o: Option<u64>,
    pub bq: Option<(u64, u64)>,
    pub f: Option<u64>,
    /// THE TRADE the transfer is a part of (actions.md list (17)): the
    /// `seq` the action's `traded` carries. None: no part of a trade.
    pub t: Option<u64>,
}

impl Leg {
    /// The memo: a label for people.
    pub fn memo(&self) -> &'static str {
        match self.w {
            "place" => "Order placed",
            "fill" => "Order filled",
            "pay" => "Payment for a trade",
            "claim" => "Proceeds of an order",
            "cancel" => "Order cancelled",
            "enter" => "Pool entry",
            "exit" => "Pool exit",
            "dust" => "Rounding to the pool",
            "move" => "Margin transfer",
            "borrow" => "Margin borrow",
            "repay" => "Margin repayment",
            "cover" => "Margin cover",
            "reward" => "Cover reward",
            "interest" => "Lending interest",
            "due" => "Owed by the pool",
            _ => "",
        }
    }
}

/// The UI events (`actions.md` section 5).
#[derive(Clone, Debug)]
pub enum Event {
    /// The market, and the market whose share token is its base or its
    /// quote (base first; 0: none).
    MarketCreated(MarketRow, u32),
    /// With the block's time (list 11).
    PoolChanged(PoolRow, u32),
    LevelChanged(GenRow),
    Traded {
        market: u32,
        side: u8,
        base: u64,
        quote: u64,
        fee: u64,
        pool_base: u64,
        levels: u32,
        px: crate::Px,
        time: u32,
        seq: u64,
    },
    /// `open`: false when the order is gone.
    OrderChanged(OrderRow, bool),
    ConfigChanged(u32),
    // Stage 2 (`actions-2.md` section 5).
    /// 8: a market's clock step advanced its clock.
    ClockChanged(ClockRow),
    /// 10, to the account only: its position as the action left it (all zero: no row).
    PositionChanged(PositionRow),
    /// 16: a market's parameters (market 0: the defaults).
    ParamsChanged(u32, MarginParams),
    /// 17.
    OpenChanged {
        open: u32,
        built: u32,
        borrow_since: u32,
    },
    /// 12: a generation of a market's exit queue as the action left it
    /// (`acc`: base, quote), with the market's `retired` and `paid_at`.
    QueueChanged {
        market: u32,
        g: u32,
        qr: u64,
        qs: u128,
        acc: [psio::pssz::Uint256; 2],
        retired: u64,
        paid_at: u32,
        open: bool,
    },
    /// 14, to the account only: its request to leave (all zero but the
    /// generation: gone).
    ExitChanged(ExitRow),
    /// 7: what is owed of a token (its id) as the action left it, with
    /// the weakest position's collateral and debt shares, and the time.
    DebtChanged(DebtRow, u32, (u64, u128), u32),
    /// 13: a cover step.
    Covered {
        market: u32,
        token: u32,
        sold: u64,
        raised: u64,
        penalty: u64,
        time: u32,
    },
    /// 18, to the sender only: `action` 1 `toSpot`, 2 `withdrawMargin`
    /// (`token`, `amount`); 3 `cancel`, 4 `cancelAll`, 5 `endNotice` of
    /// the lend order `order`.
    CoversFirst {
        account: AccountNumber,
        market: u32,
        action: u8,
        token: u32,
        amount: u64,
        order: u64,
    },
    /// 9: the lend figures of a generation as the action left them (one
    /// that went: `sl` and `sn` 0).
    LendChanged(LendGenRow),
    /// 11, to the account only: the lend figures of one of its orders.
    LendOrderChanged(AccountNumber, LendOrderRow),
    /// 19.
    CoverShort {
        market: u32,
        token: u32,
        short: u64,
        time: u32,
    },
}

pub trait World {
    fn ex(&self) -> AccountNumber;
    fn sender(&self) -> AccountNumber;
    fn now(&self) -> u32;

    fn config(&mut self) -> ConfigRow;
    fn put_config(&mut self, c: &ConfigRow);
    fn market(&mut self, id: u32) -> Option<MarketRow>;
    fn put_market(&mut self, m: &MarketRow);
    fn market_of_pair(&mut self, lo: u32, hi: u32, fee_ppm: u32) -> bool;
    fn pool(&mut self, id: u32) -> Option<PoolRow>;
    fn put_pool(&mut self, p: &PoolRow);
    /// Whether `ex` has accepted the token.
    fn accepted(&mut self, token: u32) -> bool;
    fn set_accepted(&mut self, token: u32, share_of: u32);
    /// The market a token is the share token of; 0: none.
    fn share_of(&mut self, token: u32) -> u32;
    /// The next trade's `seq`: block number << 32 | its number in the block.
    fn next_seq(&mut self) -> u64;

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow>;
    fn put_head(&mut self, h: &LevelRow);
    fn del_head(&mut self, market: u32, side: u8, rank: u32);
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow>;
    fn put_gen(&mut self, g: &GenRow);
    fn del_gen(&mut self, g: &GenRow);
    /// The book: the levels whose open generation has shares.
    fn book_add(&mut self, market: u32, side: u8, rank: u32);
    fn book_del(&mut self, market: u32, side: u8, rank: u32);
    /// The best level of a side: the highest bid, the lowest ask.
    fn best(&mut self, market: u32, side: u8) -> Option<u32>;
    /// The best level of a side that is WORSE than `rank` (a bid under it,
    /// an ask over it). Only a trial asks: it reads past a level it has
    /// itself taken away ([`trial::Trial`]).
    fn best_beyond(&mut self, market: u32, side: u8, rank: u32) -> Option<u32>;

    fn order(&mut self, id: u64) -> Option<OrderRow>;
    fn put_order(&mut self, o: &OrderRow);
    fn del_order(&mut self, o: &OrderRow);
    /// An account's orders of a market, lowest id first.
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow>;

    // Stage 2.
    /// The parts that are open and the defaults; before rule 20 or 21
    /// wrote it: nothing open, `MarginParams::DEFAULTS`.
    fn config2(&mut self) -> Config2Row;
    fn put_config2(&mut self, c: &Config2Row);
    /// None: a market made before stage 2 that has had no clock step yet.
    fn params(&mut self, market: u32) -> Option<MarginParams>;
    fn put_params(&mut self, market: u32, p: &MarginParams);
    fn clock(&mut self, market: u32) -> Option<ClockRow>;
    fn put_clock(&mut self, c: &ClockRow);
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow>;
    fn put_position(&mut self, p: &PositionRow);
    fn del_position(&mut self, account: AccountNumber, market: u32);
    /// THE WEAKEST INDEX: among the positions of a market that owe the
    /// token at place `t`, weakest first (the collateral a debt share,
    /// then the account number), the one after `skip` others. `skip = 0`:
    /// `weakest(t)`. One read of the index; kept by `put_position`.
    fn weak(&mut self, market: u32, t: u8, skip: u32) -> Option<PositionRow>;
    /// What is owed of the token at place `t` of a market.
    fn debt(&mut self, market: u32, t: u8) -> Option<DebtRow>;
    fn put_debt(&mut self, d: &DebtRow);
    /// 2e: the lend figures of a generation of a level.
    fn lend_gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<LendGenRow>;
    fn put_lend_gen(&mut self, l: &LendGenRow);
    fn del_lend_gen(&mut self, l: &LendGenRow);
    /// THE LEND INDEX: the generations of a side with `SL > 0` whose rank
    /// is within `lo..=hi`, at most `limit` of them, from the BEST price
    /// (the highest bid, the lowest ask) when `best_first`, else from the
    /// worst. One range read of the index, never more than `limit` rows.
    fn lend_levels(
        &mut self,
        market: u32,
        side: u8,
        lo: u32,
        hi: u32,
        best_first: bool,
        limit: u32,
    ) -> Vec<LendGenRow>;
    /// 2e: the lend figures of an order of kind LEND.
    fn lend_order(&mut self, id: u64) -> Option<LendOrderRow>;
    fn put_lend_order(&mut self, o: &LendOrderRow);
    fn del_lend_order(&mut self, o: &LendOrderRow);
    /// The exit queue of a market; None: nobody ever asked to leave it.
    fn queue(&mut self, market: u32) -> Option<QueueRow>;
    fn put_queue(&mut self, q: &QueueRow);
    fn qgen(&mut self, market: u32, g: u32) -> Option<QGenRow>;
    fn put_qgen(&mut self, g: &QGenRow);
    fn del_qgen(&mut self, g: &QGenRow);
    /// The highest number of a generation of the market that has a row.
    fn newest_qgen(&mut self, market: u32) -> Option<u32>;
    fn exit(&mut self, account: AccountNumber, market: u32) -> Option<ExitRow>;
    fn put_exit(&mut self, e: &ExitRow);
    fn del_exit(&mut self, e: &ExitRow);

    // The token service, asked as `ex`.
    fn token(&mut self, id: u32) -> Option<TokenInfo>;
    fn accept(&mut self, token: u32);
    fn look(&mut self, token: u32, at: &Address) -> Look;
    fn transfer(
        &mut self,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        terms: u8,
        leg: &Leg,
    );
    fn open_row(&mut self, token: u32, at: &Address, terms: u8);
    fn new_share_token(&mut self, precision: u8) -> u32;
    fn mint(&mut self, token: u32, amount: u64);
    fn burn(&mut self, token: u32, amount: u64);

    fn emit(&mut self, e: Event);
    /// Hands a record to the index service `ex+2`.
    fn index(&mut self, r: crate::index::Record);
}

/// The record of a pool as an action left it, for the index service.
fn pool_record(p: &PoolRow, time: u32) -> crate::index::Record {
    crate::index::Record {
        kind: crate::index::POOL,
        px: crate::Px::default(),
        market: p.id,
        side: 0,
        traded_base: 0,
        traded_quote: 0,
        fee: 0,
        seq: 0,
        base: p.x.saturating_add(p.fx),
        quote: p.y.saturating_add(p.fy),
        shares: p.t,
        time,
    }
}

fn add(a: u64, b: u64) -> R<u64> {
    a.checked_add(b).ok_or(OVERFLOW)
}

fn amount(v: u128) -> R<u64> {
    math::narrow(v).ok_or(OVERFLOW)
}

/// One transfer by `ex`. A transfer of nothing is not made.
fn send<W: World>(
    w: &mut W,
    token: u32,
    from: &Address,
    to: &Address,
    amount: u64,
    terms: u8,
    leg: &Leg,
) {
    if amount != 0 {
        w.transfer(token, from, to, amount, terms, leg);
    }
}

/// RULE S1, THE ONE DEBIT OF A SPOT ROW. `ex` takes funds out of
/// SPOT(owner) only inside an action whose sender is `owner`. No other
/// function of this build names a spot row as `from`.
fn debit_spot<W: World>(
    w: &mut W,
    owner: AccountNumber,
    token: u32,
    to: &Address,
    amount: u64,
    terms: u8,
    leg: &Leg,
) -> R<()> {
    if w.sender() != owner {
        return Err("fault: spot");
    }
    let from = spot(w.ex(), owner);
    send(w, token, &from, to, amount, terms, leg);
    Ok(())
}

/// RULE S2, THE ONE DEBIT OF A MARGIN ROW (I10, the wall). `ex` takes
/// funds out of MARGIN(owner, market) only inside an action whose sender
/// is `owner`. No other function of this build names a margin row as
/// `from`. The text's other case is HERE and nowhere else: `covered`,
/// the position whose cover step (K3 to K5, or the M1 and M2 before it)
/// the action is making.
#[allow(clippy::too_many_arguments)]
fn debit_margin<W: World>(
    w: &mut W,
    owner: AccountNumber,
    market: u32,
    token: u32,
    to: &Address,
    amount: u64,
    terms: u8,
    leg: &Leg,
    covered: Option<AccountNumber>,
) -> R<()> {
    if w.sender() != owner && covered != Some(owner) {
        return Err("fault: margin");
    }
    let from = margin_row(w.ex(), owner, market);
    send(w, token, &from, to, amount, terms, leg);
    Ok(())
}

/// E6: everything `ex` pays a person goes to that person's spot row.
fn pay_person<W: World>(
    w: &mut W,
    token: u32,
    from: &Address,
    person: AccountNumber,
    amount: u64,
    leg: &Leg,
) {
    let to = spot(w.ex(), person);
    send(w, token, from, &to, amount, TERMS_SPOT, leg);
}

/// E2: what the action takes from SPOT(sender) of a token must be there.
fn need<W: World>(w: &mut W, token: u32, amount: u64) -> R<()> {
    if amount == 0 {
        return Ok(());
    }
    let at = spot(w.ex(), w.sender());
    if w.look(token, &at).amount < amount {
        return Err(NO_FUNDS);
    }
    Ok(())
}

fn accept_once<W: World>(w: &mut W, token: u32, share_of: u32) {
    if !w.accepted(token) {
        w.accept(token);
        w.set_accepted(token, share_of);
    }
}

/// Rule 0.
pub fn open<W: World>(w: &mut W, token: u32) -> R<()> {
    if w.token(token).is_none() {
        return Err("no token");
    }
    accept_once(w, token, 0);
    let at = spot(w.ex(), w.sender());
    let row = w.look(token, &at);
    if !row.exists {
        w.open_row(token, &at, TERMS_SPOT);
    }
    // (Nothing is said: the row and what it holds are the token service's to tell.)
    Ok(())
}

/// Rule 11.
pub fn set_max_levels<W: World>(w: &mut W, n: u32) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    if n == 0 || n > math::MAX_MAX_LEVELS {
        return Err("bad number");
    }
    let mut c = w.config();
    c.max_levels = n;
    w.put_config(&c);
    w.emit(Event::ConfigChanged(n));
    Ok(())
}

/// Rule 3.
pub fn create_market<W: World>(
    w: &mut W,
    base: u32,
    quote: u32,
    base_amount: u64,
    quote_amount: u64,
    fee_ppm: u32,
) -> R<u32> {
    if base == quote {
        return Err("same token");
    }
    let tb = w.token(base).ok_or("no token")?;
    let tq = w.token(quote).ok_or("no token")?;
    if !tb.listable || !tq.listable {
        return Err("token not listable");
    }
    let (ex, sender) = (w.ex(), w.sender());
    let mine = spot(ex, sender);
    let (has_base, has_quote) = (w.look(base, &mine), w.look(quote, &mine));
    if has_base.frozen || has_quote.frozen {
        return Err("token frozen");
    }
    if fee_ppm > math::MAX_FEE_PPM {
        return Err("bad fee");
    }
    if w.market_of_pair(base.min(quote), base.max(quote), fee_ppm) {
        return Err("market exists");
    }
    let bp = tb.precision;
    if base_amount < math::minx(bp) || quote_amount < math::MINY {
        return Err("pool too small");
    }
    if has_base.amount < base_amount || has_quote.amount < quote_amount {
        return Err(NO_FUNDS);
    }
    // The market one of whose shares this market trades (base first).
    let side_pool = match w.share_of(base) {
        0 => w.share_of(quote),
        market => market,
    };
    accept_once(w, base, 0);
    accept_once(w, quote, 0);
    let mut c = w.config();
    let id = c.next_market;
    c.next_market += 1;
    w.put_config(&c);
    let leg = Leg {
        w: "enter",
        mk: id,
        bq: Some((base_amount, quote_amount)),
        ..Default::default()
    };
    let to = pool_row(ex, id);
    debit_spot(w, sender, base, &to, base_amount, TERMS_POOL, &leg)?;
    debit_spot(w, sender, quote, &to, quote_amount, TERMS_POOL, &leg)?;
    let share_token = w.new_share_token(bp);
    accept_once(w, share_token, id);
    let shares = base_amount;
    w.mint(share_token, shares);
    pay_person(w, share_token, &Address::own(ex), sender, shares, &leg);
    let m = MarketRow {
        id,
        base,
        quote,
        bp,
        fee_ppm,
        share_token,
        lo: base.min(quote),
        hi: base.max(quote),
    };
    let p = PoolRow {
        id,
        x: base_amount,
        y: quote_amount,
        fx: 0,
        fy: 0,
        t: shares,
        unclaimed_base: 0,
        unclaimed_quote: 0,
        next_g: 0,
        handed: 1,
    };
    w.put_market(&m);
    w.put_pool(&p);
    w.emit(Event::MarketCreated(m, side_pool));
    let now = w.now();
    // Rule 3 (stage 2): the market starts with the defaults, and
    // `createMarket` is its clock step of this block: the average starts
    // at the pool's price (C2). Events 16 and 8 after 0.
    let params = w.config2().defaults;
    let clock = ClockRow {
        market: id,
        time: now,
        slow: math::slow_at(p.x, p.y),
        cover_turn: debt::FIRST_TURN,
    };
    w.put_params(id, &params);
    w.put_clock(&clock);
    // Nothing is owed: the rate starts at its initial value, stepped now (C3).
    for t in 0..2 {
        w.put_debt(&DebtRow {
            rate: params.rateInitialPpm,
            stepped: now,
            ..debt::no_debt(id, t)
        });
    }
    w.emit(Event::ParamsChanged(id, params));
    w.emit(Event::ClockChanged(clock));
    w.index(pool_record(&p, now));
    w.emit(Event::PoolChanged(p, now));
    Ok(id)
}

/// What the legs of a take did.
#[derive(Default, Debug)]
pub struct Legs {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    /// The base and the quote of the pool legs.
    pub pool_base: u64,
    pub pool_quote: u64,
    /// What the levels are paid, all together (into PAID).
    pub level_pay: u64,
    /// Each level's delivery to the taker, in leg order: (rank, amount).
    pub fills: Vec<(u32, u64)>,
    pub levels: u32,
    pub passed: u32,
    pub left: u64,
    /// The level of the final fill; none when the pool made it (list 13).
    pub last_level: Option<Price>,
    /// 9b: the pool leg last worked out was cut short by the band.
    pub band_cut: bool,
    /// K1a: after the covers that come before the first leg somebody was
    /// still outside, so the legs ended before their first; or K2: a
    /// level leg would have taken what the weakest position needs
    /// (`stopped` 2).
    pub held: bool,
    /// The cover steps made before the first leg (K1 and K1b; not the
    /// clock's).
    pub covers: u32,
}

/// What `cancelAll` did (rule 7b): how many orders it cancelled, and
/// whether an order of the sender's in the market lies beyond the last one
/// it judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CancelAllOut {
    pub cancelled: u32,
    pub more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TakeOut {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub levels: u32,
    // Stage 2 (rule 9). The first three are 0 in a build without debt.
    pub borrowed: u64,
    pub repaid: u64,
    pub covers: u32,
    /// Why the take ended with base left: 0 it did not, or its limit
    /// ended it; 1 the level limit; 2 the covers come first (K1a; K2
    /// with lend orders, 2e); 3 the band; 4 (`payBack` only) the
    /// sender's own break-even.
    pub stopped: u8,
}

/// A POSITION's figures (`actions-2.md` section 2), base then quote:
/// what `ex` has counted of the two margin rows, the debt shares, the
/// account's lendable orders, and what the pool owes the account (`due`,
/// rule 24: neither collateral nor set against a debt). All zero: no row;
/// so a row that holds nothing but a due figure stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Position {
    pub held: [u64; 2],
    pub ds: [u128; 2],
    pub lend_orders: u16,
    pub due: [u64; 2],
}

impl Position {
    fn of(row: Option<PositionRow>) -> Position {
        row.map_or(Position::default(), |r| Position {
            held: [r.held_base, r.held_quote],
            ds: [r.ds_base, r.ds_quote],
            lend_orders: r.lend_orders,
            due: [r.due_base, r.due_quote],
        })
    }
    fn row(&self, account: AccountNumber, market: u32) -> PositionRow {
        PositionRow {
            account,
            market,
            held_base: self.held[0],
            held_quote: self.held[1],
            ds_base: self.ds[0],
            ds_quote: self.ds[1],
            lend_orders: self.lend_orders,
            due_base: self.due[0],
            due_quote: self.due[1],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PlaceOut {
    pub order: u64,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub rests_at: Option<Price>,
    pub rested: u64,
    pub returned: u64,
    pub levels: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EnterOut {
    pub shares: u64,
    pub sold: (u64, u64),
    pub bought: (u64, u64),
    pub fee: u64,
    pub paid_in: (u64, u64),
    pub returned: (u64, u64),
    pub levels: u32,
    /// False: the level limit or a level stopped the conversion.
    pub whole: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct OrderIn {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: Ratio,
    pub kind: u8,
}

/// A resting order that has passed every check and is not yet written.
struct Rest {
    side: u8,
    price: Price,
    offered: u64,
    base: u64,
    stale: Option<GenRow>,
    gen: GenRow,
    shares: u128,
}

/// What is left of an order in its generation and what it can claim
/// now: (remaining, claimable). Also what the queries answer.
pub fn order_figures(o: &OrderRow, g: &GenRow) -> R<(u64, u64)> {
    let left = if g.open {
        math::remaining(o.s, g.r, g.s)
    } else {
        math::remaining(o.s, g.r0, g.s).min(g.r)
    };
    let earned = math::earned(o.s, g.acc, o.acc0).ok_or(OVERFLOW)?;
    let claimable = earned - o.taken;
    if claimable > g.due {
        // A level never draws on another's proceeds (D 1.4).
        return Err("fault: due");
    }
    Ok((left, claimable))
}

/// ONE ACTION ON ONE MARKET: the market's rows in hand, written once when
/// the action is done, with its events and the PAID check.
pub struct Act<'a, W: World> {
    pub w: &'a mut W,
    ex: AccountNumber,
    sender: AccountNumber,
    now: u32,
    pub m: MarketRow,
    pub p: PoolRow,
    before: PoolRow,
    max_levels: u32,
    paid_touched: bool,
    /// `levelChanged`: one per generation, its final figures.
    levels: Vec<GenRow>,
    /// `orderChanged` of the sender's own orders, and the action's one
    /// `traded`, sent after the levels (section 5: 0, 1, 2, 4, 3, 5, 6).
    orders: Vec<(OrderRow, bool)>,
    tape: Option<Event>,
    /// The seq of the action's trade, once it is known to trade ([`Act::trade`]).
    seq: Option<u64>,
    /// Without funds, PAID check or transfers: the query's "what would it do".
    pub dry: bool,

    // STAGE 2. What the clock step read, once ([`Act::clock_step`]). An
    // action made with [`Act::quiet`] has read none of it: nothing is open
    // for it and it makes no pool leg.
    /// The parts that are open (rule 20).
    pub open: u32,
    /// The market's parameters (P).
    pub params: MarginParams,
    /// The market's clock after this action's clock step.
    pub clock: ClockRow,
    /// The clock step advanced the clock in this action: event 8.
    stepped: bool,
    /// The market's parameters were written in this action: event 16.
    params_said: bool,
    /// 9m: THE ACTION IS IN MARGIN MODE. What it pays comes from the
    /// sender's margin account of this market and what it is paid goes
    /// into it; it names no spot row (I10).
    margin: bool,
    /// THE POSITIONS THE ACTION READ, each with what was stored when it
    /// first read it and what it is now. A change is WRITTEN AT ONCE
    /// ([`Act::put_pos`]): the weakest index is read from the rows.
    positions: Vec<(AccountNumber, Position, Position)>,
    /// Rule 23: event 10 is sent whether the position changed or not.
    said: bool,
    /// The exit queue's rows the action read, and as it leaves them ([`queue`]).
    q: queue::Held,

    // THE DEBT ([`debt`]). What is owed of base and of quote: as the
    // action found the rows, and as it leaves them (written when it is
    // done, and before a trial).
    debt0: [DebtRow; 2],
    pub debt: [DebtRow; 2],
    /// The rows are in the table.
    debt_stored: bool,
    /// Event 7's weakest positions as the action found them.
    weak0: [(u64, u128); 2],
    /// The cover steps' events, 13 and its 3, in the order made.
    cover_events: Vec<Event>,
    /// The positions covered, in the order covered (event 10's order).
    covered: Vec<AccountNumber>,
    /// Event 19: the token (its place) of a position K1 could not cover
    /// in full, and what the sale of its collateral would leave unpaid.
    shorts: Vec<(usize, u64)>,
    /// Event 18: what the sender asked to take out and was not moved.
    waits: Vec<Event>,
    /// THE ACTION'S COVER STEPS so far, the clock's and its own: at most
    /// `covers_per_action` (K1, K1b, K1c share the one count).
    k1_covers: u32,
    /// K1 has run before this action's first leg.
    k1_done: bool,
    /// K1a: after K1 somebody is still outside: the legs end before their first.
    hold: bool,
    /// S2: the position whose cover step (or whose M1 before it) the
    /// action is making: its margin rows may be debited.
    covering: Option<AccountNumber>,
    /// A TRIAL of the action's own legs (K1b, K3): no covers come before them.
    trial: bool,
    /// What K1b tries: the action itself.
    tried: Option<debt::Tried>,

    // LEND ORDERS ([`lend`]).
    /// The generations and the orders of kind LEND the action touched, as
    /// it found them; W as last read; K2's reading of the weakest.
    lend: lend::Held,
    /// The rows of what is owed are read ([`Act::read_debt`]). A quiet
    /// action reads them only when it meets a generation that has lend
    /// figures ([`Act::need_debt`]).
    debt_read: bool,
    /// A TRIAL'S COVER STEP: the lend rows stay as the step left them (a
    /// step is no action: the action that follows it ends them).
    keep_lend: bool,
    /// RULE 4c's ENTRY ([`Act::enter_with_no_leg`]): rule 4's entry of two
    /// amounts in proportion makes NOTHING of a conversion's covers. The
    /// action's K1 was made before its figure was read; the entry has no
    /// leg, so K1b has nothing to cover ahead of, K2 nothing to read, and
    /// K1a nothing to end. (It spares their reads; what the entry does is
    /// the same with them, since no leg follows: the fault list's
    /// `EQUIVALENT`, EP7a.)
    alone: bool,
}

impl<'a, W: World> Act<'a, W> {
    /// An action that names a market: `no market`, then C1 FIRST.
    pub fn new(w: &'a mut W, market: u32) -> R<Act<'a, W>> {
        let mut act = Act::quiet(w, market)?;
        act.clock_step()?;
        Ok(act)
    }

    /// The actions C1's own list leaves out (`cancel`, `claim` and
    /// `cancelAll` of orders that are not lendable): no clock step, and
    /// nothing of stage 2 is read.
    pub fn quiet(w: &'a mut W, market: u32) -> R<Act<'a, W>> {
        let m = w.market(market).ok_or(NO_MARKET)?;
        let p = w.pool(market).ok_or(NO_MARKET)?;
        let max_levels = w.config().max_levels;
        Ok(Act {
            ex: w.ex(),
            sender: w.sender(),
            now: w.now(),
            w,
            m,
            before: p.clone(),
            p,
            max_levels,
            paid_touched: false,
            levels: Vec::new(),
            orders: Vec::new(),
            tape: None,
            seq: None,
            dry: false,
            open: 0,
            params: MarginParams::DEFAULTS,
            clock: ClockRow {
                market,
                time: 0,
                slow: 0,
                cover_turn: debt::FIRST_TURN,
            },
            stepped: false,
            params_said: false,
            margin: false,
            positions: Vec::new(),
            said: false,
            q: queue::Held::default(),
            debt0: [debt::no_debt(market, 0), debt::no_debt(market, 1)],
            debt: [debt::no_debt(market, 0), debt::no_debt(market, 1)],
            debt_stored: true,
            weak0: [(0, 0); 2],
            cover_events: Vec::new(),
            covered: Vec::new(),
            shorts: Vec::new(),
            waits: Vec::new(),
            k1_covers: 0,
            k1_done: false,
            hold: false,
            covering: None,
            trial: false,
            tried: None,
            lend: lend::Held::default(),
            debt_read: false,
            keep_lend: false,
            alone: false,
        })
    }

    /// C1, THE CLOCK STEP, AND THE ONE PLACE IT IS. Once per market and
    /// block time, before anything else of an action that names the
    /// market; a second action at that time finds `now = clock.time` and
    /// does nothing. It is the only place the block's time decides
    /// anything, and it sends no transfer. It runs whatever parts are
    /// open (rule 20's bits gate actions and bounds, not the clock).
    ///
    /// It is also where an action reads the parts that are open, the
    /// market's parameters and its clock: once.
    fn clock_step(&mut self) -> R<()> {
        let id = self.id();
        let config = self.w.config2();
        self.open = config.open;
        self.params = match self.w.params(id) {
            Some(p) => p,
            None => {
                // A market made before stage 2: it gets the defaults as
                // they stand at its first clock step (event 16).
                self.w.put_params(id, &config.defaults);
                self.params_said = true;
                config.defaults
            }
        };
        let (x, y, now) = (self.p.x, self.p.y, self.now);
        self.read_debt();
        let dt = match self.w.clock(id) {
            Some(c) if now <= c.time => {
                self.clock = c;
                return Ok(());
            }
            Some(c) => {
                // C2: the average moves toward the pool's price as the
                // block found it: what the last action of an earlier
                // block left.
                let dt = now - c.time;
                self.clock = ClockRow {
                    market: id,
                    time: now,
                    slow: math::slow_after(c.slow, x, y, self.params.slowWindow, dt),
                    cover_turn: c.cover_turn,
                };
                dt
            }
            // A market made before stage 2: its clock starts here, at the
            // pool's price, as a new market's does at `createMarket`.
            None => {
                self.clock = ClockRow {
                    market: id,
                    time: now,
                    slow: math::slow_at(x, y),
                    cover_turn: debt::FIRST_TURN,
                };
                0
            }
        };
        // For each token C4, then C3.
        let due = self.charge(dt, config.borrow_since);
        self.w.put_clock(&self.clock);
        self.stepped = true;
        // C5: the exit queue's slice of this clock step (18s). Figures
        // only; the average above was taken from the pool before it.
        let paid = self.slice(None)?;
        // C6: who earns.
        self.c6();
        // K1c: K1 follows the interest in every clock step in which
        // interest was DUE, whatever the action, AND EVERY CLOCK STEP WHOSE
        // SLICE PAID (19 Dec, ruling C, K1c (b): a slice thins the pool and
        // may leave the weakest outside its line with no interest due);
        // once, if both happened. Its steps count toward the action's
        // `covers_per_action`, and it covers the weakest whoever owns it:
        // the sender's own position like any other.
        if due || paid > 0 {
            self.k1_steps(false)?;
        }
        Ok(())
    }

    /// 9b: what bounds a pool leg beside rule 9's own bounds, read from
    /// the pool as it stands before the leg. While the part BAND is
    /// closed, or `speed_ppm` is 0: nothing.
    fn band(&self) -> Band {
        // 9b's second bound holds whatever is open: a pool leg never pays
        // out what the pool has lent (I8), NOR WHAT THE POOL COULD NOT SELL
        // TO COVER IT (19 Dec, the ruling on the stream's finding, shape
        // (a)): a pool leg of a take, of a conversion and of `payBack`'s
        // sale that pays out token `t` ends where `R[t] - floor[t] =
        // SD[t]`. All of `SD[t]`, not the part `debt_limit_ppm`. Nothing
        // lent of `t`: the floor's own rule. (A cover step's sale asks no
        // band: its pool leg lowers `R[t]` and `SD[t]` together.)
        let above = |t: usize| {
            let lent = self.debt[t].sd;
            if lent == 0 {
                0
            } else {
                lent.saturating_add(crate::debt::floor_of(self.m.bp, t))
            }
        };
        let lent = (above(0), above(1));
        if self.open & part::BAND == 0 || self.params.speedPpm == 0 {
            return Band::NONE.lent(lent);
        }
        Band::of(self.p.x, self.p.y, self.clock.slow, self.params.speedPpm).lent(lent)
    }

    /// Rule 21 for this market, after its clock step ran with the old values.
    fn set_params(&mut self, params: MarginParams) {
        self.params = params;
        self.w.put_params(self.m.id, &params);
        self.params_said = true;
    }

    /// WHAT THE ACTION TAKES FROM ITS SENDER: from the spot row (S1), or
    /// in margin mode from the margin account of this market (S2).
    fn debit(&mut self, token: u32, to: &Address, amount: u64, terms: u8, leg: &Leg) -> R<()> {
        if self.margin {
            debit_margin(
                self.w,
                self.sender,
                self.m.id,
                token,
                to,
                amount,
                terms,
                leg,
                None,
            )
        } else {
            debit_spot(self.w, self.sender, token, to, amount, terms, leg)
        }
    }

    /// WHAT THE ACTION PAYS ITS SENDER: into the spot row (E6), or in
    /// margin mode into the margin account of this market (9m).
    fn deliver(&mut self, token: u32, from: &Address, amount: u64, leg: &Leg) {
        if self.margin {
            let to = margin_row(self.ex, self.sender, self.m.id);
            send(self.w, token, from, &to, amount, TERMS_MARGIN, leg);
        } else {
            pay_person(self.w, token, from, self.sender, amount, leg);
        }
    }

    fn id(&self) -> u32 {
        self.m.id
    }

    /// The token a side offers, and the token its proceeds are in.
    fn offered(&self, side: u8) -> u32 {
        if side == BID {
            self.m.quote
        } else {
            self.m.base
        }
    }
    fn proceeds(&self, side: u8) -> u32 {
        if side == BID {
            self.m.base
        } else {
            self.m.quote
        }
    }
    fn fee(&self, a: u64) -> u64 {
        math::fee(a, self.m.fee_ppm)
    }
    fn level(&self, side: u8, rank: u32) -> Address {
        level_row(self.ex, self.id(), side, rank)
    }
    fn pool_at(&self) -> Address {
        pool_row(self.ex, self.id())
    }
    fn paid_at(&self) -> Address {
        paid_row(self.ex, self.id())
    }

    fn note(&mut self, g: &GenRow) {
        // W reads the levels: it is read again when it is next asked.
        self.lend.stale();
        match self
            .levels
            .iter_mut()
            .find(|l| l.side == g.side && l.rank == g.rank && l.g == g.g)
        {
            Some(l) => *l = g.clone(),
            None => self.levels.push(g.clone()),
        }
    }

    fn unclaimed(&mut self, side: u8) -> &mut u64 {
        if side == BID {
            &mut self.p.unclaimed_base
        } else {
            &mut self.p.unclaimed_quote
        }
    }
    fn pot(&mut self, token: u32) -> &mut u64 {
        if token == self.m.base {
            &mut self.p.fx
        } else {
            &mut self.p.fy
        }
    }

    /// E5: the last order of a generation went. What is left of its `R`
    /// and of its `due` goes to the pool's fee pot, and its row is removed.
    fn sweep(&mut self, g: &GenRow) -> R<()> {
        let leg = Leg {
            w: "dust",
            mk: self.id(),
            ..Default::default()
        };
        let to = self.pool_at();
        if g.r != 0 {
            let token = self.offered(g.side);
            let from = self.level(g.side, g.rank);
            send(self.w, token, &from, &to, g.r, TERMS_POOL, &leg);
            let pot = self.pot(token);
            *pot = add(*pot, g.r)?;
        }
        if g.due != 0 {
            let token = self.proceeds(g.side);
            let from = self.paid_at();
            send(self.w, token, &from, &to, g.due, TERMS_POOL, &leg);
            let pot = self.pot(token);
            *pot = add(*pot, g.due)?;
            *self.unclaimed(g.side) -= g.due;
            self.paid_touched = true;
        }
        self.w.del_gen(g);
        // A swept generation always says so (list 13): R 0, S 0, closed.
        self.note(&GenRow {
            open: false,
            r: 0,
            r0: 0,
            s: 0,
            ..g.clone()
        });
        Ok(())
    }

    /// Takes a level's open generation out of the book as it is: it is
    /// closed, frozen (TS A5) and kept while an order of it exists.
    fn close(&mut self, mut g: GenRow) -> R<()> {
        self.lend_at(&g);
        g.open = false;
        g.r0 = g.r;
        self.w.book_del(g.market, g.side, g.rank);
        self.w.del_head(g.market, g.side, g.rank);
        self.note(&g);
        if g.n == 0 {
            self.sweep(&g)
        } else {
            self.w.put_gen(&g);
            Ok(())
        }
    }

    /// A generation after an order of it went (cancel, claim): written,
    /// closed or swept.
    fn settle(&mut self, g: GenRow) -> R<()> {
        if g.open && g.n == 0 {
            // E5 (list 12): the last order left an OPEN generation. It is
            // off the book, what is left of its R and its due goes to the
            // pot, its row is removed, and the next order at the level
            // starts a new generation. One event: R = 0, S = 0, closed.
            self.w.book_del(g.market, g.side, g.rank);
            self.w.del_head(g.market, g.side, g.rank);
            self.sweep(&g)
        } else if g.open {
            self.note(&g);
            self.w.put_gen(&g);
            Ok(())
        } else if g.n == 0 {
            self.sweep(&g)
        } else {
            // A closed generation an order left: its frozen figures again.
            self.note(&g);
            self.w.put_gen(&g);
            Ok(())
        }
    }

    fn gen_of(&mut self, o: &OrderRow) -> R<GenRow> {
        self.w
            .gen(o.market, o.side, o.rank, o.g)
            .ok_or("fault: generation")
    }

    /// What a LIVE order has left in its generation and has earned and
    /// not been paid: (remaining, claimable).
    fn figures(o: &OrderRow, g: &GenRow) -> R<(u64, u64)> {
        order_figures(o, g)
    }

    /// `offered` of a side's own asset and `proceeds` of the other, as
    /// (base, quote).
    fn as_pair(&self, side: u8, offered: u64, proceeds: u64) -> (u64, u64) {
        if side == BID {
            (proceeds, offered)
        } else {
            (offered, proceeds)
        }
    }

    /// The action is done: the pool's row and `poolChanged` if it
    /// changed, the levels' events, and E4. With stage 2's events in the
    /// fixed order (`actions-2.md` section 5): 16, 8, 12, then 1, 7, 2,
    /// 9, 13 with its 3, 19, 4, 11, the action's 3, then 10, 14, 18.
    pub fn done(mut self) -> R<()> {
        if self.params_said {
            self.w.emit(Event::ParamsChanged(self.m.id, self.params));
        }
        if self.stepped {
            self.w.emit(Event::ClockChanged(self.clock.clone()));
        }
        // The exit queue's rows, and 12 for each generation that changed;
        // 14, the sender's own request, goes after 10.
        let exit_said = self.queue_done();
        let mut pool_changed = false;
        // A record goes to the index service when the action traded or
        // changed the pool's figures: counted in the row before it is written.
        if !self.dry
            && (self.tape.is_some()
                || (self.p.x, self.p.y, self.p.t, self.p.fx, self.p.fy)
                    != (
                        self.before.x,
                        self.before.y,
                        self.before.t,
                        self.before.fx,
                        self.before.fy,
                    ))
        {
            self.p.handed += 1;
        }
        if self.p != self.before {
            self.w.put_pool(&self.p);
            if (self.p.x, self.p.y, self.p.t, self.p.fx, self.p.fy)
                != (
                    self.before.x,
                    self.before.y,
                    self.before.t,
                    self.before.fx,
                    self.before.fy,
                )
            {
                pool_changed = true;
                let now = self.w.now();
                self.w.emit(Event::PoolChanged(self.p.clone(), now));
            }
        }
        // 2e: the lend rows as the action leaves them, and `LIN`.
        if !self.keep_lend {
            self.lend_done()?;
        }
        // 7: the debt rows, and each token whose figures or whose weakest
        // position changed.
        self.debt_done();
        for g in core::mem::take(&mut self.levels) {
            self.w.emit(Event::LevelChanged(g));
        }
        // 9, after the levels.
        for e in core::mem::take(&mut self.lend.said9) {
            self.w.emit(e);
        }
        // 13 with its 3, each cover step in the order made; then 19.
        for e in core::mem::take(&mut self.cover_events) {
            self.w.emit(e);
        }
        for (t, short) in core::mem::take(&mut self.shorts) {
            let token = [self.m.base, self.m.quote][t];
            self.w.emit(Event::CoverShort {
                market: self.m.id,
                token,
                short,
                time: self.now,
            });
        }
        for (o, open) in core::mem::take(&mut self.orders) {
            self.w.emit(Event::OrderChanged(o, open));
        }
        // 11, after the orders.
        for e in core::mem::take(&mut self.lend.said11) {
            self.w.emit(e);
        }
        if let Some(Event::Traded {
            market,
            side,
            base,
            quote,
            fee,
            pool_base,
            levels,
            px,
            time,
            ..
        }) = self.tape.take()
        {
            let seq = self.trade();
            self.w.emit(Event::Traded {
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
            });
            // One record for the index service: the trade, and the pool as
            // the action left it.
            if !self.dry {
                let r = crate::index::Record {
                    kind: crate::index::TRADED,
                    px,
                    side,
                    traded_base: base,
                    traded_quote: quote,
                    fee,
                    seq,
                    ..pool_record(&self.p, time)
                };
                self.w.index(r);
            }
        } else if pool_changed && !self.dry {
            let r = pool_record(&self.p, self.w.now());
            self.w.index(r);
        }
        // 10 (the rows are written already): the covered positions in the
        // order covered, then every other that changed in the order of
        // the account numbers, the sender's own last. Said to its account
        // when it changed, was covered, or (the sender's) was asked for.
        let (sender, market, said) = (self.sender, self.m.id, self.said);
        let covered = core::mem::take(&mut self.covered);
        let mut read = core::mem::take(&mut self.positions);
        let place = |a: &AccountNumber| covered.iter().position(|c| c == a).unwrap_or(usize::MAX);
        read.sort_by_key(|(a, _, _)| (place(a), *a == sender, a.value));
        for (account, stored, now) in read {
            if now != stored || covered.contains(&account) || (said && account == sender) {
                self.w
                    .emit(Event::PositionChanged(now.row(account, market)));
            }
        }
        if let Some(e) = exit_said {
            self.w.emit(e);
        }
        // 18, last: what the sender asked to take out and was not moved.
        for e in core::mem::take(&mut self.waits) {
            self.w.emit(e);
        }
        if self.paid_touched && !self.dry {
            // E4: PAID holds exactly what is unclaimed, or the action is refused.
            let at = self.paid_at();
            if self.w.look(self.m.base, &at).amount != self.p.unclaimed_base
                || self.w.look(self.m.quote, &at).amount != self.p.unclaimed_quote
            {
                return Err("fault: paid");
            }
        }
        Ok(())
    }

    /// THE SEQ OF THE ACTION'S TRADE, taken once, when the action is known
    /// to trade and before its first transfer: every transfer of the trade
    /// carries it (`Leg::t`, list (17)) and `traded` says the same one.
    fn trade(&mut self) -> u64 {
        match self.seq {
            Some(seq) => seq,
            None => {
                let seq = self.w.next_seq();
                self.seq = Some(seq);
                seq
            }
        }
    }

    fn need(&mut self, token: u32, amount: u64) -> R<()> {
        if self.dry {
            return Ok(());
        }
        need(self.w, token, amount)
    }

    /// The best level of a side, with its open generation.
    fn best(&mut self, side: u8) -> R<Option<(Price, GenRow)>> {
        let Some(rank) = self.w.best(self.id(), side) else {
            return Ok(None);
        };
        let head = self.w.head(self.id(), side, rank).ok_or("fault: book")?;
        let g = self
            .w
            .gen(self.id(), side, rank, head.g)
            .ok_or("fault: book")?;
        Ok(Some((Price::from_rank(rank), g)))
    }

    /// The best bid that can buy; those that cannot are closed as they
    /// are and passed over (TS G1), each counting toward the level limit.
    fn best_for(&mut self, buy: bool, levels: u32, passed: &mut u32) -> R<Option<(Price, GenRow)>> {
        loop {
            let side = if buy { ASK } else { BID };
            let Some((p, g)) = self.best(side)? else {
                return Ok(None);
            };
            if !buy && !math::can_buy(g.r, p) {
                self.close(g)?;
                *passed += 1;
                if levels + *passed >= self.max_levels {
                    return Ok(None);
                }
                continue;
            }
            return Ok(Some((p, g)));
        }
    }

    /// A fill of a level: `out` of what it offers leaves it and it is
    /// paid `paid`. Closed when it can offer no more.
    fn fill(&mut self, mut g: GenRow, p: Price, out: u64, paid: u64) -> R<()> {
        self.lend_at(&g);
        g.r -= out;
        g.acc = g
            .acc
            .checked_add(math::acc_step(paid, g.s))
            .ok_or(OVERFLOW)?;
        g.due = add(g.due, paid)?;
        let side = g.side;
        let u = self.unclaimed(side);
        *u = add(*u, paid)?;
        let closed = if side == ASK {
            g.r == 0
        } else {
            !math::can_buy(g.r, p)
        };
        if closed {
            self.close(g)
        } else {
            self.note(&g);
            self.w.put_gen(&g);
            Ok(())
        }
    }

    /// Rule 9: the legs of a take of `amount` base within `limit`.
    fn legs(&mut self, buy: bool, amount: u64, limit: Ratio) -> R<Legs> {
        let mut l = Legs {
            left: amount,
            ..Default::default()
        };
        let minx = math::minx(self.m.bp);
        while l.left > 0 && l.levels + l.passed < self.max_levels {
            let level = self.best_for(buy, l.levels, &mut l.passed)?;
            if l.levels + l.passed >= self.max_levels {
                break;
            }
            let level = level.filter(|(p, _)| math::within(buy, *p, limit));
            let (x, y) = (self.p.x, self.p.y);
            // 9b: one more bound on the pool leg. Level legs are not
            // bounded by it: orders the pool cannot reach are still filled.
            let band = self.band();
            l.band_cut = false;
            let pool_within = if buy {
                math::pool_cheaper_than_limit(x, y, limit)
            } else {
                math::pool_better_than_limit(x, y, limit)
            };
            if level.is_none() && !pool_within {
                break;
            }
            let pool_beats = match &level {
                None => true,
                Some((p, _)) => {
                    if buy {
                        math::pool_cheaper_than(x, y, *p)
                    } else {
                        math::pool_better_than(x, y, *p)
                    }
                }
            };
            if pool_beats {
                let bound = match &level {
                    Some((p, _)) => Bound::Grid(*p),
                    None => Bound::Exact(limit),
                };
                if buy {
                    let free = math::buy_pool_leg(x, y, l.left, bound, minx);
                    let dx = band.buy_leg(x, y, free);
                    l.band_cut = dx < free;
                    if dx > 0 {
                        match self.first_leg(&mut l, buy)? {
                            debt::First::Again => continue,
                            debt::First::End => break,
                            debt::First::Go => {}
                        }
                        let dy = amount_of(math::buy_cost(x, y, dx))?;
                        let fee = self.fee(dy);
                        self.p.x -= dx;
                        self.p.y = add(y, dy)?;
                        self.p.fy = add(self.p.fy, fee)?;
                        l.pool_base += dx;
                        l.last_level = None;
                        l.pool_quote = add(l.pool_quote, dy)?;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.left -= dx;
                        continue;
                    }
                } else {
                    let free = math::sell_pool_leg(x, y, l.left, bound);
                    let dx = band.sell_leg(x, y, free);
                    l.band_cut = dx < free;
                    // A pool leg that would pay nothing is not made (TS H2,
                    // N1): the take goes on with the level.
                    let dy = math::sell_proceeds(x, y, dx);
                    if dx > 0 && dy > 0 {
                        match self.first_leg(&mut l, buy)? {
                            debt::First::Again => continue,
                            debt::First::End => break,
                            debt::First::Go => {}
                        }
                        let fee = self.fee(dx);
                        self.p.x = add(x, dx)?;
                        self.p.y -= dy;
                        self.p.fx = add(self.p.fx, fee)?;
                        l.pool_base += dx;
                        l.last_level = None;
                        l.pool_quote += dy;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.left -= dx;
                        continue;
                    }
                }
            }
            // The level leg; a round that makes no leg ends the loop.
            let Some((p, g)) = level else { break };
            let rank = p.rank();
            if buy {
                let d = l.left.min(g.r);
                if d == 0 {
                    break;
                }
                match self.first_leg(&mut l, buy)? {
                    debt::First::Again => continue,
                    debt::First::End => break,
                    debt::First::Go => {}
                }
                // K2: a trade does not take what the weakest position needs.
                if self.k2_ends(&g, d) {
                    l.held = true;
                    break;
                }
                let q = math::quote_ceil(d, p).ok_or(OVERFLOW)?;
                let fee = self.fee(q);
                self.p.fy = add(self.p.fy, fee)?;
                self.fill(g, p, d, q)?;
                l.fills.push((rank, d));
                l.level_pay = add(l.level_pay, q)?;
                l.quote = add(l.quote, q)?;
                l.fee = add(l.fee, fee)?;
                l.left -= d;
            } else {
                let d = l.left.min(math::max_base(g.r, p));
                let q = math::quote_floor_wide(d, p) as u64;
                if q == 0 {
                    // A level leg that would pay nothing is not made and
                    // the take ends here (TS H2).
                    break;
                }
                match self.first_leg(&mut l, buy)? {
                    debt::First::Again => continue,
                    debt::First::End => break,
                    debt::First::Go => {}
                }
                if self.k2_ends(&g, q) {
                    l.held = true;
                    break;
                }
                let fee = self.fee(d);
                self.p.fx = add(self.p.fx, fee)?;
                self.fill(g, p, q, d)?;
                l.fills.push((rank, q));
                l.level_pay = add(l.level_pay, d)?;
                l.quote = add(l.quote, q)?;
                l.fee = add(l.fee, fee)?;
                l.left -= d;
            }
            l.levels += 1;
            l.last_level = Some(p);
        }
        l.base = amount - l.left;
        Ok(l)
    }

    /// Rule 9's `stopped`: why the legs ended with base left. The level
    /// limit goes before the band; 3 exactly when the take ended with
    /// base left, was not ended by the level limit, and the last pool leg
    /// worked out was cut by 9b. 2: the legs ended before their first
    /// because the covers come first (K1a).
    fn stopped(&self, l: &Legs) -> u8 {
        if l.left == 0 {
            0
        } else if l.levels + l.passed >= self.max_levels {
            1
        } else if l.held {
            2
        } else if l.band_cut {
            3
        } else {
            0
        }
    }

    /// What the legs take from SPOT(sender), in the token paid.
    /// What the legs take from the spot row, fee included. It is only
    /// compared with the balance, never paid as one amount: a sum beyond
    /// a u64 is more than any row holds, not an `overflow` (TS A3).
    fn cost(buy: bool, l: &Legs) -> u128 {
        (if buy { l.quote } else { l.base }) as u128 + l.fee as u128
    }

    /// E2 for a sum of amounts.
    fn need_sum(&mut self, token: u32, sum: u128) -> R<()> {
        match math::narrow(sum) {
            Some(amount) => self.need(token, amount),
            None if self.dry => Ok(()),
            None => Err(NO_FUNDS),
        }
    }

    /// Rule 9's transfers: one per level, one into PAID, one each way
    /// for the pool.
    fn settle_legs(&mut self, buy: bool, l: &Legs, order: u64) -> R<()> {
        let side = if buy { 0 } else { 1 };
        // Every transfer of a trade names it.
        let t = if l.base != 0 {
            Some(self.trade())
        } else {
            None
        };
        let leg = Leg {
            mk: self.id(),
            s: Some(side),
            o: Some(order),
            bq: Some((l.base, l.quote)),
            t,
            ..Default::default()
        };
        let (pays, gets) = if buy {
            (self.m.quote, self.m.base)
        } else {
            (self.m.base, self.m.quote)
        };
        let book = if buy { ASK } else { BID };
        // (In margin mode the sender's pocket is its margin account: 9m.)
        for (rank, out) in &l.fills {
            let from = self.level(book, *rank);
            self.deliver(
                gets,
                &from,
                *out,
                &Leg {
                    w: "fill",
                    p: Some(Price::from_rank(*rank)),
                    ..leg
                },
            );
        }
        let pay = Leg { w: "pay", ..leg };
        let (paid, pool) = (self.paid_at(), self.pool_at());
        self.debit(pays, &paid, l.level_pay, TERMS_PAID, &pay)?;
        if l.level_pay != 0 {
            self.paid_touched = true;
        }
        let (to_pool, from_pool) = if buy {
            (add(l.pool_quote, l.fee)?, l.pool_base)
        } else {
            (add(l.pool_base, l.fee)?, l.pool_quote)
        };
        self.debit(
            pays,
            &pool,
            to_pool,
            TERMS_POOL,
            &Leg {
                f: Some(l.fee),
                ..pay
            },
        )?;
        self.deliver(gets, &pool, from_pool, &Leg { w: "fill", ..leg });
        Ok(())
    }

    fn traded(&mut self, side: u8, l: &Legs) {
        if l.base != 0 {
            // The price reached: the final fill's level, or the pool after the trade.
            let px = l
                .last_level
                .map_or(math::px_of_pool(self.p.x, self.p.y), math::px_of_grid);
            self.tape = Some(Event::Traded {
                market: self.id(),
                side,
                base: l.base,
                quote: l.quote,
                fee: l.fee,
                pool_base: l.pool_base,
                levels: l.levels,
                px,
                time: self.now,
                seq: 0,
            });
        }
    }

    /// Rule 9, and in margin mode 9m.
    pub fn take(&mut self, side: u8, amount: u64, limit: Ratio, at_least: u64) -> R<TakeOut> {
        let buy = side == math::BUY;
        let (mut had, mut weak_before) = ([0u128; 2], [None, None]);
        if self.margin {
            // 9m step 1: M1 (and M2) for the sender. K1 comes with the first leg.
            had = self.count()?.ds;
            // M4 (g) asks how the weakest of others stood before the action.
            if self.params.protectWeakest {
                for (t, before) in weak_before.iter_mut().enumerate() {
                    *before = self.weakest_other_inside(t);
                }
            }
        }
        // 9m step 2: the legs exactly as mode 0, with 9b and the covers before them.
        let l = self.legs(buy, amount, limit)?;
        if !self.margin {
            let cost = Self::cost(buy, &l);
            let pays = if buy { self.m.quote } else { self.m.base };
            self.need_sum(pays, cost)?;
        }
        if l.base < at_least {
            return Err("filled too little");
        }
        // A spot take says every cover step of the action, the clock's
        // too; a margin take those made before its legs.
        let covers = if self.margin {
            l.covers
        } else {
            self.k1_covers
        };
        if l.base == 0 {
            if l.held {
                // Accepted with nothing traded: the covers and the clock step stand.
                return Ok(TakeOut {
                    covers,
                    stopped: 2,
                    ..Default::default()
                });
            }
            // (A take the band stops wholly: this.)
            return Err(NOTHING);
        }
        let (mut borrowed, mut repaid) = (0, 0);
        if self.margin {
            // The position as K1's covers left it (they may have been its own).
            let mut p = self.pos(self.sender);
            // 9m step 3: what the legs pay, fees included, against what
            // is held of it; what the account cannot pay is borrowed
            // from the pool.
            let (pays, gets) = if buy { (1, 0) } else { (0, 1) };
            let pay = add(if buy { l.quote } else { l.base }, l.fee)?;
            if pay > p.held[pays] {
                if self.open & part::BORROW == 0 {
                    return Err(BORROWING);
                }
                // I15: nobody both lends and borrows in a market.
                if p.lend_orders > 0 {
                    return Err(self.lender_text());
                }
                borrowed = pay - p.held[pays];
                // THE BORROW ASKS THE ROW FIRST (9m step 3, 19 Dec): the
                // borrow is the take's means, and the POOL row holds it or
                // the take is `pool is lent out`. (M4 (d) is read after
                // the legs and counts what the take's own pool legs pay
                // in: it is not the row's test.) Asked before the
                // borrow's transfer; no transfer of the take has left the
                // row. One read, only for a take that borrows.
                let (token, at) = ([self.m.base, self.m.quote][pays], self.pool_at());
                if self.w.look(token, &at).amount < borrowed {
                    return Err(LENT_OUT);
                }
                self.borrow(pays, &mut p, borrowed)?;
            }
            if !self.dry {
                self.settle_legs(buy, &l, 0)?;
            }
            // Step 4: what the legs deliver is added to `held`, from the
            // amounts the legs name (I9 holds with equality after it);
            // then M2: what they delivered of a token owed repays, and
            // that repayment is the sender's own.
            p.held[pays] -= pay;
            p.held[gets] = add(p.held[gets], if buy { l.base } else { l.quote })?;
            repaid = self.m2(self.sender, &mut p, true)?;
            self.put_pos(self.sender, p);
            // Step 5: new debt (more debt shares than before the action)
            // meets the creation test (M4); a position that owes and
            // took none must be inside its line (M3).
            match (0..2).find(|t| p.ds[*t] > had[*t]) {
                Some(t) => self.creation(t, &p, weak_before[t])?,
                None if !self.inside(&p) => return Err(debt::OVER_LIMIT),
                None => {}
            }
            // M4 (h): a position that owes after its owner's own take is of size.
            self.sized(&p)?;
        } else if !self.dry {
            self.settle_legs(buy, &l, 0)?;
        }
        self.traded(side, &l);
        Ok(TakeOut {
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            levels: l.levels,
            borrowed,
            repaid,
            covers,
            stopped: self.stopped(&l),
        })
    }

    /// The checks of a resting order of `base` at `price` (TS 6 with A2,
    /// A4), funds apart. Nothing is written.
    fn plan(&mut self, side: u8, price: Price, base: u64) -> R<Rest> {
        let offered = if side == BID {
            math::quote_ceil(base, price).ok_or(OVERFLOW)?
        } else {
            base
        };
        let (x, y) = (self.p.x, self.p.y);
        let other = self.w.best(self.id(), side ^ 1);
        let rank = price.rank();
        if side == BID {
            if math::bid_crosses_pool(x, y, price, math::minx(self.m.bp))
                || other.is_some_and(|ask| rank >= ask)
            {
                return Err(CROSS);
            }
        } else if math::ask_crosses_pool(x, y, price) || other.is_some_and(|bid| rank <= bid) {
            return Err(CROSS);
        }
        let fresh = |g: u32| GenRow {
            market: self.m.id,
            side,
            rank,
            g,
            open: true,
            r: 0,
            r0: 0,
            s: 0,
            acc: 0,
            due: 0,
            n: 0,
        };
        let mut stale = None;
        let gen = match self.w.head(self.id(), side, rank) {
            Some(h) => {
                let g = self
                    .w
                    .gen(self.id(), side, rank, h.g)
                    .ok_or("fault: book")?;
                if g.s > g.r as u128 * math::SHARE_RATIO {
                    // Nearly empty (TS A4): closed as it is, and a new one opened.
                    stale = Some(g);
                    fresh(self.p.next_g)
                } else {
                    g
                }
            }
            // List 13: the market's counter; `rest` takes the number.
            None => fresh(self.p.next_g),
        };
        let shares = if gen.s == 0 {
            offered as u128
        } else {
            math::shares_for(offered, gen.r, gen.s).ok_or(OVERFLOW)?
        };
        if shares == 0 {
            return Err(TOO_SMALL);
        }
        if gen.r.checked_add(offered).is_none() || gen.s + shares >= math::SHARE_LIMIT {
            return Err(OVERFLOW);
        }
        Ok(Rest {
            side,
            price,
            offered,
            base,
            stale,
            gen,
            shares,
        })
    }

    /// Writes a planned order: the funds go SPOT -> LEVEL.
    fn rest(&mut self, r: Rest, kind: u8) -> R<u64> {
        if let Some(old) = r.stale {
            self.close(old)?;
        }
        let mut c = self.w.config();
        let id = c.next_order;
        c.next_order += 1;
        self.w.put_config(&c);
        let mut g = r.gen;
        self.lend_at(&g);
        if g.n == 0 {
            // A new generation: its number is used, never again (list 13).
            self.p.next_g = g.g + 1;
        }
        let rank = r.price.rank();
        let order = OrderRow {
            id,
            owner: self.sender,
            market: self.id(),
            side: r.side,
            kind,
            rank,
            g: g.g,
            s: r.shares,
            acc0: g.acc,
            taken: 0,
        };
        g.r += r.offered;
        g.s += r.shares;
        g.n += 1;
        self.w.put_gen(&g);
        self.w.put_head(&LevelRow {
            market: self.id(),
            side: r.side,
            rank,
            g: g.g,
            open: true,
        });
        self.w.book_add(self.id(), r.side, rank);
        self.note(&g);
        self.w.put_order(&order);
        if !self.dry {
            // (The rest of a placing that traded is a transfer of that trade's action: it names it too.)
            let leg = Leg {
                w: "place",
                mk: self.id(),
                s: Some(r.side),
                p: Some(r.price),
                o: Some(id),
                t: self.seq,
                ..Default::default()
            };
            let (to, token) = (self.level(r.side, rank), self.offered(r.side));
            debit_spot(
                self.w,
                self.sender,
                token,
                &to,
                r.offered,
                TERMS_LEVEL,
                &leg,
            )?;
        }
        self.orders.push((order, true));
        Ok(id)
    }

    /// Rule 6, after its argument checks.
    pub fn place(&mut self, o: &OrderIn) -> R<PlaceOut> {
        let buy = o.side == math::BUY;
        let g = math::back(buy, o.limit).ok_or("bad price")?;
        if math::too_small(o.amount, g, self.m.bp) {
            return Err(TOO_SMALL);
        }
        let pays = if buy { self.m.quote } else { self.m.base };
        if o.kind >= 1 {
            // Post only, and an order of kind LEND (6L): it rests at `g`
            // or is refused.
            let offered = if buy {
                math::quote_ceil(o.amount, g).ok_or(OVERFLOW)?
            } else {
                o.amount
            };
            self.need(pays, offered)?;
            let lend = o.kind == lend::KIND_LEND;
            if lend {
                // 6L's checks, before `would cross`. (A buy rests as a bid.)
                self.lend_checks(if buy { BID } else { ASK }, offered)?;
            }
            let plan = self.plan(o.side, g, o.amount)?;
            let id = self.rest(plan, o.kind)?;
            if lend {
                self.lent(id)?;
            }
            return Ok(PlaceOut {
                order: id,
                rests_at: Some(g),
                rested: o.amount,
                ..Default::default()
            });
        }
        let l = self.legs(buy, o.amount, o.limit)?;
        // The remainder rests back at `g`, or is not placed and nothing
        // is paid for it (D 1G.3).
        let mut plan = None;
        if l.left > 0
            && !l.held
            && l.levels + l.passed < self.max_levels
            && !math::too_small(l.left, g, self.m.bp)
        {
            plan = self.plan(o.side, g, l.left).ok();
        }
        if l.base == 0 && plan.is_none() {
            if l.held {
                // K1a: accepted, nothing traded and nothing resting; all
                // of it is `returned`, and the covers stand.
                return Ok(PlaceOut {
                    returned: l.left,
                    ..Default::default()
                });
            }
            return Err(NOTHING);
        }
        let cost = Self::cost(buy, &l) + plan.as_ref().map_or(0, |p| p.offered) as u128;
        self.need_sum(pays, cost)?;
        // The order's number is known before the legs are sent: their
        // data names it.
        let next = if plan.is_some() {
            self.w.config().next_order
        } else {
            0
        };
        if !self.dry {
            self.settle_legs(buy, &l, next)?;
        }
        let mut out = PlaceOut {
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            levels: l.levels,
            returned: l.left,
            ..Default::default()
        };
        if let Some(plan) = plan {
            out.rested = plan.base;
            out.returned = 0;
            out.rests_at = Some(g);
            out.order = self.rest(plan, o.kind)?;
        }
        self.traded(o.side, &l);
        Ok(out)
    }

    /// Rule 7 for a LIVE order of the sender: it leaves its level; what
    /// is left of it and what it earned are paid.
    fn remove(&mut self, mut o: OrderRow) -> R<()> {
        let mut g = self.gen_of(&o)?;
        self.lend_at(&g);
        let (left, claimable) = Self::figures(&o, &g)?;
        g.r -= left;
        if g.open {
            g.s -= o.s;
        }
        g.n -= 1;
        let leg = Leg {
            w: "cancel",
            mk: self.id(),
            s: Some(o.side),
            p: Some(Price::from_rank(o.rank)),
            o: Some(o.id),
            ..Default::default()
        };
        let (from, token) = (self.level(o.side, o.rank), self.offered(o.side));
        pay_person(self.w, token, &from, o.owner, left, &leg);
        if claimable != 0 {
            let (from, token) = (self.paid_at(), self.proceeds(o.side));
            pay_person(self.w, token, &from, o.owner, claimable, &leg);
            g.due -= claimable;
            *self.unclaimed(o.side) -= claimable;
            self.paid_touched = true;
        }
        self.w.del_order(&o);
        o.taken = add(o.taken, claimable)?;
        self.orders.push((o, false));
        self.settle(g)
    }

    /// Rules 7 and 8 after `no order` and `not owner`, with 7L for an
    /// order of kind LEND. `claim`: false for `cancel`.
    pub fn cancel_or_claim(&mut self, id: u64, claim: bool) -> R<()> {
        let Some(o) = self.w.order(id) else {
            return Err("no order");
        };
        if claim {
            self.claim_one(o)
        } else {
            self.cancel_one(&o).map(|_| ())
        }
    }

    /// Rule 8 as stage 1 wrote it (TS 8 with A5, A6). Answers whether
    /// the order went (its generation is closed).
    fn claim(&mut self, mut o: OrderRow) -> R<bool> {
        let mut g = self.gen_of(&o)?;
        let (left, claimable) = Self::figures(&o, &g)?;
        if g.open && claimable == 0 {
            return Err(NOTHING);
        }
        let leg = Leg {
            w: "claim",
            mk: self.id(),
            s: Some(o.side),
            p: Some(Price::from_rank(o.rank)),
            o: Some(o.id),
            bq: Some(self.as_pair(o.side, if g.open { 0 } else { left }, claimable)),
            ..Default::default()
        };
        if claimable != 0 {
            let (from, token) = (self.paid_at(), self.proceeds(o.side));
            pay_person(self.w, token, &from, o.owner, claimable, &leg);
            g.due -= claimable;
            *self.unclaimed(o.side) -= claimable;
            self.paid_touched = true;
        }
        o.taken = add(o.taken, claimable)?;
        if g.open {
            self.w.put_order(&o);
            self.w.put_gen(&g);
            self.orders.push((o, true));
            return Ok(false);
        }
        // A closed generation: what is left of the order is paid too and
        // the order is gone.
        let (from, token) = (self.level(o.side, o.rank), self.offered(o.side));
        pay_person(self.w, token, &from, o.owner, left, &leg);
        g.r -= left;
        g.n -= 1;
        self.w.del_order(&o);
        self.orders.push((o, false));
        self.settle(g)?;
        Ok(true)
    }

    /// Rule 7b's orders, AND THE BOUND ON WHAT `cancelAll` READS: the
    /// first `CANCEL_ALL_EXAMINED` (64) of the sender's orders of the
    /// market, lowest id first, and whether one lies beyond them. One
    /// range read of the index by owner, market and order id: 64 rows
    /// and one more, whatever the sender has. Whatever decides the
    /// action's clock step and its K1 is read among the 64.
    fn mine(&mut self) -> (Vec<OrderRow>, bool) {
        let mut mine = self
            .w
            .orders_of(self.sender, self.id(), math::CANCEL_ALL_EXAMINED + 1);
        let beyond = mine.len() > math::CANCEL_ALL_EXAMINED;
        mine.truncate(math::CANCEL_ALL_EXAMINED);
        (mine, beyond)
    }

    /// Rule 4, after `zero amount`; under stage 2 after the action's K1
    /// too, which its caller makes ([`enter_pool_as`], [`enter_in_proportion`]).
    pub fn enter(&mut self, base: u64, quote: u64, at_least: u64) -> R<EnterOut> {
        self.need(self.m.base, base)?;
        self.need(self.m.quote, quote)?;
        let minx = math::minx(self.m.bp);
        // The entrant's holding as the conversion goes.
        let (mut a, mut b) = (base as u128, quote as u128);
        let mut out = EnterOut {
            whole: true,
            ..Default::default()
        };
        // What the pool legs moved and what the levels delivered and are paid.
        let (mut pool_in, mut pool_out, mut level_pay) = (0u128, 0u128, 0u64);
        let mut fees = 0u64;
        // The base the conversion's pool legs moved.
        let mut pool_base = 0u64;
        let mut last_level: Option<Price> = None;
        let mut deliveries: Vec<(u32, u64)> = Vec::new();
        let (mut levels, mut passed) = (0u32, 0u32);
        let rows = pool_totals;
        let direction = |p: &PoolRow| {
            let (rx, ry) = rows(p);
            match math::cmp_mul(a, ry, b, rx) {
                Ordering::Greater => Some(true),
                Ordering::Less => Some(false),
                Ordering::Equal => None,
            }
        };
        // WHETHER THE ENTRY CONVERTS IS READ HERE, from the rows the
        // action's clock step and its K1 left ([`enter_pool_as`]).
        let mut selling = direction(&self.p);
        // (Rule 4c's entry makes no cover of its own: [`Act::alone`].)
        if let Some(sells) = selling.filter(|_| !self.alone) {
            if self.ahead_of_legs()? > 0 {
                // K1b before a conversion's legs (no second K1): its
                // covers moved the pool, and the conversion is of the
                // pool as they left it.
                selling = direction(&self.p);
            }
            // K2 reads the weakest of the side the conversion was to take
            // from when its covers began (too much base: it sells, into
            // the bids).
            self.k2_start(!sells);
        }
        // K1a: somebody is still outside: no conversion.
        if let Some(selling) = selling.filter(|_| !self.hold) {
            let ppm = self.m.fee_ppm;
            let fee = |v: u64| math::fee(v, ppm) as u128;
            loop {
                if levels + passed >= self.max_levels {
                    out.whole = false;
                    break;
                }
                let (rx, ry) = rows(&self.p);
                // 1. In proportion: done.
                let excess = if selling {
                    math::cmp_mul(a, ry, b, rx)
                } else {
                    math::cmp_mul(b, rx, a, ry)
                };
                if excess != Ordering::Greater {
                    break;
                }
                let level = self.best_for(!selling, levels, &mut passed)?;
                if levels + passed >= self.max_levels {
                    out.whole = false;
                    break;
                }
                let (x, y) = (self.p.x, self.p.y);
                // 9b bounds the conversion's pool legs as a take's (not
                // its level legs). Whether the PROPORTION is what ended a
                // pool leg (`stopped` below) does not look at the band.
                let band = self.band();
                let pool_beats = match &level {
                    None => true,
                    Some((p, _)) => {
                        if selling {
                            math::pool_better_than(x, y, *p)
                        } else {
                            math::pool_cheaper_than(x, y, *p)
                        }
                    }
                };
                if pool_beats {
                    let bound = level.as_ref().map_or(Bound::None, |(p, _)| Bound::Grid(*p));
                    if selling {
                        // 2. The pool leg, and not past the proportion.
                        let even = |dx: u64| {
                            let s = dx as u128 + fee(dx);
                            let dy = math::sell_proceeds(x, y, dx) as u128;
                            s <= a
                                && math::cmp_mul(a - s, ry - dy, b + dy, rx + s) != Ordering::Less
                        };
                        let hi = u64::MAX - x;
                        let dx = math::largest(hi, |dx| {
                            math::sell_fits(x, y, dx, bound) && even(dx) && band.sell_fits(x, y, dx)
                        });
                        let stopped = dx < hi && !even(dx + 1);
                        let dy = math::sell_proceeds(x, y, dx);
                        let made = dx > 0 && dy > 0;
                        if made {
                            let f = self.fee(dx);
                            a -= dx as u128 + f as u128;
                            b += dy as u128;
                            self.p.x = add(x, dx)?;
                            self.p.fx = add(self.p.fx, f)?;
                            self.p.y -= dy;
                            pool_in += dx as u128 + f as u128;
                            pool_out += dy as u128;
                            pool_base = add(pool_base, dx)?;
                            last_level = None;
                            out.sold.0 = add(out.sold.0, dx)?;
                            out.bought.1 = add(out.bought.1, dy)?;
                            fees = add(fees, f)?;
                        }
                        if stopped {
                            break;
                        }
                        if made {
                            continue;
                        }
                    } else {
                        let even = |dx: u64| {
                            let dy = math::buy_cost(x, y, dx);
                            if dy > u64::MAX as u128 {
                                return false;
                            }
                            let s = dy + fee(dy as u64);
                            s <= b
                                && math::cmp_mul(b - s, rx - dx as u128, a + dx as u128, ry + s)
                                    != Ordering::Less
                        };
                        let hi = x.saturating_sub(minx);
                        let dx = math::largest(hi, |dx| {
                            math::buy_fits(x, y, dx, bound) && even(dx) && band.buy_fits(x, y, dx)
                        });
                        let stopped = dx < hi && !even(dx + 1);
                        if dx > 0 {
                            let dy = amount(math::buy_cost(x, y, dx))?;
                            let f = self.fee(dy);
                            b -= dy as u128 + f as u128;
                            a += dx as u128;
                            self.p.x -= dx;
                            self.p.y = add(y, dy)?;
                            self.p.fy = add(self.p.fy, f)?;
                            pool_in += dy as u128 + f as u128;
                            pool_out += dx as u128;
                            out.sold.1 = add(out.sold.1, dy)?;
                            pool_base = add(pool_base, dx)?;
                            last_level = None;
                            out.bought.0 = add(out.bought.0, dx)?;
                            fees = add(fees, f)?;
                        }
                        if stopped {
                            break;
                        }
                        if dx > 0 {
                            continue;
                        }
                    }
                }
                // 3. The level leg.
                let Some((p, g)) = level else { break };
                let rank = p.rank();
                if selling {
                    let most = math::max_base(g.r, p);
                    let d = math::largest(most, |d| {
                        let f = fee(d);
                        let s = d as u128 + f;
                        let q = math::quote_floor_wide(d, p);
                        s <= a && math::cmp_mul(a - s, ry, b + q, rx + f) != Ordering::Less
                    });
                    let q = math::quote_floor_wide(d, p) as u64;
                    if d == 0 || q == 0 {
                        out.whole = d != 0;
                        break;
                    }
                    // K2: the conversion does not take what the weakest position needs.
                    if self.k2_ends(&g, q) {
                        out.whole = false;
                        break;
                    }
                    let f = self.fee(d);
                    a -= d as u128 + f as u128;
                    b += q as u128;
                    self.p.fx = add(self.p.fx, f)?;
                    self.fill(g, p, q, d)?;
                    deliveries.push((rank, q));
                    level_pay = add(level_pay, d)?;
                    pool_in += f as u128;
                    out.sold.0 = add(out.sold.0, d)?;
                    out.bought.1 = add(out.bought.1, q)?;
                    fees = add(fees, f)?;
                    levels += 1;
                    last_level = Some(p);
                    if d < most {
                        break;
                    }
                } else {
                    let most = g.r;
                    let d = math::largest(most, |d| {
                        let q = math::quote_ceil_wide(d, p);
                        if q > u64::MAX as u128 {
                            return false;
                        }
                        let f = fee(q as u64);
                        let s = q + f;
                        s <= b && math::cmp_mul(b - s, rx, a + d as u128, ry + f) != Ordering::Less
                    });
                    if d == 0 {
                        break;
                    }
                    if self.k2_ends(&g, d) {
                        out.whole = false;
                        break;
                    }
                    let q = math::quote_ceil(d, p).ok_or(OVERFLOW)?;
                    let f = self.fee(q);
                    b -= q as u128 + f as u128;
                    a += d as u128;
                    self.p.fy = add(self.p.fy, f)?;
                    self.fill(g, p, d, q)?;
                    deliveries.push((rank, d));
                    level_pay = add(level_pay, q)?;
                    pool_in += f as u128;
                    out.sold.1 = add(out.sold.1, q)?;
                    out.bought.0 = add(out.bought.0, d)?;
                    fees = add(fees, f)?;
                    levels += 1;
                    last_level = Some(p);
                    if d < most {
                        break;
                    }
                }
            }
        }
        // Minting: the most shares the holding pays for (TS 4 with A1).
        let (x, y, fx, fy, t) = (self.p.x, self.p.y, self.p.fx, self.p.fy, self.p.t);
        let price = |sh: u64| {
            (
                math::mul_div_ceil64(x, sh, t),
                math::mul_div_ceil64(fx, sh, t),
                math::mul_div_ceil64(y, sh, t),
                math::mul_div_ceil64(fy, sh, t),
            )
        };
        let sh = math::largest(u64::MAX - t, |sh| {
            let (dx, dfx, dy, dfy) = price(sh);
            dx + dfx <= a && dy + dfy <= b
        });
        if sh == 0 || sh < at_least {
            return Err("too few shares");
        }
        let (dx, dfx, dy, dfy) = price(sh);
        self.p.x = add(x, amount(dx)?)?;
        self.p.fx = add(fx, amount(dfx)?)?;
        self.p.y = add(y, amount(dy)?)?;
        self.p.fy = add(fy, amount(dfy)?)?;
        self.p.t = t + sh;
        let paid_in = (amount(dx + dfx)?, amount(dy + dfy)?);
        out.shares = sh;
        out.fee = fees;
        out.paid_in = paid_in;
        out.returned = (
            amount(a - paid_in.0 as u128)?,
            amount(b - paid_in.1 as u128)?,
        );
        out.levels = levels;
        // Rule 4 (list 8): a conversion that traded is on the tape: side 0
        // when the entrant bought base, 1 when it sold base.
        let (traded_base, traded_quote) =
            (out.sold.0.max(out.bought.0), out.sold.1.max(out.bought.1));
        if traded_base != 0 {
            let side = if out.bought.0 != 0 { math::BUY } else { 1 };
            // The pool as the conversion left it, before the entry itself.
            let px = last_level.map_or(math::px_of_pool(x, y), math::px_of_grid);
            self.tape = Some(Event::Traded {
                market: self.id(),
                side,
                base: traded_base,
                quote: traded_quote,
                fee: fees,
                pool_base,
                levels,
                px,
                time: self.now,
                seq: 0,
            });
        }
        if self.dry {
            return Ok(out);
        }
        // The transfers: each level's delivery to the pool, the payment
        // for all the levels, the net of each token, the shares.
        // An entry that converted is a trade: its transfers name it.
        let t = if traded_base != 0 {
            Some(self.trade())
        } else {
            None
        };
        let leg = Leg {
            w: "enter",
            mk: self.id(),
            bq: Some(paid_in),
            f: Some(fees),
            t,
            ..Default::default()
        };
        let (pool, paid) = (self.pool_at(), self.paid_at());
        let selling = selling.unwrap_or(true);
        // (sold token, bought token) of the conversion.
        let (sold, bought) = if selling {
            (self.m.base, self.m.quote)
        } else {
            (self.m.quote, self.m.base)
        };
        let book = if selling { BID } else { ASK };
        let mut delivered = 0u128;
        for (rank, v) in &deliveries {
            let from = self.level(book, *rank);
            send(self.w, bought, &from, &pool, *v, TERMS_POOL, &leg);
            delivered += *v as u128;
        }
        debit_spot(
            self.w,
            self.sender,
            sold,
            &paid,
            level_pay,
            TERMS_PAID,
            &leg,
        )?;
        if level_pay != 0 {
            self.paid_touched = true;
        }
        let (in_sold, in_bought) = if selling {
            (paid_in.0, paid_in.1)
        } else {
            (paid_in.1, paid_in.0)
        };
        // Of the token sold the pool's row gains the pool legs, every fee
        // and the entrant's part; of the token bought, the entrant's part
        // less what the pool paid out and what the levels delivered to it.
        let net_sold = amount(pool_in + in_sold as u128)?;
        let owed = pool_out + delivered;
        let moves = [
            (sold, net_sold as u128, 0u128),
            (bought, in_bought as u128, owed),
        ];
        // Base first, then quote.
        let order = if selling { [0, 1] } else { [1, 0] };
        for i in order {
            let (token, gives, gets) = moves[i];
            if gives >= gets {
                debit_spot(
                    self.w,
                    self.sender,
                    token,
                    &pool,
                    amount(gives - gets)?,
                    TERMS_POOL,
                    &leg,
                )?;
            } else {
                pay_person(
                    self.w,
                    token,
                    &pool,
                    self.sender,
                    amount(gets - gives)?,
                    &leg,
                );
            }
        }
        self.w.mint(self.m.share_token, sh);
        pay_person(
            self.w,
            self.m.share_token,
            &Address::own(self.ex),
            self.sender,
            sh,
            &leg,
        );
        // 4n: NEW MONEY NETS FIRST. After the minting, one more slice of
        // the exit queue, of at most the shares minted and without the
        // rate: those waiting are paid for at once, at the pool's figures
        // as the entry left them. No transfer.
        self.slice(Some(sh))?;
        Ok(out)
    }

    /// Rule 4c, its last two steps: rule 4's entry of EXACTLY these two
    /// amounts, which must make NO LEG. Where rule 4's conversion made one
    /// all the same (anything sold or bought, a fee, a level traded with, a
    /// trade for the tape) the action fails `fault: leg`: it never sells
    /// silently. `returned` is nothing: no more was taken than was paid in.
    ///
    /// Stage 2: the entry makes no K1b, K2 or K1a of a conversion
    /// ([`Act::alone`]), and THE GUARD READS THE ENTRY ALONE: a cover step
    /// the action made before it traded, and that trade is the cover's
    /// (event 13 with its own event 3; it is never the action's tape and
    /// never in `out`).
    pub fn enter_with_no_leg(&mut self, base: u64, quote: u64) -> R<EnterOut> {
        self.alone = true;
        let out = self.enter(base, quote, 0);
        self.alone = false;
        let mut out = out?;
        if out.sold != (0, 0)
            || out.bought != (0, 0)
            || out.fee != 0
            || out.levels != 0
            || self.tape.is_some()
        {
            return Err(LEG);
        }
        out.returned = (0, 0);
        Ok(out)
    }

    /// Rule 5, after `insufficient shares`.
    pub fn exit(&mut self, shares: u64, at_least: (u64, u64)) -> R<(u64, u64)> {
        let (x, y, fx, fy, t) = (self.p.x, self.p.y, self.p.fx, self.p.fy, self.p.t);
        let dx = math::mul_div_floor64(x, shares, t) as u64;
        let dy = math::mul_div_floor64(y, shares, t) as u64;
        let dfx = math::mul_div_floor64(fx, shares, t) as u64;
        let dfy = math::mul_div_floor64(fy, shares, t) as u64;
        if x - dx < math::minx(self.m.bp) || y - dy < math::MINY {
            return Err("pool too small");
        }
        let gets = (add(dx, dfx)?, add(dy, dfy)?);
        if gets.0 < at_least.0 || gets.1 < at_least.1 {
            return Err("too little");
        }
        self.p.x -= dx;
        self.p.y -= dy;
        self.p.fx -= dfx;
        self.p.fy -= dfy;
        self.p.t -= shares;
        let leg = Leg {
            w: "exit",
            mk: self.id(),
            bq: Some(gets),
            ..Default::default()
        };
        let own = Address::own(self.ex);
        debit_spot(
            self.w,
            self.sender,
            self.m.share_token,
            &own,
            shares,
            TERMS_OWN,
            &leg,
        )?;
        self.w.burn(self.m.share_token, shares);
        let pool = self.pool_at();
        pay_person(self.w, self.m.base, &pool, self.sender, gets.0, &leg);
        pay_person(self.w, self.m.quote, &pool, self.sender, gets.1, &leg);
        Ok(gets)
    }
}

fn amount_of(v: u128) -> R<u64> {
    amount(v)
}

/// Rule 4.
pub fn enter_pool<W: World>(
    w: &mut W,
    market: u32,
    base: u64,
    quote: u64,
    at_least: u64,
) -> R<EnterOut> {
    enter_pool_as(w, market, base, quote, at_least, false)
}

/// Rule 4; `trial`: as a trial of its own legs (K1b).
///
/// STAGE 2 (`actions-2.md` at rule 4, "ONE RULE FOR BOTH ENTRIES"): the
/// clock step, then K1, WHATEVER THE AMOUNTS (the sender's own position
/// covered like any other; none in a trial), the same two as
/// [`enter_in_proportion`]'s; then rule 4's entry on the rows they leave.
/// An entry of two amounts exactly in proportion covers first too.
pub(crate) fn enter_pool_as<W: World>(
    w: &mut W,
    market: u32,
    base: u64,
    quote: u64,
    at_least: u64,
    trial: bool,
) -> R<EnterOut> {
    let mut act = Act::new(w, market)?;
    act.trial = trial;
    act.tried = Some(debt::Tried::Enter {
        market,
        base,
        quote,
        at_least,
    });
    act.k1_steps(false)?;
    if base == 0 && quote == 0 {
        return Err("zero amount");
    }
    let out = act.enter(base, quote, at_least)?;
    act.done()?;
    Ok(out)
}

/// THE POOL'S PROPORTION is that of its ROWS: reserve plus fee pot of each
/// token, `(RX, RY)` (rule 4, TS A1). The one measure of rule 4's
/// conversion and of rule 4b.
pub fn pool_totals(p: &PoolRow) -> (u128, u128) {
    (p.x as u128 + p.fx as u128, p.y as u128 + p.fy as u128)
}

/// Rule 4b on the two rows it is answered from: the LEAST amount of the
/// market's other token with which `amount` of `token` is not in excess by
/// rule 4's own first test, `amount * R_other <= answer * R_token`:
/// `ceil(amount * R_other / R_token)`. Entered together the two make no
/// conversion leg: they are in proportion, or the other token is over by
/// less than one atom, and rule 4 converts whole atoms and never past the
/// proportion.
pub fn proportion(m: &MarketRow, p: &PoolRow, token: u32, amount: u64) -> R<u64> {
    let (rx, ry) = pool_totals(p);
    let (of_token, of_other) = if token == m.base {
        (rx, ry)
    } else if token == m.quote {
        (ry, rx)
    } else {
        return Err(NOT_ITS_TOKEN);
    };
    if amount == 0 {
        return Err("zero amount");
    }
    math::mul_div_ceil(amount as u128, of_other, of_token)
        .and_then(math::narrow)
        .ok_or(OVERFLOW)
}

/// Rule 4b, A READ: the market's row and its pool's row, each by its key,
/// and nothing else. No row is written, no transfer and no event sent,
/// nothing is handed to the index; the sender and the time are not asked.
pub fn in_proportion<W: World>(w: &mut W, market: u32, token: u32, amount: u64) -> R<u64> {
    let m = w.market(market).ok_or(NO_MARKET)?;
    let p = w.pool(market).ok_or(NO_MARKET)?;
    proportion(&m, &p, token, amount)
}

/// Rule 4c: rule 4's entry of `amount` of `token` and of rule 4b's figure
/// for it of the market's other token, where that figure is at most
/// `at_most`. It takes the proportion itself, on the rows in hand: the
/// figure is [`proportion`]'s (rule 4b's own function), the entry
/// [`Act::enter`]'s (rule 4's). The refusals in their order: `no market`,
/// `not this market's token`, `zero amount`, `overflow`, `too much`; then
/// rule 4's with the two amounts. Nothing is sold: [`Act::enter_with_no_leg`].
///
/// STAGE 2 (`actions-2.md` at rule 4, "RULE 4c UNDER STAGE 2"), in order:
/// (i) the three refusals that read no figure, before anything of stage 2
/// is read; (ii) WHAT THE ACTION DOES FIRST OF ITS OWN: the market's clock
/// step (C1, with K1c when interest was due) and then K1, the sender's own
/// position covered like any other, the two together at most
/// `coversPerAction` steps; (iii) the figure, OF THE ROWS (ii) LEAVES: the
/// state the entry is made in (`overflow`, `too much`); (iv) rule 4's entry
/// of exactly the two amounts, with no cover of its own; (v) 4n. The figure
/// is of the market's own row (reserve and fee pot), never of the pool's
/// balance at the token service, which is less what is lent.
pub fn enter_in_proportion<W: World>(
    w: &mut W,
    market: u32,
    token: u32,
    amount: u64,
    at_most: u64,
) -> R<EnterOut> {
    let mut act = Act::quiet(w, market)?;
    // (i) Rule 4b's refusals that read no figure.
    match proportion(&act.m, &act.p, token, amount) {
        Err(text) if text != OVERFLOW => return Err(text),
        _ => {}
    }
    // (ii) The clock step, then K1.
    act.clock_step()?;
    act.k1_steps(false)?;
    // (iii) The figure, from the rows they left.
    let other = proportion(&act.m, &act.p, token, amount)?;
    if other > at_most {
        return Err(TOO_MUCH);
    }
    let (base, quote) = if token == act.m.base {
        (amount, other)
    } else {
        (other, amount)
    };
    let out = act.enter_with_no_leg(base, quote)?;
    act.done()?;
    Ok(out)
}

/// Rule 5; behind the bit QUEUE, rule 18 in its place: the shares join
/// the exit queue and nothing is paid yet (`at_least` is not read; the
/// answer is then (0, 0)).
pub fn exit_pool<W: World>(
    w: &mut W,
    market: u32,
    shares: u64,
    at_least: (u64, u64),
) -> R<(u64, u64)> {
    let mut act = Act::new(w, market)?;
    let mine = spot(act.ex, act.sender);
    if shares == 0 || act.w.look(act.m.share_token, &mine).amount < shares {
        return Err("insufficient shares");
    }
    if act.open & part::QUEUE != 0 {
        act.exit_queued(shares)?;
        act.done()?;
        return Ok((0, 0));
    }
    let out = act.exit(shares, at_least)?;
    act.done()?;
    Ok(out)
}

/// The argument checks of rule 6, in its order, the market being known.
/// (T0: no rule reads the time for an order.)
pub fn place_checks(o: &OrderIn) -> R<()> {
    if o.mode != 0 {
        return Err(MARGIN);
    }
    if o.side > 1 {
        return Err("bad side");
    }
    // 0 takes and rests, 1 only rests, 2 is an order of kind LEND (6L).
    if o.kind > lend::KIND_LEND {
        return Err("bad kind");
    }
    if o.amount == 0 {
        return Err("zero amount");
    }
    if !o.limit.valid() || math::back(o.side == math::BUY, o.limit).is_none() {
        return Err("bad price");
    }
    Ok(())
}

/// Rule 6.
pub fn place_limit<W: World>(w: &mut W, o: &OrderIn) -> R<PlaceOut> {
    place_limit_as(w, o, false)
}

/// Rule 6; `trial`: as a trial of its own legs (K1b).
pub(crate) fn place_limit_as<W: World>(w: &mut W, o: &OrderIn, trial: bool) -> R<PlaceOut> {
    let mut act = Act::new(w, o.market)?;
    act.trial = trial;
    act.tried = Some(debt::Tried::Place(*o));
    if o.mode != 0 && act.open & part::MARGIN != 0 {
        // 6m (D17). Any mode but 0 is margin mode.
        return Err("margin cannot rest");
    }
    place_checks(o)?;
    let out = act.place(o)?;
    act.done()?;
    Ok(out)
}

/// The argument checks of rule 9 for a take from the spot row: any other
/// mode is `margin not open` here (while the part MARGIN is open
/// [`take`] goes by 9m instead).
pub fn take_checks(mode: u8, side: u8, amount: u64, worst: Ratio) -> R<()> {
    if mode != 0 {
        return Err(MARGIN);
    }
    take_args(side, amount, worst)
}

/// The argument checks rule 9 and 9m share.
fn take_args(side: u8, amount: u64, worst: Ratio) -> R<()> {
    if side > 1 {
        return Err("bad side");
    }
    if amount == 0 {
        return Err("zero amount");
    }
    if !worst.valid() {
        return Err("bad price");
    }
    Ok(())
}

/// Rule 9. `no market`; C1; then by mode.
pub fn take<W: World>(
    w: &mut W,
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: Ratio,
    at_least: u64,
) -> R<TakeOut> {
    take_as(w, market, mode, side, amount, worst, at_least, false)
}

/// Rule 9; `trial`: as a trial of its own legs (K1b).
#[allow(clippy::too_many_arguments)]
pub(crate) fn take_as<W: World>(
    w: &mut W,
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: Ratio,
    at_least: u64,
    trial: bool,
) -> R<TakeOut> {
    let mut act = Act::new(w, market)?;
    act.trial = trial;
    act.tried = Some(debt::Tried::Take {
        market,
        mode,
        side,
        amount,
        worst,
        at_least,
    });
    if mode != 0 && act.open & part::MARGIN != 0 {
        // 9m. Any mode but 0 is margin mode.
        act.margin = true;
        take_args(side, amount, worst)?;
    } else {
        take_checks(mode, side, amount, worst)?;
    }
    let out = act.take(side, amount, worst, at_least)?;
    act.done()?;
    Ok(out)
}

/// `no order`, `not owner`; the order's market, and whether it is of
/// kind LEND.
fn own_order<W: World>(w: &mut W, order: u64) -> R<(u32, bool)> {
    let o = w.order(order).ok_or("no order")?;
    if o.owner != w.sender() {
        return Err("not owner");
    }
    Ok((o.market, o.kind == lend::KIND_LEND))
}

/// Rules 7 and 8. C1's list: no clock step for an order that is not of
/// kind LEND; 7L: C1 first for one that is.
pub fn cancel_or_claim<W: World>(w: &mut W, order: u64, claim: bool) -> R<()> {
    let (market, lend) = own_order(w, order)?;
    let mut act = if lend {
        Act::new(w, market)?
    } else {
        Act::quiet(w, market)?
    };
    act.cancel_or_claim(order, claim)?;
    act.done()
}

/// Rule 7b: how many orders it cancelled, and whether an order of the
/// sender's in the market lies beyond the last one it judged. It examines
/// the first 64 of them and reads no further ([`Act::mine`]). 7L: C1 when
/// an order of kind LEND is AMONG THOSE IT EXAMINES.
pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<CancelAllOut> {
    let mut act = Act::quiet(w, market)?;
    let (mine, beyond) = act.mine();
    let lends = mine.iter().any(|o| o.kind == lend::KIND_LEND);
    if lends {
        act.clock_step()?;
    }
    let out = act.cancel_all(&mine, lends, beyond)?;
    act.done()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world that only says who sent the action and records transfers.
    struct Sender {
        sender: AccountNumber,
        sent: Vec<(Address, Address, u64)>,
    }

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    #[rustfmt::skip]
    impl World for Sender {
        fn ex(&self) -> AccountNumber { account("ex") }
        fn sender(&self) -> AccountNumber { self.sender }
        fn now(&self) -> u32 { 0 }
        fn config(&mut self) -> ConfigRow { unimplemented!() }
        fn put_config(&mut self, _: &ConfigRow) { unimplemented!() }
        fn market(&mut self, _: u32) -> Option<MarketRow> { unimplemented!() }
        fn put_market(&mut self, _: &MarketRow) { unimplemented!() }
        fn market_of_pair(&mut self, _: u32, _: u32, _: u32) -> bool { unimplemented!() }
        fn pool(&mut self, _: u32) -> Option<PoolRow> { unimplemented!() }
        fn put_pool(&mut self, _: &PoolRow) { unimplemented!() }
        fn accepted(&mut self, _: u32) -> bool { unimplemented!() }
        fn set_accepted(&mut self, _: u32, _: u32) { unimplemented!() }
        fn share_of(&mut self, _: u32) -> u32 { unimplemented!() }
        fn next_seq(&mut self) -> u64 { unimplemented!() }
        fn head(&mut self, _: u32, _: u8, _: u32) -> Option<LevelRow> { unimplemented!() }
        fn put_head(&mut self, _: &LevelRow) { unimplemented!() }
        fn del_head(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<GenRow> { unimplemented!() }
        fn put_gen(&mut self, _: &GenRow) { unimplemented!() }
        fn del_gen(&mut self, _: &GenRow) { unimplemented!() }
        fn book_add(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn book_del(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn best(&mut self, _: u32, _: u8) -> Option<u32> { unimplemented!() }
        fn best_beyond(&mut self, _: u32, _: u8, _: u32) -> Option<u32> { unimplemented!() }
        fn order(&mut self, _: u64) -> Option<OrderRow> { unimplemented!() }
        fn put_order(&mut self, _: &OrderRow) { unimplemented!() }
        fn del_order(&mut self, _: &OrderRow) { unimplemented!() }
        fn orders_of(&mut self, _: AccountNumber, _: u32, _: usize) -> Vec<OrderRow> { unimplemented!() }
        fn config2(&mut self) -> Config2Row { unimplemented!() }
        fn put_config2(&mut self, _: &Config2Row) { unimplemented!() }
        fn params(&mut self, _: u32) -> Option<MarginParams> { unimplemented!() }
        fn put_params(&mut self, _: u32, _: &MarginParams) { unimplemented!() }
        fn clock(&mut self, _: u32) -> Option<ClockRow> { unimplemented!() }
        fn put_clock(&mut self, _: &ClockRow) { unimplemented!() }
        fn position(&mut self, _: AccountNumber, _: u32) -> Option<PositionRow> { unimplemented!() }
        fn put_position(&mut self, _: &PositionRow) { unimplemented!() }
        fn del_position(&mut self, _: AccountNumber, _: u32) { unimplemented!() }
        fn weak(&mut self, _: u32, _: u8, _: u32) -> Option<PositionRow> { unimplemented!() }
        fn debt(&mut self, _: u32, _: u8) -> Option<DebtRow> { unimplemented!() }
        fn put_debt(&mut self, _: &DebtRow) { unimplemented!() }
        fn lend_gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<LendGenRow> { unimplemented!() }
        fn put_lend_gen(&mut self, _: &LendGenRow) { unimplemented!() }
        fn del_lend_gen(&mut self, _: &LendGenRow) { unimplemented!() }
        fn lend_levels(&mut self, _: u32, _: u8, _: u32, _: u32, _: bool, _: u32) -> Vec<LendGenRow> { unimplemented!() }
        fn lend_order(&mut self, _: u64) -> Option<LendOrderRow> { unimplemented!() }
        fn put_lend_order(&mut self, _: &LendOrderRow) { unimplemented!() }
        fn del_lend_order(&mut self, _: &LendOrderRow) { unimplemented!() }
        fn queue(&mut self, _: u32) -> Option<QueueRow> { unimplemented!() }
        fn put_queue(&mut self, _: &QueueRow) { unimplemented!() }
        fn qgen(&mut self, _: u32, _: u32) -> Option<QGenRow> { unimplemented!() }
        fn put_qgen(&mut self, _: &QGenRow) { unimplemented!() }
        fn del_qgen(&mut self, _: &QGenRow) { unimplemented!() }
        fn newest_qgen(&mut self, _: u32) -> Option<u32> { unimplemented!() }
        fn exit(&mut self, _: AccountNumber, _: u32) -> Option<ExitRow> { unimplemented!() }
        fn put_exit(&mut self, _: &ExitRow) { unimplemented!() }
        fn del_exit(&mut self, _: &ExitRow) { unimplemented!() }
        fn token(&mut self, _: u32) -> Option<TokenInfo> { unimplemented!() }
        fn accept(&mut self, _: u32) { unimplemented!() }
        fn look(&mut self, _: u32, _: &Address) -> Look { unimplemented!() }
        fn transfer(&mut self, _: u32, from: &Address, to: &Address, amount: u64, _: u8, _: &Leg) { self.sent.push((*from, *to, amount)); }
        fn open_row(&mut self, _: u32, _: &Address, _: u8) { unimplemented!() }
        fn new_share_token(&mut self, _: u8) -> u32 { unimplemented!() }
        fn mint(&mut self, _: u32, _: u64) { unimplemented!() }
        fn burn(&mut self, _: u32, _: u64) { unimplemented!() }
        fn emit(&mut self, _: Event) { unimplemented!() }
        fn index(&mut self, _: crate::index::Record) { unimplemented!() }
    }

    /// S1: the one debit of a spot row refuses any owner but the sender,
    /// and sends nothing then. (No action asks it for another account's
    /// row, so no chain test can reach the refusal.)
    #[test]
    fn a_spot_row_is_debited_only_in_its_owners_action() {
        let (alice, bob) = (account("alice"), account("bob"));
        let mut w = Sender {
            sender: alice,
            sent: Vec::new(),
        };
        let to = pool_row(account("ex"), 1);
        assert_eq!(
            debit_spot(&mut w, bob, 7, &to, 5, TERMS_POOL, &Leg::default()),
            Err("fault: spot")
        );
        assert!(
            w.sent.is_empty(),
            "funds left another account's spot row: {:?}",
            w.sent
        );
        assert_eq!(
            debit_spot(&mut w, alice, 7, &to, 5, TERMS_POOL, &Leg::default()),
            Ok(())
        );
        assert_eq!(w.sent, vec![(spot(account("ex"), alice), to, 5)]);
    }

    /// S2: the one debit of a margin row refuses any owner but the
    /// sender and the position the action is covering, and sends nothing
    /// then. (The rules ask it for another account's row only with that
    /// account named as covered, so no chain test can reach the refusal.)
    #[test]
    fn a_margin_row_is_debited_only_in_its_owners_action_or_its_own_cover() {
        let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
        let mut w = Sender {
            sender: alice,
            sent: Vec::new(),
        };
        let to = pool_row(account("ex"), 1);
        let leg = Leg::default();
        // Nobody is being covered; and somebody else is.
        for covered in [None, Some(carol), Some(alice)] {
            assert_eq!(
                debit_margin(&mut w, bob, 1, 7, &to, 5, TERMS_POOL, &leg, covered),
                Err("fault: margin"),
                "bob's row, covering {covered:?}"
            );
        }
        assert!(
            w.sent.is_empty(),
            "funds left another account's margin row: {:?}",
            w.sent
        );
        assert_eq!(
            debit_margin(&mut w, alice, 1, 7, &to, 5, TERMS_POOL, &leg, None),
            Ok(())
        );
        // The position being covered pays its own cover, whoever sent the action.
        assert_eq!(
            debit_margin(&mut w, bob, 1, 7, &to, 3, TERMS_POOL, &leg, Some(bob)),
            Ok(())
        );
        assert_eq!(
            w.sent,
            vec![
                (margin_row(account("ex"), alice, 1), to, 5),
                (margin_row(account("ex"), bob, 1), to, 3)
            ]
        );
    }
}
