//! Trade's queries (trade-spec-stage1, section 4 with Amendment 2, W2).
//!
//! Two roots, so that a request is wholly one or the other:
//!
//! - `public { markets market levels trades }`: the same answer for every
//!   caller. Nothing under it reads who is asking, so one answer per
//!   block can be cached for everybody.
//! - `me(user) { balances orders poolShares history }`: answered only
//!   when the request's user is `user`; anything else is the field's
//!   error.
//!
//! Served as pql (`POST /pql`, `GET /pql-schema`); GraphQL text POSTed to
//! `/graphql` is compiled by the node's `http` service and asked here.
//! Every list is a connection read a page at a time in key order; a
//! cursor is the row's key within its list, as hex. `block` on either
//! root is the block the answer was read at.

#[psibase::service(name = "trade+1")]
#[allow(non_snake_case)]
mod service {
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;
    use trade::math::{self, digits_string, ASK, BID};
    use trade::store::*;

    /// The most rows of one page, and the rows when `first` is not given.
    const MAX_ROWS: usize = 100;
    const DEFAULT_ROWS: usize = 25;
    const NOT_A_CURSOR: &str = "not a cursor of this list";

    type Answer<T> = Result<T, String>;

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
    }

    #[derive(psio::GraphqlObject)]
    pub struct Level {
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub remaining: u64,
        pub shares: String,
        pub acc: String,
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
        pub shares: String,
        pub acc0: String,
        pub taken: u64,
        pub remaining: u64,
        pub claimable: u64,
    }

    #[derive(psio::GraphqlObject)]
    pub struct PoolShare {
        pub market: u32,
        pub shares: u64,
    }

    /// A stored `traded` event.
    #[derive(psio::GraphqlObject, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Trade {
        pub market: u32,
        pub side: u8,
        #[serde(deserialize_with = "number")]
        pub base: u64,
        #[serde(deserialize_with = "number")]
        pub quote: u64,
        #[serde(deserialize_with = "number")]
        pub fee: u64,
        #[serde(deserialize_with = "number")]
        pub pool_base: u64,
        pub legs: u32,
    }

    /// A stored `activity` event.
    #[derive(psio::GraphqlObject, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Activity {
        pub account: String,
        pub market: u32,
        pub kind: u8,
        pub token: u32,
        #[serde(deserialize_with = "number")]
        pub amount: u64,
        #[serde(deserialize_with = "number")]
        pub base: u64,
        #[serde(deserialize_with = "number")]
        pub quote: u64,
        #[serde(deserialize_with = "number")]
        pub fee: u64,
        #[serde(deserialize_with = "number")]
        pub order: u64,
    }

    /// A 64-bit column, which the events database gives as a number or as text.
    fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        use serde::Deserialize;
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Either {
            Number(u64),
            Text(String),
        }
        match Either::deserialize(d)? {
            Either::Number(n) => Ok(n),
            Either::Text(t) => t.parse().map_err(serde::de::Error::custom),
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

    fn head_block() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key()).ok().flatten().and_then(|status| status.head).map_or(0, |head| head.header.blockNum)
    }

    fn market_of(id: u32, m: &trade::store::Market) -> Market {
        Market { id, base: m.base, quote: m.quote, pool_base: m.x, pool_quote: m.y, shares: m.t, fee_base: m.fx, fee_quote: m.fy }
    }

    /// The stored events of `table` that match `condition`, newest first:
    /// a cursor is the event's row number.
    fn stored<T: serde::de::DeserializeOwned>(table: &str, condition: &str, params: Vec<String>, first: Option<i32>, after: &Option<String>) -> Answer<Connection<T>> {
        #[derive(serde::Deserialize)]
        struct Row<T> {
            #[serde(deserialize_with = "number")]
            rowid: u64,
            #[serde(flatten)]
            data: T,
        }
        let limit = rows(first);
        let before = match after {
            Some(text) => format!(" AND ROWID < {}", text.parse::<u64>().map_err(|_| NOT_A_CURSOR)?),
            None => String::new(),
        };
        let sql = format!("SELECT ROWID, * FROM \"{table}\" WHERE {condition}{before} ORDER BY ROWID DESC LIMIT {}", limit + 1);
        let json = psibase::services::r_events::Wrapper::call().sqlQuery(sql, params.into_iter().map(Into::into).collect());
        let mut found: Vec<Row<T>> = serde_json::from_slice(&json).map_err(|e| format!("the stored events cannot be read: {e}"))?;
        let more = found.len() > limit;
        found.truncate(limit);
        Ok(Connection::new(found.into_iter().map(|row| (row.rowid.to_string(), row.data)), after.is_some(), more))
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
        /// The block this answer was read at.
        fn block(&self) -> u32 {
            head_block()
        }

        /// The markets, by id.
        fn markets(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Market>> {
            let db = Db::open(KvMode::Read);
            page(&db, &Key::new(MARKET), 4, first, &after, |tail, row: &[u8; 48]| {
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
                Some(Level { m: p.m, x: p.x, generation: l.g, remaining: l.r, shares: digits_string(l.s), acc: digits_string(l.acc) })
            })
        }

        /// A market's trades, newest first: the stored `traded` events.
        fn trades(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Trade>> {
            stored("history.trade.traded", &format!("market = {market}"), Vec::new(), first, &after)
        }
    }

    #[psio::graphql_object]
    impl Me {
        /// The block this answer was read at.
        fn block(&self) -> u32 {
            head_block()
        }

        /// What the account holds in the service, by token.
        fn balances(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Balance>> {
            let db = Db::open(KvMode::Read);
            page(&db, &Key::new(BAL).u64(self.user), 4, first, &after, |tail, row: &[u8; 8]| {
                Some(Balance { token: u32::from_be_bytes(tail.try_into().ok()?), amount: u64::from_le_bytes(*row) })
            })
        }

        /// The account's orders in a market, by id, with what is left of
        /// each and what it can claim now.
        fn orders(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Order>> {
            let db = Db::open(KvMode::Read);
            page(&db, &mine_prefix(self.user, market), 8, first, &after, |tail, _: &[u8; 0]| {
                let id = u64::from_be_bytes(tail.try_into().ok()?);
                let o = db.order(id)?;
                let p = o.price();
                // The order's generation: the level's open one, or a closed one.
                let l = match db.book(o.market, o.side, p) {
                    Some(l) if l.g == o.g => l,
                    _ => db.closed(o.market, o.side, p, o.g)?,
                };
                Some(Order {
                    id,
                    market: o.market,
                    side: o.side,
                    m: o.m,
                    x: o.x,
                    generation: o.g,
                    shares: digits_string(o.s),
                    acc0: digits_string(o.acc0),
                    taken: o.taken,
                    remaining: math::remaining(o.s, l.r, l.s),
                    claimable: math::earned(o.s, l.acc, o.acc0).map_or(0, |e| e - o.taken),
                })
            })
        }

        /// The account's shares of pools, by market.
        fn poolShares(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<PoolShare>> {
            let db = Db::open(KvMode::Read);
            page(&db, &Key::new(SHARE).u64(self.user), 4, first, &after, |tail, row: &[u8; 8]| {
                Some(PoolShare { market: u32::from_be_bytes(tail.try_into().ok()?), shares: u64::from_le_bytes(*row) })
            })
        }

        /// The account's own history in a market, newest first: its
        /// stored `activity` events (deposits and withdrawals: market 0).
        fn history(&self, market: u32, first: Option<i32>, after: Option<String>) -> Answer<Connection<Activity>> {
            let user = AccountNumber::new(self.user).to_string();
            stored("history.trade.activity", &format!("account = ? AND market = {market}"), vec![user], first, &after)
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

        serve_pql(&request, &Query { user })
    }
}
