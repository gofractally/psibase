#![cfg(test)]
#![allow(non_snake_case)]

use crate::{TakeResult, Wrapper};
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::services::token_types::Precision;
use psibase::*;

const TRADE: AccountNumber = Wrapper::SERVICE;

fn memo() -> Memo {
    Memo::new(String::new()).unwrap()
}

#[psibase::test_case(packages("Tokens", "Trade"))]
fn smoke(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, issuer) = (account!("alice"), account!("mint"));
    chain.new_account(alice)?;
    chain.new_account(issuer)?;
    let t = Tokens::push_from(&chain, issuer);
    let base = t.create(Precision::new(4).unwrap(), u64::MAX.into()).get()?;
    let quote = t.create(Precision::new(4).unwrap(), u64::MAX.into()).get()?;
    for token in [base, quote] {
        t.mint(token, 1_000_000_000_000u64.into(), memo()).get()?;
        let a = Tokens::push_from(&chain, alice);
        a.accept(token).get()?;
        a.setState(token, 1).get()?;
        t.transfer(token, Address::own(issuer), Address::own(alice), 500_000_000_000u64.into(), memo(), vec![], 0, 0).get()?;
        a.transfer(token, Address::own(alice), Address { trustee: alice, beneficiary: TRADE, kind: 16, tag: String::new() }, 400_000_000_000u64.into(), memo(), vec![], 0, 0).get()?;
        Wrapper::push_from(&chain, alice).deposit(token, 400_000_000_000).get()?;
    }
    let w = Wrapper::push_from(&chain, alice);
    let id = w.create(base, quote, 1_000_000_000, 100_000_000_000).get()?;
    assert_eq!(id, 1);
    let r: TakeResult = w.take(1, 0, 624_414, Some(crate::Price { m: 801, x: -3 }), false).get()?;
    assert_eq!(r, TakeResult { base: 624_414, quote: 62_480_414, fee: 62_481, order: 0 });
    let o = w.place(1, 1, 900, -3, 300_000).get()?;
    assert_eq!(o, 1);
    w.withdraw(base, 5).get()?;
    println!("events: {}", chain.take_events().len());
    Ok(())
}
