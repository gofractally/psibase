//! A TRANSACTION SENT AS AN ACCOUNT YOU OWN, on a tester chain: the
//! accounts the registry offers a person (`rolesOf`, owned through
//! `auth-delg`) are sent AS THEMSELVES and signed with the person's own
//! key; `auth-delg` passes the chain's question to the auth service of the
//! account at the top of the owners. Nothing wraps the send. (`actAs`, the
//! action by which an owner sends for an account it owns from a
//! transaction of its own, is held in the service's C++ tests.)
//!
//! Each test names the fault of the implementation it is there to catch.

use super::{answered, make_owned, owned_row};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::auth_delegate::OwnerChain;
use psibase::services::{accounts, auth_any, auth_delegate, auth_sig, nft};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const MALLORY: AccountNumber = account!("mallory");
const SHOP: AccountNumber = account!("shop0000");
const KIOSK: AccountNumber = account!("kiosk000");

// Public, deterministic test keys; never keys of anything real.
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}
/// alice's owner key.
fn owner_key() -> SigningKey {
    key(1)
}
/// alice's sign-in key.
fn sign_in_key() -> SigningKey {
    key(2)
}
fn mallorys_key() -> SigningKey {
    key(3)
}

fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

/// Pushes `actions` as one transaction signed with `keys` (and carrying
/// their claims): with none, unsigned, with no claim at all.
fn push(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    // (A new block: the same actions pushed again are another transaction.)
    chain.start_block();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: keys
            .iter()
            .map(|key| Claim {
                service: psibase::verifier_for(&public(key)).unwrap(),
                rawData: public(key).into(),
            })
            .collect(),
    };
    chain.fill_tapos(&mut tx, 2);
    let bytes = psio::to_pssz(&tx);
    let digest = psibase::sha256(&bytes);
    let proofs = keys
        .iter()
        .map(|key| {
            let signature: Signature = key.sign_prehash(&digest[..]).unwrap();
            // The verifiers only accept the low-S form.
            signature
                .normalize_s()
                .unwrap_or(signature)
                .to_bytes()
                .to_vec()
                .into()
        })
        .collect();
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs,
        subjectiveData: None,
    })
}

#[track_caller]
fn ok(trace: TransactionTrace) -> TransactionTrace {
    if let Some(error) = &trace.error {
        panic!("refused: {error}");
    }
    trace
}

/// The transaction failed, and the chain said `text`.
#[track_caller]
fn refused(trace: TransactionTrace, text: &str) {
    trace.match_error(text).unwrap();
}

/// The senders of every call of `service::method` in a transaction.
fn called(trace: &TransactionTrace, service: AccountNumber, method: &str) -> Vec<AccountNumber> {
    fn walk(
        trace: &ActionTrace,
        service: AccountNumber,
        method: MethodNumber,
        found: &mut Vec<AccountNumber>,
    ) {
        if trace.action.service == service && trace.action.method == method {
            found.push(trace.action.sender);
        }
        for inner in &trace.inner_traces {
            if let InnerTraceEnum::ActionTrace(trace) = &inner.inner {
                walk(trace, service, method, found);
            }
        }
    }
    let mut found = Vec::new();
    for action in &trace.action_traces {
        walk(action, service, MethodNumber::from(method), &mut found);
    }
    found
}

fn mint_as(sender: AccountNumber) -> Action {
    nft::Wrapper::pack_from(sender).mint(None)
}

/// `accounts::setAuthServ(auth-any)` sent as `sender`: for an account
/// under auth-sig, an action that only its OWNER key authorizes.
fn leave_as(sender: AccountNumber) -> Action {
    accounts::Wrapper::pack_from(sender).setAuthServ(auth_any::SERVICE)
}

fn auth_of(chain: &Chain, account: AccountNumber) -> AccountNumber {
    accounts::Wrapper::push(chain)
        .getAuthOf(account)
        .get()
        .unwrap()
}

/// `name`, an account on auth-any, moves to auth-sig with these two keys.
fn keyed(chain: &Chain, name: AccountNumber, owner: &SigningKey, active: &SigningKey) {
    let spec = |key: &SigningKey| auth_sig::KeySpec::of(public(key).into());
    ok(push(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(name).setKeys(spec(owner), spec(active)),
            accounts::Wrapper::pack_from(name).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    ));
}

