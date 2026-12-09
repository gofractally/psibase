//! On a simulated chain: a new symbol is told to everybody, and its NFT
//! is offered to the account it was created for, who is told by the nft
//! service.

#![allow(non_snake_case)]

use crate::events::{self, Event};
use crate::Wrapper;
use event_wire::Audience;

/// What a service streams goes out as UI events. A block also holds the
/// services' history events, which the node stores and streams to nobody.
const STREAMED: u32 = event_wire::Kind::Ui as u32;
use psibase::services::nft;
use psibase::*;

#[psibase::test_case(packages("Symbol"))]
fn a_new_symbol_is_public_and_its_nft_is_offered(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    chain.finish_block();
    chain.take_events();

    // The symbol service creates one for alice without payment.
    let symbol = account!("abc");
    Wrapper::push_from(&chain, Wrapper::SERVICE).admin_create(symbol, alice).get()?;
    chain.finish_block();
    let emitted = chain.take_events();

    let ours: Vec<(Audience, Event)> = emitted
        .iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == STREAMED)
        .map(|e| {
            let (audience, body) = event_wire::unpack(&e.event).unwrap();
            let (_, event) = events::unpack_body(body).unwrap();
            (audience, event)
        })
        .collect();
    let record = Wrapper::push(&chain).getSymbol(symbol).get()?;
    assert_eq!(
        ours,
        vec![(
            Audience::Public,
            Event::Created { symbol: symbol.value, nft: record.ownerNft, recipient: alice.value }
        )]
    );

    // The nft service told the symbol service of the mint, and both
    // parties of the offer; nobody else.
    let theirs: Vec<(Audience, ::nft::events::Event)> = emitted
        .iter()
        .filter(|e| e.service == nft::SERVICE && e.kind == STREAMED)
        .map(|e| {
            let (audience, body) = event_wire::unpack(&e.event).unwrap();
            (audience, ::nft::events::unpack_body(body).unwrap().1)
        })
        .collect();
    let service = Wrapper::SERVICE.value;
    assert_eq!(theirs.len(), 2);
    assert_eq!(theirs[0].0, Audience::of(&[service]));
    assert!(matches!(theirs[0].1, ::nft::events::Event::Minted { .. }));
    assert_eq!(theirs[1].0, Audience::of(&[service, alice.value]));
    assert!(matches!(theirs[1].1, ::nft::events::Event::Offered { .. }));

    // A contract that buys a symbol finds the NFT's number with getSymbol
    // and accepts it itself; here alice does.
    nft::Wrapper::push_from(&chain, alice).debit(record.ownerNft, "".into()).get()?;
    let owner = nft::Wrapper::push(&chain).getNft(record.ownerNft).get()?.unwrap().owner;
    assert_eq!(owner, alice);
    Ok(())
}

/// The symbol's NFT, accepted by `owner`.
fn own_symbol(chain: &Chain, name: AccountNumber, owner: AccountNumber) -> Result<u32, psibase::Error> {
    Wrapper::push_from(chain, Wrapper::SERVICE).admin_create(name, owner).get()?;
    let nft_id = Wrapper::push(chain).getSymbol(name).get()?.ownerNft;
    nft::Wrapper::push_from(chain, owner).debit(nft_id, "".into()).get()?;
    Ok(nft_id)
}

fn owner_of(chain: &Chain, nft_id: u32) -> AccountNumber {
    nft::Wrapper::push(chain).getNft(nft_id).get().unwrap().unwrap().owner
}

fn refusal(result: ChainEmptyResult) -> String {
    result.trace.error_text().unwrap_or_default()
}

