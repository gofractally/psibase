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

    let tokens = ::tokens2::Wrapper::push_from(&chain, alice);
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
    let symbol_on = |token: u32| ::tokens2::Wrapper::push(&chain).getToken(token).get().unwrap().unwrap().symbol;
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
    let named = ::tokens2::Wrapper::push_from(&chain, alice).setSymbol(second, Some(tea));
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
                method(::tokens2::Wrapper::SERVICE, "create"),
                method(nft::SERVICE, "debit"),
                method(nft::SERVICE, "credit"),
            ],
        )
        .get()?;
    let token = Wrapper::push(&chain).getTokenOf(cfe).get()?.expect("the symbol is on a token");
    let row = ::tokens2::Wrapper::push(&chain).getToken(token).get()?.unwrap();
    assert_eq!(row.precision, 2);
    assert_eq!(owner_of(&chain, row.nft), alice);
    assert_eq!(Wrapper::push(&chain).getAssigned(token).get()?, Some(cfe));
    assert_eq!(row.symbol, cfe);
    assert_eq!(owner_of(&chain, cfe_nft), Wrapper::SERVICE);
    // Alice can use the token at once.
    ::tokens2::Wrapper::push_from(&chain, alice).mint(token, 100.into(), "".into()).get()?;
    Ok(())
}

#[psibase::test_case(packages("Symbol"))]
fn a_symbol_is_bought_in_the_networks_token_and_put_on_a_token(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use ::tokens2::Address;
    let alice = account!("alice");
    let bob = account!("bob");
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    let cfe = account!("cfe");

    // The token symbols are sold for: alice makes one, and the symbol
    // service names it below.
    let tokens = ::tokens2::Wrapper::push_from(&chain, alice);
    let places = |n: u8| psibase::services::token_types::Precision::new(n).unwrap();
    let net = tokens.create(places(2), 1_000_000_000.into()).get()?;
    tokens.mint(net, 100_000.into(), "".into()).get()?;
    let read_tokens = ::tokens2::Wrapper::push(&chain);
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
    assert_eq!(read_tokens.getOffer(mine, Wrapper::SERVICE, crate::PAYMENT).get()?, Some(2 | 16));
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
    assert_eq!(read_tokens.getOffer(net, Wrapper::SERVICE, crate::PAYMENT).get()?, Some(2 | 16));

    // Not without paying in: nothing is pulled from a balance.
    assert!(refusal(a.buyFor(mine, cfe, 5000.into())).contains("insufficient"));
    // Alice pays in 60.00, a transfer of her own, and offers at most 49.99.
    tokens.transfer(net, Address::own(alice), paid_in.clone(), 6000.into(), "".into(), vec![], false).get()?;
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
    // The symbol service holds the NFT, as for every symbol on a token.
    assert_eq!(owner_of(&chain, nft), Wrapper::SERVICE);
    // The price went to the symbol service; the rest is still alice's.
    // (A balance is read by its own account: the ledger tells nobody else.)
    let symbol_reads = ::tokens2::Wrapper::push_from(&chain, Wrapper::SERVICE);
    assert_eq!(symbol_reads.getBalance(net, Wrapper::SERVICE).get()?.value, 5000);
    assert_eq!(tokens.getBalance(net, alice).get()?.value, 94_000);
    tokens.transfer(net, paid_in, Address::own(alice), 1000.into(), "".into(), vec![], false).get()?;
    assert_eq!(tokens.getBalance(net, alice).get()?.value, 95_000);

    // It is taken: not bought again, for this token or another.
    let second = tokens.create(psibase::services::token_types::Precision::new(0).unwrap(), 10.into()).get()?;
    assert!(refusal(a.buyFor(second, cfe, 5000.into())).contains("Symbol already exists"));
    assert!(refusal(a.buyFor(mine, account!("tea"), 9000.into())).contains("token already has a symbol"));

    // Taken off, it is offered to alice like any other, and can go on
    // another token of hers.
    a.unassign(mine).get()?;
    assert_eq!(read_tokens.getToken(mine).get()?.unwrap().symbol.value, 0);
    nft::Wrapper::push_from(&chain, alice).debit(nft, "".into()).get()?;
    assert_eq!(owner_of(&chain, nft), alice);
    nft::Wrapper::push_from(&chain, alice).credit(nft, Wrapper::SERVICE, "".into()).get()?;
    a.assign(second, cfe).get()?;
    assert_eq!(read.getTokenOf(cfe).get()?, Some(second));
    Ok(())
}

