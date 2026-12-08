//! `disk_market_core::exec::Chain` on the chain: the service's tables,
//! the token ledger asked as the service, `vserver` for the index, and
//! the events.

use crate::tables::*;
use crate::{book, funds_of, BOOK_TERMS, FUNDS_TERMS, KIND_FUNDS};
use disk_market_core as core;
use disk_market_core::exec::{Account, Chain, Event};
use psibase::services::tokens::Wrapper as Tokens;
use psibase::services::transact::Wrapper as Transact;
use psibase::services::virtual_server::Wrapper as VServer;
use psibase::{AccountNumber, ServiceWrapper, Table};

#[derive(Default)]
pub struct OnChain {
    params: Option<Params>,
    /// The billing token, once read.
    token: Option<u32>,
    block: Option<(u32, u32)>,
}

fn n(account: Account) -> AccountNumber {
    AccountNumber::new(account)
}

impl OnChain {
    fn params(&mut self) -> &Params {
        self.params.get_or_insert_with(|| ParamsTable::new().get_index_pk().get(&()).unwrap_or_default())
    }
    fn vserver(&mut self) -> AccountNumber {
        self.params().vserver
    }
    fn token(&mut self) -> u32 {
        *self.token.get_or_insert_with(|| PeriodTable::new().get_index_pk().get(&()).map_or(0, |p| p.token))
    }
}

impl Chain for OnChain {
    fn rules(&self) -> core::Rules {
        ParamsTable::new().get_index_pk().get(&()).unwrap_or_default().rules()
    }
    fn period(&self) -> core::Period {
        let p = PeriodTable::new().get_index_pk().get(&()).unwrap_or_default();
        core::Period { number: p.number, start_block: p.start_block, end_block: p.end_block, k: p.k, index_start: p.index_start }
    }
    fn put_period(&mut self, p: &core::Period) {
        let token = self.token();
        PeriodTable::new().put(&Period { number: p.number, token, start_block: p.start_block, end_block: p.end_block, k: p.k, index_start: p.index_start }).unwrap();
    }
    fn market(&self) -> core::Market {
        let m = MarketTable::new().get_index_pk().get(&()).unwrap_or_default();
        core::Market { pairs: m.pairs, pool_tokens: m.pool_tokens, pool_long: m.pool_long, pool_short: m.pool_short, shares: m.shares, subsidy_shares: m.subsidy_shares, owed: m.owed, fees: m.fees }
    }
    fn put_market(&mut self, m: &core::Market) {
        MarketTable::new()
            .put(&Market { pairs: m.pairs, pool_tokens: m.pool_tokens, pool_long: m.pool_long, pool_short: m.pool_short, shares: m.shares, subsidy_shares: m.subsidy_shares, owed: m.owed, fees: m.fees })
            .unwrap();
    }
    fn holding(&self, account: Account) -> core::Holding {
        PositionTable::new().get_index_pk().get(&n(account)).map_or(core::Holding::default(), |p| core::Holding { long: p.long, short: p.short, shares: p.shares, period: p.period })
    }
    fn put_holding(&mut self, account: Account, h: &core::Holding) {
        let row = Position { account: n(account), long: h.long, short: h.short, shares: h.shares, period: h.period };
        if h.is_empty() {
            PositionTable::new().remove(&row);
        } else {
            PositionTable::new().put(&row).unwrap();
        }
    }
    fn settlement(&self, period: u32) -> Option<core::Settlement> {
        SettlementTable::new().get_index_pk().get(&period).map(|s| core::Settlement { period: s.period, block: s.block, time: s.time, index: s.index, k: s.k, k_next: s.k_next })
    }
    fn put_settlement(&mut self, s: &core::Settlement) {
        SettlementTable::new().put(&Settlement { period: s.period, block: s.block, time: s.time, index: s.index, k: s.k, k_next: s.k_next }).unwrap();
    }
    fn index(&mut self) -> u64 {
        VServer::call_to(self.vserver()).get_disk_index().index
    }
    fn block(&mut self) -> (u32, u32) {
        *self.block.get_or_insert_with(|| {
            let header = Transact::call().currentBlock();
            (header.blockNum, header.time.floor::<psibase::psio::time::Seconds>().ticks() as u32)
        })
    }
    fn fee_receiver(&mut self) -> Option<Account> {
        VServer::call_to(self.vserver()).get_fee_receiver().map(|a| a.value)
    }
    fn start(&mut self) -> core::Result<()> {
        let Some(token) = VServer::call_to(self.vserver()).get_billing_token() else {
            return Err("the network has no billing token yet: the market starts when it has one");
        };
        // A trustee holds only a token it has accepted; an account's
        // funds here open under this offer by the account's own deposit.
        Tokens::call().accept(token);
        Tokens::call().setOffer(token, KIND_FUNDS, Some(FUNDS_TERMS));
        self.token = Some(token);
        Ok(())
    }
    fn take(&mut self, account: Account, tokens: u64) -> core::Result<()> {
        if tokens > 0 {
            let token = self.token();
            Tokens::call().transfer(token, funds_of(n(account)), book(), tokens.into(), "the market in the price of disk: paid in".into(), vec![], 0, BOOK_TERMS);
        }
        Ok(())
    }
    fn pay(&mut self, account: Account, tokens: u64) -> core::Result<()> {
        if tokens > 0 {
            let token = self.token();
            Tokens::call().transfer(token, book(), funds_of(n(account)), tokens.into(), "the market in the price of disk: paid out".into(), vec![], 0, FUNDS_TERMS);
        }
        Ok(())
    }
    fn emit(&mut self, event: Event) {
        let (block, time) = self.block();
        let history = crate::Wrapper::emit().history();
        match event {
            Event::Moved { account, kind, units, tokens, fee, price, long, short, shares, period } => {
                history.moved(n(account), kind, units, tokens, fee, price, long, short, shares, period, block, time);
            }
            Event::Marked { period, index, k, price, market: m } => {
                history.marked(block, time, period, index, k, price, m.pairs, m.pool_tokens, m.pool_long, m.pool_short, m.shares, m.fees);
            }
            Event::Settled { settlement: s, settled, market: m } => {
                history.settled(s.period, block, time, s.index, s.k, s.k_next, settled.pairs_before, settled.pairs_after, settled.paid, m.pool_tokens, m.pool_long, m.pool_short);
            }
        }
    }
}
