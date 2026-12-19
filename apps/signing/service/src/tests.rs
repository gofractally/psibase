//! TESTS, on a simulated chain (`cargo psibase test -p signing`).
//!
//! What is tested is what the service PROMISES an app that keeps a key
//! here: only the provider it chose publishes the key, and once; only the
//! owner asks for a signature; a signature is stored only if it is the
//! right one for the digest and the key; and a provider's daemon is shown
//! exactly what is waiting for it.

use crate::Wrapper;
use psibase::*;

const APP: AccountNumber = Wrapper::SERVICE;
/// A provider's secret, as its daemon would hold it (never on the chain).
const SEED: &str = "0707070707070707070707070707070707070707070707070707070707070707";
const DIGEST: &str = "abababababababababababababababababababababababababababababababab";

/// Why a call failed, in the service's own words.
fn refused<T: std::fmt::Debug>(result: Result<T, psibase::Error>) -> String {
    format!("{:#}", result.expect_err("the call was not refused"))
}

/// A chain with the service initialised for two providers, and an app
/// account (`bridge`) that will own a key.
fn chain_with_providers(
    chain: &Chain,
) -> Result<(AccountNumber, AccountNumber, AccountNumber), psibase::Error> {
    let (alice, bob, bridge) = (account!("alice"), account!("bob"), account!("bridge"));
    for account in [alice, bob, bridge] {
        chain.new_account(account)?;
    }
    Wrapper::push_from(chain, APP)
        .init("11".repeat(32), vec![alice, bob])
        .get()?;
    Ok((alice, bob, bridge))
}

/// What the daemon's query answers for `provider`.
fn snapshot(chain: &Chain, provider: AccountNumber) -> serde_json::Value {
    snapshot_asked(chain, &provider.to_string())
}

/// The same, for a provider spelled as a daemon's configuration spells it.
fn snapshot_asked(chain: &Chain, spelling: &str) -> serde_json::Value {
    let reply = chain
        .get(APP, &format!("/snapshot?provider={spelling}"))
        .unwrap();
    assert_eq!(reply.status, 200);
    serde_json::from_slice(&reply.body).unwrap()
}

/// Two more blocks: a request is acted on only once its block is final.
fn made_final(chain: &Chain) {
    chain.start_block();
    chain.start_block();
}

#[psibase::test_case(packages("Signing"))]
fn only_the_services_own_account_initialises_it_and_only_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, _) = (account!("alice"), account!("bob"), ());
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    assert!(refused(
        Wrapper::push_from(&chain, alice)
            .init("11".repeat(32), vec![alice])
            .get()
    )
    .contains("Signing initialization authority"));
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("11".repeat(32), vec![alice, alice])
            .get()
    )
    .contains("Duplicate signing provider"));
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("xyz".to_string(), vec![alice])
            .get()
    )
    .contains("Deployment identity must be 32-byte hex"));
    Wrapper::push_from(&chain, APP)
        .init("11".repeat(32), vec![alice, bob])
        .get()?;
    assert!(refused(
        Wrapper::push_from(&chain, APP)
            .init("22".repeat(32), vec![alice])
            .get()
    )
    .contains("already initialized"));
    Ok(())
}

#[psibase::test_case(packages("Signing"))]
fn a_key_is_published_once_by_the_provider_its_owner_chose(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, bridge) = chain_with_providers(&chain)?;
    chain.new_account(account!("carol"))?;

    assert!(refused(
        Wrapper::push_from(&chain, bridge)
            .newKey(account!("carol"))
            .get()
    )
    .contains("Unknown signing provider"));
    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    assert_eq!(key, 1);
    made_final(&chain);

    let root = signing_core::public_key(SEED, key).unwrap();
    assert!(refused(
        Wrapper::push_from(&chain, bob)
            .publishKey(key, root.clone())
            .get()
    )
    .contains("requires designated provider"));
    assert!(
        refused(
            Wrapper::push_from(&chain, alice)
                .publishKey(key, "not a key".to_string())
                .get()
        )
        .len()
            > 0
    );
    Wrapper::push_from(&chain, alice)
        .publishKey(key, root.clone())
        .get()?;
    let other = signing_core::public_key(&"08".repeat(32), key).unwrap();
    assert!(refused(
        Wrapper::push_from(&chain, alice)
            .publishKey(key, other)
            .get()
    )
    .contains("Public key is immutable"));

    let stored = Wrapper::push_from(&chain, bridge).getKey(key).get()?;
    assert_eq!(
        (stored.owner, stored.provider, stored.public_root),
        (bridge, alice, root)
    );
    Ok(())
}

