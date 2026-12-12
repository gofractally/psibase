//! `trade`: the trading core, stage 1 (trade-spec-stage1 with its
//! Amendments 1 and 2). A market is one constant-product pool and one
//! limit book on a 10-bit price grid; the orders of a price are pooled
//! and filled in proportion.
//!
//! - [`math`]: the numbers, exact, with every rounding direction.
//! - [`store`]: the rows and why they are laid out as they are.
//! - [`events`]: the UI events' records and numbers.
//! - [`index`]: what is asked of the index service (`trade+2`), which
//!   keeps `trades` and `history`, and the rows it keeps.
//!
//! What an action costs (its time on the chain thread, the rows and bytes
//! it writes, its events and its index request) is measured by the tests
//! in `tests/bench.rs` (`packages/user/Trade/run-tests.sh bench_`).
#![allow(non_snake_case)]

pub mod events;
pub mod index;
pub mod math;
pub mod store;
#[cfg(test)]
mod tests;

/// The limit of a `take`, and a level's price: `m * 2^x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

/// What a `take` did: base and quote traded (quote without the fee), the
/// fee in the asset paid, and the order the remainder rests in, or 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct TakeResult {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: u64,
}

#[psibase::service(name = "trade")]
pub mod service {
    use crate::events::{self, kind};
    use crate::math::{self, Price as P, ASK, BID, MAX_LEGS, MIN_ORDER, MIN_POOL};
    use crate::store::*;
    use crate::{Price, TakeResult};
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    use psibase::*;

    const OVERFLOW: &str = "overflow";
    const NO_BALANCE: &str = "insufficient balance";
    const TOO_SMALL: &str = "order too small";
    const CROSS: &str = "would cross";

    fn fail(why: &str) -> ! {
        abort_message(why)
    }

    fn add(a: u64, b: u64) -> u64 {
        match a.checked_add(b) {
            Some(v) => v,
            None => fail(OVERFLOW),
        }
    }

    fn amount(v: u128) -> u64 {
        if v > u64::MAX as u128 {
            fail(OVERFLOW)
        }
        v as u64
    }

    fn set_balance(db: &Db, account: u64, token: u32, value: u64) {
        let key = balance_key(account, token);
        if value == 0 {
            db.remove(&key);
        } else {
            db.put(&key, &value.to_le_bytes());
        }
    }

    /// Writes a balance that changed and tells its owner.
    fn settle(db: &Db, account: u64, token: u32, before: u64, after: u64) {
        if before != after {
            set_balance(db, account, token, after);
            events::balance_changed(account, token, after);
        }
    }

    fn set_share(db: &Db, account: u64, market: u32, value: u64) {
        let key = share_key(account, market);
        if value == 0 {
            db.remove(&key);
        } else {
            db.put(&key, &value.to_le_bytes());
        }
        events::pool_share_changed(account, market, value);
    }

    fn put_market(db: &Db, id: u32, m: &Market) {
        db.put(&market_key(id), &m.encode());
        events::pool_changed(id, m);
    }

    fn the_market(db: &Db, id: u32) -> Market {
        match db.market(id) {
            Some(m) => m,
            None => fail("no market"),
        }
    }

    fn counters(db: &Db) -> Counters {
        let mut b = [0u8; Counters::SIZE];
        db.get(&Key::new(COUNT), &mut b);
        let mut c = Counters::decode(&b);
        if c.next_order == 0 {
            c = Counters { next_order: 1, next_market: 1 };
        }
        c
    }

    /// An action's entry in its account's history: the UI event, and
    /// the one index request of the action.
    #[allow(clippy::too_many_arguments)]
    fn log(account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64) {
        events::activity(account, market, kind, token, amount, base, quote, fee, order);
        crate::index::request(account, market, kind, token, amount, base, quote, fee, order, None);
    }

    fn no_memo() -> Memo {
        Memo::new(String::new()).unwrap()
    }

