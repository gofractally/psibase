//! Which tokens the exchange holds, what a token's issuer can do to a
//! book, and a deposit and a withdrawal from end to end, on a chain.
//! The rules are `custody.rs` and `ledger.rs`; the reasons,
//! `DESIGN-TOKENS2.md`.
use super::*;
use crate::custody::{BOOK_TERMS, KIND_BOOK, KIND_FUNDS, MARGIN_NEEDS_FIRM, NOT_HELD_CANCELLED, NOT_HELD_PROXIED};
use crate::ledger::PAUSED;
use psibase::services::tokens2::{
    FROZEN, PROXY_ACCEPT, PROXY_READ, PROXY_SET_UP, PROXY_TRANSFER, TOKEN_ISSUER_SEES_ALL,
};

trait Outcome {
    fn trace(&self) -> &psibase::TransactionTrace;
}
impl<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> Outcome for psibase::ChainResult<T> {
    fn trace(&self) -> &psibase::TransactionTrace {
        &self.trace
    }
}
impl Outcome for psibase::ChainEmptyResult {
    fn trace(&self) -> &psibase::TransactionTrace {
        &self.trace
    }
}
/// The action was refused, in these words.
fn said(result: &impl Outcome, words: &str) -> bool {
    result.trace().error.as_deref().is_some_and(|e| String::from_utf8_lossy(e).contains(words))
}
fn market_row(chain: &Chain, market: u64) -> Market {
    chain.open::<_, MarketTable>().get_index_pk().get(&market).unwrap()
}
fn people(chain: &Chain) -> Result<(), Error> {
    for name in [account!("issuer"), account!("alice"), account!("bob"), account!("carol")] {
        chain.new_account(name)?;
    }
    Ok(())
}
/// A token the issuer may come to route to its own service (`may_proxy`),
/// all of it minted. (Such a token keeps take, freeze and cancel, and its
/// issuer sees all: the ledger's rule.)
fn proxied_token(chain: &Chain, may_proxy: u8) -> Result<u32, Error> {
    let t = Tokens::push_from(chain, account!("issuer"));
    let id = t.createWith(4.try_into().unwrap(), 1_000_000_000_u64.into(), TOKEN_ISSUER_SEES_ALL, may_proxy).get()?;
    t.mint(id, 1_000_000_000_u64.into(), "".into()).get()?;
    Ok(id)
}
fn freeze(chain: &Chain, token: u32, address: Address, frozen: bool) -> Result<(), Error> {
    Tokens::push_from(chain, account!("issuer")).freeze(token, address, frozen).get()
}

// ------------------------------------------------ deposit and withdrawal

