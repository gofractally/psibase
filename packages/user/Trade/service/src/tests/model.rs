//! A second implementation of the standard, for the tests: written from
//! the text (sections 1 to 3 and Amendments 1 to 3), with none of the
//! service's code. Everything is kept the plain way: every order and
//! every generation in a map, wide numbers in five 64-bit words, the
//! pool's leg found by bisection on the text's own condition.

use std::cmp::Ordering;
use std::collections::BTreeMap;

pub type Res<T> = Result<T, &'static str>;

pub const FEE_PPM: u64 = 1000;
pub const MIN_ORDER: u64 = 10_000;
pub const MIN_POOL: u64 = 1_000_000;
pub const MAX_LEGS: u32 = 32;
/// Amendment 15, P1.
pub const PAGES: usize = 8;
pub const PAGE_ORDERS: usize = 32;

/// An unsigned number of 320 bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Big([u64; 5]);

impl Big {
    pub fn of(v: u128) -> Big {
        Big([v as u64, (v >> 64) as u64, 0, 0, 0])
    }
    pub fn mul(self, o: Big) -> Big {
        let mut out = [0u64; 5];
        for i in 0..5 {
            let mut carry = 0u128;
            for j in 0..5 - i {
                let v = self.0[i] as u128 * o.0[j] as u128 + out[i + j] as u128 + carry;
                out[i + j] = v as u64;
                carry = v >> 64;
            }
        }
        Big(out)
    }
    pub fn add(self, o: Big) -> Big {
        let mut out = [0u64; 5];
        let mut carry = 0u128;
        for i in 0..5 {
            let v = self.0[i] as u128 + o.0[i] as u128 + carry;
            out[i] = v as u64;
            carry = v >> 64;
        }
        Big(out)
    }
    pub fn sub(self, o: Big) -> Big {
        assert!(self >= o);
        let mut out = [0u64; 5];
        let mut borrow = 0i128;
        for i in 0..5 {
            let v = self.0[i] as i128 - o.0[i] as i128 - borrow;
            out[i] = v as u64;
            borrow = (v < 0) as i128;
        }
        Big(out)
    }
    pub fn bit(self, n: usize) -> bool {
        self.0[n / 64] >> (n % 64) & 1 == 1
    }
    pub fn shl(self, n: u32) -> Big {
        let (words, bits) = ((n / 64) as usize, n % 64);
        let mut out = [0u64; 5];
        for i in (words..5).rev() {
            let from = i - words;
            out[i] = self.0[from] << bits;
            if bits > 0 && from > 0 {
                out[i] |= self.0[from - 1] >> (64 - bits);
            }
        }
        Big(out)
    }
    fn top_bit(self) -> usize {
        for i in (0..5).rev() {
            if self.0[i] != 0 {
                return i * 64 + 64 - self.0[i].leading_zeros() as usize;
            }
        }
        0
    }
    /// (quotient, remainder), by long division a bit at a time from the dividend's top bit.
    pub fn div(self, d: Big) -> (Big, Big) {
        assert!(d != Big::of(0));
        let mut q = Big([0; 5]);
        let mut r = Big([0; 5]);
        for i in (0..self.top_bit()).rev() {
            r = r.shl(1);
            if self.bit(i) {
                r.0[0] |= 1;
            }
            if r >= d {
                r = r.sub(d);
                q.0[i / 64] |= 1 << (i % 64);
            }
        }
        (q, r)
    }
    pub fn floor_div(self, d: Big) -> Big {
        self.div(d).0
    }
    pub fn ceil_div(self, d: Big) -> Big {
        let (q, r) = self.div(d);
        if r == Big::of(0) {
            q
        } else {
            q.add(Big::of(1))
        }
    }
    pub fn u128(self) -> Option<u128> {
        (self.0[2] == 0 && self.0[3] == 0 && self.0[4] == 0).then(|| self.0[0] as u128 | (self.0[1] as u128) << 64)
    }
    pub fn u64(self) -> Option<u64> {
        self.u128().filter(|v| *v <= u64::MAX as u128).map(|v| v as u64)
    }
}

