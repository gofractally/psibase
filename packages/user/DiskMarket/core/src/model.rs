//! The market in a few maps: what stands for the chain in the native
//! tests, and what the chain tests compare the chain with.

use crate::exec::{execute, Account, Action, Chain, Event, Outcome};
use crate::*;
use std::collections::BTreeMap;

pub const NOT_ENOUGH_FUNDS: &str = "the account's funds here do not cover it";

#[derive(Debug, Clone, Default)]
pub struct World {
    pub rules: Rules,
    pub period: Period,
    pub market: Market,
    pub holdings: BTreeMap<Account, Holding>,
    pub settlements: BTreeMap<u32, Settlement>,
    /// What the market holds, in tokens.
    pub book: u64,
    /// Each account's funds at the service.
    pub funds: BTreeMap<Account, u64>,
    pub index: u64,
    pub block: u32,
    pub time: u32,
    pub fee_receiver: Option<Account>,
    pub events: Vec<Event>,
}

impl Chain for World {
    fn rules(&self) -> Rules {
        self.rules
    }
    fn period(&self) -> Period {
        self.period
    }
    fn put_period(&mut self, period: &Period) {
        self.period = *period;
    }
    fn market(&self) -> Market {
        self.market
    }
    fn put_market(&mut self, market: &Market) {
        self.market = *market;
    }
    fn holding(&self, account: Account) -> Holding {
        self.holdings.get(&account).copied().unwrap_or_default()
    }
    fn put_holding(&mut self, account: Account, holding: &Holding) {
        if holding.is_empty() {
            self.holdings.remove(&account);
        } else {
            self.holdings.insert(account, *holding);
        }
    }
    fn settlement(&self, period: u32) -> Option<Settlement> {
        self.settlements.get(&period).copied()
    }
    fn put_settlement(&mut self, settlement: &Settlement) {
        self.settlements.insert(settlement.period, *settlement);
    }
    fn index(&mut self) -> u64 {
        self.index
    }
    fn block(&mut self) -> (u32, u32) {
        (self.block, self.time)
    }
    fn fee_receiver(&mut self) -> Option<Account> {
        self.fee_receiver
    }
    fn start(&mut self) -> Result<()> {
        Ok(())
    }
    fn take(&mut self, account: Account, tokens: u64) -> Result<()> {
        let funds = self.funds.entry(account).or_default();
        *funds = funds.checked_sub(tokens).ok_or(NOT_ENOUGH_FUNDS)?;
        self.book += tokens;
        Ok(())
    }
    fn pay(&mut self, account: Account, tokens: u64) -> Result<()> {
        self.book = self.book.checked_sub(tokens).ok_or("the market does not hold what it is to pay")?;
        *self.funds.entry(account).or_default() += tokens;
        Ok(())
    }
    fn emit(&mut self, event: Event) {
        self.events.push(event);
    }
}

impl World {
    pub fn new(rules: Rules, index: u64, block: u32) -> World {
        World { rules, index, block, time: block, ..World::default() }
    }

    /// An action; a refusal changes nothing.
    pub fn act(&mut self, sender: Account, action: Action) -> Result<Outcome> {
        let before = self.clone();
        let result = execute(self, sender, &action);
        if result.is_err() {
            *self = before;
        }
        result
    }

    pub fn funds_of(&self, account: Account) -> u64 {
        self.funds.get(&account).copied().unwrap_or(0)
    }

    /// The same market with the period settled if it is over and every
    /// holding brought to the period.
    pub fn rolled(&self) -> World {
        let mut all = self.clone();
        if all.block > all.period.end_block {
            execute(&mut all, 0, &Action::Settle).unwrap();
        }
        let accounts: Vec<Account> = all.holdings.keys().copied().collect();
        for account in &accounts {
            while all.holding(*account).period < all.period.number && (all.holding(*account).long > 0 || all.holding(*account).short > 0) {
                execute(&mut all, 0, &Action::Roll { account: *account }).unwrap();
            }
        }
        all
    }