/// A DEPOSIT AND A WITHDRAWAL, END TO END: each is ONE transfer of the
/// user's own in the token ledger, between its own balance and
/// `{exchange, user, 16}`; and who can and cannot do what at that address.
#[psibase::test_case(packages("Exchange"))]
fn a_deposit_and_a_withdrawal_end_to_end(chain: Chain) -> Result<(), Error> {
    people(&chain)?;
    let (alice, bob, carol, issuer) = (account!("alice"), account!("bob"), account!("carol"), account!("issuer"));
    let base = issue_token(&chain, 1_000_000_000, true, true)?;
    let quote = issue_token(&chain, 1_000_000_000, true, true)?;
    let t = |who: AccountNumber| Tokens::push_from(&chain, who);
    let own_balance = |who: AccountNumber, token: u32| t(who).getBalance(token, who).get().unwrap().value;
    let transfer = |who: AccountNumber, token: u32, from: Address, to: Address, n: u64, terms: u8| {
        t(who).transfer(token, from, to, n.into(), "".into(), vec![], 0, terms)
    };
    let row = |who: AccountNumber, token: u32, address: Address| t(who).getEscrow(token, address).get().unwrap();

    // Alice has accepted both tokens and holds them in her wallet. Carol
    // holds quote only: she has never accepted base.
    for token in [base, quote] {
        pay(&chain, alice, token, 10_000_000)?;
    }
    pay(&chain, carol, quote, 50_000_000)?;

    // BEFORE THE EXCHANGE HOLDS THE TOKEN nobody deposits it.
    assert!(said(&transfer(alice, base, Address::own(alice), funds_of(alice), 1_000, 0), "no such escrow, and the trustee does not offer one"));
    Wrapper::push_from(&chain, bob).offer(base).get()?;
    Wrapper::push_from(&chain, bob).offer(quote).get()?;
    assert!(!row(alice, base, funds_of(alice)).exists, "an offer opens nobody's trading balance");

    // THE DEPOSIT: one transfer, by the user, from its own balance. A
    // wallet that states nothing (terms 0) and one that states the terms
    // it showed the user both land; the row has the exchange's terms.
    transfer(alice, base, Address::own(alice), funds_of(alice), 600_000, 0).get()?;
    let opened = row(alice, base, funds_of(alice));
    assert_eq!((opened.amount.value, opened.terms, opened.orders, opened.exists), (600_000, FUNDS_TERMS, 0, true));
    transfer(alice, base, Address::own(alice), funds_of(alice), 400_000, FUNDS_TERMS).get()?;
    assert_eq!(held(&chain, alice, base), 1_000_000);
    assert_eq!(own_balance(alice, base), 9_000_000);
    // A deposit that expects other terms than the exchange gives is refused.
    assert!(said(
        &transfer(alice, base, Address::own(alice), funds_of(alice), 1, FUNDS_TERMS | psibase::services::tokens2::ANYONE_DEPOSITS),
        "the address's terms are not the terms the depositor expects"
    ));
    // The exchange reads the row as its trustee; a stranger is told nothing.
    assert_eq!(row(crate::SERVICE, base, funds_of(alice)).amount.value, 1_000_000);
    assert!(t(bob).getEscrow(base, funds_of(alice)).trace.error.is_some());
    // NOBODY ELSE PAYS INTO IT (no third-party bit), opened or not.
    pay(&chain, bob, base, 1_000)?;
    assert!(said(&transfer(bob, base, Address::own(bob), funds_of(alice), 1_000, 0), "the trustee has not opened this escrow to deposits"));
    assert!(said(&transfer(bob, base, Address::own(bob), funds_of(carol), 1_000, 0), "the trustee has not opened this escrow to deposits"));
    // NOBODY ELSE TAKES FROM IT.
    assert!(transfer(bob, base, funds_of(alice), Address::own(bob), 1, 0).trace.error.is_some());
    // An account that has not accepted a token has none to deposit.
    assert!(transfer(carol, base, Address::own(carol), funds_of(carol), 1, 0).trace.error.is_some());
    // The exchange keeps nothing as its own, and has made no book row yet.
    assert_eq!(t(crate::SERVICE).getBalance(base, crate::SERVICE).get()?.value, 0);
    assert_eq!(t(crate::SERVICE).getOffer(base, crate::SERVICE, KIND_BOOK).get()?, None);
    assert_eq!(t(crate::SERVICE).getOffer(base, crate::SERVICE, KIND_FUNDS).get()?, Some(FUNDS_TERMS));

    // TRADING moves funds between the trading balance and the book only.
    transfer(alice, quote, Address::own(alice), funds_of(alice), 10_000_000, 0).get()?;
    let market = Wrapper::push_from(&chain, alice).create(base, quote, 500_000, 5_000_000, 100, 100).get()?;
    let book = row(crate::SERVICE, base, book_of(market));
    assert_eq!((book.amount.value, book.terms, book.exists), (500_000, BOOK_TERMS, true));
    assert_eq!(held(&chain, alice, base), 500_000);
    // Nobody but the exchange pays into a book or takes from it: not the
    // user whose funds are in it, not a stranger.
    for who in [alice, bob] {
        assert!(transfer(who, base, Address::own(who), book_of(market), 1, 0).trace.error.is_some());
        assert!(transfer(who, base, book_of(market), Address::own(who), 1, 0).trace.error.is_some());
        assert!(t(who).getEscrow(base, book_of(market)).trace.error.is_some());
    }

    // PROCEEDS IN A TOKEN THE USER NEVER ACCEPTED. Carol deposits quote and
    // buys base: the exchange (which accepted base) holds it for her.
    transfer(carol, quote, Address::own(carol), funds_of(carol), 1_000_000, 0).get()?;
    let (spent, got, _) = Wrapper::push_from(&chain, carol).trade(market, false, 100_000, 0, 16).get()?;
    assert!(spent > 0 && got > 0);
    assert_eq!(held(&chain, carol, base), got);
    let hers = row(carol, base, funds_of(carol));
    assert_eq!((hers.terms, hers.exists), (FUNDS_TERMS, true), "opened under the exchange's offer, on its terms");
    // She cannot take it to her wallet until she accepts the token there:
    // the ledger's rule, in its words. Nothing is lost meanwhile.
    assert!(said(&transfer(carol, base, funds_of(carol), Address::own(carol), got, 0), "the account has not accepted this token"));
    assert_eq!(held(&chain, carol, base), got);
    t(carol).accept(base).get()?;

    // THE WITHDRAWAL: one transfer, by the user, any part, at any time,
    // whatever its own balance says of others' deposits (ask is the default).
    transfer(carol, base, funds_of(carol), Address::own(carol), got - 1, 0).get()?;
    assert_eq!((held(&chain, carol, base), own_balance(carol, base)), (1, got - 1));
    transfer(carol, base, funds_of(carol), Address::own(carol), 1, 0).get()?;
    // The row stays at zero (a trading balance is kept when empty).
    let emptied = row(carol, base, funds_of(carol));
    assert_eq!((emptied.amount.value, emptied.exists), (0, true));
    // More than is there is refused.
    assert!(transfer(alice, base, funds_of(alice), Address::own(alice), 500_001, 0).trace.error.is_some());
    transfer(alice, base, funds_of(alice), Address::own(alice), 500_000, 0).get()?;
    assert_eq!(own_balance(alice, base), 9_500_000);
    // What is committed to the book is not in the trading balance: it
    // leaves by the exchange's actions only.
    assert_eq!(held(&chain, alice, base), 0);
    assert!(Wrapper::push_from(&chain, alice).limit(market, false, 200, 100).trace.error.is_some(), "nothing left to commit");
    let _ = issuer;
    audit(&chain);
    Ok(())
}