/// alice: a person under auth-sig with an owner key and another sign-in
/// key. mallory: a person with one key of her own.
fn people(chain: &Chain) {
    chain.new_account(ALICE).unwrap();
    keyed(chain, ALICE, &owner_key(), &sign_in_key());
    chain.new_account(MALLORY).unwrap();
    keyed(chain, MALLORY, &mallorys_key(), &mallorys_key());
}

/// alice makes `name`, owned by `owner`, in a transaction of her own.
fn alice_makes(chain: &Chain, name: AccountNumber, owner: AccountNumber) {
    ok(push(
        chain,
        vec![auth_delegate::Wrapper::pack_from(ALICE).newAccount(
            name,
            owner,
            accounts::NewAccountMode::RequireNew,
        )],
        &[&sign_in_key()],
    ));
}

fn owner_chain(chain: &Chain, account: AccountNumber) -> OwnerChain {
    auth_delegate::Wrapper::push(chain)
        .ownerChain(account)
        .get()
        .unwrap()
}

// FAULT: a transaction sent as an owned account passes without its
// owner's key (unsigned, or signed by somebody who does not own it), or is
// refused with it; or what runs is not the owned account's action.
#[psibase::test_case(packages("Roles", "AuthDelegate", "AuthSig", "Nft"))]
fn the_owners_key_signs_a_transaction_sent_as_the_owned_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    people(&chain);
    alice_makes(&chain, SHOP, ALICE);
    assert_eq!(auth_of(&chain, SHOP), auth_delegate::SERVICE);

    // Sent AS shop, signed with alice's own key: the action is shop's.
    let trace = ok(push(&chain, vec![mint_as(SHOP)], &[&sign_in_key()]));
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![SHOP]);
    // Nothing wraps it: no `actAs` runs anywhere in the transaction.
    assert_eq!(called(&trace, auth_delegate::SERVICE, "actAs"), vec![]);

    // Unsigned, and signed by somebody who does not own it.
    refused(push(&chain, vec![mint_as(SHOP)], &[]), &no_mint(SHOP));
    refused(
        push(&chain, vec![mint_as(SHOP)], &[&mallorys_key()]),
        &no_mint(SHOP),
    );
    Ok(())
}

/// What the chain says when the signatures of a transaction do not answer
/// for `sender` sending `nft::mint`.
fn no_mint(sender: AccountNumber) -> String {
    format!("Authorization for {sender} -> nft::mint failed")
}

/// The same for `accounts::setAuthServ`.
fn no_leave(sender: AccountNumber) -> String {
    format!("Authorization for {sender} -> accounts::setauthserv failed")
}

