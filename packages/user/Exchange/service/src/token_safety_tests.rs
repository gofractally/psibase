//! A deposit and a withdrawal from end to end, which tokens the exchange
//! holds, and THE RECOURSE RULE on a chain: what everybody in a market
//! gets when a token's issuer takes from, freezes or cancels what the
//! exchange holds, or its service refuses a payment. The rules are
//! `custody.rs` and `ledger.rs`; the reasons, `DESIGN-TOKENS.md`.
use super::*;
use crate::custody::{
    BOOK_TERMS, KIND_BOOK, KIND_FUNDS, NOT_HELD_CANCELLED, STATE_CANCELLED, STATE_FIRM,
    STATE_PROXIED,
};
use crate::ledger::PAUSED;
use psibase::services::tokens::{Orders, Proxies, Terms, TokenSettings, TransferFlags};

trait Outcome {
    fn trace(&self) -> &psibase::TransactionTrace;
}
impl<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> Outcome
    for psibase::ChainResult<T>
{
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
    result
        .trace()
        .error
        .as_deref()
        .is_some_and(|e| String::from_utf8_lossy(e).contains(words))
}
fn market_row(chain: &Chain, market: u64) -> Market {
    chain
        .open::<_, MarketTable>()
        .get_index_pk()
        .get(&market)
        .unwrap()
}
fn people(chain: &Chain) -> Result<(), Error> {
    for name in [
        account!("issuer"),
        account!("alice"),
        account!("bob"),
        account!("carol"),
    ] {
        chain.new_account(name)?;
    }
    Ok(())
}
/// A token the issuer may come to route to its own service (`may_proxy`),
/// all of it minted. (Such a token keeps take, freeze and cancel, and its
/// issuer sees all: the ledger's rule.)
fn proxied_token(chain: &Chain, may_proxy: Proxies) -> Result<u32, Error> {
    let t = Tokens::push_from(chain, account!("issuer"));
    let id = t
        .createWith(
            4.try_into().unwrap(),
            1_000_000_000_u64.into(),
            TokenSettings::ISSUER_SEES_ALL,
            may_proxy,
        )
        .get()?;
    t.mint(id, 1_000_000_000_u64.into(), "".into()).get()?;
    Ok(id)
}
fn freeze(chain: &Chain, token: u32, address: Address, frozen: bool) -> Result<(), Error> {
    Tokens::push_from(chain, account!("issuer"))
        .freeze(token, address, frozen)
        .get()
}

// ------------------------------------------------ deposit and withdrawal