// ------------------------------------------------- tokens that are not held

/// The exchange does not hold a token whose issuer's service answers, or
/// may come to answer, for its transfers, its set-up or its balances; nor
/// a cancelled one. `offer` and `create` refuse, so no trading balance and
/// no book of such a token can ever open.
#[psibase::test_case(packages("Exchange"))]
fn tokens_the_exchange_does_not_hold_are_refused_by_offer_and_create(chain: Chain) -> Result<(), Error> {
    people(&chain)?;
    let alice = account!("alice");
    let good = issue_token(&chain, 1_000_000_000, false, false)?;
    fund(&chain, alice, good, 10_000_000)?;
    let before = state(&chain);
    for group in [PROXY_TRANSFER, PROXY_SET_UP, PROXY_READ, PROXY_TRANSFER | PROXY_ACCEPT | PROXY_SET_UP | PROXY_READ] {
        let token = proxied_token(&chain, group)?;
        pay(&chain, alice, token, 1_000_000)?;
        let before = state(&chain);
        // (It need not proxy anything YET: that it may is enough.)
        assert_eq!(Tokens::push(&chain).getToken(token).get()?.unwrap().proxies, 0);
        assert!(said(&Wrapper::push_from(&chain, alice).offer(token), NOT_HELD_PROXIED), "group {group}");
        for (base, quote) in [(token, good), (good, token)] {
            assert!(said(&Wrapper::push_from(&chain, alice).create(base, quote, 100_000, 100_000, 100, 100), NOT_HELD_PROXIED));
        }
        // No offer was made, so no deposit can open a trading balance.
        assert_eq!(Tokens::push(&chain).getOffer(token, crate::SERVICE, KIND_FUNDS).get()?, None);
        assert!(Tokens::push_from(&chain, alice)
            .transfer(token, Address::own(alice), funds_of(alice), 1_u64.into(), "".into(), vec![], 0, 0)
            .trace
            .error
            .is_some());
        assert_eq!(state(&chain), before);
    }
    let _ = before;
    // A token whose issuer gives the right up for good is then held.
    let token = proxied_token(&chain, PROXY_TRANSFER)?;
    assert!(said(&Wrapper::push_from(&chain, alice).offer(token), NOT_HELD_PROXIED));
    Tokens::push_from(&chain, account!("issuer")).giveUpProxy(token, PROXY_TRANSFER).get()?;
    Wrapper::push_from(&chain, alice).offer(token).get()?;

    // A cancelled token.
    let gone = issue_token(&chain, 1_000_000, false, false)?;
    Tokens::push_from(&chain, account!("issuer")).cancel(gone, 30).get()?;
    assert!(said(&Wrapper::push_from(&chain, alice).offer(gone), NOT_HELD_CANCELLED));
    assert!(said(&Wrapper::push_from(&chain, alice).create(gone, good, 100_000, 100_000, 100, 100), NOT_HELD_CANCELLED));
    Ok(())
}

