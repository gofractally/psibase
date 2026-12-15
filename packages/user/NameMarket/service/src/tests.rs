//! On a simulated chain: which names are free, what a name costs, and that
//! a name bought here can be registered in the transaction that bought it
//! and in no other.

#![allow(non_snake_case)]

use crate::{Quote, Wrapper};
use psibase::services::accounts;
use psibase::services::token_types::Precision;
use psibase::*;
use tokens::Address;

fn refusal(trace: &TransactionTrace) -> String {
    trace.error_text().unwrap_or_default()
}

/// One transaction of `actions`, in order.
fn push(chain: &Chain, actions: Vec<Action>) -> TransactionTrace {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    chain.start_block();
    trace
}

/// `sender` registers `name`, as anybody registers an account.
fn register(sender: AccountNumber, name: &str) -> Action {
    new_account_action(sender, name.parse::<AccountName>().unwrap())
}

fn exists(chain: &Chain, name: &str) -> bool {
    accounts::Wrapper::push(chain)
        .exists(AccountNumber::from_exact(name).unwrap())
        .get()
        .unwrap()
}

#[psibase::test_case(packages("NameMarket"))]
fn a_name_without_a_digit_is_bought_and_registered_in_one_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    // (The accounts service makes this one itself: the rule is for
    // everybody else.)
    chain.new_account(alice)?;

    // Free: four characters or more with a digit, registered by anybody.
    for free in ["bob1", "carol-22", "abcdefghijklmnopqrstuvw1"] {
        let trace = push(&chain, vec![register(alice, free)]);
        assert_eq!(refusal(&trace), "", "{free}");
        assert!(exists(&chain, free), "{free}");
    }
    // Not free: short, or without a digit, however long.
    for sold in ["ab1", "carol", "abcdefghijklmnopqrstuvwx"] {
        let trace = push(&chain, vec![register(alice, sold)]);
        assert!(
            refusal(&trace).contains("is sold at the name market"),
            "{sold}: {}",
            refusal(&trace)
        );
        assert!(!exists(&chain, sold), "{sold}");
    }

    // The market names its token and puts five and eleven characters on
    // sale at 25.00.
    let tokens = ::tokens::Wrapper::push_from(&chain, alice);
    let net = tokens
        .create(Precision::new(2).unwrap(), 1_000_000_000.into())
        .get()?;
    tokens.mint(net, 100_000.into(), "".into()).get()?;
    let own = Wrapper::push_from(&chain, Wrapper::SERVICE);
    let a = Wrapper::push_from(&chain, alice);
    assert!(a
        .setSaleToken(net)
        .trace
        .error_text()
        .unwrap_or_default()
        .contains("only the name market's own account"));
    assert!(own
        .sellLength(5, 2500.into(), 24, 2500.into())
        .trace
        .error_text()
        .unwrap_or_default()
        .contains("name the token names are sold in first"));
    own.setSaleToken(net).get()?;
    own.sellLength(5, 2500.into(), 24, 2500.into()).get()?;
    own.sellLength(11, 2500.into(), 24, 2500.into()).get()?;
    assert_eq!(Wrapper::push(&chain).getPrice(5).get()?, 2500.into());

    // What the market says of a name.
    let quote = |name: &str| Wrapper::push(&chain).quote(name.to_string()).get().unwrap();
    assert_eq!(
        quote("carol"),
        Quote {
            free: false,
            taken: false,
            forSale: true,
            price: 2500,
            token: net
        }
    );
    assert!(quote("dave1").free && !quote("dave1").forSale);
    assert!(quote("bob1").taken && !quote("bob1").forSale);
    // Not on sale: a length nobody listed, a reserved name, no name.
    for name in ["abcdef", "x-abc", "Carol"] {
        let said = quote(name);
        assert!(!said.forSale && !said.free && said.price == 0, "{name}");
    }

    // What cannot be bought whatever is paid.
    let buy = |name: &str, max: u64| Wrapper::pack_from(alice).buy(name.to_string(), max.into());
    for (name, why) in [
        ("dave1", "that name is free"),
        ("x-abc", "kept for infrastructure providers"),
        ("Carol", "not an account name"),
        ("abcdef", "not for sale"),
        ("alice", "that name is taken"),
    ] {
        let said = refusal(&push(&chain, vec![buy(name, 1_000_000)]));
        assert!(said.contains(why), "{name}: {said}");
    }

    // Not without paying in: nothing is pulled from a balance.
    let trace = push(&chain, vec![buy("carol", 2500), register(alice, "carol")]);
    assert_ne!(refusal(&trace), "");
    assert!(!exists(&chain, "carol"));

    // Alice pays in 60.00.
    let paid_in = Address {
        trustee: Wrapper::SERVICE,
        beneficiary: alice,
        kind: crate::PAYMENT,
        tag: String::new(),
    };
    tokens
        .transfer(
            net,
            Address::own(alice),
            paid_in.clone(),
            6000.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    let left = || {
        ::tokens::Wrapper::push_from(&chain, alice)
            .getEscrow(net, paid_in.clone())
            .get()
            .unwrap()
            .amount
    };
    assert_eq!(left(), 6000.into());

    // Not above what she offers, and then nothing is taken.
    let trace = push(&chain, vec![buy("carol", 2499), register(alice, "carol")]);
    assert!(refusal(&trace).contains("more than the 2499 offered"));
    assert_eq!(left(), 6000.into());

    // Bought and registered in one transaction.
    let trace = push(&chain, vec![buy("carol", 2500), register(alice, "carol")]);
    assert_eq!(refusal(&trace), "");
    assert!(exists(&chain, "carol"));
    assert_eq!(left(), 3500.into());
    assert!(quote("carol").taken);
    // Not a second time.
    let said = refusal(&push(&chain, vec![buy("carol", 1_000_000)]));
    assert!(said.contains("that name is taken"), "{said}");

    // The approval ends with the transaction: a later one cannot register
    // a name that an earlier one bought.
    let trace = push(&chain, vec![buy("frank", 1_000_000)]);
    assert_eq!(refusal(&trace), "");
    let trace = push(&chain, vec![register(alice, "frank")]);
    assert!(refusal(&trace).contains("is sold at the name market"));
    assert!(!exists(&chain, "frank"));

    // A name whose number is a hash of it is bought the same way.
    let long = "abcdefghijk";
    assert!(AccountNumber::from_exact(long).unwrap().is_hashed());
    tokens
        .transfer(
            net,
            Address::own(alice),
            paid_in.clone(),
            6000.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    let trace = push(&chain, vec![buy(long, 1_000_000), register(alice, long)]);
    assert_eq!(refusal(&trace), "");
    assert!(exists(&chain, long));
    Ok(())
}

/// alice, a token of hers with two decimal places, minted to her, which
/// the market sells names for; five characters and eleven on sale at 25.00.
fn a_market(chain: &Chain) -> (AccountNumber, u32, Address) {
    let alice = account!("alice");
    chain.new_account(alice).unwrap();
    let tokens = ::tokens::Wrapper::push_from(chain, alice);
    let net = tokens
        .create(Precision::new(2).unwrap(), 1_000_000_000.into())
        .get()
        .unwrap();
    tokens.mint(net, 100_000.into(), "".into()).get().unwrap();
    let own = Wrapper::push_from(chain, Wrapper::SERVICE);
    own.setSaleToken(net).get().unwrap();
    own.sellLength(5, 2500.into(), 24, 2500.into())
        .get()
        .unwrap();
    own.sellLength(11, 2500.into(), 24, 2500.into())
        .get()
        .unwrap();
    let paid_in = Address {
        trustee: Wrapper::SERVICE,
        beneficiary: alice,
        kind: crate::PAYMENT,
        tag: String::new(),
    };
    (alice, net, paid_in)
}

#[psibase::test_case(packages("NameMarket"))]
fn only_the_market_itself_sets_what_is_sold(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (alice, net, _) = a_market(&chain);
    let a = Wrapper::push_from(&chain, alice);
    let said = |trace: TransactionTrace| trace.error_text().unwrap_or_default();
    // Each action that changes what is sold, sent by somebody else: refused,
    // and nothing changed.
    assert!(said(a.setSaleToken(net).trace).contains("only the name market's own account"));
    assert!(said(a.sellLength(7, 1.into(), 24, 1.into()).trace)
        .contains("only the name market's own account can put a length on sale"));
    assert!(said(a.delLength(5).trace)
        .contains("only the name market's own account can take a length off sale"));
    assert_eq!(Wrapper::push(&chain).getPrice(5).get()?, 2500.into());
    assert!(said(Wrapper::push(&chain).getPrice(7).trace)
        .contains("names of that length are not on sale"));
    assert_eq!(Wrapper::push(&chain).getSaleToken().get()?, net);
    // The market itself takes the length off sale. (FAULT: a market that
    // never took the NFT of the length's price rule cannot.)
    Wrapper::push_from(&chain, Wrapper::SERVICE)
        .delLength(5)
        .get()?;
    assert!(said(Wrapper::push(&chain).getPrice(5).trace)
        .contains("names of that length are not on sale"));
    Ok(())
}

#[psibase::test_case(packages("NameMarket"))]
fn one_action_buys_a_name_and_registers_it_as_an_account_its_buyer_owns(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::auth_delegate;
    let (alice, net, paid_in) = a_market(&chain);
    let tokens = ::tokens::Wrapper::push_from(&chain, alice);
    let a = Wrapper::push_from(&chain, alice);
    let left = || {
        ::tokens::Wrapper::push_from(&chain, alice)
            .getEscrow(net, paid_in.clone())
            .get()
            .unwrap()
            .amount
    };
    let said = |trace: TransactionTrace| trace.error_text().unwrap_or_default();

    // Not without paying in, and then there is no account.
    assert_ne!(said(a.buyAccount("carol".into(), 2500.into()).trace), "");
    assert!(!exists(&chain, "carol"));

    tokens
        .transfer(
            net,
            Address::own(alice),
            paid_in.clone(),
            6000.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()?;
    // Not above what she offers, and then nothing is taken and nothing made.
    assert!(said(a.buyAccount("carol".into(), 2499.into()).trace)
        .contains("more than the 2499 offered"));
    assert_eq!(left(), 6000.into());
    assert!(!exists(&chain, "carol"));

    // One action: the price is taken, and the account exists, on
    // `auth-delegate`, owned by the buyer.
    assert_eq!(
        a.buyAccount("carol".into(), 2500.into()).get()?,
        2500.into()
    );
    assert_eq!(left(), 3500.into());
    assert!(exists(&chain, "carol"));
    let carol = accounts::Wrapper::push(&chain)
        .getAccount(account!("carol"))
        .get()?
        .expect("carol is an account");
    assert_eq!(carol.authService, auth_delegate::Wrapper::SERVICE);
    // (Whose it is, in `auth-delegate`'s own words: it is not bob's.)
    let bob = account!("bob");
    chain.new_account(bob).unwrap();
    let whose = said(
        auth_delegate::Wrapper::push_from(&chain, bob)
            .newAccount(
                account!("carol"),
                bob,
                accounts::NewAccountMode::MatchExisting,
            )
            .trace,
    );
    assert!(whose.contains("carol is owned by alice"), "{whose}");
    // Not a second time, and what cannot be bought cannot be bought this way either.
    for (name, why) in [
        ("carol", "that name is taken"),
        ("dave1", "that name is free"),
        ("x-abc", "kept for infrastructure providers"),
        ("Carol", "not an account name"),
        ("abcdef", "not for sale"),
    ] {
        let refused = said(a.buyAccount(name.into(), 1_000_000.into()).trace);
        assert!(refused.contains(why), "{name}: {refused}");
    }
    assert_eq!(left(), 3500.into());

    // A name whose number is a hash of it: registered under its spelling.
    let long = "abcdefghijk";
    assert!(AccountNumber::from_exact(long).unwrap().is_hashed());
    a.buyAccount(long.into(), 1_000_000.into()).get()?;
    assert!(exists(&chain, long));
    assert_eq!(left(), 1000.into());
    Ok(())
}