/// A DEPOSIT AND A WITHDRAWAL, END TO END: each is ONE transfer of the
/// user's own in the token ledger, between its own balance and
/// `{exchange, user, 16}`; and who can and cannot do what at that address.
#[psibase::test_case(packages("Exchange"))]
fn a_deposit_and_a_withdrawal_end_to_end(chain: Chain) -> Result<(), Error> {
    people(&chain)?;
    let (alice, bob, carol, issuer) = (
        account!("alice"),
        account!("bob"),
        account!("carol"),
        account!("issuer"),
    );
    let base = issue_token(&chain, 1_000_000_000, true, true)?;
    let quote = issue_token(&chain, 1_000_000_000, true, true)?;
    let t = |who: AccountNumber| Tokens::push_from(&chain, who);
    let own_balance =
        |who: AccountNumber, token: u32| t(who).getBalance(token, who).get().unwrap().value;
    let transfer =
        |who: AccountNumber, token: u32, from: Address, to: Address, n: u64, terms: Terms| {
            t(who).transfer(
                token,
                from,
                to,
                n.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                terms,
            )
        };
    let row = |who: AccountNumber, token: u32, address: Address| {
        t(who).getEscrow(token, address).get().unwrap()
    };

    // Alice has accepted both tokens and holds them in her wallet. Carol
    // holds quote only: she has never accepted base.
    for token in [base, quote] {
        pay(&chain, alice, token, 10_000_000)?;
    }
    pay(&chain, carol, quote, 50_000_000)?;

    // BEFORE THE EXCHANGE HOLDS THE TOKEN nobody deposits it.
    assert!(said(
        &transfer(
            alice,
            base,
            Address::own(alice),
            funds_of(alice),
            1_000,
            Terms::NONE
        ),
        "no such escrow, and the trustee does not offer one"
    ));
    Wrapper::push_from(&chain, bob).offer(base).get()?;
    Wrapper::push_from(&chain, bob).offer(quote).get()?;
    assert!(
        !row(alice, base, funds_of(alice)).exists,
        "an offer opens nobody's trading balance"
    );

    // THE DEPOSIT: one transfer, by the user, from its own balance. A
    // wallet that states nothing (terms 0) and one that states the terms
    // it showed the user both land; the row has the exchange's terms.
    transfer(
        alice,
        base,
        Address::own(alice),
        funds_of(alice),
        600_000,
        Terms::NONE,
    )
    .get()?;
    let opened = row(alice, base, funds_of(alice));
    assert_eq!(
        (
            opened.amount.value,
            opened.terms,
            opened.orders,
            opened.exists
        ),
        (600_000, FUNDS_TERMS, Orders::NONE, true)
    );
    transfer(
        alice,
        base,
        Address::own(alice),
        funds_of(alice),
        400_000,
        FUNDS_TERMS,
    )
    .get()?;
    assert_eq!(held(&chain, alice, base), 1_000_000);
    assert_eq!(own_balance(alice, base), 9_000_000);
    // A deposit that expects other terms than the exchange gives is refused.
    assert!(said(
        &transfer(
            alice,
            base,
            Address::own(alice),
            funds_of(alice),
            1,
            FUNDS_TERMS | Terms::ANYONE_DEPOSITS
        ),
        "the address's terms are not the terms the depositor expects"
    ));
    // The exchange reads the row as its trustee; a stranger is told nothing.
    assert_eq!(
        row(crate::SERVICE, base, funds_of(alice)).amount.value,
        1_000_000
    );
    assert!(t(bob)
        .getEscrow(base, funds_of(alice))
        .trace
        .error
        .is_some());
    // NOBODY ELSE PAYS INTO IT (no third-party bit), opened or not.
    pay(&chain, bob, base, 1_000)?;
    assert!(said(
        &transfer(
            bob,
            base,
            Address::own(bob),
            funds_of(alice),
            1_000,
            Terms::NONE
        ),
        "the trustee has not opened this escrow to deposits"
    ));
    assert!(said(
        &transfer(
            bob,
            base,
            Address::own(bob),
            funds_of(carol),
            1_000,
            Terms::NONE
        ),
        "the trustee has not opened this escrow to deposits"
    ));
    // NOBODY ELSE TAKES FROM IT.
    assert!(transfer(
        bob,
        base,
        funds_of(alice),
        Address::own(bob),
        1,
        Terms::NONE
    )
    .trace
    .error
    .is_some());
    // An account that has not accepted a token has none to deposit.
    assert!(transfer(
        carol,
        base,
        Address::own(carol),
        funds_of(carol),
        1,
        Terms::NONE
    )
    .trace
    .error
    .is_some());
    // The exchange keeps nothing as its own, and has made no book row yet.
    assert_eq!(
        t(crate::SERVICE)
            .getBalance(base, crate::SERVICE)
            .get()?
            .value,
        0
    );
    assert_eq!(
        t(crate::SERVICE)
            .getOffer(base, crate::SERVICE, KIND_BOOK)
            .get()?,
        None
    );
    assert_eq!(
        t(crate::SERVICE)
            .getOffer(base, crate::SERVICE, KIND_FUNDS)
            .get()?,
        Some(FUNDS_TERMS)
    );

    // TRADING moves funds between the trading balance and the book only.
    transfer(
        alice,
        quote,
        Address::own(alice),
        funds_of(alice),
        10_000_000,
        Terms::NONE,
    )
    .get()?;
    let market = Wrapper::push_from(&chain, alice)
        .create(base, quote, 500_000, 5_000_000, 100, 100)
        .get()?;
    let book = row(crate::SERVICE, base, book_of(market));
    assert_eq!(
        (book.amount.value, book.terms, book.exists),
        (500_000, BOOK_TERMS, true)
    );
    assert_eq!(held(&chain, alice, base), 500_000);
    // Nobody but the exchange pays into a book or takes from it: not the
    // user whose funds are in it, not a stranger.
    for who in [alice, bob] {
        assert!(transfer(
            who,
            base,
            Address::own(who),
            book_of(market),
            1,
            Terms::NONE
        )
        .trace
        .error
        .is_some());
        assert!(transfer(
            who,
            base,
            book_of(market),
            Address::own(who),
            1,
            Terms::NONE
        )
        .trace
        .error
        .is_some());
        assert!(t(who)
            .getEscrow(base, book_of(market))
            .trace
            .error
            .is_some());
    }

    // PROCEEDS IN A TOKEN THE USER NEVER ACCEPTED. Carol deposits quote and
    // buys base: the exchange (which accepted base) holds it for her. That
    // is the token ledger's design: only the trustee has to have accepted.
    transfer(
        carol,
        quote,
        Address::own(carol),
        funds_of(carol),
        1_000_000,
        Terms::NONE,
    )
    .get()?;
    let (spent, got, _) = Wrapper::push_from(&chain, carol)
        .trade(market, false, 100_000, 0, 16)
        .get()?;
    assert!(spent > 0 && got > 0);
    assert_eq!(held(&chain, carol, base), got);
    let hers = row(carol, base, funds_of(carol));
    assert_eq!(
        (hers.terms, hers.exists),
        (FUNDS_TERMS, true),
        "opened under the exchange's offer, on its terms"
    );
    // The ledger asks for her acceptance when she takes it to her own
    // balance, in its words. Nothing is lost meanwhile.
    assert!(said(
        &transfer(
            carol,
            base,
            funds_of(carol),
            Address::own(carol),
            got,
            Terms::NONE
        ),
        "the account has not accepted this token"
    ));
    assert_eq!(held(&chain, carol, base), got);
    t(carol).accept(base).get()?;

    // THE WITHDRAWAL: one transfer, by the user, any part, at any time,
    // whatever its own balance says of others' deposits (ask is the default).
    transfer(
        carol,
        base,
        funds_of(carol),
        Address::own(carol),
        got - 1,
        Terms::NONE,
    )
    .get()?;
    assert_eq!(
        (held(&chain, carol, base), own_balance(carol, base)),
        (1, got - 1)
    );
    transfer(
        carol,
        base,
        funds_of(carol),
        Address::own(carol),
        1,
        Terms::NONE,
    )
    .get()?;
    // The row stays at zero (a trading balance is kept when empty).
    let emptied = row(carol, base, funds_of(carol));
    assert_eq!((emptied.amount.value, emptied.exists), (0, true));
    // More than is there is refused.
    assert!(transfer(
        alice,
        base,
        funds_of(alice),
        Address::own(alice),
        500_001,
        Terms::NONE
    )
    .trace
    .error
    .is_some());
    transfer(
        alice,
        base,
        funds_of(alice),
        Address::own(alice),
        500_000,
        Terms::NONE,
    )
    .get()?;
    assert_eq!(own_balance(alice, base), 9_500_000);
    // What is committed to the book is not in the trading balance: it
    // leaves by the exchange's actions only.
    assert_eq!(held(&chain, alice, base), 0);
    assert!(
        Wrapper::push_from(&chain, alice)
            .limit(market, false, 200, 100)
            .trace
            .error
            .is_some(),
        "nothing left to commit"
    );
    let _ = issuer;
    audit(&chain);
    Ok(())
}

// ------------------------------------------------- which tokens are held