#[psibase::test_case(packages("Signing"))]
fn only_the_owner_asks_and_only_the_right_signature_is_stored(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, bridge) = chain_with_providers(&chain)?;
    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;

    // Before the provider has published the key there is nothing to sign with.
    assert!(refused(
        Wrapper::push_from(&chain, bridge)
            .requestHash(key, vec![0, 9], DIGEST.to_string())
            .get()
    )
    .contains("Public key is not ready"));
    made_final(&chain);
    Wrapper::push_from(&chain, alice)
        .publishKey(key, signing_core::public_key(SEED, key).unwrap())
        .get()?;

    assert!(refused(
        Wrapper::push_from(&chain, bob)
            .requestHash(key, vec![0, 9], DIGEST.to_string())
            .get()
    )
    .contains("Only key owner may request signatures"));
    assert!(refused(
        Wrapper::push_from(&chain, bridge)
            .requestHash(key, vec![0, 9], "abab".to_string())
            .get()
    )
    .contains("Expected a 32-byte digest"));
    let request = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![0, 9], DIGEST.to_string())
        .get()?;
    assert_eq!(request, 1);
    made_final(&chain);

    // A signature of another digest, and one by another key, are refused.
    let of_another_digest = signing_core::sign(SEED, key, &[0, 9], &"ac".repeat(32)).unwrap();
    assert!(Wrapper::push_from(&chain, alice)
        .publishSig(request, of_another_digest)
        .get()
        .is_err());
    let by_another_key = signing_core::sign(&"08".repeat(32), key, &[0, 9], DIGEST).unwrap();
    assert!(Wrapper::push_from(&chain, alice)
        .publishSig(request, by_another_key)
        .get()
        .is_err());
    assert!(
        !Wrapper::push_from(&chain, bridge)
            .getRequest(request)
            .get()?
            .complete
    );

    // The right one is stored, by whoever relays it, and only once.
    let signature = signing_core::sign(SEED, key, &[0, 9], DIGEST).unwrap();
    Wrapper::push_from(&chain, bob)
        .publishSig(request, signature.clone())
        .get()?;
    let stored = Wrapper::push_from(&chain, bridge)
        .getRequest(request)
        .get()?;
    assert!(stored.complete);
    assert_eq!(stored.signature, signature);
    signing_core::verify(&stored.public_key, DIGEST, &stored.signature).unwrap();
    assert!(refused(
        Wrapper::push_from(&chain, alice)
            .publishSig(request, signature)
            .get()
    )
    .contains("Signature already published"));
    Ok(())
}

/// An owner that asked is CALLED when a signature of its key is stored.
/// Shown here with an owner that cannot be called at all (an account with
/// no service): while it asks to be told nothing is published under its
/// key, and under nobody else's key anything changes. An owner that is a
/// service, told and gathering, is the Bitcoin bridge's own chain test
/// (`apps/bitcoin/service/src/tests.rs`).
#[psibase::test_case(packages("Signing"))]
fn an_owner_that_asked_is_told_of_a_signature_and_only_the_owner_asks(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, bridge) = chain_with_providers(&chain)?;
    let other = account!("other");
    chain.new_account(other)?;
    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    let others = Wrapper::push_from(&chain, other).newKey(alice).get()?;
    made_final(&chain);
    for key in [key, others] {
        Wrapper::push_from(&chain, alice)
            .publishKey(key, signing_core::public_key(SEED, key).unwrap())
            .get()?;
    }

    // Only the key's owner chooses, and of a key that exists.
    assert!(
        refused(Wrapper::push_from(&chain, bob).tellOwner(key, true).get())
            .contains("Only key owner chooses to be told")
    );
    assert!(
        refused(Wrapper::push_from(&chain, bridge).tellOwner(99, true).get())
            .contains("Unknown signing key")
    );
    Wrapper::push_from(&chain, bridge)
        .tellOwner(key, true)
        .get()?;

    let request = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![0, 9], DIGEST.to_string())
        .get()?;
    let of_other = Wrapper::push_from(&chain, other)
        .requestHash(others, vec![0, 9], DIGEST.to_string())
        .get()?;
    made_final(&chain);
    let signature = signing_core::sign(SEED, key, &[0, 9], DIGEST).unwrap();

    // The owner is called, and here it cannot be: nothing is stored.
    assert!(Wrapper::push_from(&chain, alice)
        .publishSig(request, signature.clone())
        .get()
        .is_err());
    assert!(
        !Wrapper::push_from(&chain, bridge)
            .getRequest(request)
            .get()?
            .complete
    );
    // Another owner's signature, which nobody is told of, is stored as ever.
    Wrapper::push_from(&chain, alice)
        .publishSig(
            of_other,
            signing_core::sign(SEED, others, &[0, 9], DIGEST).unwrap(),
        )
        .get()?;
    assert!(
        Wrapper::push_from(&chain, other)
            .getRequest(of_other)
            .get()?
            .complete
    );

    // Asked no longer, the same signature is stored.
    chain.start_block();
    Wrapper::push_from(&chain, bridge)
        .tellOwner(key, false)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .publishSig(request, signature)
        .get()?;
    assert!(
        Wrapper::push_from(&chain, bridge)
            .getRequest(request)
            .get()?
            .complete
    );
    Ok(())
}