    /// The sender has put `amount` of `token` at `{sender, trade, 16}`
    /// in the token service (a transfer from its own balance); this takes
    /// it into `trade`'s own balance there and credits the sender here.
    #[action]
    fn deposit(token: u32, amount: u64) {
        if amount == 0 {
            fail("zero amount")
        }
        let sender = get_sender();
        let db = Db::open(KvMode::ReadWrite);
        let seen = Key::new(TOKEN).u32(token);
        if !db.has(&seen) {
            Tokens::call().accept(token);
            db.put(&seen, &[]);
        }
        let from = Address { trustee: sender, beneficiary: SERVICE, kind: crate::FUNDING_KIND, tag: String::new() };
        Tokens::call().transfer(token, from, Address::own(SERVICE), amount.into(), no_memo(), Vec::new(), 0, 0);
        let before = db.balance(sender.value, token);
        settle(&db, sender.value, token, before, add(before, amount));
        log(sender.value, 0, kind::DEPOSIT, token, amount, 0, 0, 0, 0);
    }

    /// Gives the sender `amount` of its balance by the token service's
    /// ordinary transfer to its own balance there.
    #[action]
    fn withdraw(token: u32, amount: u64) {
        if amount == 0 {
            fail("zero amount")
        }
        let sender = get_sender();
        let db = Db::open(KvMode::ReadWrite);
        let before = db.balance(sender.value, token);
        if before < amount {
            fail(NO_BALANCE)
        }
        settle(&db, sender.value, token, before, before - amount);
        Tokens::call().transfer(token, Address::own(SERVICE), Address::own(sender), amount.into(), no_memo(), Vec::new(), 0, 0);
        log(sender.value, 0, kind::WITHDRAW, token, amount, 0, 0, 0, 0);
    }

    /// A new market with the pool `x0`, `y0`, paid from the sender's balance.
    #[action]
    fn create(base: u32, quote: u32, x0: u64, y0: u64) -> u32 {
        if base == quote {
            fail("same token")
        }
        if x0 < MIN_POOL || y0 < MIN_POOL {
            fail("pool too small")
        }
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let has_base = db.balance(sender, base);
        let has_quote = db.balance(sender, quote);
        if has_base < x0 || has_quote < y0 {
            fail(NO_BALANCE)
        }
        let mut count = counters(&db);
        let id = count.next_market;
        count.next_market += 1;
        db.put(&Key::new(COUNT), &count.encode());
        let m = Market { base, quote, x: x0, y: y0, t: x0, fx: 0, fy: 0, best: [0, 0] };
        events::market_created(id, base, quote);
        put_market(&db, id, &m);
        settle(&db, sender, base, has_base, has_base - x0);
        settle(&db, sender, quote, has_quote, has_quote - y0);
        set_share(&db, sender, id, x0);
        log(sender, id, kind::CREATE, 0, 0, x0, y0, 0, 0);
        id
    }

    /// Buys `shares` of the pool: `ceil` of that part of the reserves
    /// and of the fee pot.
    #[action]
    fn join(market: u32, shares: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut m = the_market(&db, market);
        if shares == 0 {
            fail("zero amount")
        }
        let dx = amount(math::mul_div_ceil64(m.x, shares, m.t));
        let dy = amount(math::mul_div_ceil64(m.y, shares, m.t));
        let dfx = amount(math::mul_div_ceil64(m.fx, shares, m.t));
        let dfy = amount(math::mul_div_ceil64(m.fy, shares, m.t));
        let pay_base = add(dx, dfx);
        let pay_quote = add(dy, dfy);
        let has_base = db.balance(sender, m.base);
        let has_quote = db.balance(sender, m.quote);
        if has_base < pay_base || has_quote < pay_quote {
            fail(NO_BALANCE)
        }
        m.x = add(m.x, dx);
        m.y = add(m.y, dy);
        m.fx = add(m.fx, dfx);
        m.fy = add(m.fy, dfy);
        m.t = add(m.t, shares);
        put_market(&db, market, &m);
        settle(&db, sender, m.base, has_base, has_base - pay_base);
        settle(&db, sender, m.quote, has_quote, has_quote - pay_quote);
        let mine = db.share(sender, market);
        set_share(&db, sender, market, add(mine, shares));
        log(sender, market, kind::JOIN, 0, 0, pay_base, pay_quote, 0, 0);
    }