/// THE EXCHANGE HOLDS ANY TOKEN THAT IS NOT CANCELLED: one whose issuer can
/// take, freeze and cancel, one its issuer's service answers for. What the
/// issuer may do is the risk of those who trade it. The book keeps what
/// each of its tokens is, and every market has margin.
#[psibase::test_case(packages("Exchange"))]
fn any_token_that_is_not_cancelled_is_held_and_its_markets_have_margin(
    chain: Chain,
) -> Result<(), Error> {
    people(&chain)?;
    let alice = account!("alice");
    let state_in = |market: u64, token: u32| {
        chain
            .open::<_, EscrowTable>()
            .get_index_pk()
            .get(&(market, token))
            .unwrap()
            .state
    };
    let firm = issue_token(&chain, 1_000_000_000, true, true)?;
    let plain = issue_token(&chain, 1_000_000_000, false, false)?;
    fund(&chain, alice, firm, 100_000_000)?;
    fund(&chain, alice, plain, 100_000_000)?;
    // Tokens that MAY come to be answered for by their issuer's service
    // (none is yet: this issuer has no service).
    for group in [
        Proxies::TRANSFER,
        Proxies::SET_UP,
        Proxies::READ,
        Proxies::ACCEPT,
        Proxies::TRANSFER | Proxies::ACCEPT | Proxies::SET_UP | Proxies::READ,
    ] {
        let token = proxied_token(&chain, group)?;
        fund(&chain, alice, token, 1_000_000)?;
        assert_eq!(
            Tokens::push(&chain)
                .getOffer(token, crate::SERVICE, KIND_FUNDS)
                .get()?,
            Some(FUNDS_TERMS)
        );
        let market = Wrapper::push_from(&chain, alice)
            .create(token, firm, 100_000, 100_000, 100, 100)
            .get()?;
        assert_eq!(market_row(&chain, market).margin_enabled, Some(true));
        assert_eq!(
            state_in(market, token),
            if group.has(Proxies::TRANSFER) {
                STATE_PROXIED
            } else {
                0
            },
            "group {group:?}"
        );
        assert_eq!(state_in(market, firm), STATE_FIRM);
        Wrapper::push_from(&chain, alice)
            .lend(market, false, 10_000)
            .get()?;
    }
    // A plain token, whose issuer kept every right: margin all the same.
    let market = Wrapper::push_from(&chain, alice)
        .create(plain, firm, 1_000_000, 1_000_000, 100, 100)
        .get()?;
    assert_eq!(
        (
            state_in(market, plain),
            market_row(&chain, market).margin_enabled
        ),
        (0, Some(true))
    );
    Wrapper::push_from(&chain, alice)
        .lend(market, false, 100_000)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .lend(market, true, 100_000)
        .get()?;
    // The issuer gives its rights up: `assess`, by anybody, notes it.
    for right in [
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
    ] {
        Tokens::push_from(&chain, account!("issuer"))
            .setTokenConf(plain, right)
            .get()?;
    }
    assert_eq!(state_in(market, plain), 0);
    Wrapper::push_from(&chain, account!("bob"))
        .assess(market)
        .get()?;
    assert_eq!(state_in(market, plain), STATE_FIRM);
    // A cancelled token is not taken up.
    let gone = issue_token(&chain, 1_000_000, false, false)?;
    Tokens::push_from(&chain, account!("issuer"))
        .cancel(gone, 30)
        .get()?;
    assert!(said(
        &Wrapper::push_from(&chain, alice).offer(gone),
        NOT_HELD_CANCELLED
    ));
    assert!(said(
        &Wrapper::push_from(&chain, alice).create(gone, firm, 100_000, 100_000, 100, 100),
        NOT_HELD_CANCELLED
    ));
    audit(&chain);
    Ok(())
}

/// A token whose issuer chooses its holders is held once the issuer lets
/// the exchange hold it; until then the refusal is the issuer's.
#[psibase::test_case(packages("Exchange"))]
fn a_token_whose_issuer_chooses_its_holders_is_held_once_the_exchange_is_approved(
    chain: Chain,
) -> Result<(), Error> {
    people(&chain)?;
    let (alice, issuer) = (account!("alice"), account!("issuer"));
    let listed = proxied_token(&chain, Proxies::ACCEPT)?;
    let t = Tokens::push_from(&chain, issuer);
    // The issuer chooses its holders (an allow-list: it has no service).
    t.setProxies(listed, Proxies::ACCEPT).get()?;
    let refused = Wrapper::push_from(&chain, alice).offer(listed);
    assert!(
        refused.trace.error.is_some(),
        "the exchange accepted a token it was not approved for"
    );
    assert_eq!(
        Tokens::push(&chain)
            .getOffer(listed, crate::SERVICE, KIND_FUNDS)
            .get()?,
        None
    );
    t.allowHolder(listed, crate::SERVICE).get()?;
    t.allowHolder(listed, alice).get()?;
    Wrapper::push_from(&chain, alice).offer(listed).get()?;
    let quote = issue_token(&chain, 1_000_000_000, true, true)?;
    fund(&chain, alice, listed, 10_000_000)?;
    fund(&chain, alice, quote, 10_000_000)?;
    Wrapper::push_from(&chain, alice)
        .create(listed, quote, 1_000_000, 1_000_000, 100, 100)
        .get()?;
    audit(&chain);
    Ok(())
}

/// What a firm token's issuer can still do to a book: nothing.
#[psibase::test_case(packages("Exchange"))]
fn a_firm_tokens_issuer_can_do_nothing_to_a_book(chain: Chain) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let alice = account!("alice");
    let t = Tokens::push_from(&chain, account!("issuer"));
    let before = state(&chain);
    assert!(recall(&chain, f.base, book_of(f.market), 1).is_err());
    assert!(recall(&chain, f.base, funds_of(alice), 1).is_err());
    assert!(t
        .freeze(f.base, book_of(f.market), true)
        .trace
        .error
        .is_some());
    assert!(t
        .freeze(f.base, funds_of(alice), true)
        .trace
        .error
        .is_some());
    assert!(t.cancel(f.base, 0).trace.error.is_some());
    assert!(t
        .setProxies(f.base, Proxies::TRANSFER)
        .trace
        .error
        .is_some());
    assert_eq!(state(&chain), before);
    audit(&chain);
    Ok(())
}

// ------------------------------------------------------- the recourse rule

