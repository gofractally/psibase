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
    const TOO_MANY: &str = "too many orders";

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
    /// the one index request of the entry.
    #[allow(clippy::too_many_arguments)]
    fn log(account: u64, market: u32, kind: u8, token: u32, amount: u64, base: u64, quote: u64, fee: u64, order: u64) {
        events::activity(account, market, kind, token, amount, base, quote, fee, order);
        crate::index::request(account, market, kind, token, amount, base, quote, fee, order, None);
    }

    fn no_memo() -> Memo {
        Memo::new(String::new()).unwrap()
    }

    /// A balance of the sender this action has read: what it was, what it is.
    #[derive(Clone, Copy, Default)]
    struct Fund {
        token: u32,
        before: u64,
        now: u64,
        /// It is in a BAL row, and stays there.
        apart: bool,
    }

    /// A `levelChanged` held back.
    type LevelEvent = (u32, u8, P, Level, bool);

    /// The `levelChanged` a take holds back, in its own space (no
    /// allocation): a take closes at most `MAX_LEGS` levels, writes one
    /// more, and its rest closes one and writes one.
    struct Held {
        n: usize,
        events: [core::mem::MaybeUninit<LevelEvent>; MAX_LEGS as usize + 3],
    }

    impl Held {
        fn new() -> Held {
            Held { n: 0, events: [core::mem::MaybeUninit::uninit(); MAX_LEGS as usize + 3] }
        }
    }

    /// The balances kept on the stack (those of the account's row and a
    /// few more); an action that touches more tokens (a collect of
    /// orders of many markets) keeps the rest apart.
    const FUNDS: usize = HELD + 4;

    /// THE SENDER WITHIN ONE ACTION (Amendment 15): its pages of orders,
    /// its turn, which pages this action has collected, and its balances,
    /// each read once and written once, when the action is done
    /// ([`Me::done`]): a balance is written and told (`balanceChanged`)
    /// once per token with its final figure.
    ///
    /// THE ROWS. A page is one row (`store::Page`). The account's row
    /// (`store::Account`) holds its balances, its turn and how many
    /// orders each page has: one lookup reads it, or finds that the
    /// account has neither balance nor order.
    struct Me<'a> {
        db: &'a Db,
        who: u64,
        turn: u8,
        counts: [u8; PAGES],
        /// The highest order id of each page: right for every page the
        /// account's row gave it for (two or more pages) and for every
        /// page this action has had in hand.
        highest: [u64; PAGES],
        /// The account's row as it was read, if it has one.
        stored: Option<Account>,
        /// Some balance of the account is in a BAL row.
        apart: bool,
        /// The pages collected in this action, a bit each.
        collected: u8,
        /// The one page in hand (the action's own space for one);
        /// `dirty`: to be written.
        page: &'a mut Page,
        have: bool,
        dirty: bool,
        funds: [Fund; FUNDS],
        used: usize,
        more: Vec<Fund>,
        /// The order a `cancel` or `claim` names: what this action's
        /// collects paid for it (base, quote), and its market if one
        /// removed it.
        watch: u64,
        paid: (u64, u64),
        gone: Option<u32>,
        /// `levelChanged` held back (a take: its own events come after
        /// every collect's; `cancelAll`: one per level, the final state).
        hold: bool,
        held: Vec<LevelEvent>,
        /// The take's space for them.
        few: Option<&'a mut Held>,
        /// The tokens of the markets a collect has paid in.
        tokens: [(u32, u32, u32); 4],
        /// A market's row in hand (cancel).
        market: Option<(u32, Market)>,
    }

    impl<'a> Me<'a> {
        /// One lookup: the account's row, or nothing.
        #[inline(never)]
        fn new(db: &'a Db, who: u64, page: &'a mut Page) -> Me<'a> {
            let mut me = Me {
                db,
                who,
                turn: 0,
                counts: [0; PAGES],
                highest: [0; PAGES],
                stored: None,
                apart: false,
                collected: 0,
                page,
                have: false,
                dirty: false,
                funds: [Fund::default(); FUNDS],
                used: 0,
                more: Vec::new(),
                watch: 0,
                paid: (0, 0),
                gone: None,
                hold: false,
                held: Vec::new(),
                few: None,
                tokens: [(0, 0, 0); 4],
                market: None,
            };
            if let Some(a) = db.account(who) {
                me.turn = a.turn;
                me.counts = a.counts;
                me.highest = a.highest;
                me.apart = a.more;
                for i in 0..a.n {
                    me.funds[i] = Fund { token: a.held[i].0, before: a.held[i].1, now: a.held[i].1, apart: false };
                }
                me.used = a.n;
                me.stored = Some(a);
            }
            me
        }

        /// Writes the page in hand if it changed; an empty page is deleted.
        #[inline(never)]
        fn put_page(&mut self) {
            if self.have {
                self.highest[self.page.number as usize] = if self.page.n == 0 { 0 } else { self.page.id(self.page.n - 1) };
            }
            if self.have && self.dirty {
                let key = page_key(self.who, self.page.number);
                if self.page.n == 0 {
                    self.db.remove(&key);
                } else {
                    let mut row = core::mem::MaybeUninit::<[u8; PAGE_MAX]>::uninit();
                    // (Only the bytes the page wrote are given.)
                    let row = unsafe { &mut *row.as_mut_ptr() };
                    let size = self.page.encode(row);
                    self.db.put_whole(&key, &row[..size]);
                }
            }
            self.dirty = false;
        }

        /// Takes page `p` in hand.
        #[inline(never)]
        fn load(&mut self, p: u8) {
            if self.have && self.page.number == p {
                return;
            }
            self.put_page();
            if self.counts[p as usize] == 0 {
                self.page.number = p;
                self.page.n = 0;
            } else if !self.db.page(self.who, p, self.page) {
                fail("page")
            }
            self.have = true;
        }

        /// M1: the first existing page at or after the turn, going on
        /// from 7 to 0, not collected in this action.
        fn next(&self) -> Option<u8> {
            (0..PAGES as u8).map(|i| (self.turn + i) % PAGES as u8).find(|p| self.counts[*p as usize] != 0 && self.collected & 1 << p == 0)
        }

        /// Collects the next page; whether there was one.
        fn collect_next(&mut self) -> bool {
            match self.next() {
                Some(p) => {
                    self.collect(p);
                    true
                }
                None => false,
            }
        }

        /// The tokens of a market (base, quote).
        fn tokens_of(&mut self, market: u32) -> (u32, u32) {
            if let Some(t) = self.tokens.iter().find(|t| t.0 == market) {
                return (t.1, t.2);
            }
            let m = the_market(self.db, market);
            self.tokens.copy_within(0..3, 1);
            self.tokens[0] = (market, m.base, m.quote);
            (m.base, m.quote)
        }

        /// Pays `offered` of the order's own asset and `proceeds` of the
        /// other into the balances: (base, quote) paid.
        fn pay(&mut self, o: &Order, offered: u64, proceeds: u64) -> (u64, u64) {
            let (base, quote) = if o.side == BID { (proceeds, offered) } else { (offered, proceeds) };
            if base | quote != 0 {
                let tokens = self.tokens_of(o.market);
                for (token, plus) in [(tokens.0, base), (tokens.1, quote)] {
                    if plus != 0 {
                        let f = self.fund(token);
                        self.plus(f, plus);
                    }
                }
            }
            (base, quote)
        }

        /// P2: settles every order of page `p` as `claim` settles one.
        /// A level's row is read once for all its orders in the page.
        #[inline(never)]
        fn collect(&mut self, p: u8) {
            self.load(p);
            self.collected |= 1 << p;
            self.turn = (p + 1) % PAGES as u8;
            let db = self.db;
            let mut levels = [core::mem::MaybeUninit::<(u32, u32, Option<Level>)>::uninit(); PAGE_ORDERS];
            let mut known = 0;
            let mut kept = 0;
            let mut changed = false;
            for i in 0..self.page.n {
                let (id, mut o) = (self.page.id(i), self.page.order(i));
                let price = o.price();
                let tag = (o.side as u32) << 24 | price.rank();
                // (The first `known` are written.)
                let seen = levels[..known].iter().map(|l| unsafe { l.assume_init_ref() }).find(|l| l.0 == o.market && l.1 == tag);
                let open = match seen {
                    Some(l) => l.2,
                    None => {
                        let l = db.book(o.market, o.side, price);
                        levels[known].write((o.market, tag, l));
                        known += 1;
                        l
                    }
                };
                let mut stays = true;
                let mut paid = (0, 0);
                match open {
                    Some(l) if l.g == o.g => {
                        let earned = claimable(&o, l.acc);
                        if earned != 0 {
                            o.taken = add(o.taken, earned);
                            paid = self.pay(&o, 0, earned);
                            events::order_changed(id, &o, true);
                            changed = true;
                        }
                    }
                    _ => {
                        let Some(mut l) = db.closed(o.market, o.side, price, o.g) else { fail("no order") };
                        let left = math::remaining(o.s, l.r, l.s);
                        let earned = claimable(&o, l.acc);
                        leave_closed(db, o.market, o.side, price, &mut l);
                        o.taken = add(o.taken, earned);
                        paid = self.pay(&o, left, earned);
                        events::order_changed(id, &o, false);
                        changed = true;
                        stays = false;
                        if id == self.watch {
                            self.gone = Some(o.market);
                        }
                    }
                }
                if id == self.watch {
                    self.paid = (add(self.paid.0, paid.0), add(self.paid.1, paid.1));
                }
                if stays {
                    self.page.set(kept, id, &o);
                    kept += 1;
                }
            }
            if changed {
                self.page.n = kept;
                self.counts[p as usize] = kept as u8;
                self.dirty = true;
            }
        }

        /// The place of a token's balance among those in hand (read once).
        #[inline(never)]
        fn fund(&mut self, token: u32) -> usize {
            for i in 0..self.used.min(FUNDS) {
                if self.funds[i].token == token {
                    return i;
                }
            }
            if let Some(i) = self.more.iter().position(|f| f.token == token) {
                return FUNDS + i;
            }
            // A balance that is not in the account's row is in a row of
            // its own, if the account has any such, or is nothing.
            let mut f = Fund { token, before: 0, now: 0, apart: false };
            if self.apart {
                let mut b = [0u8; 8];
                f.apart = self.db.get(&balance_key(self.who, token), &mut b);
                f.before = u64::from_le_bytes(b);
                f.now = f.before;
            }
            self.used += 1;
            if self.used <= FUNDS {
                self.funds[self.used - 1] = f;
            } else {
                self.more.push(f);
            }
            self.used - 1
        }
        fn at(&mut self, f: usize) -> &mut Fund {
            if f < FUNDS {
                &mut self.funds[f]
            } else {
                &mut self.more[f - FUNDS]
            }
        }
        fn has(&mut self, f: usize) -> u64 {
            self.at(f).now
        }
        fn plus(&mut self, f: usize, v: u64) {
            let fund = self.at(f);
            fund.now = add(fund.now, v);
        }
        fn minus(&mut self, f: usize, v: u64) {
            self.at(f).now -= v;
        }

        /// P3: whether the balance covers `need`, collecting the next
        /// page, and the next, while it does not.
        fn covers(&mut self, f: usize, need: u64) -> bool {
            while self.has(f) < need {
                if !self.collect_next() {
                    return false;
                }
            }
            true
        }

        /// P4: whether a page has room, collecting while none has.
        fn room(&mut self) -> bool {
            loop {
                if self.counts.iter().any(|n| (*n as usize) < PAGE_ORDERS) {
                    return true;
                }
                if !self.collect_next() {
                    return false;
                }
            }
        }

        /// P1: a new order goes into the lowest page that has room. Its id
        /// is above every other: it is the page's last.
        fn insert(&mut self, id: u64, o: &Order) {
            let Some(p) = self.counts.iter().position(|n| (*n as usize) < PAGE_ORDERS) else { fail(TOO_MANY) };
            self.load(p as u8);
            self.page.set(self.page.n, id, o);
            self.page.n += 1;
            self.counts[p] += 1;
            self.dirty = true;
        }

        /// Takes the order at `at` of the page in hand out of it.
        fn remove(&mut self, at: usize) {
            self.page.remove(at);
            self.counts[self.page.number as usize] -= 1;
            self.dirty = true;
        }

        /// P5: where an order of the sender is: its place in the page
        /// then in hand. The page in hand is looked at first.
        #[inline(never)]
        fn find(&mut self, id: u64) -> Option<usize> {
            if self.have {
                if let Some(at) = self.page.find(id) {
                    return Some(at);
                }
            }
            // The other pages (the account then has a row, with each
            // page's highest id): those that can hold the id, the one
            // with the lowest such first (pages mostly fill in turn).
            let mut tried = if self.have { 1u8 << self.page.number } else { 0 };
            loop {
                let mut best = None;
                for p in 0..PAGES {
                    if tried & 1 << p == 0 && self.counts[p] != 0 && self.highest[p] >= id && best.is_none_or(|b: usize| self.highest[p] < self.highest[b]) {
                        best = Some(p);
                    }
                }
                let p = best?;
                tried |= 1 << p;
                self.load(p as u8);
                if let Some(at) = self.page.find(id) {
                    return Some(at);
                }
            }
        }

        /// A market's row, as the database has it or as this action wrote it.
        fn market_row(&mut self, id: u32) -> Market {
            match self.market {
                Some((have, m)) if have == id => m,
                _ => {
                    let m = the_market(self.db, id);
                    self.market = Some((id, m));
                    m
                }
            }
        }

        /// `levelChanged`, now or when the action's collects are over.
        fn level_changed(&mut self, market: u32, side: u8, p: P, l: &Level, open: bool) {
            if !self.hold {
                return events::level_changed(market, side, p, l, open);
            }
            if let Some(few) = self.few.as_mut() {
                // (A take touches a generation of a level once.)
                if few.n < few.events.len() {
                    few.events[few.n].write((market, side, p, *l, open));
                    few.n += 1;
                    return;
                }
            }
            match self.held.iter_mut().find(|e| e.0 == market && e.1 == side && e.2 == p && e.3.g == l.g) {
                Some(e) => *e = (market, side, p, *l, open),
                None => self.held.push((market, side, p, *l, open)),
            }
        }

        fn tell_levels(&mut self) {
            if let Some(few) = self.few.as_mut() {
                for e in &few.events[..few.n] {
                    // (The first `n` are written.)
                    let (market, side, p, l, open) = unsafe { e.assume_init() };
                    events::level_changed(market, side, p, &l, open);
                }
                few.n = 0;
            }
            for (market, side, p, l, open) in self.held.drain(..) {
                events::level_changed(market, side, p, &l, open);
            }
            self.hold = false;
        }

        /// The action is done: the page in hand and the account's row
        /// (the balances, the turn, the counts) are written if they
        /// changed; the events held back and `balanceChanged` (once per
        /// token, the final balance) are sent.
        #[inline(never)]
        fn done(&mut self) {
            self.put_page();
            self.tell_levels();
            // (The highest ids are of use, and kept, with two or more pages.)
            let pages = self.counts.iter().filter(|n| **n != 0).count();
            let highest = if pages >= 2 { self.highest } else { [0; PAGES] };
            let mut a = Account { turn: self.turn, more: self.apart, counts: self.counts, highest, ..Default::default() };
            for i in 0..self.used {
                let f = *self.at(i);
                if f.now != f.before {
                    events::balance_changed(self.who, f.token, f.now);
                }
                if !f.apart && f.now != 0 && a.n < HELD {
                    a.held[a.n] = (f.token, f.now);
                    a.n += 1;
                } else if f.apart || f.now != 0 {
                    // A row of its own: one that was, or a ninth token's.
                    let key = balance_key(self.who, f.token);
                    if f.now == 0 {
                        self.db.remove(&key);
                    } else if f.now != f.before || !f.apart {
                        self.db.put(&key, &f.now.to_le_bytes());
                        a.more = true;
                    }
                }
            }
            let key = account_key(self.who);
            if a.n != 0 || a.more || pages != 0 {
                if self.stored != Some(a) {
                    let mut row = [0u8; ACCOUNT_MAX];
                    let size = a.encode(&mut row);
                    self.db.put(&key, &row[..size]);
                }
            } else if self.stored.is_some() {
                self.db.remove(&key);
            }
        }
    }

    /// The sender, its minimum collect made (M2): the first thing an
    /// action does after its checks that need no state.
    #[inline(never)]
    fn begin<'a>(db: &'a Db, who: u64, page: &'a mut Page) -> Me<'a> {
        let mut me = Me::new(db, who, page);
        me.collect_next();
        me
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
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender.value, &mut page);
        let seen = Key::new(TOKEN).u32(token);
        if !db.has(&seen) {
            Tokens::call().accept(token);
            db.put(&seen, &[]);
        }
        let from = Address { trustee: sender, beneficiary: SERVICE, kind: crate::FUNDING_KIND, tag: String::new() };
        Tokens::call().transfer(token, from, Address::own(SERVICE), amount.into(), no_memo(), Vec::new(), 0, 0);
        let f = me.fund(token);
        me.plus(f, amount);
        me.done();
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
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender.value, &mut page);
        let f = me.fund(token);
        if !me.covers(f, amount) {
            fail(NO_BALANCE)
        }
        me.minus(f, amount);
        me.done();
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
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender, &mut page);
        let has_base = me.fund(base);
        if !me.covers(has_base, x0) {
            fail(NO_BALANCE)
        }
        let has_quote = me.fund(quote);
        if !me.covers(has_quote, y0) {
            fail(NO_BALANCE)
        }
        let mut count = counters(&db);
        let id = count.next_market;
        count.next_market += 1;
        db.put(&Key::new(COUNT), &count.encode());
        let m = Market { base, quote, x: x0, y: y0, t: x0, fx: 0, fy: 0, best: [0, 0] };
        events::market_created(id, base, quote);
        put_market(&db, id, &m);
        me.minus(has_base, x0);
        me.minus(has_quote, y0);
        me.done();
        set_share(&db, sender, id, x0);
        log(sender, id, kind::CREATE, 0, 0, x0, y0, 0, 0);
        id
    }

    /// Buys `shares` of the pool: `ceil` of that part of the reserves
    /// and of the fee pot.
    #[action]
    fn join(market: u32, shares: u64) {
        if shares == 0 {
            fail("zero amount")
        }
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender, &mut page);
        let mut m = the_market(&db, market);
        let dx = amount(math::mul_div_ceil64(m.x, shares, m.t));
        let dy = amount(math::mul_div_ceil64(m.y, shares, m.t));
        let dfx = amount(math::mul_div_ceil64(m.fx, shares, m.t));
        let dfy = amount(math::mul_div_ceil64(m.fy, shares, m.t));
        let pay_base = add(dx, dfx);
        let pay_quote = add(dy, dfy);
        let has_base = me.fund(m.base);
        if !me.covers(has_base, pay_base) {
            fail(NO_BALANCE)
        }
        let has_quote = me.fund(m.quote);
        if !me.covers(has_quote, pay_quote) {
            fail(NO_BALANCE)
        }
        m.x = add(m.x, dx);
        m.y = add(m.y, dy);
        m.fx = add(m.fx, dfx);
        m.fy = add(m.fy, dfy);
        m.t = add(m.t, shares);
        put_market(&db, market, &m);
        me.minus(has_base, pay_base);
        me.minus(has_quote, pay_quote);
        me.done();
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
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender, &mut page);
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
        let get_base = add(dx, dfx);
        let get_quote = add(dy, dfy);
        let f = me.fund(m.base);
        me.plus(f, get_base);
        let f = me.fund(m.quote);
        me.plus(f, get_quote);
        me.done();
        set_share(&db, sender, market, mine - shares);
        log(sender, market, kind::LEAVE, 0, 0, get_base, get_quote, 0, 0);
    }

    /// Takes a level's open generation out of the book as it is: it is
    /// closed. With orders it is kept, frozen; without, only its number.
    fn close(me: &mut Me, market: u32, side: u8, p: P, l: &Level) {
        let db = me.db;
        db.remove(&book_key(market, side, p));
        if l.n > 0 {
            db.put(&gen_key(market, side, p, l.g), &l.encode());
        } else {
            db.put(&last_key(market, side, p), &Last { g: l.g, open: false, acc: 0 }.encode());
        }
        me.level_changed(market, side, p, l, false);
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

    /// The rules of `place`, the market being in hand. Nothing of the
    /// book is written before every check has passed; the collects the
    /// checks of funds (P3) and of room (P4) make are made where those
    /// checks stand. The order's id, or why not.
    #[inline(never)]
    fn rest_order(me: &mut Me, market: u32, m: &mut Market, side: u8, p: P, offered: u64) -> Result<u64, &'static str> {
        if offered < MIN_ORDER {
            return Err(TOO_SMALL);
        }
        let db = me.db;
        let fund = me.fund(if side == BID { m.quote } else { m.base });
        if !me.covers(fund, offered) {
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
        // The last check: a page with room (a collect touches no row read above
        // but a closed generation's, whose number is in hand already).
        if !me.room() {
            return Err(TOO_MANY);
        }
        // Every check has passed.
        if let Some(old) = stale {
            close(me, market, side, p, &old);
        }
        if reopened {
            db.remove(&last_key(market, side, p));
        }
        l.r = r;
        l.s += s;
        l.n += 1;
        db.put(&book_key(market, side, p), &l.encode());
        me.level_changed(market, side, p, &l, true);
        // (The caller writes the market's row if this changed it.)
        m.offer(side, p);

        let mut count = counters(db);
        let id = count.next_order;
        count.next_order += 1;
        db.put(&Key::new(COUNT), &count.encode());
        let order = Order { owner: me.who, market, side, x: p.x, m: p.m, g: l.g, taken: 0, s, acc0: l.acc };
        me.insert(id, &order);
        events::order_changed(id, &order, true);
        me.minus(fund, offered);
        Ok(id)
    }

    /// A resting order of `amount` of the offered asset (bid: quote, ask: base).
    #[action]
    fn place(market: u32, side: u8, m: u16, x: i8, amount: u64) -> u64 {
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
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut me = begin(&db, sender, &mut page);
        let mut mkt = the_market(&db, market);
        let best = mkt.best;
        match rest_order(&mut me, market, &mut mkt, side, p, amount) {
            Ok(id) => {
                if mkt.best != best {
                    // A new best level: the row says so (no reserve changed: no event).
                    db.put(&market_key(market), &mkt.encode());
                }
                me.done();
                let (base, quote) = if side == BID { (0, amount) } else { (amount, 0) };
                log(sender, market, kind::PLACE, 0, 0, base, quote, 0, id);
                id
            }
            Err(why) => fail(why),
        }
    }

    fn claimable(o: &Order, acc: u128) -> u64 {
        match math::earned(o.s, acc, o.acc0) {
            Some(e) => e - o.taken,
            None => fail(OVERFLOW),
        }
    }

    /// `cancel` of the order at `at` of the page in hand: it leaves its
    /// level, what is left of it and what it earned go to the balance,
    /// and it leaves its page. (base, quote) paid.
    #[inline(never)]
    fn cancel_at(me: &mut Me, at: usize) -> (u64, u64) {
        let db = me.db;
        let (id, mut o) = (me.page.id(at), me.page.order(at));
        let mut m = me.market_row(o.market);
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
                    me.level_changed(o.market, o.side, p, &l, true);
                } else {
                    if l.r != 0 {
                        // Dust nobody has a share of: closed, and it stays.
                        close(me, o.market, o.side, p, &l);
                    } else {
                        // Open and empty: joined again under the same number.
                        db.remove(&book_key(o.market, o.side, p));
                        db.put(&last_key(o.market, o.side, p), &Last { g: l.g, open: true, acc: l.acc }.encode());
                        me.level_changed(o.market, o.side, p, &l, true);
                    }
                    // The level left the book: if it was the side's best, the next one is.
                    if m.best_of(o.side) == Some(p) {
                        m.set_best(o.side, db.best(o.market, o.side).map(|(next, _)| next));
                        db.put(&market_key(o.market), &m.encode());
                        me.market = Some((o.market, m));
                    }
                }
                (left, earned)
            }
            _ => {
                let Some(mut l) = db.closed(o.market, o.side, p, o.g) else { fail("no order") };
                let paid = (math::remaining(o.s, l.r, l.s), claimable(&o, l.acc));
                leave_closed(db, o.market, o.side, p, &mut l);
                paid
            }
        };
        o.taken = add(o.taken, earned);
        let paid = me.pay(&o, left, earned);
        me.remove(at);
        events::order_changed(id, &o, false);
        paid
    }

    /// Takes the order out of its level: what is left of it and what it
    /// earned go to the balance. The entry says what this action paid for
    /// the order, its minimum collect's part included (Note 3 (67)); an
    /// order that collect removed is cancelled already (M4).
    #[action]
    fn cancel(order: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut me = Me::new(&db, sender, &mut page);
        me.watch = order;
        me.collect_next();
        let (market, own) = match me.gone {
            Some(market) => (market, (0, 0)),
            None => {
                let Some(at) = me.find(order) else { fail("no order") };
                (me.page.order(at).market, cancel_at(&mut me, at))
            }
        };
        let paid = (add(me.paid.0, own.0), add(me.paid.1, own.1));
        me.done();
        log(sender, market, kind::CANCEL, 0, 0, paid.0, paid.1, 0, order);
    }

    /// Collects the page that holds the order (P5), if this action has
    /// not already (M4); done whether or not anything was paid. The
    /// entry says what this action paid for the order.
    #[action]
    fn claim(order: u64) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut me = Me::new(&db, sender, &mut page);
        me.watch = order;
        me.collect_next();
        let market = match me.gone {
            Some(market) => market,
            None => {
                let Some(at) = me.find(order) else { fail("no order") };
                let market = me.page.order(at).market;
                let p = me.page.number;
                if me.collected & 1 << p == 0 {
                    me.collect(p);
                }
                market
            }
        };
        let paid = me.paid;
        me.done();
        log(sender, market, kind::CLAIM, 0, 0, paid.0, paid.1, 0, order);
    }

    /// Cancels every order of the sender in `market`, or in every market
    /// for 0: page by page, in order of id, each as `cancel` does. The
    /// other orders of a page are not settled; no page is collected and
    /// the turn is not moved (P6, M2).
    #[action]
    fn cancelAll(market: u32) {
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut me = Me::new(&db, sender, &mut page);
        if market != 0 && db.market(market).is_none() {
            fail("no market")
        }
        // One `levelChanged` per level, with its final figures.
        me.hold = true;
        let mut any = false;
        for p in 0..PAGES as u8 {
            if me.counts[p as usize] == 0 {
                continue;
            }
            me.load(p);
            let mut at = 0;
            while at < me.page.n {
                let (id, of) = (me.page.id(at), me.page.order(at).market);
                if market != 0 && of != market {
                    at += 1;
                    continue;
                }
                let (base, quote) = cancel_at(&mut me, at);
                log(sender, of, kind::CANCEL, 0, 0, base, quote, 0, id);
                any = true;
            }
        }
        if !any {
            fail("nothing done")
        }
        me.done();
    }

    /// Trades `amount` of base now (side 0: buys it, 1: sells it), the
    /// pool and the book each where it is the better, to at most
    /// `MAX_LEGS` legs and not beyond `limit`; with `rest`, what is left
    /// rests at the limit.
    #[action]
    fn take(market: u32, side: u8, amount: u64, limit: Option<Price>, rest: bool) -> TakeResult {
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
        let sender = get_sender().value;
        let db = Db::open(KvMode::ReadWrite);
        let mut page = Page::empty(0);
        let mut held = Held::new();
        let mut me = begin(&db, sender, &mut page);
        me.few = Some(&mut held);
        let mut m = the_market(&db, market);
        let buy = side == 0;
        // What the sender pays with (a collect may add to it when a leg is
        // short: P3), and what it has received.
        let funds = me.fund(if buy { m.quote } else { m.base });
        let mut received = 0u64;
        // The quote paid, without the fees (a buy).
        let mut cost_of_buy = 0u64;
        let mut left = amount;
        let mut legs = 0u32;
        // Bid levels a sell closed and passed over: each counts toward
        // MAX_LEGS (Amendment 5, X2), none is a leg that traded.
        let mut passed = 0u32;
        let mut fees = 0u64;
        let mut pool_base = 0u64;
        // The take's own `levelChanged` are sent after every collect's
        // events (P8): a leg that is short collects in the middle.
        me.hold = true;
        // The side of the book this take meets, and its best level: its
        // price (the market's row names it), and its row once it is read.
        // Nothing here (`None`): to be found in the book.
        let book_side = if buy { ASK } else { BID };
        let book_before = m.best;
        let mut best: Option<Option<(P, Option<Level>)>> = Some(m.best_of(book_side).map(|p| (p, None)));
        // The best level was filled in part and is not written yet. (No
        // leg follows such a fill: it used the amount up. So a collect in
        // the middle of the legs finds every level this take changed in
        // the database: the closed ones are written as they close.)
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
                    close(&mut me, market, BID, p, &l);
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
                        if !me.covers(funds, cost) {
                            fail(NO_BALANCE)
                        }
                        me.minus(funds, cost);
                        cost_of_buy += dy;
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
                        if !me.covers(funds, cost) {
                            fail(NO_BALANCE)
                        }
                        me.minus(funds, cost);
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
                if !me.covers(funds, cost) {
                    fail(NO_BALANCE)
                }
                me.minus(funds, cost);
                cost_of_buy += q;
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
                if !me.covers(funds, cost) {
                    fail(NO_BALANCE)
                }
                me.minus(funds, cost);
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
                close(&mut me, market, book_side, p, &l);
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
                me.level_changed(market, book_side, p, &l, true);
            }
            _ => {}
        }

        let done = amount - left;
        let (base, quote) = if buy { (done, cost_of_buy) } else { (done, received) };
        // The remainder rests at the limit.
        let mut order = 0;
        if let (true, Some(l), true, true) = (rest, limit, left > 0, legs + passed < MAX_LEGS) {
            let offered = if buy { math::quote_ceil(left, l) } else { Some(left) };
            if let Some(offered) = offered {
                if let Ok(id) = rest_order(&mut me, market, &mut m, if buy { BID } else { ASK }, l, offered) {
                    order = id;
                }
            }
        }
        if legs == 0 && order == 0 {
            fail("nothing done")
        }
        // Every collect of the action is made: its own events follow.
        me.tell_levels();
        if legs > 0 {
            put_market(&db, market, &m);
            events::traded(market, side, base, quote, fees, pool_base, legs);
        } else if m.best != book_before {
            // Only the book's best levels changed (a level passed over, the order resting).
            db.put(&market_key(market), &m.encode());
        }
        let gets = me.fund(if buy { m.base } else { m.quote });
        me.plus(gets, received);
        me.done();
        // One index request for both of the take's records.
        // (Amendment 17, U1: the entry's kind says the side.)
        let kind = if buy { kind::TAKE } else { kind::TAKE_SELL };
        events::activity(sender, market, kind, 0, 0, base, quote, fees, order);
        let trade = if legs > 0 { Some((side, pool_base, legs)) } else { None };
        crate::index::request(sender, market, kind, 0, 0, base, quote, fees, order, trade);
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
