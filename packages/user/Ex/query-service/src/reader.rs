//! `ex::rules::World` for a query: `ex`'s tables read as they are, every
//! write kept in memory and read back, nothing sent to the token service
//! and no event. So `quote` and `entry` run the action's own rules to
//! their result and leave the chain as it was.
//!
//! A run that makes forced covers or hand-overs first is made on a copy
//! over this reader (`ex::trial::Trial`, which keeps every row, transfer
//! and event of the run in memory and is dropped). A READ WHOSE ANSWER IS
//! WHAT A ROW HOLDS (`payable`) has the reader ASK THE TOKEN SERVICE
//! ([`Reader::with_funds`]). A quote does not: no price and no amount of
//! a trade or of a forced cover reads a row.

use ex::math::BID;
use ex::rules::{Event, Leg, Look, TokenInfo, World};
use ex::tables::*;
use psibase::services::tokens::Address;
use psibase::{AccountNumber, Table};
use std::collections::BTreeMap;

const EX: AccountNumber = ex::Wrapper::SERVICE;

#[derive(Default)]
pub struct Reader {
    /// The time the run is made at ([`Reader::at`]); 0: no time passes.
    now: u32,
    /// The token service is asked what a row holds ([`Reader::with_funds`]).
    funds: bool,
    /// Who the run is made as ([`Reader::sent_by`]); 0: nobody.
    sender: u64,
    /// A clock stepped in memory to that time.
    clocks: BTreeMap<u32, ClockRow>,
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

    /// A reader for a DRY RUN at the time `now`: the run's clock step is
    /// made in memory, as the action's own would be in a block of that
    /// time, and nothing is written.
    pub fn at(now: u32) -> Reader {
        Reader {
            now,
            ..Reader::default()
        }
    }

    /// The same reader, asking the token service what a row holds
    /// (`ex::chain::look`, as an action does). Nothing is ever sent.
    pub fn with_funds(self) -> Reader {
        Reader {
            funds: true,
            ..self
        }
    }

    /// The same reader, for a run made AS `sender`: an action of that
    /// account's own, tried and never sent.
    pub fn sent_by(self, sender: AccountNumber) -> Reader {
        Reader {
            sender: sender.value,
            ..self
        }
    }
}

