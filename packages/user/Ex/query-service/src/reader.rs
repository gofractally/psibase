//! `ex::rules::World` for a query: `ex`'s tables read as they are, every
//! write kept in memory and read back, nothing sent to the token service
//! and no event. So `quote` and `entry` run the action's own rules to
//! their result and leave the chain as it was.

use ex::math::BID;
use ex::rules::{Event, Leg, Look, TokenInfo, World};
use ex::tables::*;
use psibase::services::tokens::Address;
use psibase::{AccountNumber, Table};
use std::collections::BTreeMap;

const EX: AccountNumber = ex::Wrapper::SERVICE;

#[derive(Default)]
pub struct Reader {
    config: Option<ConfigRow>,
    heads: BTreeMap<(u32, u8, u32), Option<LevelRow>>,
    /// A generation written, or removed (`None`).
    gens: BTreeMap<(u32, u8, u32, u32), Option<GenRow>>,
    /// A level put in the book (true) or taken out of it.
    book: BTreeMap<(u32, u8, u32), bool>,
}

impl Reader {
    pub fn new() -> Reader {
        Reader::default()
    }
}

impl World for Reader {
    fn ex(&self) -> AccountNumber {
        EX
    }
    /// Nobody: a public answer reads no caller.
    fn sender(&self) -> AccountNumber {
        AccountNumber::new(0)
    }
    fn now(&self) -> u32 {
        0
    }

    fn config(&mut self) -> ConfigRow {
        self.config.clone().unwrap_or_else(|| {
            ConfigTable::with_service(EX)
                .get_index_pk()
                .get(&())
                .unwrap_or(ConfigRow {
                    next_market: 1,
                    next_order: 1,
                    max_levels: ex::math::DEFAULT_MAX_LEVELS,
                })
        })
    }
    fn put_config(&mut self, c: &ConfigRow) {
        self.config = Some(c.clone());
    }
    fn market(&mut self, id: u32) -> Option<MarketRow> {
        MarketTable::with_service(EX).get_index_pk().get(&id)
    }
    fn put_market(&mut self, _: &MarketRow) {}
    fn market_of_pair(&mut self, lo: u32, hi: u32, fee_ppm: u32) -> bool {
        MarketTable::with_service(EX)
            .get_index::<(u32, u32, u32)>(1)
            .get(&(lo, hi, fee_ppm))
            .is_some()
    }
    fn pool(&mut self, id: u32) -> Option<PoolRow> {
        PoolTable::with_service(EX).get_index_pk().get(&id)
    }
    fn put_pool(&mut self, _: &PoolRow) {}
    fn accepted(&mut self, token: u32) -> bool {
        TokenTable::with_service(EX)
            .get_index_pk()
            .get(&token)
            .is_some()
    }
    fn set_accepted(&mut self, _: u32, _: u32) {}
    fn share_of(&mut self, token: u32) -> u32 {
        TokenTable::with_service(EX)
            .get_index_pk()
            .get(&token)
            .map_or(0, |t| t.share_of)
    }
    fn next_seq(&mut self) -> u64 {
        0
    }

