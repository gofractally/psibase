//! On a simulated chain: a new symbol is told to everybody, and its NFT
//! is offered to the account it was created for, who is told by the nft
//! service.

#![allow(non_snake_case)]

use crate::events::{self, Event};
use crate::Wrapper;
use event_wire::Audience;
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
        .filter(|e| e.service == Wrapper::SERVICE)
        .map(|e| {
            let (audience, body) = event_wire::unpack(&e.event).unwrap();
            let (_, event) = events::unpack_body(body).unwrap();
            assert_eq!(e.kind, event.kind() as u32);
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
        .filter(|e| e.service == nft::SERVICE)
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