#[psibase::test_case(packages("Symbol"))]
fn a_symbol_goes_on_a_token_and_comes_off(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let cfe = account!("cfe");
    let tea = account!("tea");
    let cfe_nft = own_symbol(&chain, cfe, alice)?;
    let tea_nft = own_symbol(&chain, tea, bob)?;

    let tokens = ::tokens::Wrapper::push_from(&chain, alice);
    let token = tokens.create(psibase::services::token_types::Precision::new(4).unwrap(), 1_000_000.into()).get()?;
    let read = Wrapper::push(&chain);
    assert_eq!(read.getAssigned(token).get()?, None);

    let a = Wrapper::push_from(&chain, alice);
    // Not before the symbol's NFT is on offer to the symbol service.
    assert!(refusal(a.assign(token, cfe)).contains("offer the symbol's NFT"));
    // Not with a symbol somebody else has put on offer.
    nft::Wrapper::push_from(&chain, bob).credit(tea_nft, Wrapper::SERVICE, "".into()).get()?;
    assert!(refusal(a.assign(token, tea)).contains("not on offer from the token's owner"));
    // Not on a token somebody else owns.
    assert!(refusal(Wrapper::push_from(&chain, bob).assign(token, tea)).contains("only the token's owner"));

    chain.finish_block();
    chain.take_events();
    nft::Wrapper::push_from(&chain, alice).credit(cfe_nft, Wrapper::SERVICE, "".into()).get()?;
    a.assign(token, cfe).get()?;
    assert_eq!(read.getAssigned(token).get()?, Some(cfe));
    assert_eq!(read.getTokenOf(cfe).get()?, Some(token));
    // The symbol service holds the NFT while the symbol is in use.
    assert_eq!(owner_of(&chain, cfe_nft), Wrapper::SERVICE);
    // Everybody is told.
    chain.finish_block();
    let ours: Vec<_> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == STREAMED)
        .map(|e| {
            let (audience, body) = event_wire::unpack(&e.event).unwrap();
            (audience, events::unpack_body(body).unwrap().1)
        })
        .collect();
    assert_eq!(ours, vec![(Audience::Public, Event::Assigned { symbol: cfe.value, token })]);
    // The token service was told, and keeps the symbol with the token.
    let symbol_on = |token: u32| ::tokens::Wrapper::push(&chain).getToken(token).get().unwrap().unwrap().symbol;
    assert_eq!(symbol_on(token), cfe);

    // One symbol per token, one token per symbol.
    let second = tokens.create(psibase::services::token_types::Precision::new(0).unwrap(), 10.into()).get()?;
    assert!(refusal(a.assign(second, cfe)).contains("symbol is already in use"));

    // Off again: the NFT is offered back, and is alice's once she accepts.
    assert!(refusal(Wrapper::push_from(&chain, bob).unassign(token)).contains("only the token's owner"));
    a.unassign(token).get()?;
    assert_eq!(read.getAssigned(token).get()?, None);
    assert_eq!(symbol_on(token).value, 0);
    assert_eq!(owner_of(&chain, cfe_nft), Wrapper::SERVICE);
    nft::Wrapper::push_from(&chain, alice).debit(cfe_nft, "".into()).get()?;
    assert_eq!(owner_of(&chain, cfe_nft), alice);

    // And it can go on another token.
    nft::Wrapper::push_from(&chain, alice).credit(cfe_nft, Wrapper::SERVICE, "".into()).get()?;
    a.assign(second, cfe).get()?;
    assert_eq!(read.getTokenOf(cfe).get()?, Some(second));
    assert_eq!(symbol_on(second), cfe);
    // Nobody but the symbol service names a token, not even its owner.
    let named = ::tokens::Wrapper::push_from(&chain, alice).setSymbol(second, Some(tea));
    assert!(named.trace.error_text().unwrap_or_default().contains("not authorized"), "{:?}", named.trace.error_text());
    Ok(())
}

#[psibase::test_case(packages("Symbol"))]
fn a_token_and_its_symbol_in_one_action(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    chain.new_account(alice)?;
    let cfe = account!("cfe");
    let cfe_nft = own_symbol(&chain, cfe, alice)?;

    // One action: the token is created for alice, its ownership accepted,
    // the symbol's NFT offered and taken, and the symbol put on the token.
    // Without alice's say-so the symbol service may not act as her.
    let refused = Wrapper::push_from(&chain, alice).newToken(cfe, psibase::services::token_types::Precision::new(2).unwrap(), 5000.into());
    assert!(refused.trace.error_text().unwrap_or_default().contains("not authorized"));

    // With it: alice sends the action through transact.runAs and lists
    // what the symbol service may do as her while it runs.
    use psibase::services::transact::{ServiceMethod, Wrapper as Transact};
    let method = |service: AccountNumber, method: &str| ServiceMethod {
        service,
        method: MethodNumber::from(method),
    };
    let action = Wrapper::pack_from_to(alice, Wrapper::SERVICE).newToken(cfe, psibase::services::token_types::Precision::new(2).unwrap(), 5000.into());
    Transact::push_from(&chain, alice)
        .runAs(
            action,
            vec![
                method(::tokens::Wrapper::SERVICE, "create"),
                method(nft::SERVICE, "debit"),
                method(nft::SERVICE, "credit"),
            ],
        )
        .get()?;
    let token = Wrapper::push(&chain).getTokenOf(cfe).get()?.expect("the symbol is on a token");
    let row = ::tokens::Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert_eq!(row.precision, 2);
    assert_eq!(row.issuer, alice, "the token's issuer is the account it was created as");
    assert_eq!(Wrapper::push(&chain).getAssigned(token).get()?, Some(cfe));
    assert_eq!(row.symbol, cfe);
    assert_eq!(owner_of(&chain, cfe_nft), Wrapper::SERVICE);
    // The symbol is in use: nobody holds it to put on another token. (The
    // offer was made as alice from inside the action, so the nft service
    // told the symbol service of it while the action ran.)
    assert_eq!(recorded(&chain), vec![]);
    assert_eq!(in_truth(&chain, &[cfe]), vec![]);
    // Alice can use the token at once.
    ::tokens::Wrapper::push_from(&chain, alice).mint(token, 100.into(), "".into()).get()?;
    Ok(())
}