/// A token that only keeps its issuer's say over WHO HOLDS it is held (its
/// ledger is the built-in one), once the issuer lets the exchange hold it;
/// it is never firm, so its markets are spot only.
#[psibase::test_case(packages("Exchange"))]
fn a_token_whose_issuer_chooses_its_holders_is_held_once_the_exchange_is_approved(chain: Chain) -> Result<(), Error> {
    people(&chain)?;
    let (alice, issuer) = (account!("alice"), account!("issuer"));
    let listed = proxied_token(&chain, PROXY_ACCEPT)?;
    let t = Tokens::push_from(&chain, issuer);
    // The issuer chooses its holders (an allow-list: it has no service).
    t.setProxies(listed, PROXY_ACCEPT).get()?;
    // The exchange is not approved: it cannot accept the token, so it
    // cannot come to hold it. The refusal is the issuer's.
    let refused = Wrapper::push_from(&chain, alice).offer(listed);
    assert!(refused.trace.error.is_some(), "the exchange accepted a token it was not approved for");
    assert_eq!(Tokens::push(&chain).getOffer(listed, crate::SERVICE, KIND_FUNDS).get()?, None);
    // Approved, it holds it.
    t.setHolder(listed, crate::SERVICE, 1).get()?;
    t.setHolder(listed, alice, 1).get()?;
    Wrapper::push_from(&chain, alice).offer(listed).get()?;
    let quote = issue_token(&chain, 1_000_000_000, true, true)?;
    fund(&chain, alice, listed, 10_000_000)?;
    fund(&chain, alice, quote, 10_000_000)?;
    let market = Wrapper::push_from(&chain, alice).create(listed, quote, 1_000_000, 1_000_000, 100, 100).get()?;
    assert_eq!(market_row(&chain, market).margin_enabled, Some(false));
    assert!(said(&Wrapper::push_from(&chain, alice).lend(market, false, 100_000), "market was not immutable at creation"));
    audit(&chain);
    Ok(())
}

// ------------------------------------------------------------- margin

/// MARGIN AND LENDING NEED FIRM TOKENS: the issuer of each gave up taking,
/// freezing AND cancelling, and the token may proxy nothing. One right
/// kept, on either token, and the market is spot only, for good.
#[psibase::test_case(packages("Exchange"))]
fn margin_needs_both_tokens_firm(chain: Chain) -> Result<(), Error> {
    people(&chain)?;
    let (alice, issuer) = (account!("alice"), account!("issuer"));
    let t = Tokens::push_from(&chain, issuer);
    let firm = issue_token(&chain, 1_000_000_000, true, true)?;
    fund(&chain, alice, firm, 100_000_000)?;
    // Each token here keeps exactly one of the issuer's rights.
    for kept in 0..3_u8 {
        let token = issue_token(&chain, 1_000_000_000, false, false)?;
        for right in (0..3_u8).filter(|r| *r != kept) {
            t.setTokenConf(token, right, true).get()?;
        }
        fund(&chain, alice, token, 10_000_000)?;
        for (base, quote) in [(token, firm), (firm, token)] {
            let market = Wrapper::push_from(&chain, alice).create(base, quote, 1_000_000, 1_000_000, 100, 100).get()?;
            assert_eq!(market_row(&chain, market).margin_enabled, Some(false), "right {kept} kept");
            for lend_base in [true, false] {
                assert!(said(&Wrapper::push_from(&chain, alice).lend(market, lend_base, 100_000), "market was not immutable at creation"));
            }
            assert!(Wrapper::push_from(&chain, alice).borrow(market, true, 80, 100).trace.error.is_some());
            // Spot works.
            Wrapper::push_from(&chain, alice).trade(market, true, 1_000, 0, 16).get()?;
        }
        // The issuer gives the last right up: NEW markets of it have
        // margin; the old ones stay as they were made.
        t.setTokenConf(token, kept, true).get()?;
        let market = Wrapper::push_from(&chain, alice).create(token, firm, 1_000_000, 1_000_000, 100, 100).get()?;
        assert_eq!(market_row(&chain, market).margin_enabled, Some(true));
        Wrapper::push_from(&chain, alice).lend(market, false, 100_000).get()?;
    }
    // A token whose issuer chooses its holders may proxy, so it is not firm
    // and cannot be made so until that right is given up (the ledger's rule).
    let listed = proxied_token(&chain, PROXY_ACCEPT)?;
    assert!(t.setTokenConf(listed, 0, true).trace.error.is_some());
    // What the service says where margin is asked of a token that is not
    // firm (`immutable`, reached when the market's record says margin).
    assert!(MARGIN_NEEDS_FIRM.contains("gave up taking, freezing, cancelling"));
    audit(&chain);
    Ok(())
}

