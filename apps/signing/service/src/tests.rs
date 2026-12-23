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

/// Several actions in ONE transaction, as a daemon publishes what one look
/// showed it.
fn push_together(chain: &Chain, actions: Vec<psibase::Action>) -> Result<(), psibase::Error> {
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&psibase::SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    match trace.error_text() {
        Some(error) => Err(psibase::anyhow!("{error}")),
        None => Ok(()),
    }
}

/// The digest of the `n`-th request made in the test below: 32 bytes, no two
/// alike.
fn digest(n: u32) -> String {
    format!("{:064x}", 0xabab_0000_0000u64 + n as u64)
}

/// THE MOST THAT WAITS FOR ONE PROVIDER, AND ITS DAEMON STILL GETS ALL OF IT.
///
/// A daemon is shown at most 256 waiting requests a look (the query
/// service's `/snapshot?provider=`), the oldest first, and it has no other
/// way to learn of one. So every request must come up in some look, however
/// many wait: a request that no look ever shows is never signed, and whatever
/// its owner holds behind it stays held.
///
/// 9,216 REQUESTS WAIT HERE FOR ONE PROVIDER. That is the most the Bitcoin
/// bridge, the app that keeps keys here, can have waiting for one signer by
/// its own ceilings: 16 outstanding batches, each with 9 revisions (a fee is
/// raised at most 8 times), each revision spending 64 inputs, and one request
/// an input for each signer. Each request has its own path and its own
/// digest, so a signature is right for one request only. Three requests for
/// ANOTHER provider are made among them.
///
/// The provider's daemon is played as it works: it looks, signs exactly what
/// the look shows (from the look's own words: the key, the path, the digest),
/// publishes, and looks again, until a look shows nothing.
///
/// What is held:
/// - a look shows the 256 oldest that still wait (the last, what is left);
///   never one that is signed, never one seen in an earlier look, never
///   another provider's; with each request the key it is for;
/// - 36 looks show something (9,216 / 256) and the 37th nothing: every
///   request was shown exactly once, and every one is signed at the end;
/// - a look's answer is far below what a daemon accepts (it refuses a body of
///   more than 4,000,000 bytes);
/// - the other provider's three wait untouched, and are shown to it.
///
/// The faults this catches: A LOOK THAT DOES NOT MOVE ON past the requests
/// that are signed (a signed request still counted as waiting: the same 256
/// come up for ever); A CAP THAT DROPS THE 257TH FOR GOOD (the look taking
/// the provider's first 256 requests of any state and leaving the signed
/// ones out: once those are signed every look is empty while 8,960 wait).
#[psibase::test_case(packages("Signing"))]
fn a_daemon_obtains_every_one_of_9216_waiting_requests_256_a_look(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const WAITING: u32 = 9_216;
    const A_LOOK: usize = 256;
    assert_eq!(WAITING, 16 * 9 * 64);
    let (alice, bob, bridge) = chain_with_providers(&chain)?;
    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    let others = Wrapper::push_from(&chain, bridge).newKey(bob).get()?;
    made_final(&chain);
    Wrapper::push_from(&chain, alice)
        .publishKey(key, signing_core::public_key(SEED, key).unwrap())
        .get()?;
    Wrapper::push_from(&chain, bob)
        .publishKey(others, signing_core::public_key(SEED, others).unwrap())
        .get()?;

    // THE REQUESTS, 64 a transaction. Request numbers are given in the order
    // asked, from the service's next number on; three of bob's are among
    // alice's (after her 100th, her 5,000th and her last).
    let first = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![0], digest(0))
        .get()?;
    let mut bobs = vec![];
    let mut asked = first + 1;
    for group in (1..WAITING).collect::<Vec<_>>().chunks(64) {
        let mut actions = vec![];
        for n in group {
            actions.push(Wrapper::pack_from(bridge).requestHash(key, vec![*n], digest(*n)));
            asked += 1;
            if [99, 4_999, WAITING - 1].contains(n) {
                actions.push(Wrapper::pack_from(bridge).requestHash(
                    others,
                    vec![*n],
                    digest(WAITING + *n),
                ));
                bobs.push(asked);
                asked += 1;
            }
        }
        push_together(&chain, actions)?;
    }
    assert_eq!(bobs.len(), 3);
    assert_eq!(asked, first + WAITING as u64 + 3);
    made_final(&chain);

    // THE DAEMON: look, sign what is shown, publish, look again.
    let mut shown: Vec<u64> = vec![];
    let mut looks = 0;
    let mut largest = 0;
    loop {
        let reply = chain
            .get(APP, "/snapshot?provider=alice")
            .expect("the look");
        assert_eq!(reply.status, 200);
        let look: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        let requests = look["requests"].as_array().unwrap();
        if requests.is_empty() {
            break;
        }
        looks += 1;
        largest = largest.max(reply.body.len());
        let left = WAITING as usize - shown.len();
        assert_eq!(requests.len(), left.min(A_LOOK), "look {looks}");
        let keys: Vec<u64> = look["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["id"].as_u64().unwrap())
            .collect();
        let mut published = vec![];
        for r in requests {
            let id = r["id"].as_u64().unwrap();
            // The oldest first, and none that an earlier look showed: each
            // number is above every number shown so far.
            assert!(
                shown.last().map_or(true, |last| id > *last),
                "look {looks} shows request {id} after {:?}",
                shown.last()
            );
            assert!(!bobs.contains(&id), "look {looks} shows bob's request {id}");
            assert_eq!(
                (&r["provider"], &r["complete"], &r["signature"]),
                (
                    &serde_json::json!("alice"),
                    &serde_json::json!(false),
                    &serde_json::json!("")
                ),
                "{r}"
            );
            let of_key = r["key"].as_u64().unwrap();
            assert!(keys.contains(&of_key), "look {looks}: no key for {r}");
            let path: Vec<u32> = r["path"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_u64().unwrap() as u32)
                .collect();
            let signature =
                signing_core::sign(SEED, of_key as u32, &path, r["hash"].as_str().unwrap())
                    .unwrap();
            published.push(Wrapper::pack_from(alice).publishSig(id, signature));
            shown.push(id);
        }
        for group in published.chunks(64) {
            push_together(&chain, group.to_vec())?;
        }
        chain.start_block();
        assert!(looks <= 36, "a 37th look still shows requests");
    }
    println!(
        "MEASURED {looks} looks showed {} requests; the largest answer {largest} bytes",
        shown.len()
    );
    // EVERY ONE WAS SHOWN, ONCE, in 36 looks.
    assert_eq!(looks, 36);
    assert_eq!(shown.len(), WAITING as usize);
    let alices: Vec<u64> = (first..asked).filter(|id| !bobs.contains(id)).collect();
    assert_eq!(shown, alices);
    assert!(largest < 4_000_000, "{largest}");
    // EVERY ONE IS SIGNED, and bob's three wait, untouched.
    let rows: Vec<crate::HashRequest> = chain
        .open::<_, crate::HashRequestTable>()
        .get_index_pk()
        .iter()
        .collect();
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        (first..asked).collect::<Vec<_>>()
    );
    for r in rows {
        let waits = bobs.contains(&r.id);
        assert_eq!(
            (r.complete, r.signature.is_empty()),
            (!waits, waits),
            "{}",
            r.id
        );
    }
    let for_bob = snapshot(&chain, bob);
    let waiting: Vec<u64> = for_bob["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_u64().unwrap())
        .collect();
    assert_eq!(waiting, bobs);
    Ok(())
}

