//! The service's rows, as bytes it lays out itself.
//!
//! WHY NOT THE TABLE MACROS: the rows of an action are read into and
//! written from the stack (no allocation), keys are as short as the data
//! allows, and every row is stored WITHOUT ITS TRAILING ZERO BYTES (a row
//! is read into a zeroed record, so the bytes come back). Storage is
//! billed by `key + value` and more than linearly, and most 128-bit
//! figures here are small most of the time.
//!
//! Keys are big-endian so that they sort by value; values little-endian.
//! The database is opened under the service's account (the platform's
//! rule: 8 bytes before every key, which the handle adds and takes off);
//! a key here is what follows: one byte for the table, then:
//!
//! | table | key after the byte                    | value                                   |
//! |-------|---------------------------------------|-----------------------------------------|
//! | COUNT | (nothing)                             | next order u64, next market u32         |
//! | TOKEN | token u32                             | (empty: `trade` accepted the token)     |
//! | MARKET| id u32                                | base, quote u32; X, Y, T, FX, FY u64; the best bid's and ask's price, 3 bytes each |
//! | BAL   | account u64, token u32                | amount u64: a balance the account's row has no room for |
//! | SHARE | account u64, market u32               | pool shares u64 (no row: 0)             |
//! | BOOK  | market u32, side u8, rank 3           | generation: g, n u32; R u64; S, acc u128|
//! | GEN   | market u32, side u8, rank 3, g u32    | a CLOSED generation, same record        |
//! | LAST  | market u32, side u8, rank 3           | g u32, open u8, acc u128                |
//! | PAGE  | account u64, page u8                  | a page of the account's orders (below)  |
//! | PAGE  | account u64                           | the ACCOUNT'S ROW: its turn, up to eight balances, its pages' counts (below) |
//!
//! BOOK holds a level's open generation while it has `R > 0`, and only
//! then: the best level of a side is the first row under `market, side`
//! (a bid's rank is stored inverted, so "first" is the highest bid), found
//! and read by ONE lookup, and a fill rewrites that one row. The market's
//! row names the best level of each side, so the book is searched only
//! when a best level leaves it (to find the next). No maker's
//! row is touched by a fill: an order's proceeds are `s * (acc - acc0)`.
//! A generation that closes with orders moves to GEN (frozen) and is
//! deleted when its last order goes. LAST remembers a level's last
//! generation number when neither BOOK nor GEN does, and an open
//! generation that became empty (`R = S = 0`: it is joined again under
//! the same number, with its `acc`).

use crate::math::Price;
use psibase::native_raw as raw;
use psibase::{DbId, KvMode, ServiceWrapper};

pub const COUNT: u8 = 0;
pub const TOKEN: u8 = 1;
pub const MARKET: u8 = 2;
pub const BAL: u8 = 3;
pub const SHARE: u8 = 4;
pub const BOOK: u8 = 5;
pub const GEN: u8 = 6;
pub const LAST: u8 = 7;
pub const PAGE: u8 = 8;

/// The pages of an account and the orders of a page (Amendment 15, P1).
pub const PAGES: usize = 8;
pub const PAGE_ORDERS: usize = 32;

/// The account's number, big-endian: the prefix the database is opened under.
pub const SERVICE_KEY: [u8; 8] = crate::SERVICE.value.to_be_bytes();
pub const MISSING: u32 = u32::MAX;

/// The size of a packed call of `db.open` for a prefix of 8 bytes.
pub const OPEN_ACTION: usize = 53;