/// What makes a firm token's book safe, tried: its issuer can no longer
/// take from the book, freeze it, freeze a trading balance, or cancel.
#[psibase::test_case(packages("Exchange"))]
fn a_firm_tokens_issuer_can_do_nothing_to_a_book(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let alice = account!("alice");
    let t = Tokens::push_from(&chain, account!("issuer"));
    let before = state(&chain);
    assert!(recall(&chain, f.base, book_of(f.market), 1).is_err());
    assert!(recall(&chain, f.base, funds_of(alice), 1).is_err());
    assert!(t.freeze(f.base, book_of(f.market), true).trace.error.is_some());
    assert!(t.freeze(f.base, funds_of(alice), true).trace.error.is_some());
    assert!(t.cancel(f.base, 0).trace.error.is_some());
    assert!(t.setProxies(f.base, PROXY_TRANSFER).trace.error.is_some());
    assert_eq!(state(&chain), before);
    audit(&chain);
    Ok(())
}

// ------------------------------- what an issuer does to a book that is not firm

/// A partly filled bid of Alice's at 99 in a market whose tokens their
/// issuer kept its rights over: her order owns quote (what it still
/// offers) and base (what it earned). Answers (earned base, offered quote).
fn partly_filled_bid(chain: &Chain, f: &Fixture) -> Result<(u64, u64), Error> {
    Wrapper::push_from(chain, account!("alice")).limit(f.market, true, 99, 50 * 99 * 100).get()?;
    Wrapper::push_from(chain, account!("trader")).trade(f.market, true, 7_000, 0, 64).get()?;
    let row = chain
        .open::<_, BookTable>()
        .get_index_pk()
        .get(&(f.market, true, crate::math::MAX_PRICE - 99))
        .expect("a level at 99");
    let level = chain.open::<_, PoolTable>().get_index_pk().get(&row.generation).unwrap();
    assert!(level.incoming > 0 && level.outgoing > 0, "a partly filled bid: {level:?}");
    audit(chain);
    Ok((level.incoming, level.outgoing))
}