#[psibase::test_case(packages("Symbol"))]
fn a_symbol_is_bought_in_the_networks_token_and_put_on_a_token(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use ::tokens::Address;
    let alice = account!("alice");
    let bob = account!("bob");
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let cfe = account!("cfe");

    // The token symbols are sold for: alice makes one, and the symbol
    // service names it below.
    let tokens = ::tokens::Wrapper::push_from(&chain, alice);
    let places = |n: u8| psibase::services::token_types::Precision::new(n).unwrap();
    let net = tokens.create(places(2), 1_000_000_000.into()).get()?;
    tokens.mint(net, 100_000.into(), "".into()).get()?;
    let read_tokens = ::tokens::Wrapper::push(&chain);
    // Before it is named, nothing can be bought this way.
    let mine = tokens.create(places(4), 1_000_000.into()).get()?;
    let a = Wrapper::push_from(&chain, alice);
    // Only the symbol service says which token it sells for.
    assert!(refusal(a.setSaleToken(net)).contains("only symbols account"));
    let own = Wrapper::push_from(&chain, Wrapper::SERVICE);
    assert!(refusal(own.setSaleToken(99)).contains("token not found"));
    assert_eq!(Wrapper::push(&chain).getSaleToken().get()?, 0);
    own.setSaleToken(net).get()?;
    assert_eq!(Wrapper::push(&chain).getSaleToken().get()?, net);
    // With nothing on sale it may still be changed: the offer in the
    // earlier token is withdrawn and one in the new token is opened.
    // Naming the token it already is changes nothing.
    own.setSaleToken(mine).get()?;
    assert_eq!(read_tokens.getOffer(net, Wrapper::SERVICE, crate::PAYMENT).get()?, None);
    assert_eq!(read_tokens.getOffer(mine, Wrapper::SERVICE, crate::PAYMENT).get()?, Some(1 | 2));
    own.setSaleToken(net).get()?;
    own.setSaleToken(net).get()?;
    assert_eq!(read_tokens.getOffer(mine, Wrapper::SERVICE, crate::PAYMENT).get()?, None);
    assert_eq!(Wrapper::push(&chain).getSaleToken().get()?, net);
    // Three letters go on sale at 50.00, which also opens the service to
    // payments in that token.
    assert!(refusal(a.buyFor(mine, cfe, 5000.into())).contains("not for sale"));
    Wrapper::push_from(&chain, Wrapper::SERVICE).sellLength(3, 5000.into(), 24, 5000.into()).get()?;
    // With a length priced in it, the token cannot be changed: its price
    // is an amount of that token. Naming the same token is still nothing.
    assert!(refusal(own.setSaleToken(mine)).contains("priced in token #"));
    own.setSaleToken(net).get()?;
    assert_eq!(Wrapper::push(&chain).getSaleToken().get()?, net);
    let paid_in = Address { trustee: Wrapper::SERVICE, beneficiary: alice, kind: crate::PAYMENT, tag: String::new() };
    assert_eq!(read_tokens.getOffer(net, Wrapper::SERVICE, crate::PAYMENT).get()?, Some(1 | 2));

    // Not without paying in: nothing is pulled from a balance.
    assert!(refusal(a.buyFor(mine, cfe, 5000.into())).contains("insufficient"));
    // Alice pays in 60.00, a transfer of her own, and offers at most 49.99.
    tokens.transfer(net, Address::own(alice), paid_in.clone(), 6000.into(), "".into(), vec![], 0, 0).get()?;
    assert!(refusal(a.buyFor(mine, cfe, 4999.into())).contains("more than the 4999 offered"));
    // Not for a token somebody else owns, and bob has paid nothing in.
    assert!(refusal(Wrapper::push_from(&chain, bob).buyFor(mine, cfe, 5000.into())).contains("only the token's owner"));

    chain.finish_block();
    chain.take_events();
    a.buyFor(mine, cfe, 5000.into()).get()?;
    // The symbol is on the token, and the token service has it.
    let read = Wrapper::push(&chain);
    assert_eq!(read.getAssigned(mine).get()?, Some(cfe));
    assert_eq!(read.getTokenOf(cfe).get()?, Some(mine));
    assert_eq!(read_tokens.getToken(mine).get()?.unwrap().symbol, cfe);
    // Everybody is told of the new symbol and of where it is.
    chain.finish_block();
    let ours: Vec<_> = chain
        .take_events()
        .into_iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == STREAMED)
        .map(|e| events::unpack_body(event_wire::unpack(&e.event).unwrap().1).unwrap().1)
        .collect();
    let nft = read.getSymbol(cfe).get()?.ownerNft;
    assert_eq!(
        ours,
        vec![
            Event::Created { symbol: cfe.value, nft, recipient: Wrapper::SERVICE.value },
            Event::Assigned { symbol: cfe.value, token: mine },
        ]
    );
    // The symbol service holds the NFT, as for every symbol on a token,
    // and nobody holds the symbol to put on another.
    assert_eq!(owner_of(&chain, nft), Wrapper::SERVICE);
    assert_eq!(recorded(&chain), vec![]);
    // The price went to the symbol service; the rest is still alice's.
    // (A balance is read by its own account: the ledger tells nobody else.)
    let symbol_reads = ::tokens::Wrapper::push_from(&chain, Wrapper::SERVICE);
    assert_eq!(symbol_reads.getBalance(net, Wrapper::SERVICE).get()?.value, 5000);
    assert_eq!(tokens.getBalance(net, alice).get()?.value, 94_000);
    tokens.transfer(net, paid_in, Address::own(alice), 1000.into(), "".into(), vec![], 0, 0).get()?;
    assert_eq!(tokens.getBalance(net, alice).get()?.value, 95_000);

    // It is taken: not bought again, for this token or another.
    let second = tokens.create(psibase::services::token_types::Precision::new(0).unwrap(), 10.into()).get()?;
    assert!(refusal(a.buyFor(second, cfe, 5000.into())).contains("Symbol already exists"));
    assert!(refusal(a.buyFor(mine, account!("tea"), 9000.into())).contains("token already has a symbol"));

    // Taken off, it is offered to alice like any other, and can go on
    // another token of hers.
    a.unassign(mine).get()?;
    assert_eq!(read_tokens.getToken(mine).get()?.unwrap().symbol.value, 0);
    assert_eq!(recorded(&chain), vec![(alice, true, cfe)]);
    assert_eq!(recorded(&chain), in_truth(&chain, &[cfe]));
    nft::Wrapper::push_from(&chain, alice).debit(nft, "".into()).get()?;
    assert_eq!(owner_of(&chain, nft), alice);
    nft::Wrapper::push_from(&chain, alice).credit(nft, Wrapper::SERVICE, "".into()).get()?;
    a.assign(second, cfe).get()?;
    assert_eq!(read.getTokenOf(cfe).get()?, Some(second));
    Ok(())
}

