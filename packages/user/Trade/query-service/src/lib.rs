//! Trade's queries (trade-spec-stage1, section 4 with Amendment 2, W2).
//!
//! Two roots, so that a request is wholly one or the other:
//!
//! - `public { markets market levels trades candles }`: the same answer for every
//!   caller. Nothing under it reads who is asking, so one answer per
//!   block can be cached for everybody.
//! - `me(user) { balances orders poolShares history }`: answered only
//!   when the request's user is `user`; anything else is the field's
//!   error.
//!
//! `trades`, `candles` and `history` are read from the index service's tables
//! (`trade+2`, `trade::index`): no SQL, no text.
//!
//! Served as pql (`POST /pql`, `GET /pql-schema`); GraphQL text POSTed to
//! `/graphql` is compiled by the node's `http` service and asked here.
//! Every list is a connection read a page at a time in key order; a
//! cursor is the row's key within its list, as hex. `first` is at most
//! 100, and 100 when absent. There is no block field: the socket's
//! QueryResult carries the block (Amendment 4, V5).

#[psibase::service(name = "trade+1")]
#[allow(non_snake_case)]
mod service {
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;
    use trade::math::{self, ASK, BID};
    use trade::store::*;

    /// The most rows of one page, and the rows when `first` is not given.
    const MAX_ROWS: usize = 100;
    const DEFAULT_ROWS: usize = 100;
    const NOT_A_CURSOR: &str = "not a cursor of this list";

    type Answer<T> = Result<T, String>;

    /// A level's or an order's `shares`, `acc`, `acc0`: 128 bits, packed
    /// as a `u128` (Amendment 3, E4). psio's Rust GraphQL engine has no
    /// leaf for `u128` (its C++ one has: the scalar `UInt128`), so this
    /// is that scalar here.
    #[derive(Clone, Copy, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
    #[psio(transparent)]
    pub struct UInt128(pub u128);
    psio::graphql_scalar!(UInt128 as "UInt128");

