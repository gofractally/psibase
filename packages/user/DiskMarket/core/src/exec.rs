//! The market's actions, written once against what stands for the chain
//! ([`Chain`]): the service's tables and the token ledger on chain, a few
//! maps in the tests ([`crate::model::World`]).

use crate::cost::kind;
use crate::*;

pub type Account = u64;

pub const NOT_FEE_RECEIVER: &str = "only the account that receives the network's fees funds the pool this way";
pub const ROLL_FIRST: &str = "the account has more settlements to go through than one action does: send `roll` for it first";
pub const FEWER_SHARES: &str = "it gives fewer shares than the least you allowed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Make { units: u64 },
    Unmake { units: u64 },
    BuyLong { units: u64, max_cost: u64 },
    SellLong { units: u64, min_proceeds: u64 },
    BuyShort { units: u64, max_cost: u64 },
    SellShort { units: u64, min_proceeds: u64 },
    Fund { amount: u64, min_shares: u64 },
    Withdraw { shares: u64 },
    Subsidize { amount: u64 },
    Settle,
    Roll { account: Account },
    /// Starts the first period if the market has none yet.
    Start,
}

impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Action::Make { .. } => "make",
            Action::Unmake { .. } => "unmake",
            Action::BuyLong { .. } => "buy_long",
            Action::SellLong { .. } => "sell_long",
            Action::BuyShort { .. } => "buy_short",
            Action::SellShort { .. } => "sell_short",
            Action::Fund { .. } => "fund",
            Action::Withdraw { .. } => "withdraw",
            Action::Subsidize { .. } => "subsidize",
            Action::Settle => "settle",
            Action::Roll { .. } => "roll",
            Action::Start => "start",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// The tokens taken or paid, or the shares given.
    Amount(u64),
    Withdrawn(Withdrawn),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A change to an account's holdings (`cost::kind`). `long`, `short`
    /// and `shares` are the account's after it, `price` the pool's
    /// price of LONG after it (the index where the pool does not trade).
    Moved { account: Account, kind: u8, units: u64, tokens: u64, fee: u64, price: u64, long: u64, short: u64, shares: u64, period: u32 },
    /// The market after an action that changed the pool.
    Marked { period: u32, index: u64, k: u64, price: u64, market: Market },
    /// A period ended.
    Settled { settlement: Settlement, settled: Settled, market: Market },
}

/// What stands for the chain.
pub trait Chain {
    fn rules(&self) -> Rules;
    fn period(&self) -> Period;
    fn put_period(&mut self, period: &Period);
    fn market(&self) -> Market;
    fn put_market(&mut self, market: &Market);
    /// An account's holding; one that holds nothing is the default.
    fn holding(&self, account: Account) -> Holding;
    /// Stores it, or removes it when it holds nothing.
    fn put_holding(&mut self, account: Account, holding: &Holding);
    fn settlement(&self, period: u32) -> Option<Settlement>;
    fn put_settlement(&mut self, settlement: &Settlement);
    /// The index of the price of disk now, per MB.
    fn index(&mut self) -> u64;
    /// The block being made and its time in seconds.
    fn block(&mut self) -> (u32, u32);
    /// The account the network's fees are collected for.
    fn fee_receiver(&mut self) -> Option<Account>;
    /// Before the first period: what the binding sets up once.
    fn start(&mut self) -> Result<()>;
    /// Takes tokens from the account's funds into what the market holds.
    fn take(&mut self, account: Account, tokens: u64) -> Result<()>;
    /// Pays tokens out of what the market holds into the account's funds.
    fn pay(&mut self, account: Account, tokens: u64) -> Result<()>;
    fn emit(&mut self, event: Event);
}

/// Brings a holding through the settlements it has not been through,
/// paying what they paid. `strict`: fails where more are left than one
/// action goes through; otherwise stops there.
fn roll_through(c: &mut impl Chain, m: &mut Market, h: &mut Holding, account: Account, period: &Period, strict: bool) -> Result<bool> {
    let mut rolled = false;
    let mut steps = 0;
    while h.period < period.number {
        if h.long == 0 && h.short == 0 {
            h.period = period.number;
            break;
        }
        if steps == ROLL_STEPS {
            if strict {
                return Err(ROLL_FIRST);
            }
            break;
        }
        let s = c.settlement(h.period).ok_or("a settlement's record is missing")?;
        let r = roll(m, h, &s)?;
        let terms = Terms::of(&s);
        c.pay(account, r.long_paid + r.short_paid)?;
        for (kind, before, paid) in [(kind::SETTLED_LONG, r.long_before, r.long_paid), (kind::SETTLED_SHORT, r.short_before, r.short_paid)] {
            if before > 0 {
                c.emit(Event::Moved { account, kind, units: before, tokens: paid, fee: 0, price: terms.long_mark, long: h.long, short: h.short, shares: h.shares, period: s.period });
            }
        }
        rolled = true;
        steps += 1;
    }
    Ok(rolled)
}

