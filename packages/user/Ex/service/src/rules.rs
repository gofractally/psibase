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

use crate::math::{self, Price, Ratio, ASK, BID};
use crate::tables::*;
use core::cmp::Ordering;
use ex_model::clock::{self, Band, Schedule};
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
pub const OFF_GRID: &str = "not on the grid at this distance from the average";

/// The kinds of `ex`'s rows in the token service, and their terms.
pub const KIND_SPOT: u8 = 16;
pub const KIND_MARGIN: u8 = 17;
pub const KIND_POOL: u8 = 18;
pub const KIND_LEVEL: u8 = 19;
pub const KIND_PAID: u8 = 22;
pub const TERMS_SPOT: u8 = 0x23;
pub const TERMS_POOL: u8 = 0x21;
pub const TERMS_LEVEL: u8 = 0x01;
pub const TERMS_PAID: u8 = 0x21;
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
            "cover" => "Forced cover",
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
    /// 18: what a claim left unpaid on an order, the absolute value.
    OrderUnpaid {
        account: AccountNumber,
        order: u64,
        market: u32,
        unpaid: u64,
    },
    /// The whole configuration: the level limit and the least take.
    ConfigChanged(u32, u64),
    /// 8: a market's clock as a clock step left it.
    ClockChanged(ClockRow),
    /// 9: a market's surcharge pots after an action that moved them.
    SurchargeChanged(SurchargeRow),
    /// 16: a market's figures (0: the defaults).
    ParamsChanged(u32, crate::MarginParams),
    /// 17: the parts open, and the parts this build has.
    OpenChanged(u32, u32),
    /// 10, to the account: its margin rows of a market (base, quote), its
    /// position (none: nothing is owed) and the figure a cover wrote on
    /// its group (0: none) after an action that changed any of them.
    PositionChanged {
        account: AccountNumber,
        market: u32,
        held: [u64; 2],
        pos: Option<PositionRow>,
        ratio: [u64; 4],
    },
    /// 7: the no-chase row a cover wrote, whole.
    ChaseChanged(ChaseRow),
    /// 13: one purchase a cover made.
    CoverMade {
        market: u32,
        token: u32,
        cause: u8,
        time: u32,
        bought: u64,
        sold: u64,
        fee: u64,
        charge: u64,
        from_pool: u64,
        crossed: u64,
        part_ppm: u32,
        accounts: u32,
        seq: u64,
    },
    /// 15, to the account: what it handed over for its group's covers.
    Covered {
        account: AccountNumber,
        market: u32,
        token: u32,
        sold: u64,
        repaid: u64,
        charge: u64,
        covers: u32,
        time: u32,
        seq: u64,
    },
    /// 11: a token's debt in a market, the row whole.
    DebtChanged(DebtRow),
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
    /// The next trade's `seq` (block number << 32 | its number in the
    /// block), not yet taken; and the one after the last taken, written.
    fn seq(&mut self) -> u64;
    fn put_seq(&mut self, next: u64);
    /// The next trade's `seq`, taken.
    fn next_seq(&mut self) -> u64 {
        let seq = self.seq();
        self.put_seq(seq + 1);
        seq
    }

    // The protections' rows (`two`).
    /// The parts open and the defaults; the build's own where no row is.
    fn config2(&mut self) -> Config2Row;
    fn put_config2(&mut self, c: &Config2Row);
    fn params(&mut self, market: u32) -> Option<crate::MarginParams>;
    fn put_params(&mut self, market: u32, p: &crate::MarginParams);
    fn clock(&mut self, market: u32) -> Option<ClockRow>;
    fn put_clock(&mut self, c: &ClockRow);
    /// A market's surcharge pots; none: both are 0.
    fn surcharge(&mut self, market: u32) -> Option<SurchargeRow>;
    fn put_surcharge(&mut self, s: &SurchargeRow);

    // Margin, part 2 (`margin`).
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow>;
    fn put_position(&mut self, p: &PositionRow);
    fn del_position(&mut self, p: &PositionRow);
    fn step(&mut self, market: u32, token: u32, step: i32) -> Option<StepRow>;
    fn put_step(&mut self, s: &StepRow);
    fn del_step(&mut self, s: &StepRow);
    /// The first occupied step of a token owed in a market at or above a
    /// rung: the first row of the table's own key from (market, token, rung).
    fn step_from(&mut self, market: u32, token: u32, rung: u32) -> Option<StepRow>;

    // Margin, part 3 (`cover`).
    /// A group covered whole, by its key (market, token owed, rung, round).
    fn closed(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow>;
    fn put_closed(&mut self, c: &ClosedRow);
    fn del_closed(&mut self, c: &ClosedRow);
    /// The first group covered whole of a market at or after (token,
    /// rung, round): the first row of the table's own key from there.
    fn closed_from(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow>;
    /// The last group covered whole of one step at or under `round`.
    fn closed_back(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow>;
    /// The no-chase row of the token a cover bought from the pool.
    fn chase(&mut self, market: u32, token: u32) -> Option<ChaseRow>;
    fn put_chase(&mut self, c: &ChaseRow);
    /// What the covered have not handed over of a token, and what the
    /// pool's row owes the row the orders are paid from.
    fn owed(&mut self, market: u32, token: u32) -> Option<OwedRow>;
    fn put_owed(&mut self, o: &OwedRow);
    fn del_owed(&mut self, o: &OwedRow);
    /// The first member of a group (market, token owed, step, round) at
    /// or after (covers seen, account): the first row of the positions'
    /// second key from there, within the group.
    fn member_from(
        &mut self,
        group: (u32, u32, i32, u32),
        seen: u32,
        account: AccountNumber,
    ) -> Option<PositionRow>;
    /// The member of a group furthest behind.
    fn member_first(
        &mut self,
        market: u32,
        token: u32,
        step: i32,
        round: u32,
    ) -> Option<PositionRow> {
        self.member_from((market, token, step, round), 0, AccountNumber::new(0))
    }
    /// What the action notes of its covers: kept by the copy an action is
    /// tried on; a world that is no such copy keeps none.
    fn cover_notes(&mut self) -> Option<&mut crate::cover::Notes> {
        None
    }
    fn debt(&mut self, market: u32, token: u32) -> Option<DebtRow>;
    fn put_debt(&mut self, d: &DebtRow);

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow>;
    fn put_head(&mut self, h: &LevelRow);
    fn del_head(&mut self, market: u32, side: u8, rank: u32);
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow>;
    fn put_gen(&mut self, g: &GenRow);
    fn del_gen(&mut self, g: &GenRow);
    /// The book: the levels whose open generation has shares.
    fn book_add(&mut self, market: u32, side: u8, rank: u32);
    fn book_del(&mut self, market: u32, side: u8, rank: u32);
    /// The best level of a side from a rank on: the highest bid at or
    /// under `rank`, the lowest ask at or over it. One read of the book's
    /// own key.
    fn best_from(&mut self, market: u32, side: u8, rank: u32) -> Option<u32>;
    /// The best level of a side: the highest bid, the lowest ask.
    fn best(&mut self, market: u32, side: u8) -> Option<u32> {
        let from = if side == BID { u32::MAX } else { 0 };
        self.best_from(market, side, from)
    }

    fn order(&mut self, id: u64) -> Option<OrderRow>;
    fn put_order(&mut self, o: &OrderRow);
    fn del_order(&mut self, o: &OrderRow);
    /// An account's orders of a market, lowest id first.
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow>;

    // The token service, asked as `ex`.
    fn token(&mut self, id: u32) -> Option<TokenInfo>;
    fn accept(&mut self, token: u32);
    fn look(&mut self, token: u32, at: &Address) -> Look;
    /// On the chain the token service makes the transfer or stops the
    /// whole action. A trial copy answers `insufficient funds` where the
    /// row it has in memory is short, so that the copy can be dropped.
    fn transfer(
        &mut self,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        terms: u8,
        leg: &Leg,
    ) -> R<()>;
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
        sender: AccountNumber::new(0),
        line: crate::index::LINE_NONE,
        order: 0,
        pooled: None,
        loan: None,
    }
}

fn add(a: u64, b: u64) -> R<u64> {
    a.checked_add(b).ok_or(OVERFLOW)
}

fn amount(v: u128) -> R<u64> {
    math::narrow(v).ok_or(OVERFLOW)
}

/// One transfer by `ex`. A transfer of nothing is not made.
pub(crate) fn send<W: World>(
    w: &mut W,
    token: u32,
    from: &Address,
    to: &Address,
    amount: u64,
    terms: u8,
    leg: &Leg,
) -> R<()> {
    if amount != 0 {
        w.transfer(token, from, to, amount, terms, leg)?;
    }
    Ok(())
}

/// RULE S1, THE ONE DEBIT OF A SPOT ROW. `ex` takes funds out of
/// SPOT(owner) only inside an action whose sender is `owner`. No other
/// function of this build names a spot row as `from`.
pub(crate) fn debit_spot<W: World>(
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
    send(w, token, &from, to, amount, terms, leg)
}

/// E6: everything `ex` pays a person goes to that person's spot row.
fn pay_person<W: World>(
    w: &mut W,
    token: u32,
    from: &Address,
    person: AccountNumber,
    amount: u64,
    leg: &Leg,
) -> R<()> {
    let to = spot(w.ex(), person);
    send(w, token, from, &to, amount, TERMS_SPOT, leg)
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
    w.emit(Event::ConfigChanged(n, c.min_take));
    Ok(())
}

/// Rule 11b: the least take (point 6, (b)). Any number: the least is
/// `max(1, n)` atoms, held to one whole token ([`math::least_take`]).
pub fn set_min_take<W: World>(w: &mut W, n: u64) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    let mut c = w.config();
    c.min_take = n;
    w.put_config(&c);
    w.emit(Event::ConfigChanged(c.max_levels, n));
    Ok(())
}