/// A partly filled bid of Alice's at 99 in a market whose tokens their
/// issuer kept its rights over: her order owns quote (what it still
/// offers) and base (what it earned). Answers (earned base, offered quote).
fn partly_filled_bid(chain: &Chain, f: &Fixture) -> Result<(u64, u64), Error> {
    Wrapper::push_from(chain, account!("alice"))
        .limit(f.market, true, 99, 50 * 99 * 100)
        .get()?;
    Wrapper::push_from(chain, account!("trader"))
        .trade(f.market, true, 7_000, 0, 64)
        .get()?;
    let row = chain
        .open::<_, BookTable>()
        .get_index_pk()
        .get(&(f.market, true, crate::math::MAX_PRICE - 99))
        .expect("a level at 99");
    let level = chain
        .open::<_, PoolTable>()
        .get_index_pk()
        .get(&row.generation)
        .unwrap();
    assert!(
        level.incoming > 0 && level.outgoing > 0,
        "a partly filled bid: {level:?}"
    );
    audit(chain);
    Ok((level.incoming, level.outgoing))
}
/// The issuer pays `n` of its token back into a book's row, by its right
/// to pay into any address of its token.
fn pay_back(chain: &Chain, token: u32, market: u64, n: u64) -> Result<(), Error> {
    let issuer = account!("issuer");
    Tokens::push_from(chain, issuer)
        .transfer(
            token,
            Address::own(issuer),
            book_of(market),
            n.into(),
            "paid back".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .map(|_| ())
}
/// Every commitment to a market is refused, and nothing changes.
fn commitments_are_refused(chain: &Chain, f: &Fixture) {
    let before = state(chain);
    let t = Wrapper::push_from(chain, account!("trader"));
    for sell in [true, false] {
        assert!(said(
            &t.trade(f.market, sell, if sell { 1_000 } else { 100_000 }, 0, 16),
            PAUSED
        ));
    }
    for (bid, price, amount) in [(true, 95, 9_500), (false, 110, 100)] {
        assert!(said(&t.limit(f.market, bid, price, amount), PAUSED));
    }
    assert!(said(
        &Wrapper::push_from(chain, account!("lp")).addliq(f.market, 10),
        PAUSED
    ));
    assert!(said(
        &Wrapper::push_from(chain, account!("lender")).lend(f.market, false, 1_000),
        PAUSED
    ));
    assert!(said(&t.stop(f.market, true, 80, 1_000), PAUSED));
    assert!(said(&t.process(f.market), PAUSED));
    assert!(said(&t.liquidate(f.market, 4), PAUSED));
    assert_eq!(state(chain), before, "a refused action changed something");
}

/// TAKEN IN PART. The issuer takes half of what a book holds in base.
/// Nothing new enters the market. Every claim in base is paid THE SAME
/// PART of itself, whoever comes first, and the rest is written down for
/// its owner; every claim in quote is paid whole. When the issuer pays
/// the amount back, what was written down is collected in full and the
/// market trades again.
#[psibase::test_case(packages("Exchange"))]
fn taken_in_part_every_claim_in_that_token_is_paid_the_same_part_and_the_other_token_whole(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader, lp) = (
        account!("alice"),
        account!("bob"),
        account!("trader"),
        account!("lp"),
    );
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 9_000)
        .get()?;
    let (_, offered_quote) = partly_filled_bid(&chain, &f)?;
    let owed_before = native_market_balance(&chain, f.market, f.base);
    let taken = owed_before / 2;
    recall(&chain, f.base, book_of(f.market), taken)?;
    let left = owed_before - taken;
    let deficits = [(f.market, f.base, taken)];
    audit_with_deficits(&chain, &deficits);
    commitments_are_refused(&chain, &f);
    // The part every claim is paid: what is left over what is owed.
    let part_of = |n: u64| (n as u128 * left as u128 / owed_before as u128) as u64;
    let close = |paid: u64, n: u64| paid <= n && paid.abs_diff(part_of(n)) <= 1;

    // Alice collects her bid's proceeds (base alone): her part of them.
    let a = Wrapper::push_from(&chain, alice);
    let base_before = held(&chain, alice, f.base);
    let earned = a.settle(f.market, true, 99).get()?;
    let paid_alice = held(&chain, alice, f.base) - base_before;
    assert!(
        earned > 0 && close(paid_alice, earned),
        "{paid_alice} of {earned}"
    );
    assert_eq!(
        owed(&chain, alice, f.market, f.base),
        (0, earned - paid_alice)
    );
    // A liquidity provider leaves: quote whole, base its part.
    let m = market_row(&chain, f.market);
    let (lp_base, lp_quote) = (held(&chain, lp, f.base), held(&chain, lp, f.quote));
    let (out_base, out_quote) = Wrapper::push_from(&chain, lp)
        .remliq(f.market, 100_000)
        .get()?;
    assert_eq!(
        (out_base as u128, out_quote as u128),
        (
            100_000 * m.x as u128 / m.lp_supply as u128,
            100_000 * m.y as u128 / m.lp_supply as u128
        )
    );
    assert_eq!(
        held(&chain, lp, f.quote),
        lp_quote + out_quote,
        "the other token is paid whole"
    );
    let paid_lp = held(&chain, lp, f.base) - lp_base;
    assert!(
        close(paid_lp, out_base),
        "{paid_lp} of {out_base}: the same part, whoever came first"
    );
    assert_eq!(owed(&chain, lp, f.market, f.base), (0, out_base - paid_lp));
    // Orders in quote leave whole: Alice's remainder, Bob's unfilled bid.
    let quote_before = held(&chain, alice, f.quote);
    assert_eq!(a.cancel(f.market, true, 99).get()?, (offered_quote, 0));
    assert_eq!(held(&chain, alice, f.quote), quote_before + offered_quote);
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .cancel(f.market, true, 90)
            .get()?,
        (9_000, 0)
    );
    // What was written down is counted (the book's row says how much in all).
    let row = chain
        .open::<_, EscrowTable>()
        .get_index_pk()
        .get(&(f.market, f.base))
        .unwrap();
    assert_eq!(row.short, (earned - paid_alice) + (out_base - paid_lp));
    audit_with_deficits(&chain, &deficits);
    // It is not collected while the row is short, and trading balances are
    // their owners' throughout.
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    withdraw(&chain, alice, f.base, paid_alice)?;
    commitments_are_refused(&chain, &f);

    // The issuer pays back what it took: the claims are paid in full.
    pay_back(&chain, f.base, f.market, taken)?;
    audit(&chain);
    assert!(
        Wrapper::push_from(&chain, bob)
            .collect(f.market, f.base)
            .trace
            .error
            .is_some(),
        "nothing is owed to bob"
    );
    assert_eq!(a.collect(f.market, f.base).get()?, earned - paid_alice);
    assert_eq!(
        Wrapper::push_from(&chain, lp)
            .collect(f.market, f.base)
            .get()?,
        out_base - paid_lp
    );
    assert_eq!(held(&chain, lp, f.base), lp_base + out_base);
    assert_eq!(
        (
            owed(&chain, alice, f.market, f.base),
            owed(&chain, lp, f.market, f.base)
        ),
        ((0, 0), (0, 0))
    );
    assert!(
        a.collect(f.market, f.base).trace.error.is_some(),
        "collected twice"
    );
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 1_000, 0, 16)
        .get()?;
    audit(&chain);
    Ok(())
}

