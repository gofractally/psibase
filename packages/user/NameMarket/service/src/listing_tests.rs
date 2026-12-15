//! On a simulated chain BOOTED AS A NODE BOOTS ONE: the name market is in
//! the app store, listed by its own package's scripts
//! (`appstore.listIfReady` in the postinstall and the postboot,
//! packages/user/AppStore/STORE.md, "A package that lists itself"), under
//! the words of `listing/profile.json`.
//!
//! The chain a `psibase::test_case` is handed is not booted so (its sites
//! are not stored), so this boots its own: the development set and this
//! package, every site stored after every postinstall, then the postboot
//! scripts.

use psibase::{
    account, create_boot_transactions, Chain, EssentialServices, PackageRegistry,
    SignedTransaction, TimePointSec,
};

/// What a future that waits for nothing gives (reading packages from a
/// directory does not wait).
fn ready<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("reading the packages waited for something"),
    }
}

/// A chain booted with `sets`, sites and postboot scripts and all.
/// (AuthAny: the test chain's producer has no key, so its account is on
/// `auth-any`.)
fn booted(sets: &[&str]) -> Chain {
    let chain = Chain::new();
    let essential = EssentialServices::with_key(&None);
    let mut names: Vec<String> = sets.iter().map(|set| set.to_string()).collect();
    names.push("AuthAny".to_string());
    let mut packages = ready(Chain::test_registry().resolve(&names, false, &essential)).unwrap();
    let (boot, rest) = create_boot_transactions(
        &None,
        &None,
        psibase::tester::PRODUCER_ACCOUNT,
        true,
        TimePointSec::from_ticks(120),
        &mut packages[..],
        &essential,
        4,
    )
    .unwrap();
    let push = |transaction: &SignedTransaction| {
        if let Some(error) = chain.push(transaction).error_text() {
            panic!("a transaction of the boot failed: {error}");
        }
    };
    boot.iter().for_each(push);
    chain.start_block();
    for (_, group, _) in &rest {
        for transaction in group {
            push(transaction);
            chain.start_block();
        }
    }
    chain.start_block();
    chain
}

// FAULT: `listIfReady` in the postinstall only (at a boot it answers false
// there: no site is stored yet); a site kept in Sites, which the store does
// not list; a listing whose words the store refuses, which stops the boot.
#[test]
fn a_booted_chain_has_the_name_market_in_the_store_under_its_listings_words() {
    let chain = booted(&["DevDefault", "NameMarket"]);
    let answer: serde_json::Value = chain
        .graphql(
            account!("appstore"),
            "query { apps(first: 48) { edges { node { account name line category } } hasNextPage } }",
        )
        .unwrap();
    assert!(answer.get("errors").is_none(), "{answer}");
    let card = answer["data"]["apps"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| &edge["node"])
        .find(|node| node["account"] == "namemarket")
        .unwrap_or_else(|| panic!("the store does not list the name market: {answer}"));
    // The words of listing/profile.json, which the scripts repeat.
    let profile: serde_json::Value =
        serde_json::from_str(include_str!("../../listing/profile.json")).unwrap();
    assert_eq!(card["name"], profile["name"], "{card}");
    assert_eq!(card["line"], profile["summary"], "{card}");
    assert_eq!(card["category"], profile["category"], "{card}");
}