/// THE ISSUER FREEZES A BOOK'S ROW of one token. Nothing new is committed
/// to the book; what pays the other token alone still pays; an exit that
/// pays both pays the other token and writes the frozen one down as owed;
/// unfrozen, the owed amount is collected and the market trades again.
#[psibase::test_case(packages("Exchange"))]
fn a_frozen_book_row_pauses_the_market_and_does_not_lock_the_other_token(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    Wrapper::push_from(&chain, bob).limit(f.market, true, 90, 9_000).get()?;
    let (earned_base, offered_quote) = partly_filled_bid(&chain, &f)?;
    freeze(&chain, f.base, book_of(f.market), true)?;
    assert_ne!(
        Tokens::push_from(&chain, crate::SERVICE).getEscrow(f.base, book_of(f.market)).get()?.orders & FROZEN,
        0
    );
    let frozen = state(&chain);
    let t = Wrapper::push_from(&chain, trader);
    for sell in [true, false] {
        assert!(said(&t.trade(f.market, sell, if sell { 1_000 } else { 100_000 }, 0, 16), PAUSED));
    }
    assert!(said(&t.limit(f.market, false, 110, 100), PAUSED));
    let a = Wrapper::push_from(&chain, alice);
    assert!(said(&a.settle(f.market, true, 99), PAUSED), "what pays the frozen token alone waits");
    assert_eq!(state(&chain), frozen);
    // Bob's unfilled bid is quote alone: it comes out.
    assert_eq!(Wrapper::push_from(&chain, bob).cancel(f.market, true, 90).get()?, (9_000, 0));
    // Alice's exit: her quote comes out, her base is owed.
    let (quote_before, base_before) = (held(&chain, alice, f.quote), held(&chain, alice, f.base));
    let (refund, earned) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    // (What her fills earned, less the level's rounding dust.)
    assert!(earned > 0 && earned <= earned_base && earned_base - earned <= 1, "{earned} of {earned_base}");
    let earned_base = earned;
    assert_eq!(held(&chain, alice, f.quote), quote_before + offered_quote);
    assert_eq!(held(&chain, alice, f.base), base_before);
    assert_eq!(owed(&chain, alice, f.market, f.base), earned_base);
    audit(&chain);
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    // Unfrozen (an issuer can always unfreeze): collected, and trading again.
    freeze(&chain, f.base, book_of(f.market), false)?;
    assert_eq!(a.collect(f.market, f.base).get()?, earned_base);
    assert_eq!(held(&chain, alice, f.base), base_before + earned_base);
    assert_eq!(owed(&chain, alice, f.market, f.base), 0);
    t.trade(f.market, true, 1_000, 0, 16).get()?;
    audit(&chain);
    Ok(())
}

/// THE ISSUER FREEZES ONE USER'S TRADING BALANCE of one token. Nobody else
/// is touched; that user's exit still pays the other token, and what it
/// cannot be paid is owed until the balance is unfrozen.
#[psibase::test_case(packages("Exchange"))]
fn a_frozen_trading_balance_stops_its_owner_alone_and_not_its_other_token(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    let (earned_base, offered_quote) = partly_filled_bid(&chain, &f)?;
    freeze(&chain, f.base, funds_of(alice), true)?;
    // Everybody else trades on, in both tokens.
    Wrapper::push_from(&chain, trader).trade(f.market, true, 1_000, 0, 16).get()?;
    Wrapper::push_from(&chain, bob).trade(f.market, false, 10_000, 0, 16).get()?;
    let a = Wrapper::push_from(&chain, alice);
    // She can neither withdraw nor commit the frozen token: the ledger's words.
    assert!(said(
        &Tokens::push_from(&chain, alice).transfer(f.base, funds_of(alice), Address::own(alice), 1_u64.into(), "".into(), vec![], 0, 0),
        "this address is frozen"
    ));
    assert!(said(&a.limit(f.market, false, 200, 100), "this address is frozen"));
    // Her quote is free: she commits it, and what an action would pay her
    // in base alone waits.
    assert!(said(&a.settle(f.market, true, 99), PAUSED));
    let level = chain
        .open::<_, BookTable>()
        .get_index_pk()
        .get(&(f.market, true, crate::math::MAX_PRICE - 99));
    let (earned_base, offered_quote) = match level {
        Some(row) => {
            let p = chain.open::<_, PoolTable>().get_index_pk().get(&row.generation).unwrap();
            (p.incoming, p.outgoing)
        }
        None => (earned_base, offered_quote),
    };
    let (quote_before, base_before) = (held(&chain, alice, f.quote), held(&chain, alice, f.base));
    let (refund, paid) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    assert!(paid > 0 && paid <= earned_base && earned_base - paid <= 1, "{paid} of {earned_base}");
    assert_eq!(held(&chain, alice, f.quote), quote_before + refund);
    assert_eq!(held(&chain, alice, f.base), base_before);
    assert_eq!(owed(&chain, alice, f.market, f.base), paid);
    audit(&chain);
    freeze(&chain, f.base, funds_of(alice), false)?;
    assert_eq!(a.collect(f.market, f.base).get()?, paid);
    assert_eq!(held(&chain, alice, f.base), base_before + paid);
    audit(&chain);
    Ok(())
}

