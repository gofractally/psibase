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
