//! Actual-chain tests: token-ledger integration, actor isolation and independent
//! custody/share/credit accounting. These are not just arithmetic-model tests.
//!
//! Funds are `tokens` funds. A user's trading balance is the address
//! `{exchange, <user>, 16}` (`held`); what a book has committed is
//! `{exchange, exchange, 17, <market>}` (`native_market_balance`), both read
//! with the ledger's own `getEscrow`.
use crate::{
    custody::{book_of, funds_of, FIRM_SETTINGS, FUNDS_TERMS},
    math::Q,
    tables::tables::*,
    Wrapper,
};
use psibase::services::tokens::{
    Address, Kind, Terms, TokenSettings, TransferFlags, Wrapper as Tokens,
};
use psibase::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

struct Fixture {
    market: u64,
    base: u32,
    quote: u32,
}
/// A new token of the issuer's, all of it minted to the issuer.
/// `unrecallable` gives up the issuer's right to take from any address;
/// `immutable` makes the token FIRM: the issuer also gives up freezing and
/// cancelling (a token made by `create` may proxy nothing), so nobody but
/// the parties of an address can ever change what is at it.
fn issue_token(
    chain: &Chain,
    supply: u64,
    unrecallable: bool,
    immutable: bool,
) -> Result<u32, Error> {
    let issuer = account!("issuer");
    let t = Tokens::push_from(chain, issuer);
    let id = t.create(4.try_into().unwrap(), supply.into()).get()?;
    t.mint(id, supply.into(), "".into()).get()?;
    if unrecallable || immutable {
        t.setTokenConf(id, TokenSettings::UNRECALLABLE).get()?;
    }
    if immutable {
        t.setTokenConf(id, TokenSettings::UNFREEZABLE).get()?;
        t.setTokenConf(id, TokenSettings::UNCANCELLABLE).get()?;
        assert_eq!(
            t.getToken(id).get()?.unwrap().flags & FIRM_SETTINGS,
            FIRM_SETTINGS
        );
    }
    Ok(id)
}
/// The issuer pays `n` of a token into `user`'s own balance: the user
/// accepts the token (its issuer's terms) and lets deposits land.
fn pay(chain: &Chain, user: AccountNumber, token: u32, n: u64) -> Result<(), Error> {
    let issuer = account!("issuer");
    Tokens::push_from(chain, user).accept(token).get()?;
    Tokens::push_from(chain, user).setState(token, 1).get()?;
    Tokens::push_from(chain, issuer)
        .transfer(
            token,
            Address::own(issuer),
            Address::own(user),
            n.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .map(|_| ())
}
/// A deposit: the ONE transfer of the user's from its own balance into its
/// trading balance, stating the terms the exchange offers (what a wallet
/// showed the user is what the ledger enforces).
fn deposit(chain: &Chain, user: AccountNumber, token: u32, n: u64) -> Result<(), Error> {
    Tokens::push_from(chain, user)
        .transfer(
            token,
            Address::own(user),
            funds_of(user),
            n.into(),
            "deposit".into(),
            vec![],
            TransferFlags::NONE,
            FUNDS_TERMS,
        )
        .get()
        .map(|_| ())
}
/// Gives `user` `n` of a token in its trading balance: the exchange comes
/// to hold the token (`offer`), the issuer pays the user's wallet, and the
/// user deposits it.
fn fund(chain: &Chain, user: AccountNumber, token: u32, n: u64) -> Result<(), Error> {
    Wrapper::push_from(chain, user).offer(token).get()?;
    pay(chain, user, token, n)?;
    deposit(chain, user, token, n)
}
/// Takes `n` out of the user's trading balance, back to its wallet: the
/// user's own transfer.
fn withdraw(chain: &Chain, user: AccountNumber, token: u32, n: u64) -> Result<(), Error> {
    Tokens::push_from(chain, user)
        .transfer(
            token,
            funds_of(user),
            Address::own(user),
            n.into(),
            "withdraw".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .map(|_| ())
}
/// The issuer takes `n` of its token out of an address by its right (what
/// was `recall`): an ordinary transfer to the token's retired address.
fn recall(chain: &Chain, token: u32, from: Address, n: u64) -> Result<(), Error> {
    let issuer = account!("issuer");
    let retired = Address::held(issuer, issuer, Kind::RETIRED);
    Tokens::push_from(chain, issuer)
        .transfer(
            token,
            from,
            retired,
            n.into(),
            "issuer recall".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .map(|_| ())
}
/// What a book owes `user` in a token and did not pay (OwedTable): (kept
/// to be paid, written down).
fn owed(chain: &Chain, user: AccountNumber, market: u64, token: u32) -> (u64, u64) {
    chain
        .open::<_, OwedTable>()
        .get_index_pk()
        .get(&(user, market, token))
        .map_or((0, 0), |o| (o.amount, o.short))
}
/// The user's trading balance, as the ledger tells the user.
fn held(chain: &Chain, user: AccountNumber, token: u32) -> u64 {
    Tokens::push_from(chain, user)
        .getEscrow(token, funds_of(user))
        .get()
        .unwrap()
        .amount
        .value
}
fn setup(chain: &Chain, immutable: bool) -> Result<Fixture, Error> {
    setup_tokens(chain, immutable, true)
}
fn setup_tokens(chain: &Chain, immutable: bool, unrecallable: bool) -> Result<Fixture, Error> {
    let users = [
        account!("lp"),
        account!("alice"),
        account!("bob"),
        account!("lender"),
        account!("trader"),
    ];
    chain.new_account(account!("issuer"))?;
    for user in users {
        chain.new_account(user)?;
    }
    let base = issue_token(chain, 10_000_000_000, unrecallable, immutable)?;
    let quote = issue_token(chain, 10_000_000_000, unrecallable, immutable)?;
    for user in users {
        for (id, n) in [(base, 10_000_000_u64), (quote, 1_000_000_000_u64)] {
            fund(chain, user, id, n)?;
        }
    }
    let market = Wrapper::push_from(chain, account!("lp"))
        .create(base, quote, 1_000_000, 100_000_000, 100, 100)
        .get()?;
    audit(chain);
    Ok(Fixture {
        market,
        base,
        quote,
    })
}
fn state(chain: &Chain) -> Value {
    json!({
        "config":chain.open::<_,ConfigTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "market":chain.open::<_,MarketTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "pool":chain.open::<_,PoolTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "book":chain.open::<_,BookTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "maker":chain.open::<_,MakerTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "loan":chain.open::<_,LoanTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "loanbook":chain.open::<_,LoanBookTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "borrower":chain.open::<_,BorrowerTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "lender":chain.open::<_,LenderTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "lp":chain.open::<_,LiquidityTable>().get_index_pk().iter().collect::<Vec<_>>(),
        // The token ledger's own rows, compared whole, before against after:
        // a refused action must leave all of them as they were. Nothing here
        // may ever DECODE them or depend on what a row means: their layout
        // is the token service's alone, and what an escrow holds is asked
        // with its declared `getEscrow`.
        "ledger_settings":chain.open::<_,tokens::tables::tables::SettingsTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "ledger_tokens":chain.open::<_,tokens::tables::tables::TokenTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "ledger_totals":chain.open::<_,tokens::tables::tables::TotalsTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "ledger_addresses":chain.open::<_,tokens::tables::tables::AddressTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "ledger_offers":chain.open::<_,tokens::tables::tables::OfferTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "ledger_holders":chain.open::<_,tokens::tables::tables::HolderTable>().get_index_pk().iter().collect::<Vec<_>>(),
        "escrow":chain.open::<_,EscrowTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"offered":chain.open::<_,OfferedTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"owed":chain.open::<_,OwedTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"stop_pool":chain.open::<_,StopPoolTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"stop_book":chain.open::<_,StopBookTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"stop_position":chain.open::<_,StopPositionTable>().get_index_pk().iter().collect::<Vec<_>>()
        ,"stop_batch":chain.open::<_,StopBatchTable>().get_index_pk().iter().collect::<Vec<_>>()
    })
}
macro_rules! rejects {
    ($chain:expr,$action:expr) => {{
        let before = state(&$chain);
        let result = $action;
        assert!(result.trace.error.is_some(), "unexpected success");
        assert_eq!(
            state(&$chain),
            before,
            "rejected action mutated accounting/native state"
        );
        audit(&$chain);
    }};
}
/// What the ledger holds as a book's committed funds in a token, as the
/// ledger tells the escrow's trustee (the exchange).
fn native_market_balance(chain: &Chain, market: u64, token: u32) -> u64 {
    Tokens::push_from(chain, crate::SERVICE)
        .getEscrow(token, book_of(market))
        .get()
        .unwrap()
        .amount
        .value
}
fn audit(chain: &Chain) {
    audit_with_deficits(chain, &[]);
}
fn audit_with_deficits(chain: &Chain, deficits: &[(u64, u32, u64)]) {
    let markets: Vec<_> = chain
        .open::<_, MarketTable>()
        .get_index_pk()
        .iter()
        .collect();
    let mut cash: BTreeMap<(u64, u32), u128> = BTreeMap::new();
    let mut units: BTreeMap<u64, u128> = BTreeMap::new();
    let mut maker_shares: BTreeMap<u64, u128> = BTreeMap::new();
    let mut maker_claims: BTreeMap<u64, u128> = BTreeMap::new();
    let mut stop_shares: BTreeMap<u64, u128> = BTreeMap::new();
    let mut batch_shares: BTreeMap<u64, u128> = BTreeMap::new();
    let mut batch_refunds: BTreeMap<u64, u128> = BTreeMap::new();
    let mut batch_outputs: BTreeMap<u64, u128> = BTreeMap::new();
    let mut armed_prices: BTreeMap<u64, usize> = BTreeMap::new();
    // Preload independent totals once. Re-reading every global table for each
    // market made the test auditor quadratic and obscured request CPU timings
    // in fixtures with more than 1,000 markets. The assertions are unchanged.
    let mut book_counts: BTreeMap<u64, usize> = BTreeMap::new();
    let mut lp_totals: BTreeMap<u64, u128> = BTreeMap::new();
    let mut lender_totals: BTreeMap<(u64, bool), u128> = BTreeMap::new();
    let mut market_loans: BTreeMap<u64, Vec<Loan>> = BTreeMap::new();
    let mut market_pools: BTreeMap<u64, Vec<Pool>> = BTreeMap::new();
    for row in chain.open::<_, BookTable>().get_index_pk().iter() {
        *book_counts.entry(row.market).or_default() += 1;
    }
    for row in chain.open::<_, LiquidityTable>().get_index_pk().iter() {
        *lp_totals.entry(row.market).or_default() += row.shares as u128;
    }
    for row in chain.open::<_, LenderTable>().get_index_pk().iter() {
        *lender_totals.entry((row.market, row.base)).or_default() += row.shares as u128;
    }
    for row in chain.open::<_, LoanTable>().get_index_pk().iter() {
        market_loans.entry(row.market).or_default().push(row);
    }
    for row in chain.open::<_, PoolTable>().get_index_pk().iter() {
        market_pools.entry(row.market).or_default().push(row);
    }
    for row in chain.open::<_, StopBookTable>().get_index_pk().iter() {
        let g = chain
            .open::<_, StopPoolTable>()
            .get_index_pk()
            .get(&row.generation)
            .unwrap();
        assert!(g.batch.is_none() && g.input > 0);
        assert_eq!((row.market, row.sell_base), (g.market, g.sell_base));
        assert_eq!(
            row.priority,
            if g.sell_base {
                crate::math::MAX_PRICE - g.trigger
            } else {
                g.trigger
            }
        );
        *armed_prices.entry(g.market).or_default() += 1;
    }
    for p in chain.open::<_, StopPositionTable>().get_index_pk().iter() {
        let g = chain
            .open::<_, StopPoolTable>()
            .get_index_pk()
            .get(&p.generation)
            .unwrap();
        assert!(p.shares > 0);
        *stop_shares.entry(g.id).or_default() += p.shares as u128;
        if let Some(id) = g.batch {
            let b = chain
                .open::<_, StopBatchTable>()
                .get_index_pk()
                .get(&id)
                .unwrap();
            assert!(b.input_total > 0 && b.market == g.market && b.sell_base == g.sell_base);
            *batch_refunds.entry(id).or_default() +=
                p.shares as u128 * b.refund_total as u128 / b.input_total as u128;
            *batch_outputs.entry(id).or_default() +=
                p.shares as u128 * b.output_total as u128 / b.input_total as u128;
        }
    }
    for g in chain.open::<_, StopPoolTable>().get_index_pk().iter() {
        assert_eq!(
            stop_shares.get(&g.id).copied().unwrap_or(0),
            g.shares as u128
        );
        if let Some(id) = g.batch {
            assert_eq!(g.input, 0);
            *batch_shares.entry(id).or_default() += g.shares as u128;
        } else {
            assert_eq!(g.input, g.shares);
            let row = chain.open::<_, StopBookTable>().get_index_pk().get(&(
                g.market,
                g.sell_base,
                if g.sell_base {
                    crate::math::MAX_PRICE - g.trigger
                } else {
                    g.trigger
                },
            ));
            if g.input > 0 {
                assert_eq!(
                    row.unwrap().generation,
                    g.id,
                    "armed input must remain discoverable"
                );
            } else {
                assert!(row.map(|r| r.generation != g.id).unwrap_or(true));
            }
            *cash
                .entry((
                    g.market,
                    if g.sell_base {
                        chain
                            .open::<_, MarketTable>()
                            .get_index_pk()
                            .get(&g.market)
                            .unwrap()
                            .base
                    } else {
                        chain
                            .open::<_, MarketTable>()
                            .get_index_pk()
                            .get(&g.market)
                            .unwrap()
                            .quote
                    },
                ))
                .or_default() += g.input as u128;
        }
    }
    for b in chain.open::<_, StopBatchTable>().get_index_pk().iter() {
        assert_eq!(
            b.input_used as u128 + b.refund_total as u128,
            b.input_total as u128
        );
        assert_eq!(
            batch_shares.get(&b.id).copied().unwrap_or(0),
            b.shares_remaining as u128
        );
        assert!(batch_refunds.get(&b.id).copied().unwrap_or(0) <= b.refund_remaining as u128);
        assert!(batch_outputs.get(&b.id).copied().unwrap_or(0) <= b.output_remaining as u128);
        assert!(b.refund_remaining <= b.refund_total && b.output_remaining <= b.output_total);
        let m = chain
            .open::<_, MarketTable>()
            .get_index_pk()
            .get(&b.market)
            .unwrap();
        *cash
            .entry((b.market, if b.sell_base { m.base } else { m.quote }))
            .or_default() += b.refund_remaining as u128;
        *cash
            .entry((b.market, if b.sell_base { m.quote } else { m.base }))
            .or_default() += b.output_remaining as u128;
    }
    for p in chain.open::<_, MakerTable>().get_index_pk().iter() {
        let g = chain
            .open::<_, PoolTable>()
            .get_index_pk()
            .get(&p.generation)
            .unwrap();
        let earned = p.shares as u128 * g.index.get() - p.debt.get();
        *maker_shares.entry(g.id).or_default() += p.shares as u128;
        *maker_claims.entry(g.id).or_default() += earned;
    }
    for p in chain.open::<_, BorrowerTable>().get_index_pk().iter() {
        *units.entry(p.generation).or_default() += p.units as u128;
    }
    for m in &markets {
        let armed = armed_prices.get(&m.id).copied().unwrap_or(0);
        assert!(armed <= 64);
        if armed > 0 {
            assert!(book_counts.get(&m.id).copied().unwrap_or(0) <= 128);
        }
        assert!(m.x as u128 * m.y as u128 >= m.k.get());
        *cash.entry((m.id, m.base)).or_default() += m.x as u128 + m.vault_base as u128;
        *cash.entry((m.id, m.quote)).or_default() += m.y as u128 + m.vault_quote as u128;
        let lp = lp_totals.get(&m.id).copied().unwrap_or(0);
        assert_eq!(lp, m.lp_supply as u128);
        for base in [true, false] {
            let shares = lender_totals.get(&(m.id, base)).copied().unwrap_or(0);
            assert_eq!(
                shares,
                if base {
                    m.lending_base
                } else {
                    m.lending_quote
                } as u128
            );
        }
        let mut debt_base = 0_u128;
        let mut debt_quote = 0_u128;
        for g in market_loans.get(&m.id).into_iter().flatten() {
            assert_eq!(
                units.get(&g.generation).copied().unwrap_or(0),
                g.units as u128
            );
            if g.active {
                let collateral = g.units as u128 * g.collateral_unit as u128;
                let debt = g.units as u128 * g.face_unit as u128;
                *cash
                    .entry((m.id, if g.long { m.base } else { m.quote }))
                    .or_default() += collateral;
                if g.long {
                    debt_quote += debt
                } else {
                    debt_base += debt
                }
            } else {
                *cash
                    .entry((m.id, if g.long { m.quote } else { m.base }))
                    .or_default() += g.surplus as u128;
            }
        }
        assert_eq!(debt_base, m.debt_base as u128);
        assert_eq!(debt_quote, m.debt_quote as u128);
        for long in [true, false] {
            let mut start = if long { m.x as u128 } else { m.y as u128 };
            for row in chain
                .open::<_, LoanBookTable>()
                .get_index_pk()
                .range((m.id, long, 0)..=(m.id, long, u64::MAX))
            {
                let g = chain
                    .open::<_, LoanTable>()
                    .get_index_pk()
                    .get(&row.generation)
                    .unwrap();
                assert!(g.active && g.long == long && g.market == m.id);
                // Independent sqrt via binary predicate, not the service's sqrt.
                let target = if long {
                    m.k.get() * m.base_lot as u128 / (g.price as u128 * m.quote_tick as u128)
                } else {
                    m.k.get() * g.price as u128 * m.quote_tick as u128 / m.base_lot as u128
                };
                let (mut lo, mut hi) = (0_u128, crate::math::MAX as u128 + 1);
                while lo + 1 < hi {
                    let mid = (lo + hi) / 2;
                    if mid * mid <= target {
                        lo = mid
                    } else {
                        hi = mid
                    }
                }
                start = start.max(lo);
                let c = g.units as u128 * g.collateral_unit as u128;
                let d = g.units as u128 * g.face_unit as u128;
                assert!(
                    d * start * (start + c) <= m.k.get() * c,
                    "joint schedule undercovered"
                );
                start += c;
            }
        }
        for p in market_pools.get(&m.id).into_iter().flatten() {
            assert_eq!(
                maker_shares.get(&p.id).copied().unwrap_or(0),
                p.shares as u128
            );
            assert_eq!(
                Q * p.incoming as u128,
                maker_claims.get(&p.id).copied().unwrap_or(0) + p.dust.get()
            );
            *cash
                .entry((m.id, if p.bid { m.quote } else { m.base }))
                .or_default() += p.outgoing as u128;
            *cash
                .entry((m.id, if p.bid { m.base } else { m.quote }))
                .or_default() += p.incoming as u128;
        }
    }
    // What a book owes in a token it could not pay stays in the book.
    let mut written_down: BTreeMap<(u64, u32), u64> = BTreeMap::new();
    for o in chain.open::<_, OwedTable>().get_index_pk().iter() {
        assert!(o.amount > 0 || o.short > 0);
        *cash.entry((o.market, o.token)).or_default() += o.amount as u128 + o.short as u128;
        *written_down.entry((o.market, o.token)).or_default() += o.short;
    }
    // What is written down for a book's token is the sum of its claims.
    for e in chain.open::<_, EscrowTable>().get_index_pk().iter() {
        assert_eq!(
            e.short,
            written_down.get(&(e.market, e.token)).copied().unwrap_or(0),
            "written down in market {} token {}",
            e.market,
            e.token
        );
    }
    let mut own: BTreeMap<u32, u64> = BTreeMap::new();
    for ((market, token), expected) in cash {
        let actual = native_market_balance(chain, market, token);
        let cached = chain
            .open::<_, EscrowTable>()
            .get_index_pk()
            .get(&(market, token))
            .map(|e| e.balance)
            .unwrap_or(0);
        assert_eq!(
            cached as u128, expected,
            "cached escrow must equal independent financial liabilities"
        );
        let deficit = deficits
            .iter()
            .find(|(m, t, _)| (*m, *t) == (market, token))
            .map(|(_, _, n)| *n)
            .unwrap_or(0);
        assert_eq!(
            actual as u128 + deficit as u128,
            expected,
            "isolated native escrow mismatch market {market} token {token}"
        );
        // What the exchange could spend as its own: nothing ever is.
        let primary = *own.entry(token).or_insert_with(|| {
            Tokens::push_from(chain, crate::SERVICE)
                .getBalance(token, crate::SERVICE)
                .get()
                .unwrap()
                .value
        });
        assert_eq!(
            primary, 0,
            "committed assets must never be in the exchange's own balance"
        );
    }
}

#[psibase::test_case(packages("Exchange"))]
fn native_custody_revoke_and_actor_isolation(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let alice = account!("alice");
    let bob = account!("bob");
    let before = native_market_balance(&chain, f.market, f.quote);
    // Alice takes her quote out of her trading balance: the exchange can
    // no longer commit it, and nobody else's funds stand in for hers.
    withdraw(&chain, alice, f.quote, 1_000_000_000)?;
    rejects!(
        chain,
        Wrapper::push_from(&chain, alice).limit(f.market, true, 90, 90_000)
    );
    assert_eq!(native_market_balance(&chain, f.market, f.quote), before);
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 900_000)
        .get()?;
    rejects!(
        chain,
        Wrapper::push_from(&chain, alice).cancel(f.market, true, 90)
    );
    rejects!(chain, Wrapper::push_from(&chain, alice).remliq(f.market, 1));
    Wrapper::push_from(&chain, bob)
        .cancel(f.market, true, 90)
        .get()?;
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn hybrid_rounding_topups_and_native_rollback(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let a = Wrapper::push_from(&chain, account!("alice"));
    let b = Wrapper::push_from(&chain, account!("bob"));
    let t = Wrapper::push_from(&chain, account!("trader"));
    a.limit(f.market, true, 90, 900_007).get()?;
    b.limit(f.market, true, 90, 900_007).get()?;
    a.limit(f.market, true, 90, 123_457).get()?;
    let own: Vec<_> = chain
        .open::<_, MakerTable>()
        .get_index_pk()
        .iter()
        .filter(|p| p.owner == account!("alice"))
        .collect();
    assert_eq!(own.len(), 1);
    rejects!(chain, t.trade(f.market, true, 200_000, 1_000_000_000, 64));
    t.trade(f.market, true, 60_000, 0, 64).get()?;
    audit(&chain);
    b.limit(f.market, true, 90, 100_003).get()?;
    audit(&chain);
    t.trade(f.market, true, 200_000, 0, 64).get()?;
    audit(&chain);
    a.settle(f.market, true, 90).get()?;
    a.cancel(f.market, true, 90).get()?;
    b.cancel(f.market, true, 90).get()?;
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn pooled_liquidation_preserves_borrower_rows(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let lend = Wrapper::push_from(&chain, account!("lender"));
    lend.lend(f.market, false, 100_000_000).get()?;
    for user in [account!("alice"), account!("bob")] {
        let a = Wrapper::push_from(&chain, user);
        a.borrow(f.market, true, 80, 100).get()?;
        a.borrow(f.market, true, 80, 7).get()?;
    }
    audit(&chain);
    let before = serde_json::to_value(
        chain
            .open::<_, BorrowerTable>()
            .get_index_pk()
            .iter()
            .collect::<Vec<_>>(),
    )
    .unwrap();
    Wrapper::push_from(&chain, account!("trader"))
        .trade(f.market, true, 500_000, 0, 64)
        .get()?;
    audit(&chain);
    assert_eq!(
        serde_json::to_value(
            chain
                .open::<_, BorrowerTable>()
                .get_index_pk()
                .iter()
                .collect::<Vec<_>>()
        )
        .unwrap(),
        before
    );
    let g = chain
        .open::<_, LoanTable>()
        .get_index_pk()
        .iter()
        .next()
        .unwrap();
    assert!(!g.active);
    assert_eq!(g.original_units, 214);
    assert_eq!(
        chain
            .open::<_, MarketTable>()
            .get_index_pk()
            .get(&f.market)
            .unwrap()
            .debt_quote,
        0
    );
    // Renewal changes only the empty active credit epoch, not old funded claims.
    Wrapper::push_from(&chain, account!("trader"))
        .renew(f.market)
        .get()?;
    audit(&chain);
    for user in [account!("alice"), account!("bob")] {
        Wrapper::push_from(&chain, user)
            .claim(f.market, true, 80)
            .get()?;
        audit(&chain);
    }
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn unsafe_liquidity_and_lender_withdrawals_rejected(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let lp = Wrapper::push_from(&chain, account!("lp"));
    let lender = Wrapper::push_from(&chain, account!("lender"));
    let a = Wrapper::push_from(&chain, account!("alice"));
    let lend_shares = lender.lend(f.market, false, 100_000_000).get()?;
    a.borrow(f.market, true, 80, 5000).get()?;
    audit(&chain);
    rejects!(chain, a.renew(f.market));
    let supply = chain
        .open::<_, MarketTable>()
        .get_index_pk()
        .get(&f.market)
        .unwrap()
        .lp_supply;
    rejects!(chain, lp.remliq(f.market, supply * 9 / 10));
    rejects!(chain, lender.unlend(f.market, false, lend_shares));
    a.repay(f.market, true, 80, 5000).get()?;
    audit(&chain);
    a.renew(f.market).get()?;
    lp.remliq(f.market, supply * 9 / 10).get()?;
    lender.unlend(f.market, false, lend_shares).get()?;
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn cascade_checkpoints_and_both_directions(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let lender = Wrapper::push_from(&chain, account!("lender"));
    lender.lend(f.market, false, 100_000_000).get()?;
    lender.lend(f.market, true, 5_000_000).get()?;
    let a = Wrapper::push_from(&chain, account!("alice"));
    for p in [90, 89, 88, 87] {
        a.borrow(f.market, true, p, 300).get()?;
    }
    for p in [110, 111, 112, 113] {
        a.borrow(f.market, false, p, 300).get()?;
    }
    let trader = Wrapper::push_from(&chain, account!("trader"));
    let result = trader.trade(f.market, true, 60_000, 0, 1).get()?;
    assert_eq!(result.2, 1);
    audit(&chain);
    assert_eq!(trader.liquidate(f.market, 1).get()?, 1);
    audit(&chain);
    trader.liquidate(f.market, 16).get()?;
    audit(&chain);
    trader.trade(f.market, false, 100_000_000, 0, 64).get()?;
    audit(&chain);
    assert_eq!(
        chain
            .open::<_, MarketTable>()
            .get_index_pk()
            .get(&f.market)
            .unwrap()
            .debt_base,
        0
    );
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn proceeds_land_in_the_trading_balance(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let user = account!("alice");
    // Whatever the account says about deposits to its own balance, what
    // the exchange pays lands in what the exchange holds for it.
    Tokens::push_from(&chain, user).setState(f.quote, 2).get()?;
    let (base_before, quote_before) = (held(&chain, user, f.base), held(&chain, user, f.quote));
    let result = Wrapper::push_from(&chain, user)
        .trade(f.market, true, 1000, 0, 16)
        .get()?;
    assert!(result.1 > 0);
    audit(&chain);
    assert_eq!(held(&chain, user, f.base), base_before - result.0);
    assert_eq!(held(&chain, user, f.quote), quote_before + result.1);
    assert_eq!(
        Tokens::push_from(&chain, user)
            .getBalance(f.quote, user)
            .get()?
            .value,
        0,
        "nothing was paid to the account's own balance"
    );
    // What an address holds is told by the ledger to its trustee (and the
    // trustee's own query service, `exchange+1`), to its beneficiary, and
    // to nobody else: another account is refused.
    assert!(Tokens::push_from(&chain, account!("bob"))
        .getEscrow(f.quote, funds_of(user))
        .trace
        .error
        .is_some());
    assert!(Tokens::push_from(&chain, user)
        .getEscrow(f.quote, book_of(f.market))
        .trace
        .error
        .is_some());
    // The proceeds are the user's to withdraw with their own transfer (an
    // account's own act lands in its balance whatever it says of deposits).
    withdraw(&chain, user, f.quote, result.1)?;
    assert_eq!(held(&chain, user, f.quote), quote_before);
    assert_eq!(
        Tokens::push_from(&chain, user)
            .getBalance(f.quote, user)
            .get()?
            .value,
        result.1
    );
    // The ledger's read and the exchange's cached total agree for a book.
    assert_eq!(
        native_market_balance(&chain, f.market, f.quote),
        chain
            .open::<_, EscrowTable>()
            .get_index_pk()
            .get(&(f.market, f.quote))
            .unwrap()
            .balance
    );
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn exactly_funded_marketable_limits_rest_without_second_debit(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let bob = account!("bob");
    let budget = 10_000_000_u64;
    withdraw(&chain, bob, f.quote, 1_000_000_000 - budget)?;
    let primary_quote = |user| held(&chain, user, f.quote);
    let primary_base = |user| held(&chain, user, f.base);
    let base_before = primary_base(bob);
    let before = primary_quote(bob);
    let b = Wrapper::push_from(&chain, bob);
    b.limit(f.market, true, 110, budget).get()?;
    audit(&chain);
    let pos = chain
        .open::<_, MakerTable>()
        .get_index_pk()
        .get(&(bob, f.market, true, 110))
        .unwrap();
    let pool = chain
        .open::<_, PoolTable>()
        .get_index_pk()
        .get(&pos.generation)
        .unwrap();
    assert!(pool.outgoing > 0 && pool.outgoing < budget);
    assert_eq!(before, budget);
    assert_eq!(
        primary_quote(bob),
        0,
        "the budget is committed once: its unspent part funds the passive remainder directly"
    );
    let received = primary_base(bob) - base_before;
    assert!(received > 0);
    let consumed = budget - pool.outgoing;
    assert!(
        received as u128 * 110 >= consumed as u128,
        "buy execution exceeded limit price"
    );
    b.cancel(f.market, true, 110).get()?;
    audit(&chain);
    let alice = account!("alice");
    let before_quote = primary_quote(alice);
    Wrapper::push_from(&chain, alice)
        .limit(f.market, false, 90, 10_000)
        .get()?;
    audit(&chain);
    assert!(
        primary_quote(alice) - before_quote >= 900_000,
        "sell execution fell below limit price"
    );
    Ok(())
}

/// A GraphQL query of the exchange's query service, as `who` (their token).
fn asked(chain: &Chain, who: Option<AccountNumber>, query: &str) -> Value {
    let token = who.map(|who| chain.login(who, crate::SERVICE).expect("a token"));
    chain
        .graphql_auth(crate::SERVICE, query, token.as_deref().unwrap_or(""))
        .expect("a GraphQL reply")
}
fn was_refused(reply: &Value) -> bool {
    reply["errors"].as_array().is_some_and(|e| !e.is_empty())
}
/// A number the query service wrote as a number or as digits.
fn digits(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

#[psibase::test_case(packages("Exchange"))]
fn the_only_read_surface_is_graphql_and_an_accounts_lists_are_its_own(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    // The REST paths the page used before it became a view of the client
    // plugin are gone: none of them answers.
    for path in [
        "/snapshot?owner=alice",
        "/api/state?account=alice",
        "/markets",
        "/api/markets",
        &format!("/market?market={}", f.market),
        &format!("/book?market={}&bid=true", f.market),
        "/positions?kind=orders",
        "/stops",
        "/funding",
        "/asset?token=1",
        &format!("/trades?market={}&limit=1", f.market),
        &format!("/candles?market={}&interval=5&limit=1", f.market),
        "/tokens?after=0&limit=1",
    ] {
        let status = chain.get(crate::SERVICE, path)?.status;
        assert_ne!(status, 200, "{path} still answers");
    }
    // Nobody may call the query service's handler but the node.
    rejects!(
        chain,
        exchange_pkg::r_exchange::Wrapper::push_from(&chain, alice).serveSys(
            HttpRequest {
                method: "GET".into(),
                target: "/graphql".into(),
                ..Default::default()
            },
            None,
            Some(bob)
        )
    );
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 90_000)
        .get()?;
    Wrapper::push_from(&chain, bob)
        .stop(f.market, true, 80, 1_000)
        .get()?;
    // What is public answers a signed-in account; what is an account's own
    // answers that account, and neither another account nor nobody.
    let public = asked(&chain, Some(alice), "{markets(first:10){edges{node{id}}}}");
    assert!(!was_refused(&public), "{public}");
    for list in ["orders", "stops", "loans", "lenders", "liquidity", "claims"] {
        let query = format!("{{{list}(user:\"bob\", first:10){{edges{{cursor}}}}}}");
        let own = asked(&chain, Some(bob), &query);
        assert!(!was_refused(&own), "{list}: {own}");
        assert!(
            was_refused(&asked(&chain, Some(alice), &query)),
            "{list} answered another account"
        );
        assert!(
            was_refused(&asked(&chain, None, &query)),
            "{list} answered nobody"
        );
    }
    let own = asked(&chain, Some(bob), "{orders(user:\"bob\", first:10){edges{node{market bid price}}} stops(user:\"bob\", first:10){edges{node{market sellBase trigger status}}}}");
    assert_eq!(own["data"]["orders"]["edges"].as_array().unwrap().len(), 1);
    assert_eq!(
        digits(&own["data"]["orders"]["edges"][0]["node"]["price"]),
        "90"
    );
    assert_eq!(own["data"]["stops"]["edges"][0]["node"]["status"], "armed");
    audit(&chain);
    Ok(())
}

/// The feed's walk of the event index (`trades::indexed_ids`) at the ends of
/// a market's rows. Three markets with ids one after another are three
/// ranges of the index side by side: a market's feed begins at its own
/// newest row though a later market has newer ones, ends at its own oldest
/// though an earlier market has older ones, and is empty between two
/// markets that have trades. (A row of this index is the market and an
/// 8-byte id: no key of it is the beginning of another.)
#[psibase::test_case(packages("Exchange"))]
fn a_markets_trade_feed_ends_where_its_neighbours_begin(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (lp, trader_account) = (account!("lp"), account!("trader"));
    let mut markets = vec![f.market];
    for _ in 0..2 {
        let base = issue_token(&chain, 10_000_000_000, true, true)?;
        for user in [lp, trader_account] {
            fund(&chain, user, base, 10_000_000)?;
        }
        markets.push(
            Wrapper::push_from(&chain, lp)
                .create(base, f.quote, 1_000_000, 100_000_000, 100, 100)
                .get()?,
        );
    }
    assert_eq!(
        markets[1],
        markets[0] + 1,
        "the markets are neighbours in the index"
    );
    assert_eq!(
        markets[2],
        markets[1] + 1,
        "the markets are neighbours in the index"
    );
    let trader = Wrapper::push_from(&chain, trader_account);
    let page = |market: u64, arguments: &str| -> Value {
        let reply = asked(
            &chain,
            Some(trader_account),
            &format!("{{trades(market:{market}, {arguments}){{edges{{cursor node{{eventId sellBase baseAmount}}}} pageInfo{{hasNextPage endCursor}}}}}}"),
        );
        assert!(!was_refused(&reply), "{reply}");
        reply["data"]["trades"].clone()
    };
    // (event, sold base, base amount) of every trade of a market, newest
    // first: one page of all of them, which must be what pages of one row
    // give when each is asked for after the one before it.
    let feed = |market: u64| -> Vec<(String, bool, String)> {
        let row = |edge: &Value| {
            let node = &edge["node"];
            (
                digits(&node["eventId"]),
                node["sellBase"].as_bool().unwrap(),
                digits(&node["baseAmount"]),
            )
        };
        let whole = page(market, "first:100");
        assert_eq!(whole["pageInfo"]["hasNextPage"], false, "market {market}");
        let whole: Vec<_> = whole["edges"].as_array().unwrap().iter().map(row).collect();
        let mut one_by_one = Vec::new();
        let mut arguments = "first:1".to_string();
        loop {
            let next = page(market, &arguments);
            let edges = next["edges"].as_array().unwrap();
            assert!(edges.len() <= 1, "market {market}: {next}");
            one_by_one.extend(edges.iter().map(row));
            assert!(
                one_by_one.len() <= whole.len(),
                "market {market}: a page went past the market's rows: {one_by_one:?}"
            );
            if next["pageInfo"]["hasNextPage"] != true {
                break;
            }
            arguments = format!(
                "first:1, after:\"{}\"",
                next["pageInfo"]["endCursor"].as_str().unwrap()
            );
        }
        assert_eq!(one_by_one, whole, "market {market}");
        whole
    };
    let settle = || {
        for _ in 0..4 {
            chain.start_block();
        }
    };
    // Trades in the first and the last market, none in the one between.
    let mut expected: Vec<Vec<(bool, String)>> = vec![Vec::new(); 3];
    for which in [0, 2, 0, 2] {
        let sold = trader
            .trade(
                markets[which],
                true,
                1000 + 100 * expected[which].len() as u64,
                0,
                16,
            )
            .get()?;
        expected[which].insert(0, (true, sold.0.to_string()));
        let bought = trader.trade(markets[which], false, 20000, 0, 16).get()?;
        expected[which].insert(0, (false, bought.1.to_string()));
    }
    settle();
    let shown = |market: u64| {
        feed(market)
            .into_iter()
            .map(|(_, sold, base)| (sold, base))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        shown(markets[0]),
        expected[0],
        "the first market's feed stops at its own oldest and newest rows"
    );
    assert!(
        feed(markets[1]).is_empty(),
        "a market without trades between two that have them"
    );
    assert_eq!(
        shown(markets[2]),
        expected[2],
        "the last market's feed stops at its own oldest and newest rows"
    );
    assert!(feed(markets[2] + 1).is_empty(), "past the last market");
    let (first, last) = (feed(markets[0]), feed(markets[2]));
    assert!(
        first
            .iter()
            .all(|row| last.iter().all(|other| other.0 != row.0)),
        "an event is in one market's feed"
    );
    // A page asked for after the market's oldest row is empty: nothing of
    // the market before it in the index is returned.
    for market in [markets[0], markets[2]] {
        let all = page(market, "first:100");
        let oldest = all["edges"].as_array().unwrap().last().unwrap()["cursor"]
            .as_str()
            .unwrap()
            .to_string();
        let past = page(market, &format!("first:10, after:\"{oldest}\""));
        assert!(
            past["edges"].as_array().unwrap().is_empty(),
            "market {market}: {past}"
        );
        assert_eq!(past["pageInfo"]["hasNextPage"], false);
    }
    // One trade in the market between: its feed is that row and the
    // neighbours' feeds are what they were.
    let sold = trader.trade(markets[1], true, 1500, 0, 16).get()?;
    settle();
    assert_eq!(shown(markets[1]), vec![(true, sold.0.to_string())]);
    assert_eq!(feed(markets[0]), first);
    assert_eq!(feed(markets[2]), last);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn the_trade_feed_is_a_connection_of_what_executed_and_excludes_rejected_actions(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let trader_account = account!("trader");
    let trader = Wrapper::push_from(&chain, trader_account);
    let first = trader.trade(f.market, true, 1000, 0, 16).get()?;
    let second = trader.trade(f.market, false, 20000, 0, 16).get()?;
    for _ in 0..4 {
        chain.start_block();
    }
    let read = |arguments: &str| -> Value {
        let reply = asked(
            &chain,
            Some(trader_account),
            &format!("{{trades({arguments}){{edges{{cursor node{{eventId sellBase baseAmount quoteAmount time kind}}}} pageInfo{{hasNextPage endCursor}}}}}}"),
        );
        assert!(!was_refused(&reply), "{reply}");
        reply["data"]["trades"].clone()
    };
    // The newest first: the purchase, then the sale before it.
    let newest = read(&format!("market:{}, first:1", f.market));
    assert_eq!(newest["edges"].as_array().unwrap().len(), 1);
    let trade = &newest["edges"][0]["node"];
    assert_eq!(trade["sellBase"], false);
    assert_eq!(digits(&trade["baseAmount"]), second.1.to_string());
    assert_eq!(digits(&trade["quoteAmount"]), second.0.to_string());
    assert!(!trade["time"].as_str().unwrap_or("").is_empty());
    assert_eq!(
        newest["pageInfo"]["hasNextPage"], true,
        "an older trade exists"
    );
    let cursor = newest["pageInfo"]["endCursor"].as_str().unwrap();
    let older = read(&format!("market:{}, first:1, after:\"{cursor}\"", f.market));
    let before = &older["edges"][0]["node"];
    assert_eq!(before["sellBase"], true);
    assert_eq!(digits(&before["baseAmount"]), first.0.to_string());
    assert_eq!(digits(&before["quoteAmount"]), first.1.to_string());
    assert_ne!(before["eventId"], trade["eventId"]);
    assert_eq!(older["pageInfo"]["hasNextPage"], false);
    // A refused trade is not in the feed.
    rejects!(chain, trader.trade(f.market, true, 1000, 1_000_000_000, 16));
    let after = read(&format!("market:{}, first:1", f.market));
    assert_eq!(after["edges"][0]["node"]["eventId"], trade["eventId"]);
    assert!(read("market:4000000000, first:10")["edges"]
        .as_array()
        .unwrap()
        .is_empty());
    // A page is at most a hundred rows.
    let greedy = asked(
        &chain,
        Some(trader_account),
        &format!(
            "{{trades(market:{}, first:101){{edges{{cursor}}}}}}",
            f.market
        ),
    );
    assert!(
        was_refused(&greedy) || greedy["data"]["trades"]["edges"].as_array().unwrap().len() <= 100,
        "{greedy}"
    );
    // Public price levels carry depth only; a loan is answered to the
    // account whose it is, with that account's units.
    let (alice, bob) = (account!("alice"), account!("bob"));
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 90, 90_000)
        .get()?;
    Wrapper::push_from(&chain, bob)
        .limit(f.market, false, 110, 1000)
        .get()?;
    Wrapper::push_from(&chain, account!("lender"))
        .lend(f.market, false, 100_000_000)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .borrow(f.market, true, 80, 100)
        .get()?;
    Wrapper::push_from(&chain, bob)
        .borrow(f.market, true, 80, 200)
        .get()?;
    let depth = asked(
        &chain,
        Some(trader_account),
        &format!(
            "{{book(market:{}, bid:true, first:10){{edges{{node{{price outgoing active}}}}}}}}",
            f.market
        ),
    );
    assert!(!was_refused(&depth), "{depth}");
    assert!(!depth["data"]["book"]["edges"]
        .as_array()
        .unwrap()
        .is_empty());
    // A level has no owner to ask for.
    assert!(was_refused(&asked(
        &chain,
        Some(trader_account),
        &format!(
            "{{book(market:{}, bid:true, first:10){{edges{{node{{owner}}}}}}}}",
            f.market
        )
    )));
    for (owner, units) in [(alice, Some(100)), (bob, Some(200)), (trader_account, None)] {
        let own = asked(&chain, Some(owner), &format!("{{loans(user:\"{owner}\", first:10){{edges{{node{{market long units active claimableSurplus}}}}}}}}"));
        assert!(!was_refused(&own), "{own}");
        let rows = own["data"]["loans"]["edges"].as_array().unwrap();
        match units {
            None => assert!(rows.is_empty()),
            Some(units) => {
                assert_eq!(rows.len(), 1);
                assert_eq!(digits(&rows[0]["node"]["units"]), units.to_string());
                assert_eq!(rows[0]["node"]["active"], true);
                assert_eq!(digits(&rows[0]["node"]["claimableSurplus"]), "0");
            }
        }
    }
    audit(&chain);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn independent_books_same_assets_cannot_capture_each_other(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let first = serde_json::to_value(
        chain
            .open::<_, MarketTable>()
            .get_index_pk()
            .get(&f.market)
            .unwrap(),
    )
    .unwrap();
    let other = Wrapper::push_from(&chain, account!("alice"))
        .create(f.base, f.quote, 2_000_000, 200_000_000, 1000, 100)
        .get()?;
    assert_ne!(other, f.market);
    audit(&chain);
    Wrapper::push_from(&chain, account!("bob"))
        .limit(other, true, 900, 900_000)
        .get()?;
    Wrapper::push_from(&chain, account!("lender"))
        .lend(other, false, 100_000_000)
        .get()?;
    Wrapper::push_from(&chain, account!("alice"))
        .borrow(other, true, 900, 10)
        .get()?;
    audit(&chain);
    Wrapper::push_from(&chain, account!("trader"))
        .trade(other, true, 200_000, 0, 64)
        .get()?;
    audit(&chain);
    assert_eq!(
        serde_json::to_value(
            chain
                .open::<_, MarketTable>()
                .get_index_pk()
                .get(&f.market)
                .unwrap()
        )
        .unwrap(),
        first
    );
    assert_eq!(
        chain
            .open::<_, BookTable>()
            .get_index_pk()
            .range((f.market, false, 0)..=(f.market, true, u64::MAX))
            .count(),
        0
    );
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn offer_opens_a_token_to_deposits_once_and_writes_nothing_else(chain: Chain) -> Result<(), Error> {
    let issuer = account!("issuer");
    let alice = account!("alice");
    chain.new_account(issuer)?;
    chain.new_account(alice)?;
    let token = issue_token(&chain, 1_000_000, true, true)?;
    let tokens = Tokens::push_from(&chain, alice);
    pay(&chain, alice, token, 1_000)?;
    let offers = || {
        (
            Tokens::push(&chain)
                .getOffer(token, crate::SERVICE, crate::custody::KIND_FUNDS)
                .get()
                .unwrap(),
            Tokens::push(&chain)
                .getOffer(token, crate::SERVICE, crate::custody::KIND_BOOK)
                .get()
                .unwrap(),
        )
    };
    assert_eq!(offers(), (None, None));
    // Before the exchange offers the token nobody can deposit it: the
    // token service refuses, in its own words.
    let refused = Tokens::push_from(&chain, alice).transfer(
        token,
        Address::own(alice),
        funds_of(alice),
        400_u64.into(),
        "deposit".into(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    );
    assert!(
        refused
            .trace
            .error_text()
            .is_some_and(|e| e.contains("no such escrow, and the trustee does not offer one")),
        "{:?}",
        refused.trace.error_text()
    );
    // Anybody may make the exchange hold an existing token. It accepts the
    // token (a trustee holds only what it accepted) and offers trading
    // balances; a book's kind is NOT offered: only the exchange opens one.
    Wrapper::push_from(&chain, alice).offer(token).get()?;
    assert_eq!(offers(), (Some(FUNDS_TERMS), None));
    assert!(
        Tokens::push_from(&chain, crate::SERVICE)
            .getEscrow(token, Address::own(crate::SERVICE))
            .get()?
            .exists,
        "the exchange has accepted the token: its own balance row is there"
    );
    let once = state(&chain);
    // It wrote the offer, the exchange's acceptance, the exchange's own
    // note that it made them (so that the next call asks the ledger
    // nothing), and nothing else.
    assert_eq!(once["offered"].as_array().unwrap().len(), 1);
    for table in [
        "market",
        "pool",
        "book",
        "maker",
        "loan",
        "loanbook",
        "borrower",
        "lender",
        "lp",
        "escrow",
        "owed",
        "stop_pool",
        "stop_book",
        "stop_position",
        "stop_batch",
    ] {
        assert!(once[table].as_array().unwrap().is_empty(), "{table}");
    }
    // Again, by anybody: nothing changes, and the ledger is not asked.
    let again = Wrapper::push_from(&chain, issuer).offer(token);
    assert_eq!(cost_benchmark_tests::ledger_calls(&again.trace).3, 0);
    again.get()?;
    Wrapper::push_from(&chain, alice).offer(token).get()?;
    assert_eq!(state(&chain), once);
    // A token that does not exist is refused.
    assert!(Wrapper::push_from(&chain, alice)
        .offer(token + 1)
        .trace
        .error
        .is_some());
    assert_eq!(state(&chain), once);
    // Now a deposit lands, and stays the depositor's to take back.
    deposit(&chain, alice, token, 400)?;
    assert_eq!(held(&chain, alice, token), 400);
    withdraw(&chain, alice, token, 400)?;
    assert_eq!(held(&chain, alice, token), 0);
    assert_eq!(tokens.getBalance(token, alice).get()?.value, 1_000);
    Ok(())
}

#[psibase::test_case(packages("Exchange"))]
fn an_action_needs_in_the_trading_balance_what_it_commits_net(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let alice = account!("alice");
    Wrapper::push_from(&chain, account!("bob"))
        .limit(f.market, true, 90, 900_000)
        .get()?;
    // With an event budget of one, a sale runs the relay to the resting
    // bid's price and stops: about 54,000 of whatever amount was named.
    let probe = chain.fork();
    let (used, _, events) = Wrapper::push_from(&probe, alice)
        .trade(f.market, true, 5_000_000, 0, 1)
        .get()?;
    assert!(events == 1 && used > 50_000 && used < 60_000, "{used}");
    // Alice keeps only a little more than that in her trading balance and
    // names an amount far above it: what is moved is what executed.
    withdraw(&chain, alice, f.base, 10_000_000 - used - 7)?;
    // One unit short of what executes: refused whole, by the ledger.
    let short = chain.fork();
    withdraw(&short, alice, f.base, 8)?;
    rejects!(
        short,
        Wrapper::push_from(&short, alice).trade(f.market, true, 5_000_000, 0, 1)
    );
    let result = Wrapper::push_from(&chain, alice).trade(f.market, true, 5_000_000, 0, 1);
    let transfers = cost_benchmark_tests::ledger_calls(&result.trace).1;
    assert_eq!(result.get()?.0, used);
    assert_eq!(transfers, 2, "one transfer in, one out");
    assert_eq!(held(&chain, alice, f.base), 7);
    audit(&chain);
    Ok(())
}

#[path = "cost_benchmark_tests.rs"]
mod cost_benchmark_tests;
#[path = "event_tests.rs"]
mod event_tests;
#[path = "graphql_tests.rs"]
mod graphql_tests;
#[path = "history_tests.rs"]
mod history_tests;
#[path = "test_metrics.rs"]
mod metrics;
#[path = "stop_benchmark_tests.rs"]
mod stop_benchmark_tests;
#[path = "stop_security_tests.rs"]
mod stop_security_tests;

#[path = "review_reproduction_tests.rs"]
mod review_reproduction_tests;

#[path = "review1_tests.rs"]
mod review1_tests;

#[path = "token_safety_tests.rs"]
mod token_safety_tests;

#[path = "candle_native_tests.rs"]
mod candle_native_tests;