    /// Sells `shares` of the pool: `floor` of that part of the reserves
    /// and of the fee pot.
    #[action]
    fn leave(market: u32, shares: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut m = the_market(&db, market);
        let mine = db.share(sender, market);
        if shares == 0 || mine < shares {
            fail("insufficient shares")
        }
        let dx = math::mul_div_floor64(m.x, shares, m.t) as u64;
        let dy = math::mul_div_floor64(m.y, shares, m.t) as u64;
        let dfx = math::mul_div_floor64(m.fx, shares, m.t) as u64;
        let dfy = math::mul_div_floor64(m.fy, shares, m.t) as u64;
        if m.x - dx < MIN_POOL || m.y - dy < MIN_POOL {
            fail("pool too small")
        }
        m.x -= dx;
        m.y -= dy;
        m.fx -= dfx;
        m.fy -= dfy;
        m.t -= shares;
        put_market(&db, market, &m);
        let has_base = db.balance(sender, m.base);
        let has_quote = db.balance(sender, m.quote);
        let get_base = add(dx, dfx);
        let get_quote = add(dy, dfy);
        settle(&db, sender, m.base, has_base, add(has_base, get_base));
        settle(&db, sender, m.quote, has_quote, add(has_quote, get_quote));
        set_share(&db, sender, market, mine - shares);
        log(sender, market, kind::LEAVE, 0, 0, get_base, get_quote, 0, 0);
    }

    /// Takes a level's open generation out of the book as it is: it is
    /// closed. With orders it is kept, frozen; without, only its number.
    fn close(db: &Db, market: u32, side: u8, p: P, l: &Level) {
        db.remove(&book_key(market, side, p));
        if l.n > 0 {
            db.put(&gen_key(market, side, p, l.g), &l.encode());
        } else {
            db.put(&last_key(market, side, p), &Last { g: l.g, open: false, acc: 0 }.encode());
        }
        events::level_changed(market, side, p, l, false);
    }

    /// An order of a closed generation went: the generation is deleted
    /// with its last order, and its number is remembered.
    fn leave_closed(db: &Db, market: u32, side: u8, p: P, l: &mut Level) {
        l.n -= 1;
        let key = gen_key(market, side, p, l.g);
        if l.n > 0 {
            db.put(&key, &l.encode());
            return;
        }
        db.remove(&key);
        let known = db.last_of(market, side, p);
        if known.is_none_or(|k| k.g < l.g) {
            db.put(&last_key(market, side, p), &Last { g: l.g, open: false, acc: 0 }.encode());
        }
    }

    /// The rules of `place`, the market and the balance of the offered
    /// asset being in hand. Nothing is written before every check has
    /// passed. The order's id, or why not.
    fn rest_order(db: &Db, sender: u64, market: u32, m: &mut Market, side: u8, p: P, offered: u64, balance: &mut u64) -> Result<u64, &'static str> {
        if offered < MIN_ORDER {
            return Err(TOO_SMALL);
        }
        if *balance < offered {
            return Err(NO_BALANCE);
        }
        // The other side's best level is named by the market's row.
        let other = m.best_of(side ^ 1);
        if side == BID {
            if math::bid_crosses_pool(m.x, m.y, p) || other.is_some_and(|ask| p.rank() >= ask.rank()) {
                return Err(CROSS);
            }
        } else if math::ask_crosses_pool(m.x, m.y, p) || other.is_some_and(|bid| p.rank() <= bid.rank()) {
            return Err(CROSS);
        }
        // The generation the order joins.
        let open = db.book(market, side, p);
        let mut stale = None;
        let mut reopened = false;
        let mut l = match open {
            Some(l) if l.s > l.r as u128 * math::SHARE_RATIO => {
                // Nearly empty: closed as it is, below, and a new one opened.
                stale = Some(l);
                Level { g: l.g + 1, ..Default::default() }
            }
            Some(l) => l,
            None => {
                let known = db.last_of(market, side, p);
                match known {
                    Some(k) if k.open => {
                        reopened = true;
                        Level { g: k.g, acc: k.acc, ..Default::default() }
                    }
                    _ => {
                        let closed = db.last_closed(market, side, p);
                        let last = match (known, closed) {
                            (Some(k), Some(c)) => Some(k.g.max(c)),
                            (Some(k), None) => Some(k.g),
                            (None, c) => c,
                        };
                        Level { g: last.map_or(0, |g| g + 1), ..Default::default() }
                    }
                }
            }
        };
        let s = if l.s == 0 {
            offered as u128
        } else {
            match math::shares_for(offered, l.r, l.s) {
                Some(s) => s,
                None => return Err(OVERFLOW),
            }
        };
        if s == 0 {
            return Err(TOO_SMALL);
        }
        let Some(r) = l.r.checked_add(offered) else { return Err(OVERFLOW) };
        if l.s + s >= math::SHARE_LIMIT {
            return Err(OVERFLOW);
        }
        // Every check has passed.
        if let Some(old) = stale {
            close(db, market, side, p, &old);
        }
        if reopened {
            db.remove(&last_key(market, side, p));
        }
        l.r = r;
        l.s += s;
        l.n += 1;
        db.put(&book_key(market, side, p), &l.encode());
        events::level_changed(market, side, p, &l, true);
        // (The caller writes the market's row if this changed it.)
        m.offer(side, p);