/// Rule 3.
/// A market's name of a token as it is kept: capitals A to Z and digits
/// (`bad name`); its length is the type's bound, held where it is packed.
/// None and the empty text are the same: no name.
pub fn name_of(name: crate::Name) -> R<crate::Name> {
    let Some(name) = name.filter(|n| !n.0.is_empty()) else {
        return Ok(None);
    };
    let good = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit();
    if name.0.len() > crate::NAME_BYTES || !name.0.bytes().all(good) {
        return Err("bad name");
    }
    Ok(Some(name))
}

pub fn create_market<W: World>(
    w: &mut W,
    base: u32,
    quote: u32,
    base_amount: u64,
    quote_amount: u64,
    fee_ppm: u32,
    names: (crate::Name, crate::Name),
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
    // Point (e), THE NAMES: asked with the arguments' form, after the fee
    // and before anything is read of what exists or of funds.
    let (base_name, quote_name) = (name_of(names.0)?, name_of(names.1)?);
    if w.market_of_pair(base.min(quote), base.max(quote), fee_ppm) {
        return Err("market exists");
    }
    let bp = tb.precision;
    if base_amount < math::MIN_RESERVE || quote_amount < math::MIN_RESERVE {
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
    pay_person(w, share_token, &Address::own(ex), sender, shares, &leg)?;
    let m = MarketRow {
        id,
        base,
        quote,
        bp,
        fee_ppm,
        share_token,
        lo: base.min(quote),
        hi: base.max(quote),
        qp: tq.precision,
        base_name,
        quote_name,
    };
    let p = PoolRow {
        id,
        x: base_amount,
        y: quote_amount,
        fx: 0,
        fy: 0,
        t: shares,
        k: base_amount as u128 * quote_amount as u128,
        unclaimed_base: 0,
        unclaimed_quote: 0,
        next_g: 0,
        handed: 1,
    };
    w.put_market(&m);
    w.put_pool(&p);
    w.emit(Event::MarketCreated(m, side_pool));
    let now = w.now();
    // Its figures and its clock (events 16 and 8, before the pool's).
    crate::two::created(w, &p, now)?;
    // The maker's own line: the creation is the pool's first entry.
    w.index(crate::index::Record {
        sender,
        line: crate::index::LINE_ENTERED,
        pooled: Some(crate::index::Pooled {
            base: base_amount,
            quote: quote_amount,
        }),
        ..pool_record(&p, now)
    });
    w.emit(Event::PoolChanged(p.clone(), now));
    // Margin, part 2: the two tokens' debt rows are made with the market
    // (event 11 after the pool's).
    if let Some(mut debts) = crate::margin::clock_rows(w, &p, now, false)? {
        debts.write(w);
    }
    Ok(id)
}

/// What the legs of a take did.
#[derive(Default, Debug)]
pub struct Legs {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    /// The part of `fee` above the market's fee: the pool legs' surcharge.
    pub surcharge: u64,
    /// The speed limit cut the last round's pool leg.
    pub band_cut: bool,
    /// Why base was left (rule 9's `stopped`): 0, 1 the level limit, 3 the
    /// speed limit left pool trade undone.
    pub stopped: u8,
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
    pub stopped: u8,
    pub surcharge: u64,
    /// Margin: what the take borrowed and what it paid back.
    pub borrowed: u64,
    pub repaid: u64,
    /// Margin, part 3: the forced covers made before the take's own effect.
    pub covers: u32,
}

/// PART 1'S PROTECTIONS as they stand for an action's pool legs: the slow
/// average and one deviation as the action's clock step left them, the
/// market's speed and cap.
#[derive(Clone, Copy, Debug)]
pub struct Guard {
    slow: i64,
    one: u64,
    speed: u32,
    cap: u32,
}

/// A pool leg's fee on `a` at its band's `rate`, and the part of it above
/// the market's fee `ppm` (the tested split: the market's part is
/// `floor(fee * ppm / rate)`).
pub fn pool_fee(a: u64, rate: u64, ppm: u32) -> (u64, u64) {
    let fee = math::fee(a, rate as u32);
    let own = if rate <= ppm as u64 {
        fee
    } else {
        (fee as u128 * ppm as u128 / rate as u128) as u64
    };
    (fee, fee - own)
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
    /// The part of `fee` above the market's fee: the pool legs' surcharge.
    /// (Not in the action's result, whose shape is declared: for a quote.)
    pub surcharge: u64,
    /// Margin: what the order borrowed and what it paid back.
    pub borrowed: u64,
    pub repaid: u64,
    /// Margin, part 3: the forced covers made before the order's own effect.
    pub covers: u32,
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
    // What it earned since it joined or was last paid ([`paid_up`]), and
    // what a claim paid in part left unpaid.
    let claimable = math::earned(o.s, g.acc, o.acc0)
        .and_then(|e| e.checked_add(o.unpaid))
        .ok_or(OVERFLOW)?;
    if claimable > g.due {
        // A level never draws on another's proceeds (D 1.4).
        return Err("fault: due");
    }
    Ok((left, claimable))
}

/// RULE 8's LAST LINE (2026-12-19): an order that was PAID stands at its
/// level's `acc` from then on. So what [`order_figures`] works out is
/// only what the order earned since it was last paid: a part of the
/// generation's `due`, which fits a u64. A figure "since it joined" is
/// never formed (it passes a u64 honestly: an ask of 3 atoms at the
/// grid's top earns up to 3 times a u64's worth, and `claim` and `cancel`
/// of that order were `overflow` for good). There is no "taken so far" to
/// take off: the row holds none. (A claim that would pay nothing is
/// `nothing done` and writes nothing, so the part of an atom an order has
/// earned goes on adding up. An order that leaves says the level's `acc`
/// in its last event, paid or not.)
fn paid_up(o: &mut OrderRow, acc: u128) {
    o.acc0 = acc;
}

/// What a LIVE order has left in its generation and what a claim or a
/// cancel PAYS it now: (remaining, paid). SHOWN = PAID: this is also the
/// order's "to collect" in the queries, and what a view works out from
/// the generation's `levelChanged` (`due` when `n` is 1, else by shares).
///
/// POINT 6, 3: an order ALONE in its generation is paid ALL the
/// generation is due, by every claim and by its cancel: the takers
/// paid it for this order's fills and for nobody else's (each part
/// fill is paid for rounded up to an atom, and the figure by shares
/// rounds that atom away again). With several orders in the
/// generation each is paid by its shares ([`order_figures`]), and
/// the one that is left alone in the end is paid what the others'
/// rounding left: nothing of `due` is left to sweep. The test of
/// [`order_figures`] comes first: `overflow` and `fault: due` are
/// refused as before.
pub fn order_pays(o: &OrderRow, g: &GenRow) -> R<(u64, u64)> {
    let (left, by_shares) = order_figures(o, g)?;
    Ok((left, if g.n == 1 { g.due } else { by_shares }))
}

/// ONE ACTION ON ONE MARKET: the market's rows in hand, written once when
/// the action is done, with its events and the PAID check.
pub struct Act<'a, W: World> {
    pub w: &'a mut W,
    pub(crate) ex: AccountNumber,
    pub(crate) sender: AccountNumber,
    pub(crate) now: u32,
    pub m: MarketRow,
    pub p: PoolRow,
    before: PoolRow,
    /// The market's surcharge pots, written with the pool's row.
    pub s: SurchargeRow,
    s_before: SurchargeRow,
    /// The configuration's level limit: the most levels a take may fill,
    /// and a forced cover's purchase (`buy_exact` in cover.rs).
    pub(crate) max_levels: u32,
    /// The configuration's least take, atoms ([`math::least_take`]).
    min_take: u64,
    pub(crate) paid_touched: bool,
    /// `levelChanged`: one per generation, its final figures.
    levels: Vec<GenRow>,
    /// `orderChanged` of the sender's own orders, and the action's one
    /// `traded`, sent after the levels (section 5: 0, 1, 2, 4, 3, 5, 6).
    orders: Vec<(OrderRow, bool)>,
    tape: Option<Event>,
    /// The seq of the action's trade, once it is known to trade ([`Act::trade`]).
    seq: Option<u64>,
    /// The SENDER's own line for the index service (`index::Record.line`):
    /// a take or a placing that traded, or proceeds paid to them.
    pub(crate) line: u8,
    /// The order of that line: the one a placing left resting, or the one
    /// a claim or a cancel paid. 0: none, and the orders of a `cancelAll`.
    line_order: u64,
    /// The side of a line that is of no trade (a margin placing that only
    /// borrowed: the resting order's).
    line_side: u8,
    /// The proceeds this action paid the sender from PAID: (base, quote).
    /// (Of a move: the atoms moved, under the token moved.)
    pub(crate) paid: (u64, u64),
    /// What the sender's entry paid into the pool, or their exit was paid
    /// out of it: (base, quote). Their line (`index::LINE_ENTERED`,
    /// `LINE_EXITED`).
    pooled: (u64, u64),
    /// Without funds, PAID check or transfers: the query's "what would it do".
    pub dry: bool,
    /// Margin, part 2: whether the part is open; the market's two debt
    /// rows once the action has them in hand; the sender's own margin
    /// action's notes.
    pub(crate) margin_open: bool,
    pub(crate) debts: Option<crate::margin::Debts>,
    pub(crate) mg: Option<crate::margin::Notes>,
}