impl PartialOrd for Big {
    fn partial_cmp(&self, o: &Big) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Big {
    fn cmp(&self, o: &Big) -> Ordering {
        for i in (0..5).rev() {
            if self.0[i] != o.0[i] {
                return self.0[i].cmp(&o.0[i]);
            }
        }
        Ordering::Equal
    }
}

fn big(v: u64) -> Big {
    Big::of(v as u128)
}

/// A price `(m, x)`.
pub type Px = (u16, i8);

pub fn price_ok(p: Px) -> bool {
    (512..=1023).contains(&p.0) && (-64..=64).contains(&p.1)
}

/// The price as a number scaled by 2^64, to compare by value.
fn value(p: Px) -> Big {
    big(p.0 as u64).shl((p.1 as i32 + 64) as u32)
}

/// `d * m * 2^x` as a fraction over 2^64.
fn scaled(d: u64, p: Px) -> Big {
    big(d).mul(value(p))
}

pub fn quote_floor(d: u64, p: Px) -> Big {
    scaled(d, p).floor_div(Big::of(1 << 64))
}

pub fn quote_ceil(d: u64, p: Px) -> Big {
    scaled(d, p).ceil_div(Big::of(1 << 64))
}

pub fn fee(a: u64) -> u64 {
    big(a).mul(big(FEE_PPM)).ceil_div(big(1_000_000)).u64().unwrap()
}

/// `floor(r / price)`.
fn buys(r: u64, p: Px) -> Big {
    big(r).mul(Big::of(1 << 64)).floor_div(value(p))
}

/// G1: a bid level can buy only if what it buys is paid at least one atom.
fn can_buy(r: u64, p: Px) -> bool {
    let d = buys(r, p).u64().unwrap_or(u64::MAX);
    quote_floor(d, p) >= big(1)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gen {
    pub r: u64,
    pub s: u128,
    pub acc: u128,
    pub open: bool,
    /// For the audit only: its orders, the proceeds held for them, and
    /// how much of `r` a closed generation has paid back (its `r` stays).
    pub orders: u32,
    pub pot: u64,
    pub returned: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub owner: u64,
    pub market: u32,
    pub side: u8,
    pub p: Px,
    pub g: u32,
    pub s: u128,
    pub acc0: u128,
    pub taken: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Market {
    pub base: u32,
    pub quote: u32,
    pub x: u64,
    pub y: u64,
    pub t: u64,
    pub fx: u64,
    pub fy: u64,
    /// (side, price) to the level's generations, by number.
    pub levels: BTreeMap<(u8, Px), Vec<Gen>>,
    pub shares: BTreeMap<u64, u64>,
}

impl Market {
    fn open_gen(&self, side: u8, p: Px) -> Option<&Gen> {
        self.levels.get(&(side, p)).and_then(|g| g.last()).filter(|g| g.open)
    }
    /// The best level of a side that has something left: the lowest ask, the highest bid.
    pub fn best(&self, side: u8) -> Option<Px> {
        let live = self.levels.iter().filter(|((s, _), g)| *s == side && g.last().is_some_and(|g| g.open && g.r > 0)).map(|((_, p), _)| *p);
        if side == 1 {
            live.min_by_key(|p| value(*p))
        } else {
            live.max_by_key(|p| value(*p))
        }
    }
    fn buy_fits(&self, dx: u64, bound: Px) -> bool {
        let dy = big(self.y).mul(big(dx)).ceil_div(big(self.x - dx));
        quote_floor(self.x - dx, bound) >= big(self.y).add(dy)
    }
    fn sell_fits(&self, dx: u64, bound: Option<Px>) -> bool {
        let xn = big(self.x).add(big(dx));
        let dy = big(self.y).mul(big(dx)).floor_div(xn);
        let rest = big(self.y).sub(dy);
        if rest < big(MIN_POOL) {
            return false;
        }
        match bound {
            None => true,
            // quote_ceil(X + dx, B) <= Y - dy, with X + dx as wide as it is
            Some(b) => xn.mul(value(b)).ceil_div(Big::of(1 << 64)) <= rest,
        }
    }
}

/// The pool leg of the text, by bisection: for the test of the service's own search.
pub fn pool_leg(x: u64, y: u64, left: u64, bound: Option<Px>, buy: bool) -> u64 {
    let m = Market { x, y, ..Default::default() };
    if buy {
        let most = left.min(x - MIN_POOL);
        match bound {
            None => most,
            Some(b) => bisect(most, |dx| m.buy_fits(dx, b)),
        }
    } else {
        bisect(left.min(u64::MAX - x), |dx| m.sell_fits(dx, bound))
    }
}

fn bisect(hi: u64, fits: impl Fn(u64) -> bool) -> u64 {
    // the largest v in 1..=hi that fits, fitting being true up to a point; 0 if none
    let (mut lo, mut hi) = (0u64, hi);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub balance: BTreeMap<(u64, u32), u64>,
    pub markets: Vec<Market>,
    pub orders: BTreeMap<u64, Order>,
    pub last_order: u64,
    /// Deposited less withdrawn, by token: what the token service holds for trade.
    pub holding: BTreeMap<u32, u64>,
    /// The events of the last action that succeeded.
    pub events: Vec<String>,
    /// The time of the block the next action is in, in whole seconds
    /// (Amendment 12): set by whoever runs the action.
    pub now: u64,
    /// The number of that block (Amendment 16, R2).
    pub block: u32,
    /// Every `traded` record so far, oldest first: (market, its block's time and number).
    pub trade_times: Vec<(u32, u64, u32)>,
    /// Every `activity` record so far, oldest first: (account, market, its block's time and number).
    pub history_times: Vec<(u64, u32, u64, u32)>,
    /// Amendment 15, P1: an account's pages 0 to 7, the ids of each in order.
    pub pages: BTreeMap<u64, [Vec<u64>; PAGES]>,
    /// M1: an account's turn; always kept (Note 3 (69)); 0 when never set.
    pub turn: BTreeMap<u64, usize>,
    /// Of the action being run: the pages it has collected, in order;
    /// what its collects paid for each order (base, quote); the orders
    /// its collects removed, with their markets; the collects' events.
    pub collected: Vec<usize>,
    pub paid: BTreeMap<u64, (u64, u64)>,
    pub gone: BTreeMap<u64, u32>,
    pub collect_events: Vec<String>,
    /// How many of `events`, from the first, are the collects' (P8: they
    /// come before the action's own, in the order the pages were collected).
    pub from_collects: usize,
}

pub mod kind {
    pub const DEPOSIT: u8 = 0;
    pub const WITHDRAW: u8 = 1;
    pub const CREATE: u8 = 2;
    pub const JOIN: u8 = 3;
    pub const LEAVE: u8 = 4;
    pub const PLACE: u8 = 5;
    pub const CANCEL: u8 = 6;
    pub const CLAIM: u8 = 7;
    /// Amendment 17, U1: 8 a take that bought base, 9 one that sold it.
    pub const TAKE: u8 = 8;
    pub const TAKE_SELL: u8 = 9;
}

impl Model {
    pub fn bal(&self, a: u64, t: u32) -> u64 {
        self.balance.get(&(a, t)).copied().unwrap_or(0)
    }
    fn credit(&mut self, a: u64, t: u32, v: u64) -> Res<()> {
        let now = self.bal(a, t).checked_add(v).ok_or("overflow")?;
        self.balance.insert((a, t), now);
        Ok(())
    }
    fn debit(&mut self, a: u64, t: u32, v: u64) -> Res<()> {
        let now = self.bal(a, t).checked_sub(v).ok_or("insufficient balance")?;
        self.balance.insert((a, t), now);
        Ok(())
    }
    fn market(&self, id: u32) -> Res<&Market> {
        if id == 0 {
            return Err("no market");
        }
        self.markets.get(id as usize - 1).ok_or("no market")
    }
    fn mkt(&mut self, id: u32) -> &mut Market {
        &mut self.markets[id as usize - 1]
    }

    /// Runs one action: all of it or none; and the events of a success.
    fn action<T>(&mut self, sender: u64, run: impl FnOnce(&mut Model, &mut Vec<String>) -> Res<T>) -> Res<T> {
        let before = self.clone();
        let mut events = Vec::new();
        self.collected.clear();
        self.paid.clear();
        self.gone.clear();
        self.collect_events.clear();
        match run(self, &mut events) {
            Ok(out) => {
                // P8: the collects' events first.
                self.from_collects = self.collect_events.len();
                let mut all = std::mem::take(&mut self.collect_events);
                all.append(&mut events);
                let mut events = all;
                // balanceChanged: only a balance that differs at the end.
                let mut tokens: Vec<u32> = self.balance.keys().filter(|(a, _)| *a == sender).map(|(_, t)| *t).collect();
                tokens.dedup();
                for t in tokens {
                    if self.bal(sender, t) != before.bal(sender, t) {
                        events.push(format!("balanceChanged to={sender} {sender} {t} {}", self.bal(sender, t)));
                    }
                }
                // Amendment 12: a trade and a history entry carry their block's time.
                for e in &events {
                    let w: Vec<&str> = e.split(' ').collect();
                    let n = |i: usize| w[i].parse::<u64>().unwrap();
                    match w[0] {
                        "traded" => self.trade_times.push((n(2) as u32, self.now, self.block)),
                        "activity" => self.history_times.push((n(2), n(3) as u32, self.now, self.block)),
                        _ => {}
                    }
                }
                self.events = events;
                Ok(out)
            }
            Err(why) => {
                *self = before;
                self.events.clear();
                self.from_collects = 0;
                Err(why)
            }
        }
    }

    fn activity(events: &mut Vec<String>, account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64) {
        events.push(format!("activity to={account} {account} {market} {kind} {token} {amount} {base} {quote} {fee} {order}"));
    }
    fn pool_changed(&self, events: &mut Vec<String>, id: u32) {
        let m = &self.markets[id as usize - 1];
        events.push(format!("poolChanged to=public {id} {} {} {} {} {}", m.x, m.y, m.t, m.fx, m.fy));
    }
    fn level_changed(&self, events: &mut Vec<String>, id: u32, side: u8, p: Px, g: usize) {
        let gen = &self.markets[id as usize - 1].levels[&(side, p)][g];
        events.push(format!("levelChanged to=public {id} {side} {} {} {g} {} {} {} {}", p.0, p.1, gen.r, gen.s, gen.acc, gen.open));
    }
    fn order_changed(events: &mut Vec<String>, id: u64, o: &Order, open: bool) {
        events.push(format!("orderChanged to={} {} {id} {} {} {} {} {} {} {} {} {open}", o.owner, o.owner, o.market, o.side, o.p.0, o.p.1, o.g, o.s, o.acc0, o.taken));
    }
    fn share_changed(&self, events: &mut Vec<String>, account: u64, id: u32) {
        let shares = self.markets[id as usize - 1].shares.get(&account).copied().unwrap_or(0);
        events.push(format!("poolShareChanged to={account} {account} {id} {shares}"));
    }

    // AMENDMENT 15 with its Notes 1 to 3, from the text.

    /// M1: the first existing page at or after the turn, going on from 7
    /// to 0, that this action has not collected.
    fn next_page(&self, a: u64) -> Option<usize> {
        let turn = self.turn.get(&a).copied().unwrap_or(0);
        let pages = self.pages.get(&a)?;
        (0..PAGES).map(|i| (turn + i) % PAGES).find(|p| !pages[*p].is_empty() && !self.collected.contains(p))
    }
    /// The page the account's next action collects first.
    pub fn next_of(&self, a: u64) -> Option<usize> {
        let turn = self.turn.get(&a).copied().unwrap_or(0);
        let pages = self.pages.get(&a)?;
        (0..PAGES).map(|i| (turn + i) % PAGES).find(|p| !pages[*p].is_empty())
    }
    /// The page an order is in.
    pub fn page_of(&self, id: u64) -> usize {
        let pages = &self.pages[&self.orders[&id].owner];
        pages.iter().position(|p| p.contains(&id)).expect("an order is in a page of its owner")
    }
    /// P1: a new order goes into the lowest page with room.
    fn into_page(&mut self, a: u64, id: u64) {
        let pages = self.pages.entry(a).or_default();
        let p = pages.iter().position(|p| p.len() < PAGE_ORDERS).expect("room was looked for");
        pages[p].push(id);
        assert!(pages[p].windows(2).all(|w| w[0] < w[1]));
    }
    fn out_of_page(&mut self, a: u64, id: u64) {
        for p in self.pages.get_mut(&a).unwrap().iter_mut() {
            p.retain(|have| *have != id);
        }
    }
    /// P2: every order of the page is settled as `claim` settles one.
    /// Whenever a page is collected the turn becomes its number plus one.
    fn collect(&mut self, a: u64, p: usize) -> Res<()> {
        self.collected.push(p);
        self.turn.insert(a, (p + 1) % PAGES);
        for id in self.pages[&a][p].clone() {
            let mut o = self.orders[&id].clone();
            let gen = self.mkt(o.market).levels.get_mut(&(o.side, o.p)).unwrap().get_mut(o.g as usize).unwrap();
            let earned = Self::claimable(&o, gen)?;
            let closed = !gen.open;
            if !closed && earned == 0 {
                // Nothing to pay, not removed: unchanged, and no event.
                continue;
            }
            let left = if closed { Self::remaining(&o, gen) } else { 0 };
            gen.pot = gen.pot.checked_sub(earned).expect("a level pays out more than it took in");
            if closed {
                gen.orders -= 1;
                gen.returned += left;
            }
            o.taken += earned;
            let (base, quote) = self.pay(&o, left, earned)?;
            if closed {
                self.orders.remove(&id);
                self.out_of_page(a, id);
                self.gone.insert(id, o.market);
            } else {
                self.orders.insert(id, o.clone());
            }
            let paid = self.paid.entry(id).or_default();
            *paid = (paid.0 + base, paid.1 + quote);
            let mut ev = std::mem::take(&mut self.collect_events);
            Self::order_changed(&mut ev, id, &o, !closed);
            self.collect_events = ev;
        }
        Ok(())
    }
    /// Collects the next page; whether there was one.
    fn collect_next(&mut self, a: u64) -> Res<bool> {
        match self.next_page(a) {
            Some(p) => self.collect(a, p).map(|_| true),
            None => Ok(false),
        }
    }
    /// P3: whether the balance covers the amount, after collecting the
    /// next page, and the next, for as long as it does not.
    fn covers(&mut self, a: u64, token: u32, amount: u64) -> Res<bool> {
        while self.bal(a, token) < amount {
            if !self.collect_next(a)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    /// P3 for an action: paid, or refused.
    fn charge(&mut self, a: u64, token: u32, amount: u64) -> Res<()> {
        if !self.covers(a, token, amount)? {
            return Err("insufficient balance");
        }
        self.debit(a, token, amount)
    }
    /// P4: whether a page has room, after collecting while none has.
    fn room(&mut self, a: u64) -> Res<bool> {
        loop {
            if self.pages.get(&a).is_none_or(|pages| pages.iter().any(|p| p.len() < PAGE_ORDERS)) {
                return Ok(true);
            }
            if !self.collect_next(a)? {
                return Ok(false);
            }
        }
    }

    pub fn deposit(&mut self, sender: u64, token: u32, amount: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            if amount == 0 {
                return Err("zero amount");
            }
            m.collect_next(sender)?;
            m.credit(sender, token, amount)?;
            *m.holding.entry(token).or_default() += amount;
            Self::activity(ev, sender, 0, kind::DEPOSIT, token, amount, 0, 0, 0, 0);
            Ok(())
        })
    }

    pub fn withdraw(&mut self, sender: u64, token: u32, amount: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            if amount == 0 {
                return Err("zero amount");
            }
            m.collect_next(sender)?;
            m.charge(sender, token, amount)?;
            *m.holding.entry(token).or_default() -= amount;
            Self::activity(ev, sender, 0, kind::WITHDRAW, token, amount, 0, 0, 0, 0);
            Ok(())
        })
    }

    pub fn create(&mut self, sender: u64, base: u32, quote: u32, x0: u64, y0: u64) -> Res<u32> {
        self.action(sender, |m, ev| {
            if base == quote {
                return Err("same token");
            }
            if x0 < MIN_POOL || y0 < MIN_POOL {
                return Err("pool too small");
            }
            m.collect_next(sender)?;
            m.charge(sender, base, x0)?;
            m.charge(sender, quote, y0)?;
            let mut market = Market { base, quote, x: x0, y: y0, t: x0, ..Default::default() };
            market.shares.insert(sender, x0);
            m.markets.push(market);
            let id = m.markets.len() as u32;
            ev.push(format!("marketCreated to=public {id} {base} {quote}"));
            m.pool_changed(ev, id);
            m.share_changed(ev, sender, id);
            Self::activity(ev, sender, id, kind::CREATE, 0, 0, x0, y0, 0, 0);
            Ok(id)
        })
    }

    pub fn join(&mut self, sender: u64, market: u32, shares: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            if shares == 0 {
                return Err("zero amount");
            }
            m.collect_next(sender)?;
            let k = m.market(market)?.clone();
            let part = |v: u64| big(v).mul(big(shares)).ceil_div(big(k.t)).u64().ok_or("overflow");
            let (dx, dy, dfx, dfy) = (part(k.x)?, part(k.y)?, part(k.fx)?, part(k.fy)?);
            let pay_base = dx.checked_add(dfx).ok_or("overflow")?;
            let pay_quote = dy.checked_add(dfy).ok_or("overflow")?;
            m.charge(sender, k.base, pay_base)?;
            m.charge(sender, k.quote, pay_quote)?;
            let mk = m.mkt(market);
            mk.x = mk.x.checked_add(dx).ok_or("overflow")?;
            mk.y = mk.y.checked_add(dy).ok_or("overflow")?;
            mk.fx = mk.fx.checked_add(dfx).ok_or("overflow")?;
            mk.fy = mk.fy.checked_add(dfy).ok_or("overflow")?;
            mk.t = mk.t.checked_add(shares).ok_or("overflow")?;
            let mine = mk.shares.entry(sender).or_default();
            *mine = mine.checked_add(shares).ok_or("overflow")?;
            m.pool_changed(ev, market);
            m.share_changed(ev, sender, market);
            Self::activity(ev, sender, market, kind::JOIN, 0, 0, pay_base, pay_quote, 0, 0);
            Ok(())
        })
    }

    pub fn leave(&mut self, sender: u64, market: u32, shares: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            m.collect_next(sender)?;
            let k = m.market(market)?.clone();
            let mine = k.shares.get(&sender).copied().unwrap_or(0);
            if shares == 0 || mine < shares {
                return Err("insufficient shares");
            }
            let part = |v: u64| big(v).mul(big(shares)).floor_div(big(k.t)).u64().unwrap();
            let (dx, dy, dfx, dfy) = (part(k.x), part(k.y), part(k.fx), part(k.fy));
            if k.x - dx < MIN_POOL || k.y - dy < MIN_POOL {
                return Err("pool too small");
            }
            let mk = m.mkt(market);
            mk.x -= dx;
            mk.y -= dy;
            mk.fx -= dfx;
            mk.fy -= dfy;
            mk.t -= shares;
            if mine == shares {
                mk.shares.remove(&sender);
            } else {
                mk.shares.insert(sender, mine - shares);
            }
            m.credit(sender, k.base, dx + dfx)?;
            m.credit(sender, k.quote, dy + dfy)?;
            m.pool_changed(ev, market);
            m.share_changed(ev, sender, market);
            Self::activity(ev, sender, market, kind::LEAVE, 0, 0, dx + dfx, dy + dfy, 0, 0);
            Ok(())
        })
    }

    /// Rule 6 with A2, A4, A7, W6, and P3, P4. The outer result is the
    /// action's (a collect can refuse it); the inner one is the order's
    /// id or why it is not placed. But for the collects its checks of
    /// funds and of room make, it changes nothing unless it succeeds.
    fn rest(&mut self, ev: &mut Vec<String>, sender: u64, market: u32, side: u8, p: Px, amount: u64) -> Res<Res<u64>> {
        let k = self.market(market)?.clone();
        if amount < MIN_ORDER {
            return Ok(Err("order too small"));
        }
        let token = if side == 0 { k.quote } else { k.base };
        if !self.covers(sender, token, amount)? {
            return Ok(Err("insufficient balance"));
        }
        // The pool (A2), then the book.
        if side == 0 {
            if k.x - 1 >= MIN_POOL && k.buy_fits(1, p) {
                return Ok(Err("would cross"));
            }
            if k.best(1).is_some_and(|ask| value(p) >= value(ask)) {
                return Ok(Err("would cross"));
            }
        } else {
            if k.sell_fits(1, Some(p)) {
                return Ok(Err("would cross"));
            }
            if k.best(0).is_some_and(|bid| value(p) <= value(bid)) {
                return Ok(Err("would cross"));
            }
        }
        let open = k.open_gen(side, p).cloned();
        let stale = open.as_ref().is_some_and(|g| g.s > g.r as u128 * 65536);
        let joined = open.filter(|_| !stale);
        let s = match &joined {
            Some(g) if g.s != 0 => match Big::of(amount as u128).mul(Big::of(g.s)).floor_div(big(g.r)).u128() {
                Some(s) => s,
                None => return Ok(Err("overflow")),
            },
            _ => amount as u128,
        };
        if s == 0 {
            return Ok(Err("order too small"));
        }
        let (r0, s0) = joined.as_ref().map_or((0, 0), |g| (g.r, g.s));
        let Some(r) = r0.checked_add(amount) else { return Ok(Err("overflow")) };
        if s0 + s >= 1 << 127 {
            return Ok(Err("overflow"));
        }
        // P4, the last check: room, after collecting while there is none.
        if !self.room(sender)? {
            return Ok(Err("too many orders"));
        }
        // Every check has passed.
        self.debit(sender, token, amount)?;
        let gens = self.mkt(market).levels.entry((side, p)).or_default();
        if stale {
            gens.last_mut().unwrap().open = false;
        }
        if gens.last().is_none_or(|g| !g.open) {
            gens.push(Gen { r: 0, s: 0, acc: 0, open: true, orders: 0, pot: 0, returned: 0 });
        }
        let g = gens.len() - 1;
        let gen = &mut gens[g];
        gen.r = r;
        gen.s += s;
        gen.orders += 1;
        let acc0 = gen.acc;
        if stale {
            self.level_changed(ev, market, side, p, g - 1);
        }
        self.level_changed(ev, market, side, p, g);
        self.last_order += 1;
        let order = Order { owner: sender, market, side, p, g: g as u32, s, acc0, taken: 0 };
        Self::order_changed(ev, self.last_order, &order, true);
        self.orders.insert(self.last_order, order);
        self.into_page(sender, self.last_order);
        Ok(Ok(self.last_order))
    }

    pub fn place(&mut self, sender: u64, market: u32, side: u8, p: Px, amount: u64) -> Res<u64> {
        self.action(sender, |m, ev| {
            // Note 3 (65): the checks that need no state, the minimum collect, the rest.
            if side > 1 {
                return Err("bad side");
            }
            if !price_ok(p) {
                return Err("bad price");
            }
            if amount < MIN_ORDER {
                return Err("order too small");
            }
            m.collect_next(sender)?;
            m.market(market)?;
            let id = m.rest(ev, sender, market, side, p, amount)??;
            let (base, quote) = if side == 0 { (0, amount) } else { (amount, 0) };
            Self::activity(ev, sender, market, kind::PLACE, 0, 0, base, quote, 0, id);
            Ok(id)
        })
    }

    fn remaining(o: &Order, g: &Gen) -> u64 {
        if g.s == 0 {
            return 0;
        }
        Big::of(o.s).mul(big(g.r)).floor_div(Big::of(g.s)).u64().unwrap()
    }
    fn claimable(o: &Order, g: &Gen) -> Res<u64> {
        let earned = Big::of(o.s).mul(Big::of(g.acc - o.acc0)).floor_div(Big::of(1 << 64)).u64().ok_or("overflow")?;
        Ok(earned - o.taken)
    }
    /// G3: whether the order's generation is the open one of its level.
    pub fn is_open(&self, id: u64) -> bool {
        let o = &self.orders[&id];
        self.markets[o.market as usize - 1].levels[&(o.side, o.p)][o.g as usize].open
    }
    /// What the queries say of an order: (remaining, claimable).
    pub fn figures(&self, id: u64) -> (u64, u64) {
        let o = &self.orders[&id];
        let g = &self.markets[o.market as usize - 1].levels[&(o.side, o.p)][o.g as usize];
        (Self::remaining(o, g), Self::claimable(o, g).unwrap())
    }

    fn owned(&self, sender: u64, id: u64) -> Res<Order> {
        // P5: the id is looked for among the sender's own orders.
        let o = self.orders.get(&id).filter(|o| o.owner == sender).ok_or("no order")?;
        Ok(o.clone())
    }

    /// Pays an order out; (base, quote) paid.
    fn pay(&mut self, o: &Order, offered: u64, proceeds: u64) -> Res<(u64, u64)> {
        let k = self.market(o.market)?.clone();
        let (base, quote) = if o.side == 0 { (proceeds, offered) } else { (offered, proceeds) };
        self.credit(o.owner, k.base, base)?;
        self.credit(o.owner, k.quote, quote)?;
        Ok((base, quote))
    }

    /// `cancel` of one order of the sender, without its events: the
    /// order as it went, (base, quote) paid, and its level if the
    /// generation was open (it changed).
    fn cancel_one(&mut self, sender: u64, id: u64) -> Res<(Order, u64, u64, Option<(u32, u8, Px, usize)>)> {
        let mut o = self.owned(sender, id)?;
        let gen = self.mkt(o.market).levels.get_mut(&(o.side, o.p)).unwrap().get_mut(o.g as usize).unwrap();
        let left = Self::remaining(&o, gen);
        let earned = Self::claimable(&o, gen)?;
        let was_open = gen.open;
        gen.pot = gen.pot.checked_sub(earned).expect("a level pays out more than it took in");
        gen.orders -= 1;
        if gen.orders == 0 {
            // What its orders left unclaimable is nobody's from now on,
            // also if the generation is joined again (an order that
            // joins earns from its own `acc0` on).
            gen.pot = 0;
        }
        if was_open {
            gen.r -= left;
            gen.s -= o.s;
            if gen.s == 0 && gen.r > 0 {
                gen.open = false;
            }
        } else {
            // Frozen (A5): its figures stay; what it gave back is counted apart.
            gen.returned += left;
        }
        o.taken += earned;
        let (base, quote) = self.pay(&o, left, earned)?;
        self.orders.remove(&id);
        self.out_of_page(sender, id);
        let level = was_open.then_some((o.market, o.side, o.p, o.g as usize));
        Ok((o, base, quote, level))
    }

    pub fn cancel(&mut self, sender: u64, id: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            m.collect_next(sender)?;
            // What the minimum collect paid for the order (Note 3 (67)).
            let (base0, quote0) = m.paid.get(&id).copied().unwrap_or((0, 0));
            if let Some(market) = m.gone.get(&id).copied() {
                // M4: the collect of this very action removed it.
                Self::activity(ev, sender, market, kind::CANCEL, 0, 0, base0, quote0, 0, id);
                return Ok(());
            }
            let (o, base, quote, level) = m.cancel_one(sender, id)?;
            if let Some((market, side, p, g)) = level {
                m.level_changed(ev, market, side, p, g);
            }
            Self::order_changed(ev, id, &o, false);
            Self::activity(ev, sender, o.market, kind::CANCEL, 0, 0, base0 + base, quote0 + quote, 0, id);
            Ok(())
        })
    }

    /// P5, M4: collects the page that holds the order unless this action
    /// has; done whether or not anything was paid.
    pub fn claim(&mut self, sender: u64, id: u64) -> Res<()> {
        self.action(sender, |m, ev| {
            m.collect_next(sender)?;
            let market = match m.gone.get(&id).copied() {
                Some(market) => market,
                None => {
                    let o = m.owned(sender, id)?;
                    let p = m.page_of(id);
                    if !m.collected.contains(&p) {
                        m.collect(sender, p)?;
                    }
                    o.market
                }
            };
            let (base, quote) = m.paid.get(&id).copied().unwrap_or((0, 0));
            Self::activity(ev, sender, market, kind::CLAIM, 0, 0, base, quote, 0, id);
            Ok(())
        })
    }

    /// P6: every order of the sender in the market (0: in all), page by
    /// page, in order of id, each as `cancel` does. No page is collected.
    pub fn cancel_all(&mut self, sender: u64, market: u32) -> Res<()> {
        self.action(sender, |m, ev| {
            if market != 0 {
                m.market(market)?;
            }
            let mut ids = Vec::new();
            if let Some(pages) = m.pages.get(&sender) {
                for page in pages {
                    ids.extend(page.iter().copied().filter(|id| market == 0 || m.orders[id].market == market));
                }
            }
            if ids.is_empty() {
                return Err("nothing done");
            }
            let mut levels = Vec::new();
            for id in ids {
                let (o, base, quote, level) = m.cancel_one(sender, id)?;
                if let Some(level) = level {
                    if !levels.contains(&level) {
                        levels.push(level);
                    }
                }
                Self::order_changed(ev, id, &o, false);
                Self::activity(ev, sender, o.market, kind::CANCEL, 0, 0, base, quote, 0, id);
            }
            // One `levelChanged` for a level, with its final figures (A10).
            for (market, side, p, g) in levels {
                m.level_changed(ev, market, side, p, g);
            }
            Ok(())
        })
    }

    pub fn take(&mut self, sender: u64, market: u32, side: u8, amount: u64, limit: Option<Px>, rest: bool) -> Res<(u64, u64, u64, u64)> {
        self.action(sender, |m, ev| {
            if side > 1 {
                return Err("bad side");
            }
            if amount == 0 {
                return Err("zero amount");
            }
            if limit.is_some_and(|l| !price_ok(l)) {
                return Err("bad price");
            }
            m.collect_next(sender)?;
            let k = m.market(market)?.clone();
            let buy = side == 0;
            let (mut left, mut legs, mut fees, mut pool_base, mut quote) = (amount, 0u32, 0u64, 0u64, 0u64);
            // X2: a bid level passed over counts toward MAX_LEGS and is not a leg.
            let mut passed = 0u32;
            let mut touched: Vec<(u8, Px, usize)> = Vec::new();
            loop {
                if left == 0 || legs + passed == MAX_LEGS {
                    break;
                }
                let now = m.market(market)?.clone();
                if buy {
                    let level = now.best(1);
                    let cheaper = |p: Px| quote_floor(now.x, p) > big(now.y);
                    if let Some(l) = limit {
                        if !cheaper(l) && level.is_none_or(|a| value(a) > value(l)) {
                            break;
                        }
                    }
                    if level.is_none_or(cheaper) {
                        let bound = match (level, limit) {
                            (Some(a), Some(l)) => Some(if value(a) <= value(l) { a } else { l }),
                            (a, l) => a.or(l),
                        };
                        let most = left.min(now.x - MIN_POOL);
                        let dx = match bound {
                            None => most,
                            Some(b) => bisect(most, |dx| now.buy_fits(dx, b)),
                        };
                        if dx > 0 {
                            let dy = big(now.y).mul(big(dx)).ceil_div(big(now.x - dx)).u64().ok_or("overflow")?;
                            let f = fee(dy);
                            m.charge(sender, k.quote, dy.checked_add(f).ok_or("overflow")?)?;
                            m.credit(sender, k.base, dx)?;
                            let mk = m.mkt(market);
                            mk.x -= dx;
                            mk.y = mk.y.checked_add(dy).ok_or("overflow")?;
                            mk.fy = mk.fy.checked_add(f).ok_or("overflow")?;
                            left -= dx;
                            legs += 1;
                            fees += f;
                            pool_base += dx;
                            quote += dy;
                            continue;
                        }
                    }
                    let Some(a) = level else { break };
                    if limit.is_some_and(|l| value(a) > value(l)) {
                        break;
                    }
                    let g = now.levels[&(1, a)].len() - 1;
                    let gen = now.levels[&(1, a)][g].clone();
                    let d = left.min(gen.r);
                    let q = quote_ceil(d, a).u64().ok_or("overflow")?;
                    let f = fee(q);
                    m.charge(sender, k.quote, q.checked_add(f).ok_or("overflow")?)?;
                    m.credit(sender, k.base, d)?;
                    let mk = m.mkt(market);
                    mk.fy = mk.fy.checked_add(f).ok_or("overflow")?;
                    let gen = &mut mk.levels.get_mut(&(1, a)).unwrap()[g];
                    gen.r -= d;
                    gen.acc = gen.acc.checked_add(Big::of((q as u128) << 64).floor_div(Big::of(gen.s)).u128().unwrap()).ok_or("overflow")?;
                    gen.pot += q;
                    if gen.r == 0 {
                        gen.open = false;
                    }
                    touched.push((1, a, g));
                    left -= d;
                    legs += 1;
                    fees += f;
                    quote += q;
                } else {
                    // The highest bid; one that cannot buy an atom is closed and passed over.
                    let level = now.best(0);
                    if let Some(b) = level {
                        let gens = m.mkt(market).levels.get_mut(&(0, b)).unwrap();
                        let g = gens.len() - 1;
                        if !can_buy(gens[g].r, b) {
                            gens[g].open = false;
                            touched.push((0, b, g));
                            passed += 1;
                            continue;
                        }
                    }
                    let better = |p: Px| quote_ceil(now.x, p) < big(now.y);
                    if let Some(l) = limit {
                        if !better(l) && level.is_none_or(|b| value(b) < value(l)) {
                            break;
                        }
                    }
                    if level.is_none_or(better) {
                        let bound = match (level, limit) {
                            (Some(b), Some(l)) => Some(if value(b) >= value(l) { b } else { l }),
                            (b, l) => b.or(l),
                        };
                        let dx = bisect(left, |dx| now.sell_fits(dx, bound));
                        let dy = big(now.y).mul(big(dx)).floor_div(big(now.x).add(big(dx))).u64().unwrap();
                        // N1: a pool leg that pays nothing is not made; the take goes on with the level
                        if dx > 0 && dy > 0 {
                            let f = fee(dx);
                            m.charge(sender, k.base, dx.checked_add(f).ok_or("overflow")?)?;
                            m.credit(sender, k.quote, dy)?;
                            let mk = m.mkt(market);
                            mk.x = mk.x.checked_add(dx).ok_or("overflow")?;
                            mk.y -= dy;
                            mk.fx = mk.fx.checked_add(f).ok_or("overflow")?;
                            left -= dx;
                            legs += 1;
                            fees += f;
                            pool_base += dx;
                            quote += dy;
                            continue;
                        }
                    }
                    let Some(b) = level else { break };
                    if limit.is_some_and(|l| value(b) < value(l)) {
                        break;
                    }
                    let g = now.levels[&(0, b)].len() - 1;
                    let gen = now.levels[&(0, b)][g].clone();
                    let d = big(left).min(buys(gen.r, b)).u64().unwrap();
                    let q = quote_floor(d, b).u64().unwrap();
                    if q == 0 {
                        break; // H2: a level leg that pays nothing is not made; the take ends
                    }
                    let f = fee(d);
                    m.charge(sender, k.base, d.checked_add(f).ok_or("overflow")?)?;
                    m.credit(sender, k.quote, q)?;
                    let mk = m.mkt(market);
                    mk.fx = mk.fx.checked_add(f).ok_or("overflow")?;
                    let gen = &mut mk.levels.get_mut(&(0, b)).unwrap()[g];
                    gen.r -= q;
                    gen.acc = gen.acc.checked_add(Big::of((d as u128) << 64).floor_div(Big::of(gen.s)).u128().unwrap()).ok_or("overflow")?;
                    gen.pot += d;
                    if !can_buy(gen.r, b) {
                        gen.open = false;
                    }
                    touched.push((0, b, g));
                    left -= d;
                    legs += 1;
                    fees += f;
                    quote += q;
                }
            }
            let base = amount - left;
            if legs > 0 {
                m.pool_changed(ev, market);
                ev.push(format!("traded to=public {market} {side} {base} {quote} {fees} {pool_base} {legs}"));
            }
            // One event for a level, with its final figures.
            touched.dedup();
            for (s, p, g) in touched {
                m.level_changed(ev, market, s, p, g);
            }
            let mut order = 0;
            if let (true, Some(l), true, true) = (rest, limit, left > 0, legs + passed < MAX_LEGS) {
                let offered = if buy { quote_ceil(left, l).u64() } else { Some(left) };
                if let Some(offered) = offered {
                    // (66): a rest that is not placed leaves its collects made.
                    order = m.rest(ev, sender, market, if buy { 0 } else { 1 }, l, offered)?.unwrap_or(0);
                }
            }
            if legs == 0 && order == 0 {
                return Err("nothing done");
            }
            Self::activity(ev, sender, market, if buy { kind::TAKE } else { kind::TAKE_SELL }, 0, 0, base, quote, fees, order);
            Ok((base, quote, fees, order))
        })
    }

    /// T6: everything the tables hold in a token. A generation with no
    /// order left holds nothing for anybody: what it has is dust.
    pub fn books(&self, token: u32) -> u64 {
        let mut sum: u64 = self.balance.iter().filter(|((_, t), _)| *t == token).map(|(_, v)| *v).sum();
        for m in &self.markets {
            if m.base == token {
                sum += m.x + m.fx;
            }
            if m.quote == token {
                sum += m.y + m.fy;
            }
        }
        // What the levels hold for their orders: what is left of each
        // generation's `r`, and the proceeds not yet claimed.
        for m in &self.markets {
            for ((side, _), gens) in &m.levels {
                let (offered, other) = if *side == 0 { (m.quote, m.base) } else { (m.base, m.quote) };
                for g in gens.iter().filter(|g| g.orders > 0) {
                    if offered == token {
                        sum += g.r - g.returned;
                    }
                    if other == token {
                        sum += g.pot;
                    }
                }
            }
        }
        sum
    }
}