// A symbol is bought with no token to put it on: `create`. The price comes
// out of what the buyer has paid in to the symbol service, in the token it
// sells for; nothing is pulled from a balance, and what is not spent stays
// the buyer's. (These were the C++ test's scenarios, which paid through the
// old `tokens` service.)
#[psibase::test_case(packages("Symbol"))]
fn a_symbol_is_bought_with_no_token_to_put_it_on(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use ::tokens::Address;
    let (alice, bob) = (account!("alice"), account!("bob"));
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let (abc, def) = (account!("abc"), account!("def"));
    let a = Wrapper::push_from(&chain, alice);
    let b = Wrapper::push_from(&chain, bob);
    let own = Wrapper::push_from(&chain, Wrapper::SERVICE);

    // Nothing is for sale before the service has named a token and a
    // length has a price in it.
    assert!(refusal(own.sellLength(3, 2500.into(), 24, 2500.into())).contains("name the token symbols are sold in first"));
    let tokens = ::tokens::Wrapper::push_from(&chain, alice);
    let net = tokens.create(psibase::services::token_types::Precision::new(2).unwrap(), 1_000_000_000.into()).get()?;
    tokens.mint(net, 100_000.into(), "".into()).get()?;
    own.setSaleToken(net).get()?;
    assert!(refusal(a.create(abc)).contains("not for sale"));
    own.sellLength(3, 2500.into(), 24, 2500.into()).get()?;

    // What cannot be a symbol, whoever pays.
    for bad in [account!("ab1"), account!("ab"), account!("abcdefgh")] {
        let refused = refusal(a.create(bad));
        assert!(
            refused.contains("lowercase alphabetic") || refused.contains("not for sale"),
            "{bad} was not refused as a symbol: {refused:?}",
        );
    }

    // Not without paying in: nothing is pulled from alice's balance.
    let paid_in = |who: AccountNumber| Address { trustee: Wrapper::SERVICE, beneficiary: who, kind: crate::PAYMENT, tag: String::new() };
    let held = |who: AccountNumber| ::tokens::Wrapper::push_from(&chain, who).getEscrow(net, paid_in(who)).get().unwrap().amount.value;
    assert!(refusal(a.create(abc)).contains("insufficient"));
    assert_eq!(tokens.getBalance(net, alice).get()?.value, 100_000);

    // Alice pays in 60.00 and buys: 25.00 is taken, 35.00 is still hers.
    tokens.transfer(net, Address::own(alice), paid_in(alice), 6000.into(), "".into(), vec![], 0, 0).get()?;
    a.create(abc).get()?;
    assert_eq!(held(alice), 3500);
    assert_eq!(::tokens::Wrapper::push_from(&chain, Wrapper::SERVICE).getBalance(net, Wrapper::SERVICE).get()?.value, 2500);
    // The symbol exists and its NFT is offered to her; she takes it.
    let nft_id = Wrapper::push(&chain).getSymbol(abc).get()?.ownerNft;
    assert_ne!(nft_id, 0);
    assert_eq!(recorded(&chain), vec![(alice, true, abc)]);
    nft::Wrapper::push_from(&chain, alice).debit(nft_id, "".into()).get()?;
    assert_eq!(owner_of(&chain, nft_id), alice);
    assert_eq!(recorded(&chain), vec![(alice, false, abc)]);

    // It is taken: not bought again, by her or by anybody.
    assert!(refusal(a.create(abc)).contains("Symbol already exists"));
    assert!(refusal(b.create(abc)).contains("Symbol already exists"));
    // Bob has paid nothing in; with 25.00 paid in he buys another, at the
    // same price (fewer were sold than the day's target).
    assert!(refusal(b.create(def)).contains("insufficient"));
    // (Bob accepts the token, state 1, so that what alice sends him lands
    // and does not wait for him.)
    ::tokens::Wrapper::push_from(&chain, bob).accept(net).get()?;
    ::tokens::Wrapper::push_from(&chain, bob).setState(net, 1).get()?;
    tokens.transfer(net, Address::own(alice), Address::own(bob), 2500.into(), "".into(), vec![], 0, 0).get()?;
    ::tokens::Wrapper::push_from(&chain, bob).transfer(net, Address::own(bob), paid_in(bob), 2500.into(), "".into(), vec![], 0, 0).get()?;
    b.create(def).get()?;
    assert_eq!(held(bob), 0);
    assert_eq!(held(alice), 3500);

    // What she did not spend is hers to take back.
    tokens.transfer(net, paid_in(alice), Address::own(alice), 3500.into(), "".into(), vec![], 0, 0).get()?;
    assert_eq!(held(alice), 0);

    // The symbol is the NFT's holder's: given to bob, the symbol's record
    // is what it was and bob holds it; burned, the record stays and nobody
    // holds it.
    let before = Wrapper::push(&chain).getSymbol(abc).get()?;
    nft::Wrapper::push_from(&chain, alice).transfer(nft_id, bob, "".into()).get()?;
    assert_eq!(owner_of(&chain, nft_id), bob);
    let after = Wrapper::push(&chain).getSymbol(abc).get()?;
    assert_eq!((after.symbolId, after.ownerNft), (before.symbolId, before.ownerNft));
    nft::Wrapper::push_from(&chain, bob).burn(nft_id).get()?;
    let burned = Wrapper::push(&chain).getSymbol(abc).get()?;
    assert_eq!((burned.symbolId, burned.ownerNft), (before.symbolId, before.ownerNft));
    assert_eq!(recorded(&chain), in_truth(&chain, &[abc, def]));
    Ok(())
}