        let mut count = counters(db);
        let id = count.next_order;
        count.next_order += 1;
        db.put(&Key::new(COUNT), &count.encode());
        let order = Order { owner: sender, market, side, x: p.x, m: p.m, g: l.g, taken: 0, s, acc0: l.acc };
        db.put(&order_key(id), &order.encode());
        db.put(&mine_key(sender, market, id), &[]);
        events::order_changed(id, &order, true);
        *balance -= offered;
        Ok(id)
    }

    /// A resting order of `amount` of the offered asset (bid: quote, ask: base).
    #[action]
    fn place(market: u32, side: u8, m: u16, x: i8, amount: u64) -> u64 {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut mkt = the_market(&db, market);
        if side > ASK {
            fail("bad side")
        }
        let p = P { m, x };
        if !p.valid() {
            fail("bad price")
        }
        if amount < MIN_ORDER {
            fail(TOO_SMALL)
        }
        let token = if side == BID { mkt.quote } else { mkt.base };
        let before = db.balance(sender, token);
        let mut balance = before;
        let best = mkt.best;
        match rest_order(&db, sender, market, &mut mkt, side, p, amount, &mut balance) {
            Ok(id) => {
                if mkt.best != best {
                    // A new best level: the row says so (no reserve changed: no event).
                    db.put(&market_key(market), &mkt.encode());
                }
                settle(&db, sender, token, before, balance);
                let (base, quote) = if side == BID { (0, amount) } else { (amount, 0) };
                log(sender, market, kind::PLACE, 0, 0, base, quote, 0, id);
                id
            }
            Err(why) => fail(why),
        }
    }

    /// The order, for its owner.
    fn own_order(db: &Db, id: u64, sender: u64) -> Order {
        let Some(o) = db.order(id) else { fail("no order") };
        if o.owner != sender {
            fail("not owner")
        }
        o
    }

    fn claimable(o: &Order, acc: u128) -> u64 {
        match math::earned(o.s, acc, o.acc0) {
            Some(e) => e - o.taken,
            None => fail(OVERFLOW),
        }
    }

    /// Pays `offered` of the order's own asset and `proceeds` of the other.
    fn pay(db: &Db, m: &Market, o: &Order, offered: u64, proceeds: u64) -> (u64, u64) {
        let (base, quote) = if o.side == BID { (proceeds, offered) } else { (offered, proceeds) };
        for (token, plus) in [(m.base, base), (m.quote, quote)] {
            if plus != 0 {
                let before = db.balance(o.owner, token);
                settle(db, o.owner, token, before, add(before, plus));
            }
        }
        (base, quote)
    }

    fn drop_order(db: &Db, id: u64, o: &Order) {
        db.remove(&order_key(id));
        db.remove(&mine_key(o.owner, o.market, id));
        events::order_changed(id, o, false);
    }

    /// Takes the order out of its level: what is left of it and what it
    /// earned go to the balance.
    #[action]
    fn cancel(order: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut o = own_order(&db, order, sender);
        let mut m = the_market(&db, o.market);
        let p = o.price();
        let (left, earned) = match db.book(o.market, o.side, p) {
            Some(mut l) if l.g == o.g => {
                let left = math::remaining(o.s, l.r, l.s);
                let earned = claimable(&o, l.acc);
                l.r -= left;
                l.s -= o.s;
                l.n -= 1;
                if l.s != 0 {
                    db.put(&book_key(o.market, o.side, p), &l.encode());
                    events::level_changed(o.market, o.side, p, &l, true);
                } else {
                    if l.r != 0 {
                        // Dust nobody has a share of: closed, and it stays.
                        close(&db, o.market, o.side, p, &l);
                    } else {
                        // Open and empty: joined again under the same number.
                        db.remove(&book_key(o.market, o.side, p));
                        db.put(&last_key(o.market, o.side, p), &Last { g: l.g, open: true, acc: l.acc }.encode());
                        events::level_changed(o.market, o.side, p, &l, true);
                    }
                    // The level left the book: if it was the side's best, the next one is.
                    if m.best_of(o.side) == Some(p) {
                        m.set_best(o.side, db.best(o.market, o.side).map(|(next, _)| next));
                        db.put(&market_key(o.market), &m.encode());
                    }
                }
                (left, earned)
            }
            _ => {
                let Some(mut l) = db.closed(o.market, o.side, p, o.g) else { fail("no order") };
                let paid = (math::remaining(o.s, l.r, l.s), claimable(&o, l.acc));
                leave_closed(&db, o.market, o.side, p, &mut l);
                paid
            }
        };
        o.taken = add(o.taken, earned);
        let (base, quote) = pay(&db, &m, &o, left, earned);
        drop_order(&db, order, &o);
        log(sender, o.market, kind::CANCEL, 0, 0, base, quote, 0, order);
    }

    /// Pays what the order has earned. Of a closed generation it also
    /// pays what is left of the order, and the order is gone.
    #[action]
    fn claim(order: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut o = own_order(&db, order, sender);
        let p = o.price();
        match db.book(o.market, o.side, p) {
            Some(l) if l.g == o.g => {
                let earned = claimable(&o, l.acc);
                if earned == 0 {
                    fail("nothing done")
                }
                o.taken = add(o.taken, earned);
                db.put(&order_key(order), &o.encode());
                let (base, quote) = pay(&db, &the_market(&db, o.market), &o, 0, earned);
                events::order_changed(order, &o, true);
                log(sender, o.market, kind::CLAIM, 0, 0, base, quote, 0, order);
            }
            _ => {
                let Some(mut l) = db.closed(o.market, o.side, p, o.g) else { fail("no order") };
                let left = math::remaining(o.s, l.r, l.s);
                let earned = claimable(&o, l.acc);
                leave_closed(&db, o.market, o.side, p, &mut l);
                o.taken = add(o.taken, earned);
                let (base, quote) = pay(&db, &the_market(&db, o.market), &o, left, earned);
                drop_order(&db, order, &o);
                log(sender, o.market, kind::CLAIM, 0, 0, base, quote, 0, order);
            }
        }
    }

    /// Trades `amount` of base now (side 0: buys it, 1: sells it), the
    /// pool and the book each where it is the better, to at most
    /// `MAX_LEGS` legs and not beyond `limit`; with `rest`, what is left
    /// rests at the limit.
    #[action]
    fn take(market: u32, side: u8, amount: u64, limit: Option<Price>, rest: bool) -> TakeResult {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut m = the_market(&db, market);
        if side > 1 {
            fail("bad side")
        }
        if amount == 0 {
            fail("zero amount")
        }
        let limit = limit.map(|l| P { m: l.m, x: l.x });
        if limit.is_some_and(|l| !l.valid()) {
            fail("bad price")
        }
        let buy = side == 0;
        let base_before = db.balance(sender, m.base);
        let quote_before = db.balance(sender, m.quote);
        // What the sender has left to pay with, and what it has received.
        let mut funds = if buy { quote_before } else { base_before };
        let mut received = 0u64;
        let mut left = amount;
        let mut legs = 0u32;
        // Bid levels a sell closed and passed over: each counts toward
        // MAX_LEGS (Amendment 5, X2), none is a leg that traded.
        let mut passed = 0u32;
        let mut fees = 0u64;
        let mut pool_base = 0u64;
        // The side of the book this take meets, and its best level: its
        // price (the market's row names it), and its row once it is read.
        // Nothing here (`None`): to be found in the book.
        let book_side = if buy { ASK } else { BID };
        let book_before = m.best;
        let mut best: Option<Option<(P, Option<Level>)>> = Some(m.best_of(book_side).map(|p| (p, None)));
        // The best level was filled in part and is not written yet.
        let mut unwritten = false;

        while left > 0 && legs + passed < MAX_LEGS {
            let mut level = match best {
                Some(known) => known,
                None => {
                    // The best level left the book: the next one is found there.
                    let found = db.best(market, book_side);
                    m.set_best(book_side, found.map(|(p, _)| p));
                    let found = found.map(|(p, l)| (p, Some(l)));
                    best = Some(found);
                    found
                }
            };
            if let (false, Some((p, row))) = (buy, level) {
                let l = row.unwrap_or_else(|| the_level(&db, market, BID, p));
                if !math::can_buy(l.r, p) {
                    // It cannot buy: closed as it is, and passed over.
                    close(&db, market, BID, p, &l);
                    passed += 1;
                    best = None;
                    continue;
                }
                level = Some((p, Some(l)));
                best = Some(level);
            }
            // Whether the pool is the better side of a price.
            let pool_beats = |p: P| {
                if buy {
                    math::quote_floor_wide(m.x, p) > m.y as u128
                } else {
                    math::quote_ceil_wide(m.x, p) < m.y as u128
                }
            };
            let within = |p: P| limit.is_none_or(|l| if buy { p.rank() <= l.rank() } else { p.rank() >= l.rank() });
            let level = level.filter(|(p, _)| within(*p));
            if let Some(l) = limit {
                if level.is_none() && !pool_beats(l) {
                    break;
                }
            }
            if level.is_none_or(|(p, _)| pool_beats(p)) {
                // The pool leg, bounded by the level and the limit.
                let bound = match (level, limit) {
                    (Some((p, _)), _) => Some(p),
                    (None, l) => l,
                };
                if buy {
                    let dx = math::buy_pool_leg(m.x, m.y, left, bound);
                    if dx > 0 {
                        let dy = amount_of(math::buy_cost(m.x, m.y, dx));
                        let fee = math::fee(dy);
                        let cost = add(dy, fee);
                        if funds < cost {
                            fail(NO_BALANCE)
                        }
                        funds -= cost;
                        received += dx;
                        m.x -= dx;
                        m.y = add(m.y, dy);
                        m.fy = add(m.fy, fee);
                        fees += fee;
                        pool_base += dx;
                        left -= dx;
                        legs += 1;
                        continue;
                    }
                } else {
                    let dx = math::sell_pool_leg(m.x, m.y, left, bound);
                    // A pool leg that would pay the taker nothing is not made
                    // (Amendments 8 and 9: H2, N1): the take goes on with
                    // the level, as when the pool has reached its bound.
                    let dy = math::sell_proceeds(m.x, m.y, dx);
                    if dx > 0 && dy > 0 {
                        let fee = math::fee(dx);
                        let cost = add(dx, fee);
                        if funds < cost {
                            fail(NO_BALANCE)
                        }
                        funds -= cost;
                        received = add(received, dy);
                        m.x = add(m.x, dx);
                        m.y -= dy;
                        m.fx = add(m.fx, fee);
                        fees += fee;
                        pool_base += dx;
                        left -= dx;
                        legs += 1;
                        continue;
                    }
                }
            }
            // The level leg; a round that makes no leg ends the loop.
            let Some((p, row)) = level else { break };
            let mut l = row.unwrap_or_else(|| the_level(&db, market, book_side, p));
            let closed;
            if buy {
                let d = left.min(l.r);
                let q = match math::quote_ceil(d, p) {
                    Some(q) => q,
                    None => fail(OVERFLOW),
                };
                let fee = math::fee(q);
                let cost = add(q, fee);
                if funds < cost {
                    fail(NO_BALANCE)
                }
                funds -= cost;
                received += d;
                l.r -= d;
                l.acc = grow(l.acc, q, l.s);
                m.fy = add(m.fy, fee);
                fees += fee;
                left -= d;
                closed = l.r == 0;
            } else {
                let d = left.min(math::max_base(l.r, p));
                // At most `l.r`: `d` is at most what `l.r` buys.
                let q = math::quote_floor_wide(d, p) as u64;
                if q == 0 {
                    // A level leg that would pay nothing is not made, and
                    // the take ends here (H2).
                    break;
                }
                let fee = math::fee(d);
                let cost = add(d, fee);
                if funds < cost {
                    fail(NO_BALANCE)
                }
                funds -= cost;
                received = add(received, q);
                l.r -= q;
                l.acc = grow(l.acc, d, l.s);
                m.fx = add(m.fx, fee);
                fees += fee;
                left -= d;
                closed = !math::can_buy(l.r, p);
            }
            legs += 1;
            if closed {
                close(&db, market, book_side, p, &l);
                best = None;
                unwritten = false;
            } else {
                // It stays the best level: written once, when the legs are done.
                best = Some(Some((p, Some(l))));
                unwritten = true;
            }
        }
        match best {
            // The last leg closed the best level: the market's row is told the next.
            None => m.set_best(book_side, db.best(market, book_side).map(|(p, _)| p)),
            Some(Some((p, Some(l)))) if unwritten => {
                db.put(&book_key(market, book_side, p), &l.encode());
                events::level_changed(market, book_side, p, &l, true);
            }
            _ => {}
        }

        let done = amount - left;
        let (base, quote) = if buy { (done, quote_before - funds - fees) } else { (done, received) };
        // The remainder rests at the limit.
        let mut order = 0;
        if let (true, Some(l), true, true) = (rest, limit, left > 0, legs + passed < MAX_LEGS) {
            let offered = if buy { math::quote_ceil(left, l) } else { Some(left) };
            if let Some(offered) = offered {
                if let Ok(id) = rest_order(&db, sender, market, &mut m, if buy { BID } else { ASK }, l, offered, &mut funds) {
                    order = id;
                }
            }
        }
        if legs > 0 {
            put_market(&db, market, &m);
            events::traded(market, side, base, quote, fees, pool_base, legs);
        } else if m.best != book_before {
            // Only the book's best levels changed (a level passed over, the order resting).
            db.put(&market_key(market), &m.encode());
        }
        if legs == 0 && order == 0 {
            fail("nothing done")
        }
        let (base_after, quote_after) = if buy { (add(base_before, received), funds) } else { (funds, add(quote_before, received)) };
        settle(&db, sender, m.base, base_before, base_after);
        settle(&db, sender, m.quote, quote_before, quote_after);
        // One index request for both of the take's records.
        events::activity(sender, market, kind::TAKE, 0, 0, base, quote, fees, order);
        let trade = if legs > 0 { Some((side, pool_base, legs)) } else { None };
        crate::index::request(sender, market, kind::TAKE, 0, 0, base, quote, fees, order, trade);
        TakeResult { base, quote, fee: fees, order }
    }

    /// A level the market's row names: it is in the book.
    fn the_level(db: &Db, market: u32, side: u8, p: P) -> Level {
        match db.book(market, side, p) {
            Some(l) => l,
            None => fail("book"),
        }
    }

    fn amount_of(v: u128) -> u64 {
        amount(v)
    }

    /// A fill of `paid` to a level of `shares`: its new `acc`.
    fn grow(acc: u128, paid: u64, shares: u128) -> u128 {
        match acc.checked_add(math::acc_step(paid, shares)) {
            Some(v) => v,
            None => fail(OVERFLOW),
        }
    }
}

/// The kind of the address a deposit is funded at in the token service:
/// `{sender, trade, 16}`.
pub const FUNDING_KIND: u8 = 16;