/// TAKEN WHOLE. The issuer takes everything a book holds in base. Every
/// claim in base is written down whole; every claim in quote is paid
/// whole; another market of the same two tokens is not touched.
#[psibase::test_case(packages("Exchange"))]
fn taken_whole_the_other_token_leaves_and_another_market_of_the_pair_is_untouched(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader, lp) = (
        account!("alice"),
        account!("bob"),
        account!("trader"),
        account!("lp"),
    );
    let other = Wrapper::push_from(&chain, bob)
        .create(f.base, f.quote, 1_000_000, 100_000_000, 100, 100)
        .get()?;
    let (earned_base, offered_quote) = partly_filled_bid(&chain, &f)?;
    let all = native_market_balance(&chain, f.market, f.base);
    recall(&chain, f.base, book_of(f.market), all)?;
    let deficits = [(f.market, f.base, all)];
    commitments_are_refused(&chain, &f);
    let a = Wrapper::push_from(&chain, alice);
    let (base_before, quote_before) = (held(&chain, alice, f.base), held(&chain, alice, f.quote));
    let (refund, earned) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    assert!(earned > 0 && earned <= earned_base);
    assert_eq!(
        (held(&chain, alice, f.base), held(&chain, alice, f.quote)),
        (base_before, quote_before + offered_quote)
    );
    assert_eq!(owed(&chain, alice, f.market, f.base), (0, earned));
    let lp_quote = held(&chain, lp, f.quote);
    let (out_base, out_quote) = Wrapper::push_from(&chain, lp)
        .remliq(f.market, 100_000)
        .get()?;
    assert_eq!(held(&chain, lp, f.quote), lp_quote + out_quote);
    assert_eq!(owed(&chain, lp, f.market, f.base), (0, out_base));
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    audit_with_deficits(&chain, &deficits);
    // The other market of the pair holds what it held and trades on.
    Wrapper::push_from(&chain, trader)
        .trade(other, true, 5_000, 0, 16)
        .get()?;
    Wrapper::push_from(&chain, trader)
        .trade(other, false, 500_000, 0, 16)
        .get()?;
    audit_with_deficits(&chain, &deficits);
    Ok(())
}

/// FROZEN, THEN UNFROZEN: the book's row. Nothing is lost, so nothing is
/// written down: a payout in that token is kept and collected when the
/// row is unfrozen; the market takes nothing new meanwhile; the other
/// token's payouts are made.
#[psibase::test_case(packages("Exchange"))]
fn a_frozen_book_row_suspends_the_market_and_keeps_its_payouts_until_it_is_unfrozen(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 9_000)
        .get()?;
    let (earned_base, offered_quote) = partly_filled_bid(&chain, &f)?;
    freeze(&chain, f.base, book_of(f.market), true)?;
    assert!(Tokens::push_from(&chain, crate::SERVICE)
        .getEscrow(f.base, book_of(f.market))
        .get()?
        .orders
        .has(Orders::FROZEN));
    commitments_are_refused(&chain, &f);
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .cancel(f.market, true, 90)
            .get()?,
        (9_000, 0)
    );
    let a = Wrapper::push_from(&chain, alice);
    let (quote_before, base_before) = (held(&chain, alice, f.quote), held(&chain, alice, f.base));
    let (refund, earned) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    assert!(earned > 0 && earned <= earned_base);
    assert_eq!(
        (held(&chain, alice, f.quote), held(&chain, alice, f.base)),
        (quote_before + offered_quote, base_before)
    );
    assert_eq!(
        owed(&chain, alice, f.market, f.base),
        (earned, 0),
        "kept, nothing written down"
    );
    audit(&chain);
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    freeze(&chain, f.base, book_of(f.market), false)?;
    assert_eq!(a.collect(f.market, f.base).get()?, earned);
    assert_eq!(held(&chain, alice, f.base), base_before + earned);
    assert_eq!(owed(&chain, alice, f.market, f.base), (0, 0));
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 1_000, 0, 16)
        .get()?;
    audit(&chain);
    Ok(())
}

/// FROZEN: one user's trading balance. Nobody else is touched; that
/// user's exit pays the other token and keeps this one until unfrozen.
#[psibase::test_case(packages("Exchange"))]
fn a_frozen_trading_balance_stops_its_owner_alone_and_not_its_other_token(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, trader) = (account!("alice"), account!("bob"), account!("trader"));
    partly_filled_bid(&chain, &f)?;
    freeze(&chain, f.base, funds_of(alice), true)?;
    // Everybody else trades on, in both tokens.
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 1_000, 0, 16)
        .get()?;
    Wrapper::push_from(&chain, bob)
        .trade(f.market, false, 10_000, 0, 16)
        .get()?;
    let a = Wrapper::push_from(&chain, alice);
    // She can neither withdraw nor commit the frozen token: the ledger's words.
    assert!(said(
        &Tokens::push_from(&chain, alice).transfer(
            f.base,
            funds_of(alice),
            Address::own(alice),
            1_u64.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE
        ),
        "this address is frozen"
    ));
    assert!(said(
        &a.limit(f.market, false, 200, 100),
        "this address is frozen"
    ));
    let (quote_before, base_before) = (held(&chain, alice, f.quote), held(&chain, alice, f.base));
    let (refund, paid) = a.cancel(f.market, true, 99).get()?;
    assert!(paid > 0);
    assert_eq!(
        (held(&chain, alice, f.quote), held(&chain, alice, f.base)),
        (quote_before + refund, base_before)
    );
    assert_eq!(owed(&chain, alice, f.market, f.base), (paid, 0));
    audit(&chain);
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    freeze(&chain, f.base, funds_of(alice), false)?;
    assert_eq!(a.collect(f.market, f.base).get()?, paid);
    assert_eq!(held(&chain, alice, f.base), base_before + paid);
    audit(&chain);
    Ok(())
}