/// The symbol service's record of who holds which symbol, whole: (account,
/// offered, symbol) in the table's order.
fn recorded(chain: &Chain) -> Vec<(AccountNumber, bool, AccountNumber)> {
    let none = AccountNumber::new(0);
    let all = AccountNumber::new(u64::MAX);
    chain
        .open::<_, crate::tables::HeldTable>()
        .get_index_pk()
        .range((none, false, none)..=(all, true, all))
        .map(|row| (row.account, row.offered, row.symbolId))
        .collect()
}

/// What that record should say, from what the nft service says of each
/// symbol's NFT now: its owner holds it and the account it is on offer to
/// has been offered it. The symbol service has no row of its own, and a
/// symbol whose NFT is gone has none.
fn in_truth(chain: &Chain, symbols: &[AccountNumber]) -> Vec<(AccountNumber, bool, AccountNumber)> {
    let service = Wrapper::SERVICE;
    let mut rows = Vec::new();
    for &symbol in symbols {
        let id = Wrapper::push(chain).getSymbol(symbol).get().unwrap().ownerNft;
        let Some(nft) = nft::Wrapper::push(chain).getNft(id).get().unwrap() else {
            continue;
        };
        rows.push((nft.owner, false, symbol));
        // The symbol service is the issuer: it is told of any offer.
        if let Some(offer) = nft::Wrapper::push_from(chain, service).getCredRecord(id).get().unwrap() {
            rows.push((offer.debitor, true, symbol));
        }
    }
    rows.retain(|row| row.0 != service);
    rows.sort_by_key(|&(account, offered, symbol)| (account.value, offered, symbol.value));
    rows
}