    /// The invariants, after any action. Panics with what is wrong.
    pub fn check(&self) {
        if self.period.number == 0 {
            return;
        }
        let m = &self.market;
        // Nobody is unpaid: what the market holds is the collateral of
        // every pair, the pool's tokens and what settlements still owe.
        assert_eq!(self.book, m.held(self.period.k).unwrap(), "tokens held = collateral of the pairs + the pool's tokens + settlement payments not collected");
        // Every holding, brought to this period.
        let all = self.rolled();
        assert_eq!(all.book, all.market.held(all.period.k).unwrap());
        let (long, short, shares) = all.holdings.values().fold((0u128, 0u128, 0u128), |(l, s, p), h| (l + h.long as u128, s + h.short as u128, p + h.shares as u128));
        let m = &all.market;
        // The pool holds the other side of what the accounts hold. (A
        // settlement rounds each holding down, so the holdings may sum
        // to less than the pairs, never to more.)
        assert!(long + m.pool_long as u128 <= m.pairs as u128, "LONG held {long} + the pool's {} > pairs {}", m.pool_long, m.pairs);
        assert!(short + m.pool_short as u128 <= m.pairs as u128, "SHORT held {short} + the pool's {} > pairs {}", m.pool_short, m.pairs);
        assert_eq!(shares + m.subsidy_shares as u128, m.shares as u128, "the shares held are the pool's shares");
    }

    /// The units lost to rounding at settlements: pairs no holding has.
    pub fn dust(&self) -> (u64, u64) {
        let all = self.rolled();
        let (long, short) = all.holdings.values().fold((0u64, 0u64), |(l, s), h| (l + h.long, s + h.short));
        (all.market.pairs - all.market.pool_long - long, all.market.pairs - all.market.pool_short - short)
    }
}

/// A small generator, so a sequence is the same on every run.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// One step of a random sequence: blocks pass, the index moves, and an
/// account does something it can mostly afford.
#[derive(Debug, Clone, Copy)]
pub struct Step {
    pub blocks: u32,
    pub index: u64,
    pub who: Account,
    pub action: Action,
}

pub fn random_step(w: &World, rng: &mut Rng, accounts: &[Account]) -> Step {
    let blocks = rng.below(8) as u32;
    // The index moves a little most of the time, and jumps now and then:
    // far up (over the cap), far down, to nothing.
    let index = match rng.below(40) {
        0 => w.index.saturating_mul(5).min(1 << 40),
        1 => w.index / 6,
        2 => 0,
        3 => 10_000,
        _ => (w.index as u128 * (900_000 + rng.below(220_000)) as u128 / 1_000_000) as u64 + rng.below(3),
    };
    let who = accounts[rng.below(accounts.len() as u64) as usize];
    let h = w.holding(who);
    let funds = w.funds_of(who);
    let size = |rng: &mut Rng, most: u64| if most == 0 { 0 } else { 1 + rng.below(most) };
    let action = match rng.below(15) {
        0 => Action::Make { units: size(rng, 3 * UNIT) },
        1 => Action::Unmake { units: size(rng, h.long.min(h.short)) },
        2 | 3 => Action::BuyLong { units: size(rng, (w.market.pool_long / 8).max(1)), max_cost: u64::MAX },
        4 | 5 => Action::SellLong { units: size(rng, h.long), min_proceeds: 0 },
        6 => Action::BuyShort { units: size(rng, (w.market.pool_long / 8).max(1)), max_cost: u64::MAX },
        7 => Action::SellShort { units: size(rng, h.short), min_proceeds: 0 },
        8 | 9 => Action::Fund { amount: size(rng, funds / 3), min_shares: 0 },
        10 => Action::Withdraw { shares: size(rng, h.shares) },
        11 => Action::Subsidize { amount: size(rng, funds / 10) },
        12 => Action::Roll { account: accounts[rng.below(accounts.len() as u64) as usize] },
        13 => Action::Start,
        _ => Action::Settle,
    };
    Step { blocks, index, who, action }
}