/// The chain is given a second producer. From then on a block no longer
/// names itself final (with one producer it does): it names the last
/// block its producer knew to be final when it began, and a block the
/// node starts and never makes, for a query or for a first try of a
/// transaction, names block 0.
fn second_producer(chain: &Chain) -> Result<(), psibase::Error> {
    let second = account!("prod2");
    chain.new_account(second)?;
    let producer = |name| Producer {
        name,
        auth: Claim::default(),
        finality: None,
    };
    services::producers::Wrapper::push_from(chain, services::producers::SERVICE)
        .setProducers(vec![producer(PRODUCER_ACCOUNT), producer(second)])
        .get()?;
    // (A change of producers takes office some blocks later.)
    for _ in 0..4 {
        chain.start_block();
    }
    Ok(())
}

/// THE SNAPSHOT'S LAST IRREVERSIBLE BLOCK ON A CHAIN WITH MORE THAN ONE
/// PRODUCER. A daemon acts on a row only once the block it was asked in
/// is at or below the snapshot's `commit_num`. The snapshot took that
/// number from the block its own query runs in, which is no block of the
/// chain: with one producer it carries the head's number, and with more
/// it carries 0. So on any chain with two producers nothing was ever
/// final for a daemon, and it published no key and no signature. The
/// snapshot says the head block's own numbers.
///
/// The fault this catches: `commit_num` read from the query's block (0
/// here, while the chain's head says what is final).
#[psibase::test_case(packages("Signing"))]
fn the_snapshot_says_what_is_final_on_a_chain_with_two_producers(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _, bridge) = chain_with_providers(&chain)?;
    second_producer(&chain)?;

    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    made_final(&chain);
    let said = snapshot(&chain, alice);
    let asked_in = said["keys"][0]["requested_block"].as_u64().unwrap();
    let head = said["block_num"].as_u64().unwrap();
    let last_final = said["commit_num"].as_u64().unwrap();
    assert!(
        asked_in <= last_final && last_final <= head,
        "the key was asked in block {asked_in}; the snapshot says the head is {head} and the last final block {last_final}"
    );
    // What a daemon publishes on that word, the service takes.
    Wrapper::push_from(&chain, alice)
        .publishKey(key, signing_core::public_key(SEED, key).unwrap())
        .get()?;
    Ok(())
}