// The symbol service keeps, for every account, the symbols it owns and the
// symbols it has been offered, as their NFTs move: by its own act and by
// anybody else's (which the nft service tells it of). After each kind of
// movement the record is what the nft service would say if it were asked
// about every symbol.
#[psibase::test_case(packages("Symbol"))]
fn who_holds_which_symbol_is_kept_as_the_nfts_move(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    let (abc, def) = (account!("abc"), account!("def"));
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let symbols = [abc, def];
    let own = Wrapper::push_from(&chain, Wrapper::SERVICE);
    let nfts = |who: AccountNumber| nft::Wrapper::push_from(&chain, who);
    let mut step = 0;
    let mut check = |expected: Vec<(AccountNumber, bool, AccountNumber)>| {
        step += 1;
        let mut expected = expected;
        expected.sort_by_key(|&(account, offered, symbol)| (account.value, offered, symbol.value));
        let mut found = recorded(&chain);
        found.sort_by_key(|&(account, offered, symbol)| (account.value, offered, symbol.value));
        assert_eq!(found, expected, "step {step}: the record is not what was expected");
        assert_eq!(found, in_truth(&chain, &symbols), "step {step}: the record is not what nft says");
    };

    // Made for alice: offered to her (the symbol service's own act).
    own.admin_create(abc, alice).get()?;
    own.admin_create(def, alice).get()?;
    let abc_nft = Wrapper::push(&chain).getSymbol(abc).get()?.ownerNft;
    let def_nft = Wrapper::push(&chain).getSymbol(def).get()?.ownerNft;
    check(vec![(alice, true, abc), (alice, true, def)]);
    // She takes one (her act: nft tells the symbol service).
    nfts(alice).debit(abc_nft, "".into()).get()?;
    check(vec![(alice, false, abc), (alice, true, def)]);
    // She offers it to bob: it is still hers, and his to take.
    nfts(alice).credit(abc_nft, bob, "".into()).get()?;
    check(vec![(alice, false, abc), (bob, true, abc), (alice, true, def)]);
    // She takes the offer back.
    nfts(alice).uncredit(abc_nft, "".into()).get()?;
    check(vec![(alice, false, abc), (alice, true, def)]);
    // She offers it again and bob takes it.
    nfts(alice).credit(abc_nft, bob, "".into()).get()?;
    nfts(bob).debit(abc_nft, "".into()).get()?;
    check(vec![(bob, false, abc), (alice, true, def)]);
    // Bob gives it back in one action (alice takes what she is given at once).
    nfts(bob).transfer(abc_nft, alice, "".into()).get()?;
    check(vec![(alice, false, abc), (alice, true, def)]);

    // On a token: the symbol service holds it, and nobody could put it on
    // another.
    let token = ::tokens::Wrapper::push_from(&chain, alice)
        .create(psibase::services::token_types::Precision::new(2).unwrap(), 1000.into())
        .get()?;
    nfts(alice).credit(abc_nft, Wrapper::SERVICE, "".into()).get()?;
    check(vec![(alice, false, abc), (alice, true, def)]);
    Wrapper::push_from(&chain, alice).assign(token, abc).get()?;
    check(vec![(alice, true, def)]);
    // Off the token: offered back to its owner (the service's own act),
    // who takes it.
    Wrapper::push_from(&chain, alice).unassign(token).get()?;
    check(vec![(alice, true, abc), (alice, true, def)]);
    // Put on again while it is still on offer to her: this one action,
    // nothing of the nft service's from her. Nobody else can: the offer
    // is hers, and the token must be the sender's own.
    let bobs = ::tokens::Wrapper::push_from(&chain, bob)
        .create(psibase::services::token_types::Precision::new(2).unwrap(), 1000.into())
        .get()?;
    assert!(refusal(Wrapper::push_from(&chain, bob).assign(bobs, abc)).contains("not on offer from the token's owner"));
    Wrapper::push_from(&chain, alice).assign(token, abc).get()?;
    check(vec![(alice, true, def)]);
    assert_eq!(owner_of(&chain, abc_nft), Wrapper::SERVICE);
    assert!(nfts(Wrapper::SERVICE).getCredRecord(abc_nft).get()?.is_none(), "the offer was withdrawn");
    Wrapper::push_from(&chain, alice).unassign(token).get()?;
    check(vec![(alice, true, abc), (alice, true, def)]);
    nfts(alice).debit(abc_nft, "".into()).get()?;
    check(vec![(alice, false, abc), (alice, true, def)]);

    // Burned: nobody holds it any more.
    nfts(alice).debit(def_nft, "".into()).get()?;
    nfts(alice).burn(def_nft).get()?;
    check(vec![(alice, false, abc)]);

    // Only the nft service says that an NFT moved: anybody else is refused
    // and nothing changes.
    for liar in [alice, bob, Wrapper::SERVICE] {
        let taken = psibase::services::nft::notify::TAKEN;
        let refused = Wrapper::push_from(&chain, liar).nftMoved(abc_nft, taken, alice, bob);
        assert!(refusal(refused).contains("not authorized"), "{liar} was believed");
    }
    check(vec![(alice, false, abc)]);
    Ok(())
}