/// The packed action `db.open(service database, the sender's account as
/// prefix, mode)` sent by `sender`: an `Action` (its fixed part of 28
/// bytes: sender, service `db`, method `open`, where the arguments
/// start) and the arguments (their fixed part of 9 bytes: the database,
/// where the prefix starts, the mode; then the prefix). A test holds it
/// to what the service library packs.
pub const fn open_action(sender: u64, mode: KvMode) -> [u8; OPEN_ACTION] {
    let mut a = [
        28, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 30, 72, 120, 113, 11, 31, 6, 55, 119, 152, 0, 0, 0, 0, 0, 28, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ];
    let (le, be) = (sender.to_le_bytes(), sender.to_be_bytes());
    let mut i = 0;
    while i < 8 {
        a[4 + i] = le[i];
        a[45 + i] = be[i];
        i += 1;
    }
    a[44] = mode as u8;
    a
}

const OPEN_READ_WRITE: [u8; OPEN_ACTION] = open_action(crate::SERVICE.value, KvMode::ReadWrite);

/// A key, built on the stack.
#[derive(Clone, Copy)]
pub struct Key {
    pub bytes: [u8; 32],
    pub len: usize,
}

impl Key {
    pub fn new(table: u8) -> Key {
        let mut bytes = [0u8; 32];
        bytes[0] = table;
        Key { bytes, len: 1 }
    }
    pub fn u8(mut self, v: u8) -> Key {
        self.bytes[self.len] = v;
        self.len += 1;
        self
    }
    pub fn u32(mut self, v: u32) -> Key {
        self.bytes[self.len..self.len + 4].copy_from_slice(&v.to_be_bytes());
        self.len += 4;
        self
    }
    pub fn u64(mut self, v: u64) -> Key {
        self.bytes[self.len..self.len + 8].copy_from_slice(&v.to_be_bytes());
        self.len += 8;
        self
    }
    /// A price's three bytes; inverted, so that a higher price sorts first.
    pub fn rank(mut self, p: Price, inverted: bool) -> Key {
        let r = if inverted { !p.rank() } else { p.rank() };
        self.bytes[self.len..self.len + 3].copy_from_slice(&r.to_be_bytes()[1..]);
        self.len += 3;
        self
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

pub fn market_key(id: u32) -> Key {
    Key::new(MARKET).u32(id)
}
pub fn balance_key(account: u64, token: u32) -> Key {
    Key::new(BAL).u64(account).u32(token)
}
pub fn share_key(account: u64, market: u32) -> Key {
    Key::new(SHARE).u64(account).u32(market)
}
pub fn book_prefix(market: u32, side: u8) -> Key {
    Key::new(BOOK).u32(market).u8(side)
}
pub fn book_key(market: u32, side: u8, p: Price) -> Key {
    book_prefix(market, side).rank(p, side == crate::math::BID)
}
/// The price of a BOOK key.
pub fn book_price(key: &[u8]) -> Price {
    let side = key[5];
    let r = u32::from_be_bytes([0, key[6], key[7], key[8]]);
    Price::from_rank(if side == crate::math::BID { !r & 0x00ff_ffff } else { r })
}
pub fn gen_prefix(market: u32, side: u8, p: Price) -> Key {
    Key::new(GEN).u32(market).u8(side).rank(p, false)
}
pub fn gen_key(market: u32, side: u8, p: Price, g: u32) -> Key {
    gen_prefix(market, side, p).u32(g)
}
pub fn last_key(market: u32, side: u8, p: Price) -> Key {
    Key::new(LAST).u32(market).u8(side).rank(p, false)
}
/// The account's row of turn and counts; and the prefix of its pages,
/// which sort after it.
pub fn account_key(account: u64) -> Key {
    Key::new(PAGE).u64(account)
}
pub fn page_key(account: u64, page: u8) -> Key {
    account_key(account).u8(page)
}

fn rd32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn rd64(b: &[u8], at: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(v)
}
fn rd128(b: &[u8], at: usize) -> u128 {
    let mut v = [0u8; 16];
    v.copy_from_slice(&b[at..at + 16]);
    u128::from_le_bytes(v)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Counters {
    pub next_order: u64,
    pub next_market: u32,
}
impl Counters {
    pub const SIZE: usize = 12;
    pub fn decode(b: &[u8; 12]) -> Counters {
        Counters { next_order: rd64(b, 0), next_market: rd32(b, 8) }
    }
    pub fn encode(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[..8].copy_from_slice(&self.next_order.to_le_bytes());
        b[8..].copy_from_slice(&self.next_market.to_le_bytes());
        b
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Market {
    pub base: u32,
    pub quote: u32,
    pub x: u64,
    pub y: u64,
    pub t: u64,
    pub fx: u64,
    pub fy: u64,
    /// The best level of each side of the book ([bids, asks]): its
    /// price's rank, 0 for an empty side. Kept here so that a take the
    /// pool fills, and the crossing test of a new order, need no search
    /// of the book: the market's row is read by them anyway.
    pub best: [u32; 2],
}
impl Market {
    pub const SIZE: usize = 54;
    pub fn decode(b: &[u8; 54]) -> Market {
        Market {
            base: rd32(b, 0),
            quote: rd32(b, 4),
            x: rd64(b, 8),
            y: rd64(b, 16),
            t: rd64(b, 24),
            fx: rd64(b, 32),
            fy: rd64(b, 40),
            best: [u32::from_le_bytes([b[48], b[49], b[50], 0]), u32::from_le_bytes([b[51], b[52], b[53], 0])],
        }
    }
    pub fn encode(&self) -> [u8; 54] {
        let mut b = [0u8; 54];
        b[0..4].copy_from_slice(&self.base.to_le_bytes());
        b[4..8].copy_from_slice(&self.quote.to_le_bytes());
        b[8..16].copy_from_slice(&self.x.to_le_bytes());
        b[16..24].copy_from_slice(&self.y.to_le_bytes());
        b[24..32].copy_from_slice(&self.t.to_le_bytes());
        b[32..40].copy_from_slice(&self.fx.to_le_bytes());
        b[40..48].copy_from_slice(&self.fy.to_le_bytes());
        b[48..51].copy_from_slice(&self.best[0].to_le_bytes()[..3]);
        b[51..54].copy_from_slice(&self.best[1].to_le_bytes()[..3]);
        b
    }
    /// The best level of a side: the highest bid, the lowest ask.
    pub fn best_of(&self, side: u8) -> Option<Price> {
        let rank = self.best[side as usize];
        (rank != 0).then(|| Price::from_rank(rank))
    }
    pub fn set_best(&mut self, side: u8, p: Option<Price>) {
        self.best[side as usize] = p.map_or(0, |p| p.rank());
    }
    /// A level at `p` now stands on `side`: it is the best if it betters what was.
    pub fn offer(&mut self, side: u8, p: Price) {
        let now = self.best[side as usize];
        let better = if side == crate::math::BID { p.rank() > now } else { p.rank() < now };
        if now == 0 || better {
            self.best[side as usize] = p.rank();
        }
    }
}

/// A generation of a level: `n` orders, `r` remaining, `s` shares, `acc`
/// proceeds per share scaled by 2^64.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Level {
    pub g: u32,
    pub n: u32,
    pub r: u64,
    pub s: u128,
    pub acc: u128,
}
impl Level {
    pub const SIZE: usize = 48;
    pub fn decode(b: &[u8; 48]) -> Level {
        Level { g: rd32(b, 0), n: rd32(b, 4), r: rd64(b, 8), s: rd128(b, 16), acc: rd128(b, 32) }
    }
    pub fn encode(&self) -> [u8; 48] {
        let mut b = [0u8; 48];
        b[0..4].copy_from_slice(&self.g.to_le_bytes());
        b[4..8].copy_from_slice(&self.n.to_le_bytes());
        b[8..16].copy_from_slice(&self.r.to_le_bytes());
        b[16..32].copy_from_slice(&self.s.to_le_bytes());
        b[32..48].copy_from_slice(&self.acc.to_le_bytes());
        b
    }
}

/// What is remembered of a level that has no BOOK row.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Last {
    pub g: u32,
    /// The generation `g` is open and empty (`R = S = 0`).
    pub open: bool,
    pub acc: u128,
}
impl Last {
    pub const SIZE: usize = 21;
    pub fn decode(b: &[u8; 21]) -> Last {
        Last { g: rd32(b, 0), open: b[4] != 0, acc: rd128(b, 5) }
    }
    pub fn encode(&self) -> [u8; 21] {
        let mut b = [0u8; 21];
        b[0..4].copy_from_slice(&self.g.to_le_bytes());
        b[4] = self.open as u8;
        b[5..21].copy_from_slice(&self.acc.to_le_bytes());
        b
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Order {
    pub owner: u64,
    pub market: u32,
    pub side: u8,
    pub x: i8,
    pub m: u16,
    pub g: u32,
    pub taken: u64,
    pub s: u128,
    pub acc0: u128,
}
impl Order {
    pub fn price(&self) -> Price {
        Price { m: self.m, x: self.x }
    }
}

/// The bytes a number needs: none for 0.
fn width(v: u128) -> usize {
    (128 - v.leading_zeros() as usize).div_ceil(8)
}

/// The most bytes an order takes in a page, and a page's row.
pub const ORDER_MAX: usize = 5 + 8 + 4 + 4 + 16 + 8 + 16;
pub const PAGE_MAX: usize = 1 + PAGE_ORDERS * ORDER_MAX;
/// The first byte of the account's row has this bit; a page's first
/// byte is its number.
pub const ACCOUNT_MARK: u8 = 0x80;
/// The balances kept in the account's row; a ninth token's is a BAL row.
pub const HELD: usize = 8;
pub const ACCOUNT_MAX: usize = 2 + HELD * 12 + PAGES + PAGES * 8;

/// THE ACCOUNT'S ROW: ONE lookup gives an action its sender's balances,
/// its turn and which pages it has (no row: no balance and no order).
///
/// ```text
/// byte 0: 0x80 | 0x40 if the account has BAL rows | the turn (3 bits)
/// byte 1: how many balances follow (at most 8)
/// then:   token u32, amount u64 for each
/// then:   the orders in each of the eight pages, a byte each
/// then:   the highest order id in each page, u64 each (only while the
///         account has two or more pages: all 0 otherwise)
/// ```
///
/// The highest ids tell `cancel` and `claim` which pages can hold an
/// order (ids only grow, and a page is filled in order): the pages whose
/// highest id is below the order's are not read.
///
/// The row exists while the account has a balance or an order. It is
/// read by its key (a point lookup); a page by its own. Balances are
/// here because every action reads and writes its sender's: a take reads
/// this row where it read two balance rows, and writes it once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Account {
    pub turn: u8,
    /// Some balance of the account is in a BAL row.
    pub more: bool,
    pub n: usize,
    pub held: [(u32, u64); HELD],
    pub counts: [u8; PAGES],
    pub highest: [u64; PAGES],
}

impl Account {
    /// The row, read into zeros (it is stored without its trailing zero bytes).
    pub fn decode(row: &[u8; ACCOUNT_MAX]) -> Account {
        let mut a = Account { turn: row[0] & 7, more: row[0] & 0x40 != 0, n: (row[1] as usize).min(HELD), ..Default::default() };
        for i in 0..a.n {
            a.held[i] = (rd32(row, 2 + i * 12), rd64(row, 6 + i * 12));
        }
        a.counts.copy_from_slice(&row[2 + a.n * 12..10 + a.n * 12]);
        for p in 0..PAGES {
            a.highest[p] = rd64(row, 10 + a.n * 12 + p * 8);
        }
        a
    }
    pub fn encode(&self, row: &mut [u8; ACCOUNT_MAX]) -> usize {
        row[0] = ACCOUNT_MARK | (self.more as u8) << 6 | self.turn;
        row[1] = self.n as u8;
        for i in 0..self.n {
            row[2 + i * 12..6 + i * 12].copy_from_slice(&self.held[i].0.to_le_bytes());
            row[6 + i * 12..14 + i * 12].copy_from_slice(&self.held[i].1.to_le_bytes());
        }
        row[2 + self.n * 12..10 + self.n * 12].copy_from_slice(&self.counts);
        for p in 0..PAGES {
            row[10 + self.n * 12 + p * 8..18 + self.n * 12 + p * 8].copy_from_slice(&self.highest[p].to_le_bytes());
        }
        ACCOUNT_MAX - (HELD - self.n) * 12
    }
}

/// A PAGE OF AN ACCOUNT'S ORDERS, in order of id: one row.
///
/// The row: one byte, the page's number (so that the lowest page of an
/// account is found and read by one lookup without fetching its key);
/// then the orders one after the other, each written with only the bytes
/// its numbers need:
///
/// ```text
/// byte 0: bytes of shares - 1 (4 bits) | bytes of taken (4 bits)
/// byte 1: bytes of acc0 (5 bits)       | bytes of generation (3 bits)
/// byte 2: bytes of id - 1 (3 bits) | bytes of market - 1 (2 bits) | side (1 bit) | m's top 2 bits
/// byte 3: m's low 8 bits
/// byte 4: x
/// then, little-endian: id, market, generation, shares, taken, acc0
/// ```
///
/// An order just placed on a level nothing has filled is 11 to 14 bytes
/// (5 + id 2..4 + market 1 + shares 3..4); the most is 61.
///
/// In memory only the first `n` places are written (a page in hand
/// costs an action nothing until it is read into).
#[derive(Clone, Copy)]
pub struct Page {
    pub number: u8,
    pub n: usize,
    ids: [core::mem::MaybeUninit<u64>; PAGE_ORDERS],
    orders: [core::mem::MaybeUninit<Order>; PAGE_ORDERS],
}

impl Page {
    pub fn empty(number: u8) -> Page {
        Page { number, n: 0, ids: [core::mem::MaybeUninit::uninit(); PAGE_ORDERS], orders: [core::mem::MaybeUninit::uninit(); PAGE_ORDERS] }
    }
    /// The id and the order at a place below `n`.
    pub fn id(&self, at: usize) -> u64 {
        assert!(at < self.n);
        unsafe { self.ids[at].assume_init() }
    }
    pub fn order(&self, at: usize) -> Order {
        assert!(at < self.n);
        unsafe { self.orders[at].assume_init() }
    }
    /// Writes a place: one below `n`, or the next (the caller counts it).
    pub fn set(&mut self, at: usize, id: u64, o: &Order) {
        self.ids[at].write(id);
        self.orders[at].write(*o);
    }

    /// The page of a row; every order is `owner`'s.
    pub fn decode(owner: u64, row: &[u8]) -> Page {
        let mut page = Page::empty(0);
        page.read(owner, row);
        page
    }

    /// Makes this the page of a row.
    pub fn read(&mut self, owner: u64, row: &[u8]) {
        let page = self;
        page.number = row[0];
        page.n = 0;
        let mut at = 1;
        let mut take = |len: usize, at: &mut usize| {
            let mut v = [0u8; 16];
            v[..len].copy_from_slice(&row[*at..*at + len]);
            *at += len;
            u128::from_le_bytes(v)
        };
        while at < row.len() && page.n < PAGE_ORDERS {
            let (h0, h1, h2) = (row[at] as usize, row[at + 1] as usize, row[at + 2]);
            let m = (h2 as u16 >> 6) << 8 | row[at + 3] as u16;
            let x = row[at + 4] as i8;
            at += 5;
            let id = take((h2 as usize & 7) + 1, &mut at) as u64;
            let market = take((h2 as usize >> 3 & 3) + 1, &mut at) as u32;
            let g = take(h1 >> 5, &mut at) as u32;
            let s = take((h0 & 15) + 1, &mut at);
            let taken = take(h0 >> 4, &mut at) as u64;
            let acc0 = take(h1 & 31, &mut at);
            page.set(page.n, id, &Order { owner, market, side: h2 >> 5 & 1, x, m, g, taken, s, acc0 });
            page.n += 1;
        }
    }

    /// The page's row; its length.
    pub fn encode(&self, row: &mut [u8; PAGE_MAX]) -> usize {
        row[0] = self.number;
        let mut at = 1;
        let mut give = |v: u128, len: usize, at: &mut usize| {
            row[*at..*at + len].copy_from_slice(&v.to_le_bytes()[..len]);
            *at += len;
        };
        for i in 0..self.n {
            let (id, o) = (self.id(i), &self.order(i));
            let (ws, wt, wa, wg) = (width(o.s).max(1), width(o.taken as u128), width(o.acc0), width(o.g as u128));
            let (wi, wm) = (width(id as u128).max(1), width(o.market as u128).max(1));
            let head = [
                (ws - 1) as u8 | (wt as u8) << 4,
                wa as u8 | (wg as u8) << 5,
                (wi - 1) as u8 | ((wm - 1) as u8) << 3 | (o.side & 1) << 5 | ((o.m >> 8) as u8) << 6,
                o.m as u8,
                o.x as u8,
            ];
            give(u128::from_le_bytes({ let mut v = [0u8; 16]; v[..5].copy_from_slice(&head); v }), 5, &mut at);
            give(id as u128, wi, &mut at);
            give(o.market as u128, wm, &mut at);
            give(o.g as u128, wg, &mut at);
            give(o.s, ws, &mut at);
            give(o.taken as u128, wt, &mut at);
            give(o.acc0, wa, &mut at);
        }
        at
    }

    /// Where an order is in the page.
    pub fn find(&self, id: u64) -> Option<usize> {
        (0..self.n).find(|at| self.id(*at) == id)
    }

    /// Takes the order at `at` out; the later ones move down.
    pub fn remove(&mut self, at: usize) {
        self.ids.copy_within(at + 1..self.n, at);
        self.orders.copy_within(at + 1..self.n, at);
        self.n -= 1;
    }
}

/// The service's database.
pub struct Db(raw::KvHandle);

impl Db {
    pub fn open(mode: KvMode) -> Db {
        match mode {
            KvMode::ReadWrite => Self::open_own(&OPEN_READ_WRITE),
            _ => Self::open_at(DbId::Service, &SERVICE_KEY, mode),
        }
    }

    /// Asks the platform's `db` service for a database under `prefix`,
    /// as every service's tables are opened, and takes the handle it
    /// grants. (The service library does the same and then derives a
    /// second handle from one it keeps for the action; an action here
    /// opens its database once, so the one handle is used and closed:
    /// two host calls fewer.)
    pub fn open_at(db: DbId, prefix: &[u8; 8], mode: KvMode) -> Db {
        let granted = psibase::services::db::Wrapper::call().open(db, prefix.to_vec(), mode as u8);
        Db(unsafe { psibase::KvHandle::import_raw(granted) })
    }

    /// The same for a service's own rows in the `service` database, with
    /// the call to `db` packed beforehand ([`open_action`]) and its
    /// answer read on the stack: nothing is allocated or packed when an
    /// action starts.
    pub fn open_own(action: &[u8; OPEN_ACTION]) -> Db {
        unsafe {
            let size = raw::call(action.as_ptr(), OPEN_ACTION as u32, 0);
            // (A call that aborted: the transaction has failed.)
            if size != 4 {
                psibase::abort_message("db");
            }
            let mut index = [0u8; 4];
            raw::getResult(index.as_mut_ptr(), 4, 0);
            let index = u32::from_le_bytes(index) as usize;
            // The handles granted: four bytes each.
            let mut handles = [0u8; 64];
            let size = raw::importHandles() as usize;
            if (index + 1) * 4 > size.min(64) {
                psibase::abort_message("db");
            }
            raw::getResult(handles.as_mut_ptr(), 64, 0);
            Db(core::mem::transmute::<u32, raw::KvHandle>(rd32(&handles, index * 4)))
        }
    }

    /// A database given by its handle; closed when this is dropped.
    pub fn from_raw(handle: raw::KvHandle) -> Db {
        Db(handle)
    }

    /// Reads a row into `out`, which is zeroed first (a row is stored
    /// without its trailing zeros). Whether the row exists.
    pub fn get(&self, key: &Key, out: &mut [u8]) -> bool {
        let size = unsafe { raw::kvGet(self.0, key.bytes.as_ptr(), key.len as u32) };
        Self::result(size, out)
    }

    fn result(size: u32, out: &mut [u8]) -> bool {
        out.fill(0);
        if size == MISSING {
            return false;
        }
        if size != 0 {
            unsafe { raw::getResult(out.as_mut_ptr(), out.len() as u32, 0) };
        }
        true
    }

    pub fn has(&self, key: &Key) -> bool {
        unsafe { raw::kvGet(self.0, key.bytes.as_ptr(), key.len as u32) != MISSING }
    }

    /// Writes a row without its trailing zero bytes.
    pub fn put(&self, key: &Key, value: &[u8]) {
        let mut len = value.len();
        while len > 0 && value[len - 1] == 0 {
            len -= 1;
        }
        unsafe { raw::kvPut(self.0, key.bytes.as_ptr(), key.len as u32, value.as_ptr(), len as u32) }
    }

    /// Writes a row as it is given (the index service's records keep their zeros).
    pub fn put_raw(&self, key: &[u8], value: &[u8]) {
        unsafe { raw::kvPut(self.0, key.as_ptr(), key.len() as u32, value.as_ptr(), value.len() as u32) }
    }

    pub fn remove(&self, key: &Key) {
        unsafe { raw::kvRemove(self.0, key.bytes.as_ptr(), key.len as u32) }
    }

    /// The first row at or after `from` whose key starts with the first
    /// `prefix` bytes of it: its key and its value.
    pub fn next(&self, from: &Key, prefix: usize, out: &mut [u8]) -> Option<Key> {
        let size = unsafe { raw::kvGreaterEqual(self.0, from.bytes.as_ptr(), from.len as u32, prefix as u32) };
        self.found(size, out)
    }

    /// The last row before `before` whose key starts with its first `prefix` bytes.
    pub fn prev(&self, before: &Key, prefix: usize, out: &mut [u8]) -> Option<Key> {
        let size = unsafe { raw::kvLessThan(self.0, before.bytes.as_ptr(), before.len as u32, prefix as u32) };
        self.found(size, out)
    }

    /// The last row whose key starts with `prefix`.
    pub fn last(&self, prefix: &Key, out: &mut [u8]) -> Option<Key> {
        let size = unsafe { raw::kvMax(self.0, prefix.bytes.as_ptr(), prefix.len as u32) };
        self.found(size, out)
    }

    fn found(&self, size: u32, out: &mut [u8]) -> Option<Key> {
        if !Self::result(size, out) {
            return None;
        }
        let mut key = Key { bytes: [0u8; 32], len: 0 };
        key.len = unsafe { raw::getKey(key.bytes.as_mut_ptr(), 32) } as usize;
        Some(key)
    }

    pub fn market(&self, id: u32) -> Option<Market> {
        let mut b = [0u8; Market::SIZE];
        self.get(&market_key(id), &mut b).then(|| Market::decode(&b))
    }
    pub fn balance(&self, account: u64, token: u32) -> u64 {
        let mut b = [0u8; 8];
        self.get(&balance_key(account, token), &mut b);
        u64::from_le_bytes(b)
    }
    pub fn share(&self, account: u64, market: u32) -> u64 {
        let mut b = [0u8; 8];
        self.get(&share_key(account, market), &mut b);
        u64::from_le_bytes(b)
    }
    /// The account's row, if it has one.
    pub fn account(&self, account: u64) -> Option<Account> {
        let mut row = [0u8; ACCOUNT_MAX];
        self.get(&account_key(account), &mut row).then(|| Account::decode(&row))
    }

    /// Reads a page of an account's orders into `page`; whether it exists.
    pub fn page(&self, account: u64, number: u8, page: &mut Page) -> bool {
        let mut row = core::mem::MaybeUninit::<[u8; PAGE_MAX]>::uninit();
        // (Only the bytes the read filled are looked at.)
        let row = unsafe { &mut *row.as_mut_ptr() };
        match self.read(&page_key(account, number), row) {
            Some(size) => {
                page.read(account, &row[..size]);
                true
            }
            None => false,
        }
    }

    /// Reads a row as it is stored: its size, the first `out.len()`
    /// bytes of it in `out` (what follows them in `out` is not touched).
    pub fn read(&self, key: &Key, out: &mut [u8]) -> Option<usize> {
        let size = unsafe { raw::kvGet(self.0, key.bytes.as_ptr(), key.len as u32) };
        Self::taken(size, out)
    }

    /// The same of the first row at or after `from` whose key starts
    /// with the first `prefix` bytes of it. Its key is not fetched.
    pub fn read_first(&self, from: &Key, prefix: usize, out: &mut [u8]) -> Option<usize> {
        let size = unsafe { raw::kvGreaterEqual(self.0, from.bytes.as_ptr(), from.len as u32, prefix as u32) };
        Self::taken(size, out)
    }

    fn taken(size: u32, out: &mut [u8]) -> Option<usize> {
        if size == MISSING {
            return None;
        }
        if size != 0 {
            unsafe { raw::getResult(out.as_mut_ptr(), out.len() as u32, 0) };
        }
        Some(size as usize)
    }

    /// Writes a row as it is given, under a [`Key`].
    pub fn put_whole(&self, key: &Key, value: &[u8]) {
        unsafe { raw::kvPut(self.0, key.bytes.as_ptr(), key.len as u32, value.as_ptr(), value.len() as u32) }
    }
    /// A level's open generation with `R > 0`.
    pub fn book(&self, market: u32, side: u8, p: Price) -> Option<Level> {
        let mut b = [0u8; Level::SIZE];
        self.get(&book_key(market, side, p), &mut b).then(|| Level::decode(&b))
    }
    /// The best level of a side: the lowest ask, the highest bid.
    pub fn best(&self, market: u32, side: u8) -> Option<(Price, Level)> {
        let mut b = [0u8; Level::SIZE];
        let prefix = book_prefix(market, side);
        let key = self.next(&prefix, prefix.len, &mut b)?;
        Some((book_price(key.as_slice()), Level::decode(&b)))
    }
    pub fn closed(&self, market: u32, side: u8, p: Price, g: u32) -> Option<Level> {
        let mut b = [0u8; Level::SIZE];
        self.get(&gen_key(market, side, p, g), &mut b).then(|| Level::decode(&b))
    }
    pub fn last_of(&self, market: u32, side: u8, p: Price) -> Option<Last> {
        let mut b = [0u8; Last::SIZE];
        self.get(&last_key(market, side, p), &mut b).then(|| Last::decode(&b))
    }
    /// The highest generation number GEN holds for a level.
    pub fn last_closed(&self, market: u32, side: u8, p: Price) -> Option<u32> {
        let mut b = [0u8; 0];
        let key = self.last(&gen_prefix(market, side, p), &mut b)?;
        let k = key.as_slice();
        Some(u32::from_be_bytes([k[k.len() - 4], k[k.len() - 3], k[k.len() - 2], k[k.len() - 1]]))
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { raw::kvClose(self.0) }
    }
}