/// THE SERVICE AND THE SNAPSHOT SAY ONE THING ABOUT WHAT IS FINAL. A daemon
/// acts when the snapshot says a row's block is final, and the service
/// takes what the daemon sends when the service says so. Both read the
/// head block. Block by block: while the snapshot says "not final" the
/// service refuses in those words, and at the first block where the
/// snapshot says "final" the service accepts.
///
/// The fault this catches: a check that reads `commitNum` from the block
/// the action runs in. On this chain, of two producers, that block is one
/// ahead of the head, so the service accepts a block before the snapshot
/// says final. On a node the same read is what refused every key and
/// every signature: a node first tries a transaction in a block that
/// names block 0 as final. No test chain makes that try, which is why
/// this test holds the two to one answer instead (the run that shows the
/// real thing is step 4 of gofractally/psibase#2732).
#[psibase::test_case(packages("Signing"))]
fn the_service_takes_a_key_or_a_signature_when_the_snapshot_says_final_and_not_before(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, _, bridge) = chain_with_providers(&chain)?;
    second_producer(&chain)?;
    // Blocks until the snapshot says the first row of `list` is final,
    // trying `publish` at each: how often it was refused on the way.
    let until_final = |list: &str,
                       words: &str,
                       publish: &dyn Fn() -> Result<(), psibase::Error>|
     -> Result<u32, psibase::Error> {
        let mut refusals = 0;
        loop {
            let said = snapshot(&chain, alice);
            let asked_in = said[list][0]["requested_block"].as_u64().unwrap();
            if asked_in <= said["commit_num"].as_u64().unwrap() {
                publish()?;
                return Ok(refusals);
            }
            assert!(
                refused(publish()).contains(words),
                "the snapshot says block {asked_in} is not final (it says {}), and the service took what was sent",
                said["commit_num"]
            );
            refusals += 1;
            assert!(
                refusals < 6,
                "the snapshot never said block {asked_in} was final"
            );
            chain.start_block();
        }
    };

    let key = Wrapper::push_from(&chain, bridge).newKey(alice).get()?;
    chain.start_block();
    let refusals = until_final("keys", "Key request is not final", &|| {
        Wrapper::push_from(&chain, alice)
            .publishKey(key, signing_core::public_key(SEED, key).unwrap())
            .get()
    })?;
    // (The premise: there was a block in which the two could differ.)
    assert!(refusals >= 1, "refused {refusals} times");

    let request = Wrapper::push_from(&chain, bridge)
        .requestHash(key, vec![], DIGEST.to_string())
        .get()?;
    chain.start_block();
    let refusals = until_final("requests", "Signing request is not final", &|| {
        Wrapper::push_from(&chain, alice)
            .publishSig(request, signing_core::sign(SEED, key, &[], DIGEST).unwrap())
            .get()
    })?;
    assert!(refusals >= 1, "refused {refusals} times");
    Ok(())
}