impl<'a, W: World> Act<'a, W> {
    pub fn new(w: &'a mut W, market: u32) -> R<Act<'a, W>> {
        let m = w.market(market).ok_or(NO_MARKET)?;
        let p = w.pool(market).ok_or(NO_MARKET)?;
        let config = w.config();
        let (max_levels, min_take) = (config.max_levels, config.min_take);
        let s = crate::two::pot_of(w, market);
        let margin_open = crate::two::is_open(w, crate::two::part::MARGIN);
        Ok(Act {
            ex: w.ex(),
            sender: w.sender(),
            now: w.now(),
            w,
            m,
            before: p.clone(),
            p,
            s,
            s_before: s,
            max_levels,
            min_take,
            paid_touched: false,
            levels: Vec::new(),
            orders: Vec::new(),
            tape: None,
            seq: None,
            line: crate::index::LINE_NONE,
            line_order: 0,
            line_side: 0,
            paid: (0, 0),
            pooled: (0, 0),
            dry: false,
            margin_open,
            debts: None,
            mg: None,
        })
    }

    fn id(&self) -> u32 {
        self.m.id
    }

    /// C1: the market's clock step, from the pool as the action found it.
    /// The first thing of an action that names the market. Answers whether
    /// the clock moved (once a market and block time).
    pub fn clock_step(&mut self) -> R<bool> {
        let moved = crate::two::clock_step(self.w, &self.p, self.now)?;
        if moved {
            // Margin, part 2: interest and the rate's periods, from the
            // pool as the step found it.
            self.margin_clock()?;
        }
        Ok(moved)
    }

    /// The row the sender's action pays from: its margin row of the
    /// market in a margin action, else its spot row.
    fn debit_me(&mut self, token: u32, to: &Address, amount: u64, terms: u8, leg: &Leg) -> R<()> {
        if self.margin_mode() {
            if self.w.sender() != self.sender {
                return Err("fault: margin");
            }
            let from = self.margin_at();
            send(self.w, token, &from, to, amount, terms, leg)
        } else {
            debit_spot(self.w, self.sender, token, to, amount, terms, leg)
        }
    }

    /// The row the sender's action is paid into.
    fn pay_me(&mut self, token: u32, from: &Address, amount: u64, leg: &Leg) -> R<()> {
        if self.margin_mode() {
            let to = self.margin_at();
            send(
                self.w,
                token,
                from,
                &to,
                amount,
                crate::margin::TERMS_MARGIN,
                leg,
            )
        } else {
            pay_person(self.w, token, from, self.sender, amount, leg)
        }
    }

    /// What an order is paid goes to its owner's spot row; a margin
    /// order's to its owner's margin row of the market.
    fn pay_owner(
        &mut self,
        o: &OrderRow,
        token: u32,
        from: &Address,
        amount: u64,
        leg: &Leg,
    ) -> R<()> {
        if o.kind >= crate::margin::KIND_ORDER {
            let to = crate::margin::margin_row(self.ex, o.owner, self.m.id);
            send(
                self.w,
                token,
                from,
                &to,
                amount,
                crate::margin::TERMS_MARGIN,
                leg,
            )
        } else {
            pay_person(self.w, token, from, o.owner, amount, leg)
        }
    }

    /// The pool's rows and the interest charged so far: a share's worth.
    fn totals(&self, earned: (u64, u64)) -> (u128, u128) {
        let (rx, ry) = pool_totals(&self.p, &self.s);
        (rx + earned.0 as u128, ry + earned.1 as u128)
    }

    /// The protections of this action's pool legs; none: bit 2 is closed.
    /// Read after the action's clock step. (A query's "what would it do"
    /// makes no clock step: it reads the average as the last step left it.)
    fn guard(&mut self) -> R<Option<Guard>> {
        if !crate::two::is_open(self.w, crate::two::part::BAND) {
            return Ok(None);
        }
        let c = self.w.clock(self.id()).ok_or(crate::two::NO_CLOCK)?;
        let p = crate::two::params_of(self.w, self.id());
        Ok(Some(Guard {
            slow: c.slow,
            one: crate::two::one_deviation(&c, &p),
            speed: p.speedPpm,
            cap: p.surchargeCapPpm,
        }))
    }

    /// 9b, THE SPEED LIMIT: the two reserves at which the pool stops, from
    /// the kept product and the average. None: closed, or a speed of 0.
    fn band(&self, g: Option<Guard>) -> Band {
        Band {
            stop: g.and_then(|g| crate::two::stops(self.p.k, g.slow, g.speed)),
        }
    }

    /// THE BANDS OF THIS ACTION'S POOL LEGS over the pool's reserve of the
    /// token handed in (`base_in`: a sell). The surcharge's: the market's
    /// fee alone while closed. And, margin part 3, NO CHASE: while the
    /// no-chase row of that token stands (a forced cover bought it from
    /// the pool less than `chaseWindow` seconds ago), the greater of the
    /// surcharge's band and the no-chase band at every reserve (the
    /// model's `schedule2`). Laid out ONCE, from the pool's reserve as the
    /// action's trade begins.
    fn schedule(&mut self, g: Option<Guard>, base_in: bool) -> Schedule {
        let bands = match g {
            Some(g) => {
                clock::schedule(self.p.k, g.slow, g.one, (self.m.fee_ppm, g.cap, 0), base_in)
            }
            None => Schedule::flat(self.m.fee_ppm),
        };
        match self.chase_bands(base_in) {
            Some(chase) => bands.max_with(&chase),
            None => bands,
        }
    }

    /// The no-chase bands a trade that hands the pool base (`base_in`) or
    /// quote pays: from the pool's reserve of that token to the reserve it
    /// would hold at the price the row holds a trade back to now, each
    /// band the fee and what brings the pool's price where the band
    /// begins to that price, at most the tested 900,000 ppm (the model's
    /// `chase2`). None: no row stands, or the pool is at that price
    /// already. One row read by its key.
    fn chase_bands(&mut self, base_in: bool) -> Option<Schedule> {
        let standing = self.chase_now(if base_in { 0 } else { 1 })?;
        let reserve = if base_in { self.p.x } else { self.p.y };
        let rates = (self.m.fee_ppm, clock::CHASE_CAP_PPM);
        clock::chase_schedule(self.p.k, standing, reserve, rates, base_in)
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
    pub(crate) fn level(&self, side: u8, rank: u32) -> Address {
        level_row(self.ex, self.id(), side, rank)
    }
    pub(crate) fn pool_at(&self) -> Address {
        pool_row(self.ex, self.id())
    }
    pub(crate) fn paid_at(&self) -> Address {
        paid_row(self.ex, self.id())
    }

    fn note(&mut self, g: &GenRow) {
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
    pub(crate) fn pot(&mut self, token: u32) -> &mut u64 {
        if token == self.m.base {
            &mut self.p.fx
        } else {
            &mut self.p.fy
        }
    }

    /// E5: the last order of a generation went. What is left of its `R`
    /// goes to the pool's fee pot, and its row is removed. NOTHING IS LEFT
    /// OF ITS `due` (point 6, 3): the order that went last was alone in
    /// the generation and was paid all of it ([`order_pays`]). A
    /// generation emptied with proceeds unpaid is a fault, and the action
    /// that would leave it so is refused.
    fn sweep(&mut self, g: &GenRow) -> R<()> {
        if g.due != 0 {
            return Err("fault: due");
        }
        if g.r != 0 {
            let leg = Leg {
                w: "dust",
                mk: self.id(),
                ..Default::default()
            };
            let to = self.pool_at();
            let token = self.offered(g.side);
            let from = self.level(g.side, g.rank);
            send(self.w, token, &from, &to, g.r, TERMS_POOL, &leg)?;
            let pot = self.pot(token);
            *pot = add(*pot, g.r)?;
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
            // off the book, its row is removed, and the next order at the
            // level starts a new generation. One event: R = 0, S = 0,
            // closed. (Nothing is left of it to go to the pot: the order
            // took all of its `R` and, alone, all of its `due`.)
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

    /// `offered` of a side's own asset and `proceeds` of the other, as
    /// (base, quote).
    fn as_pair(&self, side: u8, offered: u64, proceeds: u64) -> (u64, u64) {
        if side == BID {
            (proceeds, offered)
        } else {
            (offered, proceeds)
        }
    }

    /// Proceeds of an order of the sender's were paid to them from PAID:
    /// their line (`index::LINE_PAID`), summed over the action by token. (An
    /// order is cancelled or claimed by its owner alone: `own_order`,
    /// `orders_of(sender)`.)
    fn paid_out(&mut self, side: u8, proceeds: u64) -> R<()> {
        let (base, quote) = self.as_pair(side, 0, proceeds);
        self.paid = (add(self.paid.0, base)?, add(self.paid.1, quote)?);
        self.line = crate::index::LINE_PAID;
        Ok(())
    }

    /// The action is done: the pool's row and `poolChanged` if it
    /// changed, the levels' events, and E4.
    pub fn done(mut self) -> R<()> {
        let mut pool_changed = false;
        // Margin: the line's margin part, and the two lines a margin
        // action leaves where stage 1's rules leave none: a placing that
        // traded nothing and borrowed, and a claim or a cancel that paid
        // no proceeds out and only paid a loan back.
        let loan = self.loan_line();
        if let (Some(l), true) = (
            &loan,
            self.tape.is_none() && self.line == crate::index::LINE_NONE,
        ) {
            if self.margin_mode() && l.borrowed > 0 {
                self.line = crate::index::LINE_BORROWED;
            } else if !self.margin_mode() && l.repaid > 0 {
                self.line = crate::index::LINE_PAID;
            }
        }
        // A line that rides no trade and no pool line.
        let line_only = matches!(
            self.line,
            crate::index::LINE_PAID | crate::index::LINE_BORROWED | crate::index::LINE_MOVED
        );
        // A record goes to the index service when the action traded or
        // changed the pool's figures, or left the sender such a line:
        // counted in the row before it is written.
        if !self.dry
            && (self.tape.is_some()
                || line_only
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
        if self.s != self.s_before {
            // Event 9 stands right after event 1.
            self.w.put_surcharge(&self.s);
            self.w.emit(Event::SurchargeChanged(self.s));
        }
        // Event 11 stands after 1 and 9.
        self.debts_done();
        for g in core::mem::take(&mut self.levels) {
            self.w.emit(Event::LevelChanged(g));
        }
        for (o, open) in core::mem::take(&mut self.orders) {
            self.w.emit(Event::OrderChanged(o, open));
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
            // the action left it; with the sender's line: they took, or
            // they entered the pool and this is the entry's conversion.
            if !self.dry {
                let took = self.line == crate::index::LINE_TOOK;
                let entered = self.line == crate::index::LINE_ENTERED;
                let r = crate::index::Record {
                    kind: crate::index::TRADED,
                    px,
                    side,
                    traded_base: base,
                    traded_quote: quote,
                    fee,
                    seq,
                    sender: if took || entered {
                        self.sender
                    } else {
                        AccountNumber::new(0)
                    },
                    line: if took || entered {
                        self.line
                    } else {
                        crate::index::LINE_NONE
                    },
                    order: if took { self.line_order } else { 0 },
                    pooled: self.pooled_line().filter(|_| entered),
                    loan: loan.filter(|_| took),
                    ..pool_record(&self.p, time)
                };
                self.w.index(r);
            }
        } else if (pool_changed || line_only) && !self.dry {
            let mut r = pool_record(&self.p, self.w.now());
            if line_only {
                // Proceeds were paid to the sender, or it borrowed for an
                // order that rests, or it moved funds: their line. Where
                // the action changed nothing the index keeps of the market,
                // the record is for the line alone.
                if !pool_changed {
                    r.kind = crate::index::PAID;
                }
                (r.traded_base, r.traded_quote) = self.paid;
                (r.sender, r.line, r.order) = (self.sender, self.line, self.line_order);
                (r.side, r.loan) = (self.line_side, loan);
            } else if let Some(pooled) = self.pooled_line() {
                // An entry that converted nothing, or an exit: their line.
                (r.sender, r.line, r.pooled) = (self.sender, self.line, Some(pooled));
            }
            self.w.index(r);
        }
        // Event 10 stands after 3.
        if !self.dry {
            self.position_done();
        }
        if self.paid_touched && !self.dry {
            // E4: PAID holds exactly what is unclaimed, or the action is
            // refused. (Less what the pool's row still owes it for a
            // cover's purchases: `OwedRow.paid_due`, 0 unless the pool's
            // row was short of what the covered had not handed over.)
            let (at, id, open) = (self.paid_at(), self.m.id, self.margin_open);
            let row = |w: &mut W, token: u32| {
                let due = match open {
                    true => w.owed(id, token).map_or(0, |o| o.paid_due),
                    false => 0,
                };
                w.look(token, &at).amount as u128 + due as u128
            };
            if row(self.w, self.m.base) != self.p.unclaimed_base as u128
                || row(self.w, self.m.quote) != self.p.unclaimed_quote as u128
            {
                return Err("fault: paid");
            }
        }
        Ok(())
    }

    /// What was pooled, where the sender's line is an entry or an exit.
    fn pooled_line(&self) -> Option<crate::index::Pooled> {
        (self.line == crate::index::LINE_ENTERED || self.line == crate::index::LINE_EXITED)
            .then_some(crate::index::Pooled {
                base: self.pooled.0,
                quote: self.pooled.1,
            })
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
    pub(crate) fn best(&mut self, side: u8) -> R<Option<(Price, GenRow)>> {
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
    pub(crate) fn fill(&mut self, mut g: GenRow, p: Price, out: u64, paid: u64) -> R<()> {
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
        // Part 1: the limit and the bands of this action. The kept product
        // and the average do not move while the legs are made, so both are
        // worked out once.
        let guard = self.guard()?;
        let band = self.band(guard);
        let bands = self.schedule(guard, !buy);
        let ppm = self.m.fee_ppm;
        while l.left > 0 && l.levels + l.passed < self.max_levels {
            let level = self.best_for(buy, l.levels, &mut l.passed)?;
            if l.levels + l.passed >= self.max_levels {
                break;
            }
            l.band_cut = false;
            let level = level.filter(|(p, _)| math::within(buy, *p, limit));
            let (x, y, k) = (self.p.x, self.p.y, self.p.k);
            let pool_within = if buy {
                math::pool_cheaper_than_limit(x, y, limit)
            } else {
                math::pool_better_than_limit(x, y, limit)
            };
            if level.is_none() && !pool_within {
                break;
            }
            // The surcharge's bands over the reserve of the token handed
            // in: the rate of the band the pool stands in, and where that
            // band ends.
            let (rate, end) = bands.at(if buy { y } else { x });
            // The hand-over (point 6, 4): with a level ahead the pool is
            // taken only while its reserve stands above the level's limit
            // on the kept product; otherwise the level comes first. The
            // limit knows the fee (the tested `v_lim_fee`): where the
            // band's rate is over the market's fee, which is all a level's
            // fill pays, the level comes earlier.
            let ahead = level.as_ref().map(|(p, _)| math::Ahead {
                p: *p,
                fee: ppm,
                rate,
            });
            let pool_beats = match ahead {
                None => true,
                Some(a) => {
                    if buy {
                        math::buy_room_at(x, k, a) > 0
                    } else {
                        math::sell_room_at(x, y, k, a) > 0
                    }
                }
            };
            if pool_beats {
                let worst = Some(limit);
                if buy {
                    // The leg as rule 9 and the speed limit bound it; `cut`:
                    // the speed limit did.
                    let all = math::buy_pool_leg_at(x, y, k, l.left, ahead, worst, |_, dy| {
                        band.buy(y, dy)
                    });
                    let cut = band.bounds()
                        && all < math::buy_pool_leg_at(x, y, k, l.left, ahead, worst, |_, _| true);
                    l.band_cut = cut;
                    if all > 0 {
                        // 9b: a leg the limit cut ends with the quote
                        // reserve EXACTLY at the stop (the tested model's
                        // leg is whole in the token handed in).
                        let cost = amount_of(math::buy_cost(x, y, k, all))?;
                        let whole = match band.stop {
                            Some([_, stop]) if cut => stop - y,
                            _ => cost,
                        };
                        // A leg that would pass its band's end stops there,
                        // the quote reserve exactly at it (it may buy no
                        // whole base atom); the round after it goes on in
                        // the next band, at that band's rate.
                        let (dx, dy) = match end.filter(|e| whole > e - y) {
                            Some(e) => {
                                l.band_cut = false;
                                let dx =
                                    math::buy_pool_leg_at(x, y, k, all, ahead, worst, |_, dy| {
                                        y as u128 + dy <= e as u128
                                    });
                                (dx, e - y)
                            }
                            None => (all, whole),
                        };
                        let (fee, sur) = pool_fee(dy, rate, ppm);
                        self.p.x -= dx;
                        self.p.y = add(y, dy)?;
                        self.p.fy = add(self.p.fy, fee - sur)?;
                        self.s.quote = add(self.s.quote, sur)?;
                        l.pool_base += dx;
                        if dx > 0 {
                            l.last_level = None;
                        }
                        l.pool_quote = add(l.pool_quote, dy)?;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.surcharge = add(l.surcharge, sur)?;
                        l.left -= dx;
                        continue;
                    }
                } else {
                    let all = math::sell_pool_leg_at(x, y, k, l.left, ahead, worst, |dx, dy| {
                        band.sell(x, y, dx, dy)
                    });
                    let cut = band.bounds()
                        && all < math::sell_pool_leg_at(x, y, k, l.left, ahead, worst, |_, _| true);
                    l.band_cut = cut;
                    // A pool leg that would pay nothing is not made (TS H2,
                    // N1): the take goes on with the level.
                    if all > 0 && math::sell_proceeds(x, y, k, all) > 0 {
                        // A leg that would pass its band's end stops there,
                        // the base reserve exactly at it; the round after it
                        // goes on in the next band.
                        let dx = match end.filter(|e| x as u128 + all as u128 > *e as u128) {
                            Some(e) => {
                                l.band_cut = false;
                                e - x
                            }
                            None => all,
                        };
                        let dy = math::sell_proceeds(x, y, k, dx);
                        let (fee, sur) = pool_fee(dx, rate, ppm);
                        self.p.x = add(x, dx)?;
                        self.p.y -= dy;
                        self.p.fx = add(self.p.fx, fee - sur)?;
                        self.s.base = add(self.s.base, sur)?;
                        l.pool_base += dx;
                        l.last_level = None;
                        l.pool_quote += dy;
                        l.quote = add(l.quote, dy)?;
                        l.fee = add(l.fee, fee)?;
                        l.surcharge = add(l.surcharge, sur)?;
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
                // A bid taken whole is paid the base its whole quote buys
                // (point 6, (a): [`math::bid_leg`]).
                let (d, q) = math::bid_leg(g.r, p, l.left);
                if q == 0 {
                    // A level leg that would pay nothing is not made and
                    // the take ends here (TS H2).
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
        l.stopped = if l.left == 0 {
            0
        } else if l.levels + l.passed >= self.max_levels {
            1
        } else if l.band_cut {
            3
        } else {
            0
        };
        Ok(l)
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
        for (rank, out) in &l.fills {
            let from = self.level(book, *rank);
            self.pay_me(
                gets,
                &from,
                *out,
                &Leg {
                    w: "fill",
                    p: Some(Price::from_rank(*rank)),
                    ..leg
                },
            )?;
        }
        let pay = Leg { w: "pay", ..leg };
        let (paid, pool) = (self.paid_at(), self.pool_at());
        self.debit_me(pays, &paid, l.level_pay, TERMS_PAID, &pay)?;
        if l.level_pay != 0 {
            self.paid_touched = true;
        }
        let (to_pool, from_pool) = if buy {
            (add(l.pool_quote, l.fee)?, l.pool_base)
        } else {
            (add(l.pool_base, l.fee)?, l.pool_quote)
        };
        self.debit_me(
            pays,
            &pool,
            to_pool,
            TERMS_POOL,
            &Leg {
                f: Some(l.fee),
                ..pay
            },
        )?;
        self.row_pays(true, gets, from_pool)?;
        self.pay_me(gets, &pool, from_pool, &Leg { w: "fill", ..leg })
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
            // The sender traded as the taker: their line rides the trade's record.
            self.line = crate::index::LINE_TOOK;
        }
    }

    /// Rule 9.
    pub fn take(&mut self, side: u8, amount: u64, limit: Ratio, at_least: u64) -> R<TakeOut> {
        let buy = side == math::BUY;
        let l = self.legs(buy, amount, limit)?;
        let cost = Self::cost(buy, &l);
        let pays = if buy { self.m.quote } else { self.m.base };
        // A margin take borrows what its row lacks: the loan's own tests bound it.
        let margin = self.margin_mode();
        if !margin {
            self.need_sum(pays, cost)?;
        }
        if l.base < at_least {
            return Err("filled too little");
        }
        if l.base == 0 {
            return Err(NOTHING);
        }
        // THE LEAST TAKE (point 6, (b)): what the take hands over, the
        // amount traded of the token it pays with and the fee, is at least
        // the configuration's figure, held to one whole token of that
        // token. By the FILL: a take that fills only in part is measured by
        // what it would hand over. `take` ONLY: a `placeLimit` is held by
        // N5 on its whole amount, the part that trades at once with it; the
        // least take is not asked of it.
        let precision = if buy { self.m.qp } else { self.m.bp };
        if cost < math::least_take(self.min_take, precision) as u128 {
            return Err(TOO_SMALL);
        }
        if !self.dry {
            // Margin: what the margin row lacks of what it hands over is
            // lent first; after the trade the loan's books, the payment,
            // the filing and the tests.
            let lent = if margin {
                self.margin_fund(pays, cost)?
            } else {
                0
            };
            self.settle_legs(buy, &l, 0)?;
            if margin {
                let got = if buy { l.base } else { l.quote };
                self.margin_traded(pays, lent, cost, got)?;
            }
        }
        self.traded(side, &l);
        let (borrowed, repaid) = self.lent();
        Ok(TakeOut {
            borrowed,
            repaid,
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            levels: l.levels,
            stopped: l.stopped,
            surcharge: l.surcharge,
            covers: 0,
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
        let (x, y, k) = (self.p.x, self.p.y, self.p.k);
        let other = self.w.best(self.id(), side ^ 1);
        let rank = price.rank();
        if side == BID {
            if math::bid_crosses_pool(x, k, price) || other.is_some_and(|ask| rank >= ask) {
                return Err(CROSS);
            }
        } else if math::ask_crosses_pool(x, y, k, price) || other.is_some_and(|bid| rank <= bid) {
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
            unpaid: 0,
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
            self.debit_me(token, &to, r.offered, TERMS_LEVEL, &leg)?;
        }
        self.orders.push((order, true));
        Ok(id)
    }

    /// Rule 6, after its argument checks.
    pub fn place(&mut self, o: &OrderIn) -> R<PlaceOut> {
        let buy = o.side == math::BUY;
        let g = math::back(buy, o.limit).ok_or("bad price")?;
        // Part 1 (d), THE GRID: far from the slow average an order's price
        // has fewer significant bits.
        if let Some(guard) = self.guard()? {
            let p = ex_model::math::Price { m: g.m, x: g.x };
            if !clock::on_grid(p, clock::grid_bits(p, guard.slow)) {
                return Err(OFF_GRID);
            }
        }
        if math::too_small(o.amount, g, self.m.bp) {
            return Err(TOO_SMALL);
        }
        let pays = if buy { self.m.quote } else { self.m.base };
        // A margin order's row says so in its kind, and it borrows what
        // its margin row lacks when it is posted.
        let margin = self.margin_mode();
        let kind = o.kind + if margin { crate::margin::KIND_ORDER } else { 0 };
        if o.kind == 1 {
            // Post only: it rests at `g` or is refused.
            let offered = if buy {
                math::quote_ceil(o.amount, g).ok_or(OVERFLOW)?
            } else {
                o.amount
            };
            if !margin {
                self.need(pays, offered)?;
            }
            let plan = self.plan(o.side, g, o.amount)?;
            let lent = match margin {
                true => Some(self.margin_rest(buy, pays, (0, 0), offered, g)?),
                false => None,
            };
            let id = self.rest(plan, kind)?;
            (self.line_order, self.line_side) = (id, o.side);
            if let Some(lent) = lent {
                self.margin_posted(pays, lent)?;
            }
            let (borrowed, repaid) = self.lent();
            return Ok(PlaceOut {
                order: id,
                rests_at: Some(g),
                rested: o.amount,
                borrowed,
                repaid,
                ..Default::default()
            });
        }
        let l = self.legs(buy, o.amount, o.limit)?;
        // The remainder rests back at `g`, or is not placed and nothing
        // is paid for it (D 1G.3).
        let mut plan = None;
        if l.left > 0
            && l.levels + l.passed < self.max_levels
            && !math::too_small(l.left, g, self.m.bp)
        {
            plan = self.plan(o.side, g, l.left).ok();
        }
        if l.base == 0 && plan.is_none() {
            return Err(NOTHING);
        }
        let cost = Self::cost(buy, &l) + plan.as_ref().map_or(0, |p| p.offered) as u128;
        if !margin {
            self.need_sum(pays, cost)?;
        }
        // Margin: the loan for the part that trades and for the part that
        // rests is taken now, when the order is posted.
        let lent = match margin {
            true => {
                let got = if buy { l.base } else { l.quote };
                let rests = plan.as_ref().map_or(0, |p| p.offered);
                Some(self.margin_rest(buy, pays, (Self::cost(buy, &l), got), rests, g)?)
            }
            false => None,
        };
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
            surcharge: l.surcharge,
            returned: l.left,
            ..Default::default()
        };
        if let Some(plan) = plan {
            out.rested = plan.base;
            out.returned = 0;
            out.rests_at = Some(g);
            out.order = self.rest(plan, kind)?;
            (self.line_order, self.line_side) = (out.order, o.side);
        }
        self.traded(o.side, &l);
        if let Some(lent) = lent {
            self.margin_posted(pays, lent)?;
        }
        (out.borrowed, out.repaid) = self.lent();
        Ok(out)
    }

    /// Rule 7 for a LIVE order of the sender: it leaves its level; what
    /// is left of it and what it earned are paid.
    fn remove(&mut self, mut o: OrderRow) -> R<()> {
        let mut g = self.gen_of(&o)?;
        let (left, claimable) = order_pays(&o, &g)?;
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
        self.pay_owner(&o, token, &from, left, &leg)?;
        if claimable != 0 {
            let (from, token) = (self.paid_at(), self.proceeds(o.side));
            // (A cancel is paid in full or refused: its action collects
            // for it first.)
            self.row_pays(false, token, claimable)?;
            self.pay_owner(&o, token, &from, claimable, &leg)?;
            g.due -= claimable;
            *self.unclaimed(o.side) -= claimable;
            self.paid_touched = true;
            self.paid_out(o.side, claimable)?;
        }
        self.w.del_order(&o);
        paid_up(&mut o, g.acc);
        self.orders.push((o, false));
        self.settle(g)
    }

    /// Rules 7 and 8 after `no order` and `not owner`.
    /// `claim`: false for `cancel`.
    pub fn cancel_or_claim(&mut self, id: u64, claim: bool) -> R<()> {
        // The sender's own margin order: its market's clock step and its
        // position off its step first; after it what it brought pays back
        // and the position is filed again.
        let margin = self
            .w
            .order(id)
            .is_some_and(|o| o.kind >= crate::margin::KIND_ORDER && o.owner == self.sender);
        if margin {
            self.margin_enter()?;
        }
        self.settle_order(id, claim)?;
        if margin {
            self.margin_end()?;
        }
        Ok(())
    }

    fn settle_order(&mut self, id: u64, claim: bool) -> R<()> {
        let Some(mut o) = self.w.order(id) else {
            return Err("no order");
        };
        self.line_order = id;
        if !claim {
            return self.remove(o);
        }
        // TS 8 with A5, A6.
        let mut g = self.gen_of(&o)?;
        let (left, by_shares) = order_figures(&o, &g)?;
        // (An order alone in its generation: all the generation is due.)
        let all = if g.n == 1 { g.due } else { by_shares };
        if g.open && all == 0 {
            return Err(NOTHING);
        }
        // A CLAIM IS PAID AS FAR AS THE ROW THE ORDERS ARE PAID FROM REACHES
        // once its action has collected what it may, and is never refused
        // whole for that ([`Act::claim_pays`]); what it is not paid of its
        // own part by its shares stays on the order's row (`unpaid`), and
        // of a generation it is alone in, in the generation's `due`.
        let (from, token) = (self.paid_at(), self.proceeds(o.side));
        let claimable = self.claim_pays(token, all)?;
        let in_part = claimable < all;
        if in_part && claimable == 0 {
            // Nothing is there to pay yet: the order's row stands as it
            // was. (The action is accepted: what it collected stays.)
            return Ok(());
        }
        // (An order paid in part stays, whatever its generation: its next
        // claim pays the rest and gives back what it did not sell.)
        let goes = !g.open && !in_part;
        // What of its own part by its shares the claim does not pay.
        let unpaid = by_shares - claimable.min(by_shares);
        let leg = Leg {
            w: "claim",
            mk: self.id(),
            s: Some(o.side),
            p: Some(Price::from_rank(o.rank)),
            o: Some(o.id),
            bq: Some(self.as_pair(o.side, if goes { left } else { 0 }, claimable)),
            ..Default::default()
        };
        if claimable != 0 {
            self.pay_owner(&o, token, &from, claimable, &leg)?;
            g.due -= claimable;
            *self.unclaimed(o.side) -= claimable;
            self.paid_touched = true;
            self.paid_out(o.side, claimable)?;
        }
        // One event per changed thing. An order ALONE in its generation
        // that stands at the level's `acc` already is paid what the
        // others' rounding left of `due`: nothing of the order changes,
        // so its row is not written and it has no event of its own.
        let stood = o.acc0 == g.acc && (goes || o.unpaid == unpaid);
        paid_up(&mut o, g.acc);
        if !goes {
            // (Event 18 where what is left unpaid on the order changed.)
            let said = o.unpaid != unpaid;
            o.unpaid = unpaid;
            let (account, order, market) = (o.owner, o.id, o.market);
            if !stood {
                self.w.put_order(&o);
                self.orders.push((o, true));
            }
            if said {
                self.w.emit(Event::OrderUnpaid {
                    account,
                    order,
                    market,
                    unpaid,
                });
            }
            // SHOWN = PAID: what the generation is still due moved. An
            // open generation's `levelChanged` says so; a closed one says
            // an order that LEFT, and this one stays.
            self.w.put_gen(&g);
            if g.open {
                self.note(&g);
            }
            return Ok(());
        }
        // A closed generation: what is left of the order is paid too and
        // the order is gone.
        let (from, token) = (self.level(o.side, o.rank), self.offered(o.side));
        self.pay_owner(&o, token, &from, left, &leg)?;
        g.r -= left;
        g.n -= 1;
        self.w.del_order(&o);
        self.orders.push((o, false));
        self.settle(g)
    }

    /// Rule 7b. THE BOUND ON WHAT IT READS: the first `CANCEL_ALL_EXAMINED`
    /// (64) of the sender's orders of the market, in the order of their
    /// ids, and one row more to say whether an order lies beyond them: one
    /// seek of the index (owner, market, order id) and at most 65 entries,
    /// however many orders the sender has. Of the 64 it cancels what may
    /// leave, in that order, until `CANCEL_ALL_MAX` (32) are cancelled.
    /// `more`: an order of the sender's in the market lies beyond the last
    /// one it judged (past the 64, or past the one at which the 32 were
    /// reached). STAGE 1: every order may leave, so it judges 32 and
    /// `more` says a 33rd was there.
    pub fn cancel_all(&mut self) -> R<CancelAllOut> {
        let mut mine = self
            .w
            .orders_of(self.sender, self.id(), math::CANCEL_ALL_EXAMINED + 1);
        // The one row more.
        let beyond = mine.len() > math::CANCEL_ALL_EXAMINED;
        mine.truncate(math::CANCEL_ALL_EXAMINED);
        let mut done = 0usize;
        // An examined order the limit left unjudged.
        let mut left = false;
        let mut margin = false;
        for o in mine {
            if done >= math::CANCEL_ALL_MAX {
                left = true;
                break;
            }
            if o.kind >= crate::margin::KIND_ORDER {
                self.margin_enter()?;
                margin = true;
            }
            self.remove(o)?;
            done += 1;
        }
        if margin {
            self.margin_end()?;
        }
        let more = beyond || left;
        if done == 0 && !more {
            return Err(NOTHING);
        }
        Ok(CancelAllOut {
            cancelled: done as u32,
            more,
        })
    }

    /// Rule 4, after `zero amount`.
    pub fn enter(&mut self, base: u64, quote: u64, at_least: u64) -> R<EnterOut> {
        self.need(self.m.base, base)?;
        self.need(self.m.quote, quote)?;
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
        // Margin, part 2: the interest charged so far is the pool's,
        // outside the curve; a share's worth counts it as it counts the fee
        // pot, and the entrant pays for its part of it into the pot.
        let earned = self.earned();
        let (rx, ry) = self.totals(earned);
        let selling = match math::cmp_mul(a, ry, b, rx) {
            Ordering::Greater => Some(true),
            Ordering::Less => Some(false),
            Ordering::Equal => None,
        };
        if let Some(selling) = selling {
            let ppm = self.m.fee_ppm;
            let fee = |v: u64| math::fee(v, ppm) as u128;
            // Part 1: the conversion's pool legs are bounded by the speed
            // limit and pay by the bands, as a take's are.
            let guard = self.guard()?;
            let band = self.band(guard);
            let bands = self.schedule(guard, selling);
            loop {
                if levels + passed >= self.max_levels {
                    out.whole = false;
                    break;
                }
                let (rx, ry) = self.totals(earned);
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
                let (x, y, k) = (self.p.x, self.p.y, self.p.k);
                // The most a pool leg may move, as in a take: up to the
                // hand-over to the level ahead, and a sale not past the
                // pool's last quote atom.
                // The band the pool stands in: its rate, and where it
                // ends. The hand-over knows the fee, as a take's does.
                let (rate, end) = bands.at(if selling { x } else { y });
                let pool_leg_fee = |v: u64| math::fee(v, rate as u32) as u128;
                let ahead = level.as_ref().map(|(p, _)| math::Ahead {
                    p: *p,
                    fee: ppm,
                    rate,
                });
                let room = if selling {
                    ahead
                        .map_or(u64::MAX, |a| math::sell_room_at(x, y, k, a))
                        .min(math::sell_last_room(x, y, k))
                } else {
                    ahead.map_or(u64::MAX, |a| math::buy_room_at(x, k, a))
                };
                if room != 0 {
                    if selling {
                        // 2. The pool leg, and not past the proportion.
                        let even = |dx: u64| {
                            let s = dx as u128 + pool_leg_fee(dx);
                            let dy = math::sell_proceeds(x, y, k, dx) as u128;
                            s <= a
                                && math::cmp_mul(a - s, ry - dy, b + dy, rx + s) != Ordering::Less
                        };
                        let hi = u64::MAX - x;
                        // Not past the speed limit either.
                        let all = math::largest(room.min(hi), |dx| {
                            even(dx) && band.sell(x, y, dx, math::sell_proceeds(x, y, k, dx))
                        });
                        // A leg that would pass its band's end stops there,
                        // the base reserve exactly at it; the round after
                        // it goes on in the next band.
                        let (dx, mut edge) =
                            match end.filter(|e| x as u128 + all as u128 > *e as u128) {
                                Some(e) => (e - x, true),
                                None => (all, false),
                            };
                        let stopped = !edge && dx < hi && !even(dx + 1);
                        let dy = math::sell_proceeds(x, y, k, dx);
                        edge &= dy > 0;
                        let made = dx > 0 && dy > 0;
                        if made {
                            let (f, sur) = pool_fee(dx, rate, ppm);
                            a -= dx as u128 + f as u128;
                            b += dy as u128;
                            self.p.x = add(x, dx)?;
                            self.p.fx = add(self.p.fx, f - sur)?;
                            self.s.base = add(self.s.base, sur)?;
                            self.p.y -= dy;
                            pool_in += dx as u128 + f as u128;
                            pool_out += dy as u128;
                            pool_base = add(pool_base, dx)?;
                            last_level = None;
                            out.sold.0 = add(out.sold.0, dx)?;
                            out.bought.1 = add(out.bought.1, dy)?;
                            fees = add(fees, f)?;
                        }
                        if edge {
                            continue;
                        }
                        if stopped {
                            break;
                        }
                        if made {
                            continue;
                        }
                    } else {
                        let even = |dx: u64| {
                            let dy = math::buy_cost(x, y, k, dx);
                            if dy > u64::MAX as u128 {
                                return false;
                            }
                            let s = dy + pool_leg_fee(dy as u64);
                            s <= b
                                && math::cmp_mul(b - s, rx - dx as u128, a + dx as u128, ry + s)
                                    != Ordering::Less
                        };
                        let hi = x.saturating_sub(math::MIN_RESERVE);
                        // Not past the speed limit either.
                        let all = math::largest(room.min(hi), |dx| {
                            even(dx) && band.buy(y, math::buy_cost(x, y, k, dx))
                        });
                        let cost = math::buy_cost(x, y, k, all);
                        // A leg that would pass its band's end stops there,
                        // the quote reserve exactly at it, as a take's does.
                        let (dx, dy, edge) =
                            match end.filter(|e| all > 0 && cost > (*e - y) as u128) {
                                Some(e) => (
                                    math::largest(all, |dx| {
                                        y as u128 + math::buy_cost(x, y, k, dx) <= e as u128
                                    }),
                                    (e - y) as u128,
                                    true,
                                ),
                                None => (all, cost, false),
                            };
                        let stopped = !edge && dx < hi && !even(dx + 1);
                        let made = dx > 0 || edge;
                        if made {
                            let dy = amount(dy)?;
                            let (f, sur) = pool_fee(dy, rate, ppm);
                            b -= dy as u128 + f as u128;
                            a += dx as u128;
                            self.p.x -= dx;
                            self.p.y = add(y, dy)?;
                            self.p.fy = add(self.p.fy, f - sur)?;
                            self.s.quote = add(self.s.quote, sur)?;
                            pool_in += dy as u128 + f as u128;
                            pool_out += dx as u128;
                            out.sold.1 = add(out.sold.1, dy)?;
                            pool_base = add(pool_base, dx)?;
                            last_level = None;
                            out.bought.0 = add(out.bought.0, dx)?;
                            fees = add(fees, f)?;
                        }
                        if edge {
                            continue;
                        }
                        if stopped {
                            break;
                        }
                        if made {
                            continue;
                        }
                    }
                }
                // 3. The level leg.
                let Some((p, g)) = level else { break };
                let rank = p.rank();
                if selling {
                    // The bid taken whole is paid the base its whole quote
                    // buys (point 6, (a): [`math::bid_leg`]), here as in a take.
                    let most = math::all_base(g.r, p).unwrap_or(u64::MAX);
                    let d = math::largest(most, |d| {
                        let f = fee(d);
                        let s = d as u128 + f;
                        let q = math::bid_leg(g.r, p, d).1 as u128;
                        s <= a && math::cmp_mul(a - s, ry, b + q, rx + f) != Ordering::Less
                    });
                    let q = math::bid_leg(g.r, p, d).1;
                    if d == 0 || q == 0 {
                        out.whole = d != 0;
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
        // The surcharge pots are paid for as the fee pots are, each pot
        // rounded by itself.
        let (sx, sy) = (self.s.base, self.s.quote);
        let price = |sh: u64| {
            (
                math::mul_div_ceil64(x, sh, t),
                math::mul_div_ceil64(fx, sh, t),
                math::mul_div_ceil64(y, sh, t),
                math::mul_div_ceil64(fy, sh, t),
                math::mul_div_ceil64(sx, sh, t),
                math::mul_div_ceil64(sy, sh, t),
            )
        };
        // The interest charged so far: once, paid into the fee pot.
        let interest = |sh: u64| {
            (
                math::mul_div_ceil64(earned.0, sh, t),
                math::mul_div_ceil64(earned.1, sh, t),
            )
        };
        let sh = math::largest(u64::MAX - t, |sh| {
            let (dx, dfx, dy, dfy, dsx, dsy) = price(sh);
            let (dex, dey) = interest(sh);
            dx + dfx + dsx + dex <= a && dy + dfy + dsy + dey <= b
        });
        if sh == 0 || sh < at_least {
            return Err("too few shares");
        }
        let (dx, dfx, dy, dfy, dsx, dsy) = price(sh);
        let (dex, dey) = interest(sh);
        let (dfx, dfy) = (dfx + dex, dfy + dey);
        self.p.x = add(x, amount(dx)?)?;
        self.p.fx = add(fx, amount(dfx)?)?;
        self.p.y = add(y, amount(dy)?)?;
        self.p.fy = add(fy, amount(dfy)?)?;
        self.s.base = add(sx, amount(dsx)?)?;
        self.s.quote = add(sy, amount(dsy)?)?;
        self.p.t = t + sh;
        // The kept product is set again from the reserves as they now
        // stand (point 6, 2): only an entry and an exit do that.
        self.p.k = self.p.x as u128 * self.p.y as u128;
        let paid_in = (amount(dx + dfx + dsx)?, amount(dy + dfy + dsy)?);
        out.shares = sh;
        out.fee = fees;
        out.paid_in = paid_in;
        // The entrant's own line: what went into the pool for the shares.
        (self.line, self.pooled) = (crate::index::LINE_ENTERED, paid_in);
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
            send(self.w, bought, &from, &pool, *v, TERMS_POOL, &leg)?;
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
                let out = amount(gets - gives)?;
                self.row_pays(true, token, out)?;
                pay_person(self.w, token, &pool, self.sender, out, &leg)?;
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
        )?;
        Ok(out)
    }

    /// Rule 4c, its last two steps: rule 4's entry of EXACTLY these two
    /// amounts, which must make NO LEG. Where rule 4's conversion made one
    /// all the same (anything sold or bought, a fee, a level traded with, a
    /// trade for the tape) the action fails `fault: leg`: it never sells
    /// silently. `returned` is nothing: no more was taken than was paid in.
    pub fn enter_with_no_leg(&mut self, base: u64, quote: u64) -> R<EnterOut> {
        let mut out = self.enter(base, quote, 0)?;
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
        if x - dx < math::MIN_RESERVE || y - dy < math::MIN_RESERVE {
            return Err("pool too small");
        }
        // The surcharge pots' part, as the fee pots': each rounded by itself.
        let dsx = math::mul_div_floor64(self.s.base, shares, t) as u64;
        let dsy = math::mul_div_floor64(self.s.quote, shares, t) as u64;
        let gets = (add(add(dx, dfx)?, dsx)?, add(add(dy, dfy)?, dsy)?);
        if gets.0 < at_least.0 || gets.1 < at_least.1 {
            return Err("too little");
        }
        self.p.x -= dx;
        self.p.y -= dy;
        self.p.fx -= dfx;
        self.p.fy -= dfy;
        self.s.base -= dsx;
        self.s.quote -= dsy;
        self.p.t -= shares;
        self.p.k = self.p.x as u128 * self.p.y as u128;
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
        self.row_pays(true, self.m.base, gets.0)?;
        self.row_pays(true, self.m.quote, gets.1)?;
        pay_person(self.w, self.m.base, &pool, self.sender, gets.0, &leg)?;
        pay_person(self.w, self.m.quote, &pool, self.sender, gets.1, &leg)?;
        // The leaver's own line: what the shares were paid.
        (self.line, self.pooled) = (crate::index::LINE_EXITED, gets);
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
    let mut act = Act::new(w, market)?;
    act.clock_step()?;
    if base == 0 && quote == 0 {
        return Err("zero amount");
    }
    let out = act.enter(base, quote, at_least)?;
    act.done()?;
    Ok(out)
}

/// THE POOL'S PROPORTION is that of its ROWS: reserve, fee pot and
/// surcharge pot of each token, `(RX, RY)` (rule 4, TS A1). The one
/// measure of rule 4's conversion and of rule 4b.
pub fn pool_totals(p: &PoolRow, s: &SurchargeRow) -> (u128, u128) {
    (
        p.x as u128 + p.fx as u128 + s.base as u128,
        p.y as u128 + p.fy as u128 + s.quote as u128,
    )
}

/// Rule 4b on the two rows it is answered from: the LEAST amount of the
/// market's other token with which `amount` of `token` is not in excess by
/// rule 4's own first test, `amount * R_other <= answer * R_token`:
/// `ceil(amount * R_other / R_token)`. Entered together the two make no
/// conversion leg: they are in proportion, or the other token is over by
/// less than one atom, and rule 4 converts whole atoms and never past the
/// proportion.
pub fn proportion(
    m: &MarketRow,
    p: &PoolRow,
    s: &SurchargeRow,
    earned: (u64, u64),
    token: u32,
    amount: u64,
) -> R<u64> {
    let (rx, ry) = pool_totals(p, s);
    // Margin, part 2: with the interest charged so far.
    let (rx, ry) = (rx + earned.0 as u128, ry + earned.1 as u128);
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

/// Rule 4b, A READ: the market's row, its pool's row and its surcharge
/// pots' row, each by its key, and nothing else. No row is written, no
/// transfer and no event sent, nothing is handed to the index; the sender
/// and the time are not asked.
pub fn in_proportion<W: World>(w: &mut W, market: u32, token: u32, amount: u64) -> R<u64> {
    let m = w.market(market).ok_or(NO_MARKET)?;
    let p = w.pool(market).ok_or(NO_MARKET)?;
    let s = crate::two::pot_of(w, market);
    let earned = crate::margin::earned_of(w, &m);
    proportion(&m, &p, &s, earned, token, amount)
}

/// Rule 4c: rule 4's entry of `amount` of `token` and of rule 4b's figure
/// for it of the market's other token, where that figure is at most
/// `at_most`. It takes the proportion itself, on the rows in hand: the
/// figure is [`proportion`]'s (rule 4b's own function), the entry
/// [`Act::enter`]'s (rule 4's). The refusals in their order: `no market`,
/// `not this market's token`, `zero amount`, `overflow`, `too much`; then
/// rule 4's with the two amounts. Nothing is sold: [`Act::enter_with_no_leg`].
pub fn enter_in_proportion<W: World>(
    w: &mut W,
    market: u32,
    token: u32,
    amount: u64,
    at_most: u64,
) -> R<EnterOut> {
    let mut act = Act::new(w, market)?;
    // What the action does first of its own, so that the figure is taken
    // after it: its clock step.
    act.clock_step()?;
    let earned = act.earned();
    let other = proportion(&act.m, &act.p, &act.s, earned, token, amount)?;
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

/// Rule 5.
pub fn exit_pool<W: World>(
    w: &mut W,
    market: u32,
    shares: u64,
    at_least: (u64, u64),
) -> R<(u64, u64)> {
    let mut act = Act::new(w, market)?;
    act.clock_step()?;
    let mine = spot(act.ex, act.sender);
    if shares == 0 || act.w.look(act.m.share_token, &mine).amount < shares {
        return Err("insufficient shares");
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
    if o.kind > 1 {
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
    let mut act = Act::new(w, o.market)?;
    act.clock_step()?;
    // Margin (mode 1) where the part is open; any other mode but 0 is
    // `margin not open`, as before.
    if o.mode != 0 {
        act.margin_begin(o.mode)?;
    }
    place_checks(&OrderIn { mode: 0, ..*o })?;
    let out = act.place(o)?;
    act.done()?;
    Ok(out)
}

/// The argument checks of rule 9.
pub fn take_checks(mode: u8, side: u8, amount: u64, worst: Ratio) -> R<()> {
    if mode != 0 {
        return Err(MARGIN);
    }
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

/// Rule 9.
pub fn take<W: World>(
    w: &mut W,
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: Ratio,
    at_least: u64,
) -> R<TakeOut> {
    let mut act = Act::new(w, market)?;
    act.clock_step()?;
    if mode != 0 {
        act.margin_begin(mode)?;
    }
    take_checks(0, side, amount, worst)?;
    let out = act.take(side, amount, worst, at_least)?;
    act.done()?;
    Ok(out)
}

fn own_order<W: World>(w: &mut W, order: u64) -> R<u32> {
    let o = w.order(order).ok_or("no order")?;
    if o.owner != w.sender() {
        return Err("not owner");
    }
    Ok(o.market)
}

/// Rules 7 and 8.
pub fn cancel_or_claim<W: World>(w: &mut W, order: u64, claim: bool) -> R<()> {
    let market = own_order(w, order)?;
    let mut act = Act::new(w, market)?;
    act.cancel_or_claim(order, claim)?;
    act.done()
}

/// Rule 7b.
pub fn cancel_all<W: World>(w: &mut W, market: u32) -> R<CancelAllOut> {
    let mut act = Act::new(w, market)?;
    let out = act.cancel_all()?;
    act.done()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world that only says who sent the action, has one market (1) with
    /// nobody's orders in it, and records transfers and what was asked of
    /// the index of an account's orders.
    #[derive(Default)]
    struct Sender {
        sender: AccountNumber,
        sent: Vec<(Address, Address, u64)>,
        asked: Vec<(AccountNumber, u32, usize)>,
    }

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    #[rustfmt::skip]
    impl World for Sender {
        fn ex(&self) -> AccountNumber { account("ex") }
        fn sender(&self) -> AccountNumber { self.sender }
        fn now(&self) -> u32 { 0 }
        fn config(&mut self) -> ConfigRow { ConfigRow { next_market: 2, next_order: 1, max_levels: 32, min_take: 10_000 } }
        fn put_config(&mut self, _: &ConfigRow) { unimplemented!() }
        fn market(&mut self, id: u32) -> Option<MarketRow> { (id == 1).then_some(MarketRow { id, base: 1, quote: 2, bp: 4, fee_ppm: 0, share_token: 3, lo: 1, hi: 2, qp: 4, base_name: None, quote_name: None }) }
        fn put_market(&mut self, _: &MarketRow) { unimplemented!() }
        fn market_of_pair(&mut self, _: u32, _: u32, _: u32) -> bool { unimplemented!() }
        fn pool(&mut self, id: u32) -> Option<PoolRow> { (id == 1).then_some(PoolRow { id, x: 0, y: 0, fx: 0, fy: 0, t: 0, k: 0, unclaimed_base: 0, unclaimed_quote: 0, next_g: 1, handed: 0 }) }
        fn put_pool(&mut self, _: &PoolRow) { unimplemented!() }
        fn accepted(&mut self, _: u32) -> bool { unimplemented!() }
        fn set_accepted(&mut self, _: u32, _: u32) { unimplemented!() }
        fn share_of(&mut self, _: u32) -> u32 { unimplemented!() }
        fn seq(&mut self) -> u64 { unimplemented!() }
        fn put_seq(&mut self, _: u64) { unimplemented!() }
        fn config2(&mut self) -> Config2Row { crate::two::config2_default() }
        fn put_config2(&mut self, _: &Config2Row) { unimplemented!() }
        fn params(&mut self, _: u32) -> Option<crate::MarginParams> { unimplemented!() }
        fn put_params(&mut self, _: u32, _: &crate::MarginParams) { unimplemented!() }
        fn clock(&mut self, _: u32) -> Option<ClockRow> { None }
        fn put_clock(&mut self, _: &ClockRow) { unimplemented!() }
        fn surcharge(&mut self, _: u32) -> Option<SurchargeRow> { None }
        fn put_surcharge(&mut self, _: &SurchargeRow) { unimplemented!() }
        fn position(&mut self, _: AccountNumber, _: u32) -> Option<PositionRow> { unimplemented!() }
        fn put_position(&mut self, _: &PositionRow) { unimplemented!() }
        fn del_position(&mut self, _: &PositionRow) { unimplemented!() }
        fn step(&mut self, _: u32, _: u32, _: i32) -> Option<StepRow> { unimplemented!() }
        fn put_step(&mut self, _: &StepRow) { unimplemented!() }
        fn del_step(&mut self, _: &StepRow) { unimplemented!() }
        fn step_from(&mut self, _: u32, _: u32, _: u32) -> Option<StepRow> { unimplemented!() }
        fn closed(&mut self, _: u32, _: u32, _: u32, _: u32) -> Option<ClosedRow> { unimplemented!() }
        fn put_closed(&mut self, _: &ClosedRow) { unimplemented!() }
        fn del_closed(&mut self, _: &ClosedRow) { unimplemented!() }
        fn closed_from(&mut self, _: u32, _: u32, _: u32, _: u32) -> Option<ClosedRow> { unimplemented!() }
        fn closed_back(&mut self, _: u32, _: u32, _: u32, _: u32) -> Option<ClosedRow> { unimplemented!() }
        fn chase(&mut self, _: u32, _: u32) -> Option<ChaseRow> { unimplemented!() }
        fn put_chase(&mut self, _: &ChaseRow) { unimplemented!() }
        fn owed(&mut self, _: u32, _: u32) -> Option<OwedRow> { unimplemented!() }
        fn put_owed(&mut self, _: &OwedRow) { unimplemented!() }
        fn del_owed(&mut self, _: &OwedRow) { unimplemented!() }
        fn member_from(&mut self, _: (u32, u32, i32, u32), _: u32, _: AccountNumber) -> Option<PositionRow> { unimplemented!() }
        fn debt(&mut self, _: u32, _: u32) -> Option<DebtRow> { unimplemented!() }
        fn put_debt(&mut self, _: &DebtRow) { unimplemented!() }
        fn head(&mut self, _: u32, _: u8, _: u32) -> Option<LevelRow> { unimplemented!() }
        fn put_head(&mut self, _: &LevelRow) { unimplemented!() }
        fn del_head(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<GenRow> { unimplemented!() }
        fn put_gen(&mut self, _: &GenRow) { unimplemented!() }
        fn del_gen(&mut self, _: &GenRow) { unimplemented!() }
        fn book_add(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn book_del(&mut self, _: u32, _: u8, _: u32) { unimplemented!() }
        fn best_from(&mut self, _: u32, _: u8, _: u32) -> Option<u32> { unimplemented!() }
        fn order(&mut self, _: u64) -> Option<OrderRow> { unimplemented!() }
        fn put_order(&mut self, _: &OrderRow) { unimplemented!() }
        fn del_order(&mut self, _: &OrderRow) { unimplemented!() }
        fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> { self.asked.push((owner, market, limit)); Vec::new() }
        fn token(&mut self, _: u32) -> Option<TokenInfo> { unimplemented!() }
        fn accept(&mut self, _: u32) { unimplemented!() }
        fn look(&mut self, _: u32, _: &Address) -> Look { unimplemented!() }
        fn transfer(&mut self, _: u32, from: &Address, to: &Address, amount: u64, _: u8, _: &Leg) -> R<()> { self.sent.push((*from, *to, amount)); Ok(()) }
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
            ..Default::default()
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

    /// Rule 7b's bound on what it reads: `cancelAll` asks the index of the
    /// sender's orders of the market once, for 64 entries and the one more,
    /// whatever the sender has. (An answer cannot show a read: where every
    /// order may leave, 32 are cancelled wherever the read stops. So the
    /// bound is held where the rule asks the world.)
    #[test]
    fn cancel_all_asks_the_index_for_sixty_four_of_the_senders_orders_and_one() {
        let alice = account("alice");
        let mut w = Sender {
            sender: alice,
            ..Default::default()
        };
        assert_eq!(cancel_all(&mut w, 1), Err(NOTHING));
        assert_eq!(w.asked, vec![(alice, 1, 65)]);
    }

    /// A MARKET WITHOUT ITS CLOCK ROW is not repaired: the action that
    /// would step its clock fails by name and writes nothing. (No action
    /// makes such a market: `createMarket` writes the row. This world has
    /// market 1 and answers no clock row; a write of one would stop it.)
    #[test]
    fn a_market_without_its_clock_row_fails_by_name() {
        let mut w = Sender {
            sender: account("alice"),
            ..Default::default()
        };
        assert_eq!(crate::two::poke(&mut w, 1), Err("fault: clock"));
        assert_eq!(
            take(&mut w, 1, 0, 0, 5, Ratio { quote: 1, base: 1 }, 0).map(|_| ()),
            Err("fault: clock")
        );
    }

    /// E5 since point 6, 3: nothing of a generation's `due` is swept. A
    /// generation emptied with proceeds unpaid is refused before anything
    /// of it is sent or removed. (No action reaches it: the last order of
    /// a generation is alone in it and is paid all of its `due`. This
    /// world answers no row of a generation, so a sweep that went on
    /// would fail on the removal.)
    #[test]
    fn a_generation_emptied_with_proceeds_unpaid_is_refused() {
        let mut w = Sender {
            sender: account("alice"),
            ..Default::default()
        };
        let mut act = Act::new(&mut w, 1).unwrap();
        let unpaid = GenRow {
            market: 1,
            side: 1,
            rank: 7,
            g: 0,
            open: false,
            r: 3,
            r0: 3,
            s: 9,
            acc: 0,
            due: 5,
            n: 0,
        };
        assert_eq!(act.sweep(&unpaid), Err("fault: due"));
        assert!(
            w.sent.is_empty(),
            "a generation that was refused sent its dust: {:?}",
            w.sent
        );
    }
}