// A symbol offered to an account and not accepted yet is listed for that
// account in a request that carries its own session, and for nobody else.
// Once it is accepted the account owns it, and who owns a symbol is public.
#[psibase::test_case(packages("Symbol"))]
fn a_symbol_on_offer_is_listed_for_the_account_it_is_offered_to(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, bob, abc) = (account!("alice"), account!("bob"), account!("abc"));
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    // The symbol service makes one for alice: its NFT is offered to her.
    Wrapper::push_from(&chain, Wrapper::SERVICE).admin_create(abc, alice).get()?;
    let nft_id = Wrapper::push(&chain).getSymbol(abc).get()?.ownerNft;
    assert_eq!(owner_of(&chain, nft_id), Wrapper::SERVICE);
    chain.finish_block();

    // What the query service lists as alice's, asked with the session of
    // `asker` (nobody for `None`) that was opened at the app `at`.
    let listed = |asker: Option<AccountNumber>, at: AccountNumber| -> Result<Vec<(String, bool)>, psibase::Error> {
        let token = match asker {
            Some(account) => chain.login(account, at)?,
            None => String::new(),
        };
        let query = format!(r#"{{ freeSymbols(user: "{alice}") {{ symbol nft offered }} }}"#);
        let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, &query, &token)?;
        Ok(reply["data"]["freeSymbols"]
            .as_array()
            .unwrap_or_else(|| panic!("{asker:?} was not answered: {reply}"))
            .iter()
            .map(|held| (held["symbol"].as_str().unwrap().to_string(), held["offered"].as_bool().unwrap()))
            .collect())
    };
    let on_offer = vec![("abc".to_string(), true)];
    assert_eq!(listed(Some(alice), Wrapper::SERVICE)?, on_offer);
    // A session is the account's wherever on this network it was opened: a
    // plugin asks with the session of the app whose page the user is on
    // (the wallet's, when the wallet lists the symbols to choose from).
    assert_eq!(listed(Some(alice), ::tokens2::Wrapper::SERVICE)?, on_offer);
    // Nobody else is shown it: not somebody signed in as another account,
    // and not somebody who is not signed in.
    assert_eq!(listed(Some(bob), Wrapper::SERVICE)?, vec![]);
    assert_eq!(listed(None, Wrapper::SERVICE)?, vec![]);

    // The action the query service asks through answers the query service
    // and nobody else: not alice, whose offer it is, either.
    for asker in [alice, bob, Wrapper::SERVICE] {
        let refused = Wrapper::push_from(&chain, asker).offeredTo(abc).trace.error_text().unwrap_or_default();
        assert!(refused.contains("not authorized"), "{asker} was answered: {refused:?}");
    }
    assert_eq!(Wrapper::push_from(&chain, crate::QUERY_SERVICE).offeredTo(abc).get()?, Some(alice));
    assert_eq!(Wrapper::push_from(&chain, crate::QUERY_SERVICE).offeredTo(account!("nosuch")).get()?, None);
    // And the nft service tells the offer to its two accounts (the symbol
    // service, which is the issuer too, and alice), and refuses bob.
    for asker in [alice, Wrapper::SERVICE] {
        let offer = nft::Wrapper::push_from(&chain, asker).getCredRecord(nft_id).get()?;
        assert_eq!(offer.map(|offer| offer.debitor), Some(alice), "{asker}");
    }
    assert!(nft::Wrapper::push_from(&chain, bob).getCredRecord(nft_id).trace.error_text().is_some_and(|e| e.contains("not authorized")));

    // Alice accepts it. She owns the symbol, and anybody is told so.
    nft::Wrapper::push_from(&chain, alice).debit(nft_id, "".into()).get()?;
    chain.finish_block();
    let owned = vec![("abc".to_string(), false)];
    assert_eq!(listed(Some(alice), Wrapper::SERVICE)?, owned);
    assert_eq!(listed(Some(bob), Wrapper::SERVICE)?, owned);
    assert_eq!(listed(None, Wrapper::SERVICE)?, owned);
    assert_eq!(Wrapper::push_from(&chain, crate::QUERY_SERVICE).offeredTo(abc).get()?, None);
    Ok(())
}