// FAULT: an account owned by an owned account is not sent with the top
// owner's key, or is sent with another's; the chain of owners is followed
// further than the registry offers a person (five levels) or not as far;
// a ring of owners is followed without end; `ownerChain` names another
// account than the one the chain asks.
#[psibase::test_case(packages("Roles", "AuthDelegate", "AuthSig", "Nft"))]
fn a_chain_of_owners_is_signed_by_the_top_owner_and_bounded(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // alice > own10000 > own20000 > ... > own70000
    let names = [
        account!("own10000"),
        account!("own20000"),
        account!("own30000"),
        account!("own40000"),
        account!("own50000"),
        account!("own60000"),
        account!("own70000"),
    ];
    chain.new_account(ALICE).unwrap();
    let mut owner = ALICE;
    for name in names {
        make_owned(&chain, ALICE, name, owner);
        owner = name;
    }

    // WHAT THE REGISTRY OFFERS ALICE IS WHAT HER KEY SENDS: five levels.
    // (Asked while she is on auth-any: the tester signs in without a key.)
    let offered: Vec<_> = (0..5)
        .map(|i| owned_row(names[i], "approve", (i > 0).then(|| names[i - 1])))
        .collect();
    assert_eq!(answered(&chain, ALICE), (offered, false));
    keyed(&chain, ALICE, &owner_key(), &sign_in_key());
    chain.new_account(MALLORY).unwrap();
    keyed(&chain, MALLORY, &mallorys_key(), &mallorys_key());
    for name in &names[..5] {
        let trace = ok(push(&chain, vec![mint_as(*name)], &[&sign_in_key()]));
        assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![*name]);
        // Not with somebody else's key, at any depth.
        refused(
            push(&chain, vec![mint_as(*name)], &[&mallorys_key()]),
            &no_mint(*name),
        );
    }
    // The sixth and the seventh are not offered and not sent, in words.
    for name in &names[5..] {
        refused(
            push(&chain, vec![mint_as(*name)], &[&sign_in_key()]),
            &format!("{name} is owned through more than 5 accounts, one above another"),
        );
    }

    // The service's own word on who answers, which its plugin follows.
    assert_eq!(
        owner_chain(&chain, names[1]),
        OwnerChain {
            owners: vec![names[0], ALICE],
            authService: Some(auth_sig::SERVICE),
            more: false,
        }
    );
    assert_eq!(
        owner_chain(&chain, names[4]),
        OwnerChain {
            owners: vec![names[3], names[2], names[1], names[0], ALICE],
            authService: Some(auth_sig::SERVICE),
            more: false,
        }
    );
    assert_eq!(
        owner_chain(&chain, names[5]),
        OwnerChain {
            owners: vec![names[4], names[3], names[2], names[1], names[0]],
            authService: None,
            more: true,
        }
    );
    assert_eq!(owner_chain(&chain, ALICE), OwnerChain::default());
    // The query service says the same to the plugin.
    chain.finish_block();
    let reply: serde_json::Value = chain
        .graphql(
            account!("auth-delg"),
            &format!(
                r#"query {{ ownerChain(account: "{}") {{ owners authService more }} }}"#,
                names[1]
            ),
        )
        .unwrap();
    assert_eq!(
        reply["data"]["ownerChain"],
        serde_json::json!({ "owners": [names[0].to_string(), "alice"], "authService": "auth-sig", "more": false }),
        "{reply}"
    );

    // A RING OF OWNERS (ring1000 > ring2000 > ring3000 > ring1000) ends
    // in the same words; it is nobody's.
    let ring = [
        account!("ring1000"),
        account!("ring2000"),
        account!("ring3000"),
    ];
    alice_makes(&chain, ring[0], ALICE);
    alice_makes(&chain, ring[1], ring[0]);
    alice_makes(&chain, ring[2], ring[1]);
    ok(push(
        &chain,
        vec![auth_delegate::Wrapper::pack_from(ring[0]).setOwner(ring[2])],
        &[&sign_in_key()],
    ));
    refused(
        push(&chain, vec![mint_as(ring[1])], &[&sign_in_key()]),
        "ring2000 is owned through more than 5 accounts, one above another",
    );
    assert!(owner_chain(&chain, ring[1]).more);
    Ok(())
}

// FAULT: the owner's SIGN-IN key does, in a transaction sent as an owned
// account, what for the owner itself only the OWNER key does (the auth
// service of the owner is asked about another action than the one sent,
// or not about each); or the owner key is refused there.
#[psibase::test_case(packages("Roles", "AuthDelegate", "AuthSig", "Nft"))]
fn the_sign_in_key_does_for_an_owned_account_what_it_does_for_its_owner(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    people(&chain);
    alice_makes(&chain, SHOP, ALICE);
    alice_makes(&chain, KIOSK, SHOP);

    // For alice herself: moving to another auth service needs the owner key.
    refused(
        push(&chain, vec![leave_as(ALICE)], &[&sign_in_key()]),
        &no_leave(ALICE),
    );
    // The same for the account she owns, and for the one that account owns;
    // also when an action the sign-in key may send comes first.
    for account in [SHOP, KIOSK] {
        refused(
            push(&chain, vec![leave_as(account)], &[&sign_in_key()]),
            &no_leave(account),
        );
        refused(
            push(
                &chain,
                vec![mint_as(account), leave_as(account)],
                &[&sign_in_key()],
            ),
            &no_leave(account),
        );
        assert_eq!(auth_of(&chain, account), auth_delegate::SERVICE);
    }
    // What the sign-in key may send for alice, it may send for both.
    ok(push(&chain, vec![mint_as(SHOP)], &[&sign_in_key()]));
    ok(push(&chain, vec![mint_as(KIOSK)], &[&sign_in_key()]));
    // With the owner key it is done, two deep first; and then the account
    // is nobody's owned account any more.
    ok(push(&chain, vec![leave_as(KIOSK)], &[&owner_key()]));
    assert_eq!(auth_of(&chain, KIOSK), auth_any::SERVICE);
    ok(push(&chain, vec![leave_as(SHOP)], &[&owner_key()]));
    assert_eq!(auth_of(&chain, SHOP), auth_any::SERVICE);
    assert_eq!(
        auth_delegate::Wrapper::push(&chain)
            .mayAct(SHOP, ALICE)
            .get()
            .unwrap(),
        0
    );
    Ok(())
}