    fn head(&mut self, market: u32, side: u8, rank: u32) -> Option<LevelRow> {
        if let Some(h) = self.heads.get(&(market, side, rank)) {
            return h.clone();
        }
        LevelTable::with_service(EX)
            .get_index_pk()
            .get(&(market, side, rank))
    }
    fn put_head(&mut self, h: &LevelRow) {
        self.heads
            .insert((h.market, h.side, h.rank), Some(h.clone()));
    }
    fn del_head(&mut self, market: u32, side: u8, rank: u32) {
        self.heads.insert((market, side, rank), None);
    }
    fn gen(&mut self, market: u32, side: u8, rank: u32, g: u32) -> Option<GenRow> {
        if let Some(row) = self.gens.get(&(market, side, rank, g)) {
            return row.clone();
        }
        GenTable::with_service(EX)
            .get_index_pk()
            .get(&(market, side, rank, g))
    }
    fn put_gen(&mut self, g: &GenRow) {
        self.gens
            .insert((g.market, g.side, g.rank, g.g), Some(g.clone()));
    }
    fn del_gen(&mut self, g: &GenRow) {
        self.gens.insert((g.market, g.side, g.rank, g.g), None);
    }
    fn book_add(&mut self, market: u32, side: u8, rank: u32) {
        self.book.insert((market, side, rank), true);
    }
    fn book_del(&mut self, market: u32, side: u8, rank: u32) {
        self.book.insert((market, side, rank), false);
    }
    fn best(&mut self, market: u32, side: u8) -> Option<u32> {
        let table = BookTable::with_service(EX);
        let index = table.get_index_pk();
        let range = (market, side, 0)..=(market, side, u32::MAX);
        let gone = |rank: u32| self.book.get(&(market, side, rank)) == Some(&false);
        let added = self
            .book
            .range(range.clone())
            .filter(|(_, on)| **on)
            .map(|(k, _)| k.2);
        if side == BID {
            let stored = index.range(range).rev().map(|r| r.rank).find(|r| !gone(*r));
            stored.max(added.max())
        } else {
            let stored = index.range(range).map(|r| r.rank).find(|r| !gone(*r));
            match (stored, added.min()) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
    }

    /// (Only a trial asks; a query makes none.)
    fn best_beyond(&mut self, _: u32, _: u8, _: u32) -> Option<u32> {
        None
    }
    fn order(&mut self, id: u64) -> Option<OrderRow> {
        OrderTable::with_service(EX).get_index_pk().get(&id)
    }
    fn put_order(&mut self, _: &OrderRow) {}
    fn del_order(&mut self, _: &OrderRow) {}
    fn orders_of(&mut self, owner: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> {
        OrderTable::with_service(EX)
            .get_index::<(AccountNumber, u32, u64)>(1)
            .range((owner, market, 0)..=(owner, market, u64::MAX))
            .take(limit)
            .collect()
    }

    // Stage 2: the parts that are open, the market's parameters and its
    // clock as they are stored, so that a dry run is bounded by the band
    // as the action would be. A dry run steps no clock (`now` is 0) and
    // reads no position.
    fn config2(&mut self) -> Config2Row {
        Config2Table::with_service(EX)
            .get_index_pk()
            .get(&())
            .unwrap_or(Config2Row {
                open: 0,
                borrow_since: 0,
                defaults: ex::MarginParams::DEFAULTS,
            })
    }
    fn put_config2(&mut self, _: &Config2Row) {}
    fn params(&mut self, market: u32) -> Option<ex::MarginParams> {
        ParamsTable::with_service(EX)
            .get_index_pk()
            .get(&market)
            .map(|r| r.params)
    }
    fn put_params(&mut self, _: u32, _: &ex::MarginParams) {}
    fn clock(&mut self, market: u32) -> Option<ClockRow> {
        ClockTable::with_service(EX).get_index_pk().get(&market)
    }
    fn put_clock(&mut self, _: &ClockRow) {}
    fn position(&mut self, _: AccountNumber, _: u32) -> Option<PositionRow> {
        None
    }
    fn put_position(&mut self, _: &PositionRow) {}
    fn del_position(&mut self, _: AccountNumber, _: u32) {}
    /// (A dry run covers nobody: the index is not read.)
    fn weak(&mut self, _: u32, _: u8, _: u32) -> Option<PositionRow> {
        None
    }
    /// What the pool has lent bounds a dry run's pool legs as it bounds a trade's (9b).
    fn debt(&mut self, market: u32, t: u8) -> Option<DebtRow> {
        DebtTable::with_service(EX).get_index_pk().get(&(market, t))
    }
    fn put_debt(&mut self, _: &DebtRow) {}
    // The lend rows are not read: a dry run covers nobody (no weakest
    // position, so K2 ends none of its legs), and it settles and says
    // nothing. Its answer is what the legs would do with the book.
    fn lend_gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<LendGenRow> {
        None
    }
    fn put_lend_gen(&mut self, _: &LendGenRow) {}
    fn del_lend_gen(&mut self, _: &LendGenRow) {}
    fn lend_levels(&mut self, _: u32, _: u8, _: u32, _: u32, _: bool, _: u32) -> Vec<LendGenRow> {
        Vec::new()
    }
    fn lend_order(&mut self, _: u64) -> Option<LendOrderRow> {
        None
    }
    fn put_lend_order(&mut self, _: &LendOrderRow) {}
    fn del_lend_order(&mut self, _: &LendOrderRow) {}

    // THE EXIT QUEUE IS NOT READ HERE: a dry run steps no clock, so it
    // makes no slice (18s); 4n's slice comes after everything a dry
    // `enterPool` answers; and no dry run is of rule 18. A query that
    // answers the queue reads `QueueTable`, `QGenTable` and `ExitTable`
    // itself.
    fn queue(&mut self, _: u32) -> Option<QueueRow> {
        None
    }
    fn put_queue(&mut self, _: &QueueRow) {}
    fn qgen(&mut self, _: u32, _: u32) -> Option<QGenRow> {
        None
    }
    fn put_qgen(&mut self, _: &QGenRow) {}
    fn del_qgen(&mut self, _: &QGenRow) {}
    fn newest_qgen(&mut self, _: u32) -> Option<u32> {
        None
    }
    fn exit(&mut self, _: AccountNumber, _: u32) -> Option<ExitRow> {
        None
    }
    fn put_exit(&mut self, _: &ExitRow) {}
    fn del_exit(&mut self, _: &ExitRow) {}

    // The token service is not asked: a dry run reads no funds and sends nothing.
    fn token(&mut self, _: u32) -> Option<TokenInfo> {
        None
    }
    fn accept(&mut self, _: u32) {}
    fn look(&mut self, _: u32, _: &Address) -> Look {
        Look::default()
    }
    fn transfer(&mut self, _: u32, _: &Address, _: &Address, _: u64, _: u8, _: &Leg) {}
    fn open_row(&mut self, _: u32, _: &Address, _: u8) {}
    fn new_share_token(&mut self, _: u8) -> u32 {
        0
    }
    fn mint(&mut self, _: u32, _: u64) {}
    fn burn(&mut self, _: u32, _: u64) {}

    fn emit(&mut self, _: Event) {}
    fn index(&mut self, _: ex::index::Record) {}
}