/// CANDLES (Amendment 11, C1), from the text: every trade `(quote, base)`
/// of a market at a block time, folded into the candle of each interval.
/// Kept the plain way: a map, and the prices compared as wide products.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    pub open: (u64, u64),
    pub high: (u64, u64),
    pub low: (u64, u64),
    pub close: (u64, u64),
    pub volume_base: u64,
    pub volume_quote: u64,
    pub trades: u32,
}

pub const CANDLE_INTERVALS: [u64; 6] = [5, 15, 60, 300, 3600, 86400];

/// `a` against `b` as prices `quote / base`.
pub fn price_cmp(a: (u64, u64), b: (u64, u64)) -> Ordering {
    Big::of(a.0 as u128).mul(Big::of(b.1 as u128)).cmp(&Big::of(b.0 as u128).mul(Big::of(a.1 as u128)))
}

#[derive(Default)]
pub struct Candles {
    /// (market, interval, start) to the candle.
    pub rows: BTreeMap<(u32, u64, u64), Candle>,
}

impl Candles {
    /// A trade of `market` in a block of time `seconds`.
    pub fn trade(&mut self, market: u32, seconds: u64, quote: u64, base: u64) {
        let t = (quote, base);
        for interval in CANDLE_INTERVALS {
            let start = seconds / interval * interval;
            match self.rows.get_mut(&(market, interval, start)) {
                None => {
                    self.rows.insert((market, interval, start), Candle { open: t, high: t, low: t, close: t, volume_base: base, volume_quote: quote, trades: 1 });
                }
                Some(c) => {
                    if price_cmp(t, c.high) == Ordering::Greater {
                        c.high = t;
                    }
                    if price_cmp(t, c.low) == Ordering::Less {
                        c.low = t;
                    }
                    c.close = t;
                    c.volume_base = c.volume_base.checked_add(base).unwrap_or(u64::MAX);
                    c.volume_quote = c.volume_quote.checked_add(quote).unwrap_or(u64::MAX);
                    c.trades = c.trades.checked_add(1).unwrap_or(u32::MAX);
                }
            }
        }
    }

    /// A market's candles of an interval, newest first.
    pub fn of(&self, market: u32, interval: u64) -> Vec<(u64, Candle)> {
        self.rows.range((market, interval, 0)..=(market, interval, u64::MAX)).rev().map(|((_, _, start), c)| (*start, *c)).collect()
    }
}