// A symbol offered to an account and not accepted yet is listed for that
// account in a request that carries its own session, and for nobody else.
// Once it is accepted the account owns it, and who owns a symbol is public.
#[psibase::test_case(packages("Symbol"))]
fn a_symbol_on_offer_is_listed_for_the_account_it_is_offered_to(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob) = (account!("alice"), account!("bob"));
    let (abc, own, zed) = (account!("abc"), account!("own"), account!("zed"));
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    // The symbol service makes three for alice: their NFTs are offered to
    // her. She takes one.
    for symbol in [zed, abc, own] {
        Wrapper::push_from(&chain, Wrapper::SERVICE).admin_create(symbol, alice).get()?;
    }
    let nft_of = |symbol: AccountNumber| Wrapper::push(&chain).getSymbol(symbol).get().unwrap().ownerNft;
    nft::Wrapper::push_from(&chain, alice).debit(nft_of(own), "".into()).get()?;
    chain.finish_block();

    // An answer of the query service to `asker` (nobody for `None`), whose
    // session was opened at the app `at`.
    let ask = |asker: Option<AccountNumber>, at: AccountNumber, query: &str| -> Result<serde_json::Value, psibase::Error> {
        let token = match asker {
            Some(account) => chain.login(account, at)?,
            None => String::new(),
        };
        let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, &token)?;
        assert!(reply["errors"].is_null(), "{asker:?} was refused: {reply}");
        Ok(reply["data"].clone())
    };
    // What it lists as alice's: (symbol, offered), in the list's order.
    let listed = |asker: Option<AccountNumber>, at: AccountNumber, page: &str| -> Result<Vec<(String, bool)>, psibase::Error> {
        let query = format!(r#"{{ freeSymbols(user: "{alice}"{page}) {{ edges {{ node {{ symbol nft offered }} }} pageInfo {{ hasNextPage endCursor }} }} }}"#);
        Ok(ask(asker, at, &query)?["freeSymbols"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| (edge["node"]["symbol"].as_str().unwrap().to_string(), edge["node"]["offered"].as_bool().unwrap()))
            .collect())
    };
    let row = |symbol: AccountNumber, offered: bool| (symbol.to_string(), offered);
    // The list's order within what is owned and within what is offered is
    // the table's: by the symbol's number.
    let in_order = |mut symbols: Vec<AccountNumber>| {
        symbols.sort_by_key(|symbol| symbol.value);
        symbols
    };
    // To alice: what she owns, then what she has been offered.
    let offered = in_order(vec![abc, zed]);
    let hers = vec![row(own, false), row(offered[0], true), row(offered[1], true)];
    assert_eq!(listed(Some(alice), Wrapper::SERVICE, "")?, hers);
    // A session is the account's wherever on this network it was opened: a
    // plugin asks with the session of the app whose page the user is on
    // (the wallet's, when the wallet lists the symbols to choose from).
    assert_eq!(listed(Some(alice), ::tokens::Wrapper::SERVICE, "")?, hers);
    // Anybody else is shown what she owns and nothing she has been offered:
    // somebody signed in as another account, and somebody not signed in.
    assert_eq!(listed(Some(bob), Wrapper::SERVICE, "")?, vec![row(own, false)]);
    assert_eq!(listed(None, Wrapper::SERVICE, "")?, vec![row(own, false)]);

    // It is a connection: a page, and the page after it.
    let first_two = format!(r#"{{ freeSymbols(user: "{alice}", first: 2) {{ edges {{ node {{ symbol }} }} pageInfo {{ hasNextPage endCursor }} }} }}"#);
    let page = ask(Some(alice), Wrapper::SERVICE, &first_two)?["freeSymbols"].clone();
    assert_eq!(page["edges"].as_array().unwrap().len(), 2);
    assert_eq!(page["pageInfo"]["hasNextPage"], true);
    let after = format!(r#", first: 2, after: "{}""#, page["pageInfo"]["endCursor"].as_str().unwrap());
    assert_eq!(listed(Some(alice), Wrapper::SERVICE, &after)?, vec![row(offered[1], true)]);

    // One symbol, looked up by its name: told as the list is.
    let one = |asker: Option<AccountNumber>, symbol: AccountNumber| -> Result<serde_json::Value, psibase::Error> {
        let query = format!(r#"{{ freeSymbol(user: "{alice}", symbol: "{symbol}") {{ symbol nft offered }} }}"#);
        Ok(ask(asker, Wrapper::SERVICE, &query)?["freeSymbol"].clone())
    };
    assert_eq!(one(Some(alice), abc)?["offered"], true);
    assert_eq!(one(Some(alice), abc)?["nft"], nft_of(abc));
    assert!(one(Some(bob), abc)?.is_null(), "bob was told of an offer to alice");
    assert!(one(None, abc)?.is_null(), "nobody was told of an offer to alice");
    assert_eq!(one(None, own)?["offered"], false);
    assert!(one(Some(alice), account!("nosuch"))?.is_null());

    // And the nft service tells the offer to its two accounts (the symbol
    // service, which is the issuer too, and alice), and refuses bob.
    for asker in [alice, Wrapper::SERVICE] {
        let offer = nft::Wrapper::push_from(&chain, asker).getCredRecord(nft_of(abc)).get()?;
        assert_eq!(offer.map(|offer| offer.debitor), Some(alice), "{asker}");
    }
    assert!(nft::Wrapper::push_from(&chain, bob).getCredRecord(nft_of(abc)).trace.error_text().is_some_and(|e| e.contains("not authorized")));

    // Alice accepts the rest. She owns them, and anybody is told so.
    for symbol in [abc, zed] {
        nft::Wrapper::push_from(&chain, alice).debit(nft_of(symbol), "".into()).get()?;
    }
    chain.finish_block();
    let owned: Vec<_> = in_order(vec![abc, own, zed]).into_iter().map(|symbol| row(symbol, false)).collect();
    for asker in [Some(alice), Some(bob), None] {
        assert_eq!(listed(asker, Wrapper::SERVICE, "")?, owned, "{asker:?}");
    }
    Ok(())
}