/// CANCELLED: as taken, with nothing left. Once somebody has the market
/// take note of it (`assess`), what is owed in the cancelled token is
/// written down and the other token leaves; until then the ledger refuses
/// whatever would move the cancelled token.
#[psibase::test_case(packages("Exchange"))]
fn a_cancelled_token_is_as_taken_whole_once_the_market_is_assessed(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, bob, lp) = (account!("alice"), account!("bob"), account!("lp"));
    Wrapper::push_from(&chain, bob)
        .limit(f.market, true, 90, 9_000)
        .get()?;
    let (_, offered_quote) = partly_filled_bid(&chain, &f)?;
    Tokens::push_from(&chain, account!("issuer"))
        .cancel(f.base, 30)
        .get()?;
    let a = Wrapper::push_from(&chain, alice);
    // Not yet noted: the ledger refuses, in its words; quote alone leaves.
    assert!(said(
        &a.cancel(f.market, true, 99),
        "this token is cancelled"
    ));
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .cancel(f.market, true, 90)
            .get()?,
        (9_000, 0)
    );
    // Anybody has it noted.
    Wrapper::push_from(&chain, bob).assess(f.market).get()?;
    assert_eq!(
        chain
            .open::<_, EscrowTable>()
            .get_index_pk()
            .get(&(f.market, f.base))
            .unwrap()
            .state,
        STATE_CANCELLED
    );
    commitments_are_refused(&chain, &f);
    let quote_before = held(&chain, alice, f.quote);
    let (refund, earned) = a.cancel(f.market, true, 99).get()?;
    assert_eq!(refund, offered_quote);
    assert_eq!(held(&chain, alice, f.quote), quote_before + offered_quote);
    assert_eq!(owed(&chain, alice, f.market, f.base), (0, earned));
    let lp_quote = held(&chain, lp, f.quote);
    let (out_base, out_quote) = Wrapper::push_from(&chain, lp)
        .remliq(f.market, 1_000)
        .get()?;
    assert_eq!(held(&chain, lp, f.quote), lp_quote + out_quote);
    assert_eq!(owed(&chain, lp, f.market, f.base), (0, out_base));
    withdraw(&chain, alice, f.quote, quote_before + offered_quote)?;
    // The query service says the market is short of the cancelled token.
    let told: Value = chain
        .graphql_auth(
            crate::SERVICE,
            &format!(
                "{{market(id:{}){{baseFunded quoteFunded}} token(id:{}){{cancelled refused}}}}",
                f.market, f.base
            ),
            "",
        )
        .expect("a GraphQL reply");
    assert_eq!(
        told["data"]["market"],
        json!({"baseFunded":false,"quoteFunded":true}),
        "{told}"
    );
    assert_eq!(
        told["data"]["token"],
        json!({"cancelled":true,"refused":NOT_HELD_CANCELLED})
    );
    // What is written down in a cancelled token is never paid.
    assert!(said(&a.collect(f.market, f.base), PAUSED));
    assert!(said(
        &Wrapper::push_from(&chain, alice).create(f.base, f.quote, 100_000, 100_000, 100, 100),
        NOT_HELD_CANCELLED
    ));
    Ok(())
}