/// One action of `sender`'s. An error leaves nothing changed on chain
/// (the transaction fails); the model restores itself.
pub fn execute(c: &mut impl Chain, sender: Account, action: &Action) -> Result<Outcome> {
    let rules = c.rules();
    let (block, time) = c.block();
    let index = c.index();
    let mut period = c.period();
    if *action == Action::Start && period.number != 0 {
        return Ok(Outcome::Nothing);
    }
    if period.number == 0 {
        c.start()?;
        period = Period { number: 1, start_block: block, end_block: block.saturating_add(rules.period_blocks - 1), k: rules.cap(index), index_start: index };
        c.put_period(&period);
    }
    let mut m = c.market();
    let before = m;
    let mut marked = false;
    if block > period.end_block {
        let (settlement, settled) = settle(&mut m, &mut period, &rules, index, block, time)?;
        c.put_settlement(&settlement);
        c.put_period(&period);
        c.emit(Event::Settled { settlement, settled, market: m });
        marked = true;
    } else if *action == Action::Settle {
        return Err(NOT_OVER);
    }
    let k = period.k;

    let outcome = match *action {
        Action::Settle | Action::Start => Outcome::Nothing,
        Action::Roll { account } => {
            let mut h = c.holding(account);
            if roll_through(c, &mut m, &mut h, account, &period, false)? {
                c.put_holding(account, &h);
            }
            Outcome::Nothing
        }
        _ => {
            let mut h = c.holding(sender);
            roll_through(c, &mut m, &mut h, sender, &period, true)?;
            h.period = period.number;
            let moved = |kind: u8, units: u64, tokens: u64, fee: u64, m: &Market, h: &Holding| Event::Moved {
                account: sender,
                kind,
                units,
                tokens,
                fee,
                price: m.price_or(index, k),
                long: h.long,
                short: h.short,
                shares: h.shares,
                period: period.number,
            };
            let mut events = Vec::new();
            let outcome = match *action {
                Action::Make { units } => {
                    let t = make(&mut m, &mut h, k, &rules, units)?;
                    c.take(sender, t.tokens)?;
                    events.push(moved(kind::MAKE, units, t.tokens, t.pair_fee, &m, &h));
                    Outcome::Amount(t.tokens)
                }
                Action::Unmake { units } => {
                    let t = unmake(&mut m, &mut h, k, &rules, units)?;
                    c.pay(sender, t.tokens)?;
                    events.push(moved(kind::UNMAKE, units, t.tokens, t.pair_fee, &m, &h));
                    Outcome::Amount(t.tokens)
                }
                Action::BuyLong { units, max_cost } | Action::BuyShort { units, max_cost } => {
                    let long = matches!(action, Action::BuyLong { .. });
                    let t = if long { buy_long(&mut m, &mut h, &rules, units)? } else { buy_short(&mut m, &mut h, k, &rules, units)? };
                    if t.tokens > max_cost {
                        return Err(COSTS_MORE);
                    }
                    c.take(sender, t.tokens)?;
                    events.push(moved(if long { kind::BUY_LONG } else { kind::BUY_SHORT }, units, t.tokens, t.fee + t.pair_fee, &m, &h));
                    marked = true;
                    Outcome::Amount(t.tokens)
                }
                Action::SellLong { units, min_proceeds } | Action::SellShort { units, min_proceeds } => {
                    let long = matches!(action, Action::SellLong { .. });
                    let t = if long { sell_long(&mut m, &mut h, &rules, units)? } else { sell_short(&mut m, &mut h, k, &rules, units)? };
                    if t.tokens < min_proceeds {
                        return Err(PAYS_LESS);
                    }
                    c.pay(sender, t.tokens)?;
                    events.push(moved(if long { kind::SELL_LONG } else { kind::SELL_SHORT }, units, t.tokens, t.fee + t.pair_fee, &m, &h));
                    marked = true;
                    Outcome::Amount(t.tokens)
                }
                Action::Fund { amount, min_shares } => {
                    let f = fund(&mut m, k, index, amount)?;
                    if f.shares < min_shares {
                        return Err(FEWER_SHARES);
                    }
                    h.shares = h.shares.checked_add(f.shares).ok_or(TOO_LARGE)?;
                    c.take(sender, amount)?;
                    events.push(moved(kind::FUND, f.shares, amount, 0, &m, &h));
                    marked = true;
                    Outcome::Amount(f.shares)
                }
                Action::Subsidize { amount } => {
                    if c.fee_receiver() != Some(sender) {
                        return Err(NOT_FEE_RECEIVER);
                    }
                    let f = fund(&mut m, k, index, amount)?;
                    m.subsidy_shares = m.subsidy_shares.checked_add(f.shares).ok_or(TOO_LARGE)?;
                    c.take(sender, amount)?;
                    events.push(moved(kind::SUBSIDY, f.shares, amount, 0, &m, &h));
                    marked = true;
                    Outcome::Amount(f.shares)
                }
                Action::Withdraw { shares } => {
                    if h.shares < shares {
                        return Err(NOT_HELD_SHARES);
                    }
                    let w = withdraw(&mut m, k, shares)?;
                    h.shares -= shares;
                    h.long = h.long.checked_add(w.long).ok_or(TOO_LARGE)?;
                    h.short = h.short.checked_add(w.short).ok_or(TOO_LARGE)?;
                    c.pay(sender, w.tokens)?;
                    let price = m.price_or(index, k).min(k);
                    events.push(moved(kind::WITHDRAW, shares, w.tokens, 0, &m, &h));
                    if w.long > 0 {
                        events.push(moved(kind::LONG_IN_KIND, w.long, worth(w.long, price), 0, &m, &h));
                    }
                    if w.short > 0 {
                        events.push(moved(kind::SHORT_IN_KIND, w.short, worth(w.short, k - price), 0, &m, &h));
                    }
                    marked = true;
                    Outcome::Withdrawn(w)
                }
                Action::Settle | Action::Roll { .. } | Action::Start => unreachable!(),
            };
            for e in events {
                c.emit(e);
            }
            c.put_holding(sender, &h);
            outcome
        }
    };
    if m != before {
        c.put_market(&m);
    }
    if marked {
        c.emit(Event::Marked { period: period.number, index, k, price: m.price_or(index, k), market: m });
    }
    Ok(outcome)
}