/// THE ISSUER CANCELS ONE TOKEN OF A BOOK. Every action of that token is
/// refused by the ledger from then on, for good. The market stops; what is
/// held in the OTHER token still leaves: trading balances by withdrawal,
/// unfilled orders, liquidity, and the other half of an exit that pays both.
#[psibase::test_case(packages("Exchange"))]
fn a_cancelled_token_stops_its_markets_and_does_not_lock_the_other_token(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader, lp) = (account!("alice"), account!("bob"), account!("trader"), account!("lp"));
    Wrapper::push_from(&chain, bob).limit(f.market, true, 90, 9_000).get()?;
    let (earned_base, offered_quote) = partly_filled_bid(&chain, &f)?;
    Tokens::push_from(&chain, account!("issuer")).cancel(f.base, 30).get()?;
    let stopped = state(&chain);
    let t = Wrapper::push_from(&chain, trader);
    for sell in [true, false] {
        assert!(said(&t.trade(f.market, sell, if sell { 1_000 } else { 100_000 }, 0, 16), PAUSED));
    }
    let a = Wrapper::push_from(&chain, alice);
    assert!(said(&a.settle(f.market, true, 99), PAUSED));
    assert_eq!(state(&chain), stopped);
    // The other token leaves.
    assert_eq!(Wrapper::push_from(&chain, bob).cancel(f.market, true, 90).get()?, (9_000, 0));
    let quote_before = held(&chain, alice, f.quote);
    let (refund, earned) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    // (What her fills earned, less the level's rounding dust.)
    assert!(earned > 0 && earned <= earned_base && earned_base - earned <= 1, "{earned} of {earned_base}");
    let earned_base = earned;
    assert_eq!(held(&chain, alice, f.quote), quote_before + offered_quote);
    assert_eq!(owed(&chain, alice, f.market, f.base), earned_base);
    let m = market_row(&chain, f.market);
    let (out_base, out_quote) = Wrapper::push_from(&chain, lp).remliq(f.market, 1_000).get()?;
    assert_eq!((out_base, out_quote as u128), (0, 1_000 * m.y as u128 / m.lp_supply as u128));
    withdraw(&chain, alice, f.quote, quote_before + offered_quote)?;
    // The query service says the market is short of the cancelled token.
    let told: Value = chain.graphql_auth(crate::SERVICE, &format!("{{market(id:{}){{baseFunded quoteFunded}} token(id:{}){{cancelled refused}}}}", f.market, f.base), "").expect("a GraphQL reply");
    assert_eq!(told["data"]["market"], json!({"baseFunded":false,"quoteFunded":true}), "{told}");
    assert_eq!(told["data"]["token"], json!({"cancelled":true,"refused":NOT_HELD_CANCELLED}));
    // What is owed in the cancelled token is never paid: the token is gone.
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    // And no new market or trading balance of it is made.
    assert!(said(&Wrapper::push_from(&chain, alice).create(f.base, f.quote, 100_000, 100_000, 100, 100), NOT_HELD_CANCELLED));
    Ok(())
}

// ------------------------------------------------------ what a client is told