#[psibase::test_case(packages("Signing"))]
fn a_providers_daemon_is_shown_what_waits_for_it_and_nothing_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, bridge) = chain_with_providers(&chain)?;
    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    chain.start_block();

    // A key waits for alice, nothing for bob. (The query service reads
    // signhash's tables as its sub-account, with no flag of its own.)
    let for_alice = snapshot(&chain, alice);
    assert_eq!(for_alice["keys"].as_array().unwrap().len(), 1);
    assert_eq!(for_alice["keys"][0]["id"], key);
    assert_eq!(for_alice["requests"].as_array().unwrap().len(), 0);
    assert_eq!(for_alice["config"]["deployment"], "11".repeat(32));
    assert_eq!(snapshot(&chain, bob)["keys"].as_array().unwrap().len(), 0);

    made_final(&chain);
    Wrapper::push_from(&chain, alice)
        .publishKey(key, signing_core::public_key(SEED, key).unwrap())
        .get()?;
    let request = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![], DIGEST.to_string())
        .get()?;
    chain.start_block();

    // Now a request waits, with the key it is for.
    let for_alice = snapshot(&chain, alice);
    assert_eq!(for_alice["requests"].as_array().unwrap().len(), 1);
    assert_eq!(for_alice["requests"][0]["hash"], DIGEST);
    assert_eq!(for_alice["keys"][0]["id"], key);

    made_final(&chain);
    Wrapper::push_from(&chain, alice)
        .publishSig(request, signing_core::sign(SEED, key, &[], DIGEST).unwrap())
        .get()?;
    chain.start_block();
    let for_alice = snapshot(&chain, alice);
    assert_eq!(for_alice["requests"].as_array().unwrap().len(), 0);
    assert_eq!(for_alice["keys"].as_array().unwrap().len(), 0);
    Ok(())
}

/// A provider whose name does not fit an account number's short form. Its
/// number's own text is `#...`, not the name, and the daemon compares each
/// row's provider with the name it is configured with: before the query
/// service wrote rows in the spelling asked, such a provider's daemon
/// stopped at its first row. The rows are found by the number and say the
/// name the question used; everything else of a row is as it was.
#[psibase::test_case(packages("Signing"))]
fn a_provider_with_a_long_name_is_answered_in_the_spelling_it_asked_by(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const LONG: &str = "qzxjvkwq7x9z2a8b5c6d4e3f";
    assert_eq!(LONG.len(), 24);
    let name: psibase::AccountName = LONG.parse().unwrap();
    let long = name.number();
    // The premise: this number is not written as the name.
    assert!(long.to_string().starts_with('#'), "{long} has a short form");
    let (bob, bridge) = (account!("bob"), account!("bridge"));
    chain.new_account(name)?;
    chain.new_account(bob)?;
    chain.new_account(bridge)?;
    Wrapper::push_from(&chain, APP)
        .init("11".repeat(32), vec![long, bob])
        .get()?;
    let key = Wrapper::push_from(&chain, bridge).newKey(long).get()?;
    chain.start_block();

    // The key waits for the provider, and its row says the name asked by.
    let waiting = snapshot_asked(&chain, LONG);
    assert_eq!(waiting["keys"].as_array().unwrap().len(), 1);
    assert_eq!(waiting["keys"][0]["id"], key);
    assert_eq!(waiting["keys"][0]["provider"], LONG);
    assert_eq!(waiting["keys"][0]["owner"], "bridge");
    // Another provider's question finds none of it.
    assert_eq!(snapshot(&chain, bob)["keys"].as_array().unwrap().len(), 0);

    made_final(&chain);
    Wrapper::push_from(&chain, long)
        .publishKey(key, signing_core::public_key(SEED, key).unwrap())
        .get()?;
    let request = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![], DIGEST.to_string())
        .get()?;
    chain.start_block();

    // A request waits: it and its key both say the name asked by.
    let waiting = snapshot_asked(&chain, LONG);
    assert_eq!(waiting["requests"].as_array().unwrap().len(), 1);
    assert_eq!(waiting["requests"][0]["id"], request);
    assert_eq!(waiting["requests"][0]["provider"], LONG);
    assert_eq!(waiting["keys"][0]["provider"], LONG);

    made_final(&chain);
    Wrapper::push_from(&chain, long)
        .publishSig(request, signing_core::sign(SEED, key, &[], DIGEST).unwrap())
        .get()?;
    chain.start_block();
    assert_eq!(
        snapshot_asked(&chain, LONG)["requests"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    Ok(())
}