impl World for Reader {
    fn ex(&self) -> AccountNumber {
        EX
    }
    /// Nobody (a public answer reads no caller), unless the run is made
    /// as an account ([`Reader::sent_by`]).
    fn sender(&self) -> AccountNumber {
        AccountNumber::new(self.sender)
    }
    fn now(&self) -> u32 {
        self.now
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
                    min_take: ex::math::DEFAULT_MIN_TAKE,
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
    fn config2(&mut self) -> Config2Row {
        Config2Table::with_service(EX)
            .get_index_pk()
            .get(&())
            .unwrap_or_else(ex::two::config2_default)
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
        match self.clocks.get(&market) {
            Some(c) => Some(c.clone()),
            None => ClockTable::with_service(EX).get_index_pk().get(&market),
        }
    }
    fn put_clock(&mut self, c: &ClockRow) {
        self.clocks.insert(c.market, c.clone());
    }
    fn surcharge(&mut self, market: u32) -> Option<SurchargeRow> {
        SurchargeTable::with_service(EX).get_index_pk().get(&market)
    }
    fn put_surcharge(&mut self, _: &SurchargeRow) {}
    // Margin, part 2: the rows as they are; a dry run writes none.
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> {
        PositionTable::with_service(EX)
            .get_index_pk()
            .get(&(account, market))
    }
    fn put_position(&mut self, _: &PositionRow) {}
    fn del_position(&mut self, _: &PositionRow) {}
    fn step(&mut self, market: u32, token: u32, step: i32) -> Option<StepRow> {
        let key = ex::margin::step_key(step);
        StepTable::with_service(EX)
            .get_index_pk()
            .get(&(market, token, key))
    }
    fn put_step(&mut self, _: &StepRow) {}
    fn del_step(&mut self, _: &StepRow) {}
    fn step_from(&mut self, market: u32, token: u32, rung: u32) -> Option<StepRow> {
        StepTable::with_service(EX)
            .get_index_pk()
            .range((market, token, rung)..=(market, token, u32::MAX))
            .next()
    }
    fn closed(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        ClosedTable::with_service(EX)
            .get_index_pk()
            .get(&(market, token, rung, round))
    }
    fn put_closed(&mut self, _: &ClosedRow) {}
    fn del_closed(&mut self, _: &ClosedRow) {}
    fn closed_from(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        ClosedTable::with_service(EX)
            .get_index_pk()
            .range((market, token, rung, round)..=(market, u32::MAX, u32::MAX, u32::MAX))
            .next()
    }
    fn closed_back(&mut self, market: u32, token: u32, rung: u32, round: u32) -> Option<ClosedRow> {
        ClosedTable::with_service(EX)
            .get_index_pk()
            .range((market, token, rung, 0)..=(market, token, rung, round))
            .next_back()
    }
    fn chase(&mut self, market: u32, token: u32) -> Option<ChaseRow> {
        ChaseTable::with_service(EX)
            .get_index_pk()
            .get(&(market, token))
    }
    fn put_chase(&mut self, _: &ChaseRow) {}
    fn owed(&mut self, market: u32, token: u32) -> Option<OwedRow> {
        OwedTable::with_service(EX)
            .get_index_pk()
            .get(&(market, token))
    }
    fn put_owed(&mut self, _: &OwedRow) {}
    fn del_owed(&mut self, _: &OwedRow) {}
    fn member_from(
        &mut self,
        group: (u32, u32, i32, u32),
        seen: u32,
        account: AccountNumber,
    ) -> Option<PositionRow> {
        let (market, token, step, round) = group;
        let last = AccountNumber::new(u64::MAX);
        PositionTable::with_service(EX)
            .get_index::<(u32, u32, i32, u32, u32, AccountNumber)>(1)
            .range(
                (market, token, step, round, seen, account)
                    ..=(market, token, step, round, u32::MAX, last),
            )
            .next()
    }
    fn debt(&mut self, market: u32, token: u32) -> Option<DebtRow> {
        DebtTable::with_service(EX)
            .get_index_pk()
            .get(&(market, token))
    }
    fn put_debt(&mut self, _: &DebtRow) {}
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
    fn seq(&mut self) -> u64 {
        0
    }
    fn put_seq(&mut self, _: u64) {}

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
    fn best_from(&mut self, market: u32, side: u8, rank: u32) -> Option<u32> {
        let table = BookTable::with_service(EX);
        let index = table.get_index_pk();
        let range = if side == BID {
            (market, side, 0)..=(market, side, rank)
        } else {
            (market, side, rank)..=(market, side, u32::MAX)
        };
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

    // Nothing is sent to the token service. It is asked what a row holds
    // only by a reader with funds: a dry run for somebody who has the
    // funds reads none.
    fn token(&mut self, _: u32) -> Option<TokenInfo> {
        None
    }
    fn accept(&mut self, _: u32) {}
    fn look(&mut self, token: u32, at: &Address) -> Look {
        if !self.funds {
            return Look::default();
        }
        ex::chain::look(token, at)
    }
    fn transfer(
        &mut self,
        _: u32,
        _: &Address,
        _: &Address,
        _: u64,
        _: u8,
        _: &Leg,
    ) -> Result<(), &'static str> {
        Ok(())
    }
    fn open_row(&mut self, _: u32, _: &Address, _: u8) {}
    fn new_share_token(&mut self, _: u8) -> u32 {
        0
    }
    fn mint(&mut self, _: u32, _: u64) {}
    fn burn(&mut self, _: u32, _: u64) {}

    fn emit(&mut self, _: Event) {}
    fn index(&mut self, _: ex::index::Record) {}
}