    #[derive(psio::GraphqlObject)]
    pub struct Market {
        pub id: u32,
        pub base: u32,
        pub quote: u32,
        pub pool_base: u64,
        pub pool_quote: u64,
        pub shares: u64,
        pub fee_base: u64,
        pub fee_quote: u64,
        /// The best level of each side: the first of `levels` (Amendment 16, R4).
        pub best_bid: Option<Price>,
        pub best_ask: Option<Price>,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Price {
        pub m: u16,
        pub x: i8,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Level {
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub remaining: u64,
        pub shares: UInt128,
        pub acc: UInt128,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Balance {
        pub token: u32,
        pub amount: u64,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Order {
        pub id: u64,
        pub market: u32,
        pub side: u8,
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub shares: UInt128,
        pub acc0: UInt128,
        pub taken: u64,
        pub remaining: u64,
        pub claimable: u64,
        /// Whether the order's generation is the open one of its level.
        pub open: bool,
        /// The page of the account's orders it is in (Amendment 15, P1, P9).
        pub page: u8,
    }

    #[derive(psio::GraphqlObject)]
    pub struct PoolShare {
        pub market: u32,
        pub shares: u64,
    }

    /// A `traded` record, as the index service keeps it, and the time of
    /// its block in whole seconds since 1970 (Amendment 12).
    #[derive(psio::GraphqlObject)]
    pub struct Trade {
        pub market: u32,
        pub side: u8,
        pub base: u64,
        pub quote: u64,
        pub fee: u64,
        pub pool_base: u64,
        pub legs: u32,
        pub time: u32,
        /// The block the take was in (Amendment 16, R2).
        pub block: u32,
    }

    /// A candle of a market (Amendment 11, C1): the trades of the blocks
    /// whose time, in whole seconds, is in `start .. start + interval`.
    /// Open, high, low and close are each the `(quote, base)` of the
    /// trade that set it: the price is `quote / base`.
    #[derive(psio::GraphqlObject)]
    pub struct Candle {
        pub start: u32,
        pub open_quote: u64,
        pub open_base: u64,
        pub high_quote: u64,
        pub high_base: u64,
        pub low_quote: u64,
        pub low_base: u64,
        pub close_quote: u64,
        pub close_base: u64,
        pub volume_base: u64,
        pub volume_quote: u64,
        pub trades: u32,
    }

    /// An `activity` record, as the index service keeps it, and the time
    /// of its block in whole seconds since 1970 (Amendment 12).
    #[derive(psio::GraphqlObject)]
    pub struct Activity {
        pub account: AccountNumber,
        pub market: u32,
        pub kind: u8,
        pub token: u32,
        pub amount: u64,
        pub base: u64,
        pub quote: u64,
        pub fee: u64,
        pub order: u64,
        pub time: u32,
        /// The block the action was in (Amendment 16, R2).
        pub block: u32,
    }

    /// An entry of a HIST row.
    fn entry(account: AccountNumber, market: u32, row: &[u8]) -> Activity {
        Activity {
            account,
            market,
            kind: row[0],
            token: u32::from_le_bytes(row[1..5].try_into().unwrap()),
            amount: u64_at(row, 5),
            base: u64_at(row, 13),
            quote: u64_at(row, 21),
            fee: u64_at(row, 29),
            order: u64_at(row, 37),
            time: u32::from_le_bytes(row[45..49].try_into().unwrap()),
            block: u32::from_le_bytes(row[49..53].try_into().unwrap()),
        }
    }

    fn hex(bytes: &[u8]) -> String {
        psio::hex::to_hex_lower(bytes)
    }

    /// How many rows were asked for.
    fn rows(first: Option<i32>) -> usize {
        first.map_or(DEFAULT_ROWS, |n| (n.max(0) as usize).min(MAX_ROWS))
    }

    /// One page of the rows under `prefix`, after the cursor `after`:
    /// `width` is the bytes a key of the list has after its prefix. Reads
    /// `first + 1` rows. `node` is given the key's tail and the row.
    fn page<N, const V: usize>(
        db: &Db,
        prefix: &Key,
        width: usize,
        first: Option<i32>,
        after: &Option<String>,
        mut node: impl FnMut(&[u8], &[u8; V]) -> Option<N>,
    ) -> Answer<Connection<N>> {
        let limit = rows(first);
        let mut from = *prefix;
        if let Some(text) = after {
            let tail = psio::hex::from_hex(text).map_err(|_| NOT_A_CURSOR)?;
            if tail.len() != width {
                return Err(NOT_A_CURSOR.into());
            }
            from.bytes[from.len..from.len + width].copy_from_slice(&tail);
            // The smallest key after the cursor's.
            from.len += width + 1;
        }
        let mut out = Vec::with_capacity(limit);
        let mut more = false;
        let mut row = [0u8; V];
        while let Some(key) = db.next(&from, prefix.len, &mut row) {
            if out.len() == limit {
                more = true;
                break;
            }
            let tail = &key.as_slice()[prefix.len..];
            if let Some(n) = node(tail, &row) {
                out.push((hex(tail), n));
            }
            from = key;
            from.len += 1;
            from.bytes[from.len - 1] = 0;
        }
        Ok(Connection::new(out, after.is_some(), more))
    }

    fn market_of(id: u32, m: &trade::store::Market) -> Market {
        // The market's row names each side's first level in the book.
        let best = |side: u8| m.best_of(side).map(|p| Price { m: p.m, x: p.x });
        Market { id, base: m.base, quote: m.quote, pool_base: m.x, pool_quote: m.y, shares: m.t, fee_base: m.fx, fee_quote: m.fy, best_bid: best(BID), best_ask: best(ASK) }
    }

    /// The index service's rows: its standard database on its index
    /// thread, which from here is that thread's `events` database
    /// (`DbId::Events2` for `trade::index::THREAD`), read as the block
    /// before left it.
    ///
    /// It is asked of `db` as every database is (Note 2 to Amendment 6,
    /// L1 and L3): `db` gives it read only to the accounts of the app
    /// (the rows are under `trade+2`, this is `trade+1`). A `db` without
    /// that rule refuses; on such a chain this service is installed
    /// privileged, finds that it is, and opens the database itself (L2:
    /// an arrangement for measuring, not for shipping).
    fn index_db() -> Db {
        use trade::index::SERVICE_KEY;
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let privileged = kv_get::<CodeRow, _>(&native, &code_key(get_service())).ok().flatten().is_some_and(|row| row.flags & CodeRow::IS_PRIVILEGED != 0);
        if privileged {
            return Db::from_raw(unsafe { psibase::native_raw::kvOpen(DbId::Events2, SERVICE_KEY.as_ptr(), 8, KvMode::Read) });
        }
        Db::open_at(DbId::Events2, &SERVICE_KEY, KvMode::Read)
    }

    fn u64_at(b: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
    }

    /// The root. Each of its two fields is a root of its own.
    struct Query {
        user: Option<AccountNumber>,
    }

    /// What everybody is told. NOTHING HERE READS THE CALLER.
    pub struct Public;

    /// What one account is told of itself.
    pub struct Me {
        user: u64,
    }

    #[psio::graphql_object]
    impl Query {
        fn public(&self) -> Public {
            Public
        }

        fn me(&self, user: AccountNumber) -> Answer<Me> {
            if self.user != Some(user) {
                return Err(format!("permission denied: this is answered to '{user}' only, signed in to trade"));
            }
            Ok(Me { user: user.value })
        }
    }

    #[psio::graphql_object]
    impl Public {
        /// The markets, by id.
        fn markets(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Market>> {
            let db = Db::open(KvMode::Read);
            page(&db, &Key::new(MARKET), 4, first, &after, |tail, row: &[u8; 54]| {
                Some(market_of(u32::from_be_bytes(tail.try_into().ok()?), &trade::store::Market::decode(row)))
            })
        }

        fn market(&self, id: u32) -> Option<Market> {
            Db::open(KvMode::Read).market(id).map(|m| market_of(id, &m))
        }

        /// A side's levels (0 bids, 1 asks), best price first: the open
        /// generations that have something left.
        fn levels(&self, market: u32, side: u8, first: Option<i32>, after: Option<String>) -> Answer<Connection<Level>> {
            if side > ASK {
                return Err("bad side".into());
            }
            let db = Db::open(KvMode::Read);
            let prefix = book_prefix(market, side);
            page(&db, &prefix, 3, first, &after, |tail, row: &[u8; 48]| {
                let rank = u32::from_be_bytes([0, tail[0], tail[1], tail[2]]);
                let p = math::Price::from_rank(if side == BID { !rank & 0x00ff_ffff } else { rank });
                let l = trade::store::Level::decode(row);
                Some(Level { m: p.m, x: p.x, generation: l.g, remaining: l.r, shares: UInt128(l.s), acc: UInt128(l.acc) })
            })
        }

        /// A market's trades, newest first: the `traded` records the
        /// index service keeps. A block behind the rest at most.
        fn trades(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Trade>> {
            let (k, len) = trade::index::trades_key(market, None);
            let mut prefix = Key { bytes: [0u8; 32], len };
            prefix.bytes[..len].copy_from_slice(&k[..len]);
            page(&index_db(), &prefix, 8, first, &after, |_, row: &[u8; trade::index::TRADES_VALUE]| {
                Some(Trade { market, side: row[0], base: u64_at(row, 1), quote: u64_at(row, 9), fee: u64_at(row, 17), pool_base: u64_at(row, 25), legs: u32::from_le_bytes(row[33..37].try_into().unwrap()), time: u32::from_le_bytes(row[37..41].try_into().unwrap()), block: u32::from_le_bytes(row[41..45].try_into().unwrap()) })
            })
        }

        /// A market's candles of one interval (5, 15, 60, 300, 3600 or
        /// 86400 seconds), newest first: what the index service folded the
        /// `traded` records into. A time with no trade has no candle. A
        /// block behind the rest at most.
        fn candles(&self, market: u32, interval: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Candle>> {
            let Some(which) = trade::index::INTERVALS.iter().position(|i| *i == interval) else {
                return Err("bad interval".into());
            };
            let (k, len) = trade::index::candle_key(market, which as u8, None);
            let mut prefix = Key { bytes: [0u8; 32], len };
            prefix.bytes[..len].copy_from_slice(&k[..len]);
            page(&index_db(), &prefix, 4, first, &after, |tail, row: &[u8; 84]| {
                Some(Candle {
                    start: !u32::from_be_bytes(tail.try_into().ok()?),
                    open_quote: u64_at(row, 0),
                    open_base: u64_at(row, 8),
                    high_quote: u64_at(row, 16),
                    high_base: u64_at(row, 24),
                    low_quote: u64_at(row, 32),
                    low_base: u64_at(row, 40),
                    close_quote: u64_at(row, 48),
                    close_base: u64_at(row, 56),
                    volume_base: u64_at(row, 64),
                    volume_quote: u64_at(row, 72),
                    trades: u32::from_le_bytes(row[80..84].try_into().unwrap()),
                })
            })
        }
    }

    #[psio::graphql_object]
    impl Me {
        /// What the account holds in the service, by token.
        fn balances(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Balance>> {
            let db = Db::open(KvMode::Read);
            let limit = rows(first);
            let mut from = None;
            if let Some(text) = &after {
                let tail = psio::hex::from_hex(text).map_err(|_| NOT_A_CURSOR)?;
                from = Some(u32::from_be_bytes(tail.as_slice().try_into().map_err(|_| NOT_A_CURSOR)?));
            }
            // Up to eight balances are in the account's row; the others
            // (an account with more tokens) in rows of their own, by token.
            let mut row = [0u8; PAGE_MAX];
            let first_key = account_key(self.user);
            let mut all: Vec<(u32, u64)> = Vec::new();
            let mut apart = false;
            if let Some(size) = db.read_first(&first_key, first_key.len, &mut row) {
                if row[0] & ACCOUNT_MARK != 0 {
                    let a = Account::decode(&row[..size]);
                    apart = a.more;
                    all.extend(a.held[..a.n].iter().filter(|h| from.is_none_or(|f| h.0 > f)));
                }
            }
            if apart {
                let prefix = Key::new(BAL).u64(self.user);
                let mut at = prefix;
                if let Some(f) = from {
                    at = prefix.u32(f);
                    at.len += 1;
                }
                let mut value = [0u8; 8];
                let mut read = 0;
                while let Some(key) = db.next(&at, prefix.len, &mut value) {
                    all.push((u32::from_be_bytes(key.as_slice()[prefix.len..].try_into().map_err(|_| NOT_A_CURSOR)?), u64::from_le_bytes(value)));
                    read += 1;
                    if read > limit {
                        break;
                    }
                    at = key;
                    at.len += 1;
                    at.bytes[at.len - 1] = 0;
                }
            }
            all.sort();
            let more = all.len() > limit;
            all.truncate(limit);
            Ok(Connection::new(all.into_iter().map(|(token, amount)| (hex(&token.to_be_bytes()), Balance { token, amount })).collect::<Vec<_>>(), after.is_some(), more))
        }

        /// The account's orders in a market, by id, with what is left of
        /// each and what it can claim now; for market 0 its orders of
        /// every market, by page and then by id (Amendment 16, R1). The
        /// orders are in at most eight rows (pages); a level's row is
        /// read once for all of its orders listed. A cursor is the id
        /// (of market 0's list: the page, then the id).
        fn orders(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Order>> {
            let db = Db::open(KvMode::Read);
            let limit = rows(first);
            // Where a listed order stands in its list.
            let place = |page: u8, id: u64| if market == 0 { (page, id) } else { (0, id) };
            let mut from = (0u8, 0u64);
            if let Some(text) = &after {
                let tail = psio::hex::from_hex(text).map_err(|_| NOT_A_CURSOR)?;
                let id = tail.len().checked_sub(8).ok_or(NOT_A_CURSOR)?;
                if id != (market == 0) as usize {
                    return Err(NOT_A_CURSOR.into());
                }
                from = place(tail[0], u64::from_be_bytes(tail[id..].try_into().unwrap()));
            }
            // The account's first row: its turn and counts, or its one page.
            let mut row = [0u8; PAGE_MAX];
            let first_key = account_key(self.user);
            let mut mine: Vec<(u64, u8, trade::store::Order)> = Vec::new();
            let mut keep = |page: &Page| {
                for i in 0..page.n {
                    if (market == 0 || page.orders[i].market == market) && place(page.number, page.ids[i]) > from {
                        mine.push((page.ids[i], page.number, page.orders[i]));
                    }
                }
            };
            if let Some(size) = db.read_first(&first_key, first_key.len, &mut row) {
                if row[0] & ACCOUNT_MARK == 0 {
                    keep(&Page::decode(self.user, &row[..size]));
                } else {
                    let counts = Account::decode(&row[..size]).counts;
                    for p in 0..PAGES as u8 {
                        if counts[p as usize] != 0 {
                            if let Some(size) = db.read(&page_key(self.user, p), &mut row) {
                                keep(&Page::decode(self.user, &row[..size]));
                            }
                        }
                    }
                }
            }
            mine.sort_by_key(|o| place(o.1, o.0));
            let more = mine.len() > limit;
            mine.truncate(limit);
            let mut levels: Vec<(u32, u8, math::Price, Option<trade::store::Level>)> = Vec::new();
            let mut out = Vec::with_capacity(mine.len());
            for (id, page, o) in mine {
                let p = o.price();
                let book = match levels.iter().find(|l| l.0 == o.market && l.1 == o.side && l.2 == p) {
                    Some(l) => l.3,
                    None => {
                        let l = db.book(o.market, o.side, p);
                        levels.push((o.market, o.side, p, l));
                        l
                    }
                };
                // The order's generation: the level's open one, or a closed one.
                let (l, open) = match book {
                    Some(l) if l.g == o.g => (l, true),
                    _ => match db.closed(o.market, o.side, p, o.g) {
                        Some(l) => (l, false),
                        None => continue,
                    },
                };
                let mut cursor = [0u8; 9];
                cursor[0] = page;
                cursor[1..].copy_from_slice(&id.to_be_bytes());
                out.push((
                    hex(&cursor[(market != 0) as usize..]),
                    Order {
                        id,
                        market: o.market,
                        side: o.side,
                        m: o.m,
                        x: o.x,
                        generation: o.g,
                        shares: UInt128(o.s),
                        acc0: UInt128(o.acc0),
                        taken: o.taken,
                        remaining: math::remaining(o.s, l.r, l.s),
                        claimable: math::earned(o.s, l.acc, o.acc0).map_or(0, |e| e - o.taken),
                        open,
                        page,
                    },
                ));
            }
            Ok(Connection::new(out, after.is_some(), more))
        }

        /// The account's shares of pools, by market.
        fn poolShares(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<PoolShare>> {
            let db = Db::open(KvMode::Read);
            page(&db, &Key::new(SHARE).u64(self.user), 4, first, &after, |tail, row: &[u8; 8]| {
                Some(PoolShare { market: u32::from_be_bytes(tail.try_into().ok()?), shares: u64::from_le_bytes(*row) })
            })
        }

        /// The account's own history in a market, newest first: the
        /// `activity` records the index service keeps (deposits and
        /// withdrawals: market 0). A block behind the rest at most.
        fn history(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Activity>> {
            let (k, len) = trade::index::hist_key(self.user, market, None);
            let mut prefix = Key { bytes: [0u8; 32], len };
            prefix.bytes[..len].copy_from_slice(&k[..len]);
            let account = AccountNumber::new(self.user);
            page(&index_db(), &prefix, 8, first, &after, |_, row: &[u8; trade::index::HIST_VALUE]| Some(entry(account, market, row)))
        }

        /// The account's history in every market, newest first (Amendment
        /// 16, R3): the same entries, kept by the index service under the
        /// account alone.
        fn activity(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Activity>> {
            let (k, len) = trade::index::all_key(self.user, None);
            let mut prefix = Key { bytes: [0u8; 32], len };
            prefix.bytes[..len].copy_from_slice(&k[..len]);
            let account = AccountNumber::new(self.user);
            page(&index_db(), &prefix, 8, first, &after, |_, row: &[u8; trade::index::ALL_VALUE]| Some(entry(account, u32::from_le_bytes(row[..4].try_into().unwrap()), &row[4..])))
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        assert_eq!(get_sender(), http_server::SERVICE, "permission denied: only 'http-server' may call serveSys");

        // A session of another host, or a request another app's page made
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request.headers.iter().any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app && request.host.eq_ignore_ascii_case(&format!("trade.{root}"))).then_some(user).flatten();

        // The queries, then the site: the pages are the folder `site` of
        // the `trade` account's files in the file store (`site-store =
        // "files"` in ../service/Cargo.toml), which an account with a
        // server of its own names itself (Ipfs/SITES.md).
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}