/// The query service says of a token what a client must know before it
/// offers a ticket (who issues it, whether it is firm, whether the exchange
/// holds it at all), of a trading balance whether there is one and whether
/// it is frozen, and lists what a book owes with what `collect` would pay
/// NOW: nothing while the token is short, the amount once it is whole.
#[psibase::test_case(packages("Exchange"))]
fn graphql_says_what_a_token_is_whether_a_balance_is_open_and_what_is_owed(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, carol) = (account!("alice"), account!("carol"));
    chain.new_account(carol)?;
    let ask = |token: Option<&str>, query: &str| -> Value { chain.graphql_auth(crate::SERVICE, query, token.unwrap_or("")).expect("a GraphQL reply") };
    // Tokens: a plain one, a firm one, one run by its issuer's contract.
    let firm = issue_token(&chain, 1_000_000, true, true)?;
    let run_by_issuer = proxied_token(&chain, PROXY_TRANSFER)?;
    let reply = ask(None, &format!("{{a:token(id:{}){{issuer firm refused}} b:token(id:{firm}){{issuer firm refused}} c:token(id:{run_by_issuer}){{firm refused}}}}", f.base));
    assert_eq!(reply["data"]["a"], json!({"issuer":"issuer","firm":false,"refused":""}), "{reply}");
    assert_eq!(reply["data"]["b"], json!({"issuer":"issuer","firm":true,"refused":""}));
    assert_eq!(reply["data"]["c"], json!({"firm":false,"refused":NOT_HELD_PROXIED}));

    // A trading balance: none, then opened by what the exchange paid, then frozen.
    let hers = chain.login(carol, crate::SERVICE)?;
    let funds = format!("{{funds(user:\"carol\",tokenIds:[{}]){{held opened frozen}}}}", f.base);
    assert_eq!(ask(Some(&hers), &funds)["data"]["funds"][0], json!({"held":"0","opened":false,"frozen":false}));
    fund(&chain, carol, f.quote, 1_000_000)?;
    let (_, got, _) = Wrapper::push_from(&chain, carol).trade(f.market, false, 100_000, 0, 16).get()?;
    assert_eq!(ask(Some(&hers), &funds)["data"]["funds"][0], json!({"held":got.to_string(),"opened":true,"frozen":false}));
    freeze(&chain, f.base, funds_of(carol), true)?;
    assert_eq!(ask(Some(&hers), &funds)["data"]["funds"][0], json!({"held":got.to_string(),"opened":true,"frozen":true}));
    freeze(&chain, f.base, funds_of(carol), false)?;

    // What is owed: Alice's exit while the book is short of base.
    let (_, _) = partly_filled_bid(&chain, &f)?;
    recall(&chain, f.base, book_of(f.market), 1)?;
    let (_, earned) = Wrapper::push_from(&chain, alice).cancel(f.market, true, 99).get()?;
    assert!(earned > 0);
    let session = chain.login(alice, crate::SERVICE)?;
    let claims = "{claims(user:\"alice\",first:10){edges{cursor node{action market side price generation base baseAmount quote quoteAmount}}}}";
    let owed_row = |reply: &Value| {
        reply["data"]["claims"]["edges"].as_array().unwrap().iter().find(|e| e["node"]["action"] == "collect").cloned().unwrap_or_else(|| panic!("no collect row in {reply}"))
    };
    let row = owed_row(&ask(Some(&session), claims));
    assert_eq!(row["cursor"], format!("w:{}/{}", f.market, f.base));
    assert_eq!(
        row["node"],
        json!({"action":"collect","market":f.market.to_string(),"side":true,"price":"0","generation":f.base.to_string(),"base":f.base,"baseAmount":"0","quote":f.quote,"quoteAmount":"0"}),
        "nothing while the book is short"
    );
    // The market says which token is short.
    assert_eq!(ask(None, &format!("{{market(id:{}){{baseFunded quoteFunded}}}}", f.market))["data"]["market"], json!({"baseFunded":false,"quoteFunded":true}));
    // The issuer puts it back: the row says what `collect` pays.
    Tokens::push_from(&chain, account!("issuer"))
        .transfer(f.base, Address::own(account!("issuer")), book_of(f.market), 1_u64.into(), "".into(), vec![], 0, 0)
        .get()?;
    let row = owed_row(&ask(Some(&session), claims));
    assert_eq!(row["node"]["baseAmount"], earned.to_string());
    // A frozen book row is "not funded" too, and the row answers nothing again.
    freeze(&chain, f.base, book_of(f.market), true)?;
    assert_eq!(ask(None, &format!("{{market(id:{}){{baseFunded}}}}", f.market))["data"]["market"]["baseFunded"], false);
    assert_eq!(owed_row(&ask(Some(&session), claims))["node"]["baseAmount"], "0");
    freeze(&chain, f.base, book_of(f.market), false)?;
    // The page after the row: nothing more. And nobody else's rows.
    let after = ask(Some(&session), &format!("{{claims(user:\"alice\",first:10,after:\"w:{}/{}\"){{edges{{cursor}}}}}}", f.market, f.base));
    assert_eq!(after["data"]["claims"]["edges"], json!([]), "{after}");
    assert!(ask(Some(&hers), claims)["errors"].as_array().is_some_and(|e| !e.is_empty()));
    assert_eq!(Wrapper::push_from(&chain, alice).collect(f.market, f.base).get()?, earned);
    assert!(ask(Some(&session), claims)["data"]["claims"]["edges"].as_array().unwrap().iter().all(|e| e["node"]["action"] != "collect"));
    audit(&chain);
    Ok(())
}