/// A TOKEN WHOSE ISSUER'S SERVICE ANSWERS FOR ITS TRANSFERS, and refuses.
/// A payout of it is never made in an action that moves anything else: it
/// is kept, and `collect` pays it in a transaction of its own. So when the
/// issuer's service refuses, that `collect` fails and nothing else: the
/// trade was made, the other token was paid, the row stays.
#[psibase::test_case(packages("Exchange", "TestIssuers"))]
fn a_proxied_tokens_refusal_fails_its_own_collect_and_leaves_the_other_token_paid(
    chain: Chain,
) -> Result<(), Error> {
    people(&chain)?;
    let (alice, bob, hostile) = (account!("alice"), account!("bob"), account!("ti-hostile"));
    let issuer_service = ti_hostile::Wrapper::push_from(&chain, hostile);
    let mode = |m: u8| issuer_service.setMode(m, 0, alice).get().unwrap();
    // The issuer's token (no decimals, 1,000 minted, transfers proxied) and
    // a firm quote token.
    let base = issuer_service.newToken().get()?;
    let quote = issue_token(&chain, 1_000_000_000, true, true)?;
    Wrapper::push_from(&chain, alice).offer(base).get()?;
    for who in [alice, bob] {
        Tokens::push_from(&chain, who).accept(base).get()?;
        Tokens::push_from(&chain, who).setState(base, 1).get()?;
        fund(&chain, who, quote, 10_000_000)?;
    }
    Tokens::push_from(&chain, hostile)
        .transfer(
            base,
            Address::own(hostile),
            Address::own(alice),
            600_u64.into(),
            "".into(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    // A deposit is the user's own transfer: it needs nothing of the exchange.
    deposit(&chain, alice, base, 600)?;
    let market = Wrapper::push_from(&chain, alice)
        .create(base, quote, 400, 4_000_000, 1, 100)
        .get()?;
    assert_eq!(
        chain
            .open::<_, EscrowTable>()
            .get_index_pk()
            .get(&(market, base))
            .unwrap()
            .state,
        STATE_PROXIED
    );

    // BOB BUYS: his quote is taken and the base he bought is KEPT for him,
    // not paid in the trade.
    let b = Wrapper::push_from(&chain, bob);
    let quote_before = held(&chain, bob, quote);
    let (spent, bought, _) = b.trade(market, false, 200_000, 0, 16).get()?;
    assert!(spent > 0 && bought > 0);
    assert_eq!(
        (held(&chain, bob, quote), held(&chain, bob, base)),
        (quote_before - spent, 0)
    );
    assert_eq!(owed(&chain, bob, market, base), (bought, 0));
    audit(&chain);
    // THE ISSUER'S SERVICE REFUSES every transfer of its token. His
    // collect fails in the issuer's words, alone; what is his stays his.
    mode(6);
    assert!(said(&b.collect(market, base), "ti-hostile: refused"));
    assert_eq!(owed(&chain, bob, market, base), (bought, 0));
    // The market goes on for everything that does not move the token by
    // itself: he buys more (kept again); he sells nothing he was not paid.
    let (_, more, _) = b.trade(market, false, 100_000, 0, 16).get()?;
    assert_eq!(owed(&chain, bob, market, base), (bought + more, 0));
    // AN EXIT THAT PAYS BOTH TOKENS under a refusing issuer. Alice has an
    // ask resting (placed while the issuer let transfers through); Bob
    // takes part of it; she cancels: her quote proceeds are PAID, her
    // unsold base is kept.
    mode(0);
    let a = Wrapper::push_from(&chain, alice);
    let price = 2 * market_row(&chain, market).y / market_row(&chain, market).x / 100;
    a.limit(market, false, price, 100).get()?;
    b.trade(market, false, 3_000_000, 0, 64).get()?;
    mode(6);
    let (a_quote, a_base) = (held(&chain, alice, quote), held(&chain, alice, base));
    let (unsold, proceeds) = a.cancel(market, false, price).get()?;
    assert!(proceeds > 0, "her ask was reached: {unsold} unsold");
    assert_eq!(
        (held(&chain, alice, quote), held(&chain, alice, base)),
        (a_quote + proceeds, a_base)
    );
    assert_eq!(owed(&chain, alice, market, base), (unsold, 0));
    audit(&chain);
    // The issuer lets transfers through again: each collects, apart.
    mode(0);
    let owed_bob = owed(&chain, bob, market, base).0;
    assert_eq!(b.collect(market, base).get()?, owed_bob);
    assert_eq!(held(&chain, bob, base), owed_bob);
    if unsold > 0 {
        assert_eq!(a.collect(market, base).get()?, unsold);
    }
    // A payout of the token ALONE is made in its action (nothing else
    // could be lost with it): Bob's bid, filled by Alice, pays him base.
    let bid = market_row(&chain, market).y / market_row(&chain, market).x / 100 - 1;
    b.limit(market, true, bid, bid * 100 * 5).get()?;
    a.trade(market, true, 50, 0, 64).get()?;
    let before = held(&chain, bob, base);
    let earned = b.settle(market, true, bid).get()?;
    assert_eq!(held(&chain, bob, base), before + earned);
    audit(&chain);
    Ok(())
}

/// MARGIN ON A TOKEN ITS ISSUER KEPT ITS RIGHTS OVER, THROUGH A TAKING. A
/// long pledges base and is advanced quote. The issuer takes half of the
/// book's base. Nothing is liquidated and nothing new is lent or borrowed.
/// The borrower repays: the debt in quote, in full, to the vault; the
/// collateral in base comes back as any claim in base does: its part now,
/// the rest written down. The lender of quote leaves whole.
#[psibase::test_case(packages("Exchange"))]
fn margin_on_a_token_its_issuer_can_take_through_a_taking(chain: Chain) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, lender) = (account!("alice"), account!("lender"));
    assert_eq!(market_row(&chain, f.market).margin_enabled, Some(true));
    let l = Wrapper::push_from(&chain, lender);
    let shares = l.lend(f.market, false, 100_000_000).get()?;
    let a = Wrapper::push_from(&chain, alice);
    let (base_start, quote_start) = (held(&chain, alice, f.base), held(&chain, alice, f.quote));
    a.borrow(f.market, true, 80, 100).get()?;
    let collateral = base_start - held(&chain, alice, f.base);
    let advanced = held(&chain, alice, f.quote) - quote_start;
    assert!(collateral > 0 && advanced > 0);
    audit(&chain);
    // The issuer takes half of the book's base, where her collateral is.
    let owed_before = native_market_balance(&chain, f.market, f.base);
    let taken = owed_before / 2;
    recall(&chain, f.base, book_of(f.market), taken)?;
    let deficits = [(f.market, f.base, taken)];
    commitments_are_refused(&chain, &f);
    assert!(said(&a.borrow(f.market, true, 80, 1), PAUSED));
    // She repays: quote leaves her balance (the whole debt), base returns
    // in part.
    let (base_before, quote_before) = (held(&chain, alice, f.base), held(&chain, alice, f.quote));
    let returned = a.repay(f.market, true, 80, 100).get()?;
    assert_eq!(returned, collateral);
    let debt = quote_before - held(&chain, alice, f.quote);
    assert!(debt >= advanced, "the debt is paid in full: {debt}");
    let paid = held(&chain, alice, f.base) - base_before;
    let part = (collateral as u128 * (owed_before - taken) as u128 / owed_before as u128) as u64;
    assert!(paid.abs_diff(part) <= 1, "{paid} of {collateral}");
    assert_eq!(
        owed(&chain, alice, f.market, f.base),
        (0, collateral - paid)
    );
    assert_eq!(market_row(&chain, f.market).debt_quote, 0);
    audit_with_deficits(&chain, &deficits);
    // The lender of the other token leaves whole, with the loan's fee.
    let lender_before = held(&chain, lender, f.quote);
    let back = l.unlend(f.market, false, shares).get()?;
    assert!(back >= 100_000_000);
    assert_eq!(held(&chain, lender, f.quote), lender_before + back);
    audit_with_deficits(&chain, &deficits);
    // Paid back by the issuer: her collateral's other part is collected.
    pay_back(&chain, f.base, f.market, taken)?;
    assert_eq!(a.collect(f.market, f.base).get()?, collateral - paid);
    assert_eq!(held(&chain, alice, f.base), base_start);
    audit(&chain);
    Ok(())
}

// ------------------------------------------------------ what a client is told

/// The query service says of a token what its issuer may do, of a trading
/// balance whether there is one, whether it is frozen and what books owe
/// its owner, and lists what is owed with what `collect` would pay NOW.
#[psibase::test_case(packages("Exchange"))]
fn graphql_says_what_a_token_is_whether_a_balance_is_open_and_what_is_owed(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, carol) = (account!("alice"), account!("carol"));
    chain.new_account(carol)?;
    let ask = |token: Option<&str>, query: &str| -> Value {
        chain
            .graphql_auth(crate::SERVICE, query, token.unwrap_or(""))
            .expect("a GraphQL reply")
    };
    // Tokens: a plain one, a firm one, one its issuer's service may answer for.
    let firm = issue_token(&chain, 1_000_000, true, true)?;
    let run_by_issuer = proxied_token(&chain, Proxies::TRANSFER | Proxies::READ)?;
    let fields = "issuer firm settings proxies mayProxy refused cancelled";
    let reply = ask(None, &format!("{{a:token(id:{}){{{fields}}} b:token(id:{firm}){{{fields}}} c:token(id:{run_by_issuer}){{{fields}}}}}", f.base));
    assert_eq!(
        reply["data"]["a"],
        json!({"issuer":"issuer","firm":false,"settings":0,"proxies":0,"mayProxy":0,"refused":"","cancelled":false}),
        "{reply}"
    );
    assert_eq!(
        reply["data"]["b"],
        json!({"issuer":"issuer","firm":true,"settings":7,"proxies":0,"mayProxy":0,"refused":"","cancelled":false})
    );
    assert_eq!(
        reply["data"]["c"],
        json!({"issuer":"issuer","firm":false,"settings":16,"proxies":0,"mayProxy":9,"refused":"","cancelled":false})
    );

    // A trading balance: none, then opened by what the exchange paid, then frozen.
    let hers = chain.login(carol, crate::SERVICE)?;
    let funds = format!(
        "{{funds(user:\"carol\",tokenIds:[{}]){{held opened frozen owed short}}}}",
        f.base
    );
    assert_eq!(
        ask(Some(&hers), &funds)["data"]["funds"][0],
        json!({"held":"0","opened":false,"frozen":false,"owed":"0","short":"0"})
    );
    fund(&chain, carol, f.quote, 1_000_000)?;
    let (_, got, _) = Wrapper::push_from(&chain, carol)
        .trade(f.market, false, 100_000, 0, 16)
        .get()?;
    assert_eq!(ask(Some(&hers), &funds)["data"]["funds"][0]["opened"], true);
    freeze(&chain, f.base, funds_of(carol), true)?;
    assert_eq!(
        ask(Some(&hers), &funds)["data"]["funds"][0],
        json!({"held":got.to_string(),"opened":true,"frozen":true,"owed":"0","short":"0"})
    );
    freeze(&chain, f.base, funds_of(carol), false)?;

    // What is owed: Alice's exit while the book is short of half its base.
    partly_filled_bid(&chain, &f)?;
    let all = native_market_balance(&chain, f.market, f.base);
    recall(&chain, f.base, book_of(f.market), all / 2)?;
    let before = held(&chain, alice, f.base);
    let (_, earned) = Wrapper::push_from(&chain, alice)
        .cancel(f.market, true, 99)
        .get()?;
    let short = earned - (held(&chain, alice, f.base) - before);
    assert!(short > 0);
    let session = chain.login(alice, crate::SERVICE)?;
    let her_funds = format!(
        "{{funds(user:\"alice\",tokenIds:[{}]){{owed short}}}}",
        f.base
    );
    assert_eq!(
        ask(Some(&session), &her_funds)["data"]["funds"][0],
        json!({"owed":"0","short":short.to_string()})
    );
    let claims = "{claims(user:\"alice\",first:10){edges{cursor node{action market side price generation base baseAmount quote quoteAmount}}}}";
    let owed_row = |reply: &Value| {
        reply["data"]["claims"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["node"]["action"] == "collect")
            .cloned()
            .unwrap_or_else(|| panic!("no collect row in {reply}"))
    };
    let row = owed_row(&ask(Some(&session), claims));
    assert_eq!(row["cursor"], format!("w:{}/{}", f.market, f.base));
    assert_eq!(
        row["node"],
        json!({"action":"collect","market":f.market.to_string(),"side":true,"price":"0","generation":f.base.to_string(),"base":f.base,"baseAmount":"0","quote":f.quote,"quoteAmount":"0"}),
        "nothing while the book is short"
    );
    assert_eq!(
        ask(
            None,
            &format!("{{market(id:{}){{baseFunded quoteFunded}}}}", f.market)
        )["data"]["market"],
        json!({"baseFunded":false,"quoteFunded":true})
    );
    // The issuer pays it back: the row says what `collect` pays.
    pay_back(&chain, f.base, f.market, all / 2)?;
    assert_eq!(
        owed_row(&ask(Some(&session), claims))["node"]["baseAmount"],
        short.to_string()
    );
    // A frozen book row is "not funded" too, and the row answers nothing again.
    freeze(&chain, f.base, book_of(f.market), true)?;
    assert_eq!(
        ask(None, &format!("{{market(id:{}){{baseFunded}}}}", f.market))["data"]["market"]
            ["baseFunded"],
        false
    );
    assert_eq!(
        owed_row(&ask(Some(&session), claims))["node"]["baseAmount"],
        "0"
    );
    freeze(&chain, f.base, book_of(f.market), false)?;
    // The page after the row: nothing more. And nobody else's rows.
    let after = ask(
        Some(&session),
        &format!(
            "{{claims(user:\"alice\",first:10,after:\"w:{}/{}\"){{edges{{cursor}}}}}}",
            f.market, f.base
        ),
    );
    assert_eq!(after["data"]["claims"]["edges"], json!([]), "{after}");
    assert!(ask(Some(&hers), claims)["errors"]
        .as_array()
        .is_some_and(|e| !e.is_empty()));
    assert_eq!(
        Wrapper::push_from(&chain, alice)
            .collect(f.market, f.base)
            .get()?,
        short
    );
    assert!(ask(Some(&session), claims)["data"]["claims"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["node"]["action"] != "collect"));
    audit(&chain);
    Ok(())
}
