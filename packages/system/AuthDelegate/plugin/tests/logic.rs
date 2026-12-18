//! What the plugin decides and packs (`src/logic.rs`), asked directly on
//! the host: who may act as an owned account, whose auth plugin answers
//! for it, what of that plugin's answer is passed on, and what the
//! service's own actions say. Each test names the fault it is there to
//! catch.

#[allow(dead_code)]
#[path = "../src/logic.rs"]
mod logic;

use logic::*;
use psibase::{AccountNumber, Action, MethodNumber};
use serde_json::json;

fn act(sender: &str, service: &str, method: &str, data: &[u8]) -> Act {
    Act {
        sender: sender.to_string(),
        service: service.to_string(),
        method: method.to_string(),
        data: data.to_vec(),
    }
}

fn name(text: &str) -> AccountNumber {
    AccountNumber::from_exact(text).unwrap()
}

fn chain(owners: &[&str], auth: Option<&str>, more: bool) -> serde_json::Value {
    json!({ "mayAct": "approve", "ownerChain": { "owners": owners, "authService": auth, "more": more } })
}

fn owner() -> serde_json::Value {
    chain(&["alice"], Some("auth-sig"), false)
}

fn answers(account: &str, auth: &str) -> Answerer {
    Answerer {
        account: account.to_string(),
        auth_service: auth.to_string(),
    }
}

// FAULT: `level` is approve for somebody who is not the owner (the
// service said "none", or said nothing readable).
#[test]
fn only_the_services_approve_is_ownership() {
    assert!(owns(&json!({ "mayAct": "approve" })));
    for said in [
        json!({ "mayAct": "none" }),
        json!({ "mayAct": "view" }),
        json!({ "mayAct": null }),
        json!({}),
        json!(null),
    ] {
        assert!(!owns(&said), "{said}");
    }
    assert_eq!(
        may_act_query("shop", "alice").unwrap(),
        r#"query { mayAct(role: "shop", person: "alice") }"#
    );
    assert_eq!(
        wrap_query("shop", "alice").unwrap(),
        r#"query { mayAct(role: "shop", person: "alice") ownerChain(account: "shop") { owners authService more } }"#
    );
    assert_eq!(
        owner_chain_query("shop").unwrap(),
        r#"query { ownerChain(account: "shop") { owners authService more } }"#
    );
    assert_eq!(wrap_query("shop\") { x }", "alice"), None);
    assert_eq!(wrap_query("shop", "Alice"), None);
    assert_eq!(owner_chain_query("shop\") { x }"), None);
    // A name that is not an account never reaches a query's text.
    assert_eq!(may_act_query("shop\") { x }", "alice"), None);
    assert_eq!(may_act_query("shop", "Alice"), None);
    // A refusal of the service is its words; an answer without data is none.
    assert_eq!(
        answer_data(r#"{"errors":[{"message":"no"}]}"#).unwrap_err(),
        "no"
    );
    assert!(answer_data(r#"{"data":null}"#).is_err());
    assert_eq!(
        answer_data(r#"{"data":{"mayAct":"approve"}}"#).unwrap(),
        json!({ "mayAct": "approve" })
    );
}

// FAULT: `wrap` answers actions for somebody who does not own the
// account, with nobody to send them, with an action of another sender, or
// more than the supervisor carries; or it refuses the owner.
#[test]
fn wrap_refuses_in_words_and_lets_the_owner_through() {
    let mint = act("shop", "nft", "mint", &[]);
    let said = |parent: Option<&str>, actions: &[Act], data: &serde_json::Value| {
        unsendable("shop", parent, actions, data)
    };
    assert_eq!(said(Some("alice"), &[mint.clone()], &owner()), None);
    assert_eq!(
        said(None, &[mint.clone()], &json!(null)).unwrap(),
        "shop is sent by its owner, and nobody is there to send it."
    );
    assert_eq!(
        said(
            Some("mallory"),
            &[mint.clone()],
            &json!({ "mayAct": "none" })
        )
        .unwrap(),
        "mallory does not own shop."
    );
    assert_eq!(
        said(Some("alice"), &[], &owner()).unwrap(),
        "Nothing to send."
    );
    assert_eq!(
        said(
            Some("alice"),
            &[mint.clone(), act("alice", "nft", "mint", &[])],
            &owner()
        )
        .unwrap(),
        "Not every action is shop's to send."
    );
    // The supervisor's bound (roles-wire.ts MAX_ACTIONS): 16 go, 17 do not.
    assert_eq!(MAX_ACTIONS, 16);
    assert_eq!(said(Some("alice"), &vec![mint.clone(); 16], &owner()), None);
    assert_eq!(
        said(Some("alice"), &vec![mint.clone(); 17], &owner()).unwrap(),
        "Too many actions at once (at most 16)."
    );
}

// FAULT: the claim, the proof or `wrap` is put to somebody who does not
// answer for the account on the chain: not the top of its chain of owners
// (the chain asks THAT account's auth service, `checkAuthSys`), or that
// account under another service's plugin; a chain longer than the service
// follows (5) is answered all the same, or one of 5 is refused; an owner
// that is not under auth-sig (a shared account) is answered with keys; an
// answer that cannot be read is taken for an owner.
#[test]
fn the_top_of_the_chain_of_owners_answers_and_no_one_else() {
    // One owner, under auth-sig: that account, that service.
    assert_eq!(answerer("shop", &owner()), Ok(answers("alice", "auth-sig")));
    // kiosk < shop < alice: the top, not the account's own owner.
    assert_eq!(
        answerer("kiosk", &chain(&["shop", "alice"], Some("auth-sig"), false)),
        Ok(answers("alice", "auth-sig"))
    );
    // Five owners are followed; a chain the service cut is refused in words.
    assert_eq!(MAX_OWNER_STEPS, 5);
    let five = ["own4", "own3", "own2", "own1", "alice"];
    assert_eq!(
        answerer("own5", &chain(&five, Some("auth-sig"), false)),
        Ok(answers("alice", "auth-sig"))
    );
    let too_deep = "own6 is owned through more than 5 accounts, one above another; that is further than is followed.";
    assert_eq!(
        answerer(
            "own6",
            &chain(&["own5", "own4", "own3", "own2", "own1"], None, true)
        )
        .unwrap_err(),
        too_deep
    );
    // (A longer list than the bound is not followed whatever it says of itself.)
    assert_eq!(
        answerer(
            "own6",
            &chain(
                &["own5", "own4", "own3", "own2", "own1", "alice"],
                Some("auth-sig"),
                false
            )
        )
        .unwrap_err(),
        too_deep
    );
    // No owner; an owner nobody answers for.
    assert_eq!(
        answerer("alice", &chain(&[], None, false)).unwrap_err(),
        "alice has no owner."
    );
    assert_eq!(
        answerer("shop", &chain(&["ghost"], None, false)).unwrap_err(),
        "Nobody answers for shop: ghost has no owner and is not an account of its own."
    );
    // AN OWNER THAT IS NOT UNDER auth-sig (a shared account, or any other
    // service), directly or at the top of a chain, is named as the one that
    // answers and does not sign alone: `wrap` and the hooks refuse in words.
    assert_eq!(
        NOT_ONE_KEY,
        "this account's owner needs several approvals; acting for it from here is not available yet"
    );
    assert!(signs_alone(&answers("alice", "auth-sig")));
    for (said, top, auth) in [
        (
            chain(&["larimerllc"], Some("auth-multi"), false),
            "larimerllc",
            "auth-multi",
        ),
        (
            chain(&["shop", "larimerllc"], Some("auth-multi"), false),
            "larimerllc",
            "auth-multi",
        ),
        (
            chain(&["dana"], Some("auth-any"), false),
            "dana",
            "auth-any",
        ),
    ] {
        let owner = answerer("kiosk", &said).unwrap();
        assert_eq!(owner, answers(top, auth));
        assert!(!signs_alone(&owner), "{said}");
    }
    // What cannot be read is nobody.
    let unreadable = "The owners of shop could not be read.";
    for said in [
        json!(null),
        json!({}),
        json!({ "ownerChain": null }),
        json!({ "ownerChain": { "owners": "alice", "authService": "auth-sig", "more": false } }),
        json!({ "ownerChain": { "owners": ["Alice"], "authService": "auth-sig", "more": false } }),
        json!({ "ownerChain": { "owners": ["alice"], "authService": "auth-sig" } }),
        json!({ "ownerChain": { "owners": ["alice"], "authService": "auth-delg", "more": false } }),
    ] {
        assert_eq!(answerer("shop", &said).unwrap_err(), unreadable, "{said}");
    }
}

// FAULT: `act_as` (what an owner that does not sign alone would send; no
// answer of `wrap` yet) is not `auth-delg::actAs(account, actions)` as the
// service reads it: another service or method (the
// supervisor then refuses to send it), a changed action inside, a lost
// one, or another order.
#[test]
fn the_owners_one_action_carries_the_accounts_actions_unchanged() {
    let actions = [
        act("shop", "tokens", "credit", &[1, 2, 3]),
        act("shop", "nft", "mint", &[]),
    ];
    let wrapped = act_as("shop", &actions).unwrap();
    assert_eq!(wrapped.service, "auth-delg");
    assert_eq!(wrapped.method, "actAs");
    let (account, inner): (AccountNumber, Vec<Action>) = psio::from_pssz(&wrapped.data).unwrap();
    assert_eq!(account, name("shop"));
    assert_eq!(inner.len(), 2);
    assert_eq!(
        (inner[0].sender, inner[0].service, inner[0].method),
        (name("shop"), name("tokens"), MethodNumber::from("credit"))
    );
    assert_eq!(inner[0].rawData.to_vec(), vec![1, 2, 3]);
    assert_eq!(
        (inner[1].sender, inner[1].service, inner[1].method),
        (name("shop"), name("nft"), MethodNumber::from("mint"))
    );
    assert!(act_as("shop", &[act("shop", "Not A Service", "mint", &[])]).is_err());

    // TWO DEEP (alice > shop > kiosk): kiosk's layer answers actAs(kiosk,
    // [X]); the dock writes shop as its sender and hands it to shop's
    // layer, which answers actAs(shop, [actAs(kiosk, [X])]).
    let x = act("kiosk", "nft", "mint", &[]);
    let mut for_shop = act_as("kiosk", &[x.clone()]).unwrap();
    for_shop.sender = "shop".to_string();
    assert_eq!(
        unsendable("shop", Some("alice"), &[for_shop.clone()], &owner()),
        None
    );
    let for_alice = act_as("shop", &[for_shop.clone()]).unwrap();
    let (outer, outer_actions) = inside(&for_alice).unwrap();
    assert_eq!(outer, name("shop"));
    assert_eq!(outer_actions.len(), 1);
    assert_eq!(outer_actions[0].sender, name("shop"));
    assert_eq!(outer_actions[0].service, name("auth-delg"));
    assert_eq!(outer_actions[0].rawData.to_vec(), for_shop.data);
    let (innermost, innermost_actions): (AccountNumber, Vec<Action>) =
        psio::from_pssz(&outer_actions[0].rawData.to_vec()).unwrap();
    assert_eq!(innermost, name("kiosk"));
    assert_eq!(innermost_actions[0].sender, name("kiosk"));
    assert_eq!(innermost_actions[0].method, MethodNumber::from("mint"));
}

// FAULT: `render` of an actAs does not name the account, leaves an
// action inside it unnamed (a person approves what they were not shown),
// names them in another order, or gives unbounded text.
#[test]
fn an_act_as_names_every_action_inside_it_in_order() {
    let wrapped = act_as(
        "shop",
        &[
            act("shop", "tokens", "credit", &[9]),
            act("shop", "nft", "mint", &[]),
        ],
    )
    .unwrap();
    assert_eq!(headline(&wrapped), "As shop: tokens · credit; nft · mint");
    // Two deep: the inner actAs is opened.
    let mut for_shop = act_as("kiosk", &[act("kiosk", "nft", "mint", &[])]).unwrap();
    for_shop.sender = "shop".to_string();
    assert_eq!(
        headline(&act_as("shop", &[for_shop]).unwrap()),
        "As shop: [As kiosk: nft · mint]"
    );
    // Bounded, whatever is inside.
    let many = vec![act("shop", "tokens", "credit", &[]); 16];
    let mut deep = act_as("shop", &many).unwrap();
    for _ in 0..2 {
        deep.sender = "shop".to_string();
        deep = act_as("shop", &vec![deep.clone(); 16]).unwrap();
    }
    let said = headline(&deep);
    assert_eq!(said.chars().count(), MAX_RENDERED);
    assert!(said.ends_with('…'));
    // What cannot be read says so, and the other actions say what they are.
    assert_eq!(
        headline(&act("alice", "auth-delg", "actAs", &[1])),
        "Act as an owned account (unreadable)"
    );
    assert_eq!(
        headline(&act("alice", "auth-delg", "newAccount", &[])),
        "Create an account you own"
    );
    assert_eq!(
        headline(&act(
            "shop",
            "auth-delg",
            "setOwner",
            &psio::to_pssz(&(name("bob"),))
        )),
        "Give this account to bob"
    );
}

// FAULT: the claim or the proof of an owned account is answered to a
// plugin other than transact: auth-sig's plugin lets THIS plugin ask for a
// signature by the owner's key, so any plugin that reached this hook would
// get one over a hash of its choosing.
#[test]
fn the_hooks_answer_the_transact_plugin_and_nobody_else() {
    assert!(only_transact("transact"));
    for other in [
        "home",
        "auth-delg",
        "auth-sig",
        "auth-multi",
        "supervisor",
        "evil-app",
        "",
        "transact ",
        "Transact",
        "transact2",
    ] {
        assert!(!only_transact(other), "{other:?}");
    }
    assert_eq!(TRANSACT, psibase::services::transact::SERVICE.to_string());
}

// FAULT: the hash passed to auth-sig's plugin is not the hash this plugin
// was given (another one, a shorter one, an empty one): the person's key
// would sign something other than the transaction they approved. Or the
// ask goes to another plugin or interface, or under the owned account's
// name instead of the owner's.
#[test]
fn the_proof_is_asked_of_the_owners_plugin_with_the_hash_as_given() {
    let owner = answers("alice", "auth-sig");
    let hash: Vec<u8> = (0u8..32)
        .map(|i| i.wrapping_mul(7).wrapping_add(3))
        .collect();
    let ask = proof_ask(&owner, Some("alice"), &hash).unwrap();
    assert_eq!(ask.hash, hash);
    assert_eq!(
        (
            ask.service.as_str(),
            ask.plugin,
            ask.interface,
            ask.account.as_str()
        ),
        ("auth-sig", "plugin", "transact-hook-user-auth", "alice")
    );
    // Whatever it is given, of whatever length: nothing is cut or filled.
    for given in [
        vec![],
        vec![0u8; 32],
        vec![0xff; 32],
        vec![1u8; 31],
        vec![2u8; 64],
    ] {
        assert_eq!(
            proof_ask(&owner, Some("alice"), &given).unwrap().hash,
            given
        );
    }
}

// FAULT: an owned account whose top owner is ANOTHER account kept on this
// device (the person has two accounts here: alice is signed in, bob's key
// is in the same key store) is given a claim, or auth-sig's plugin is asked
// for a proof under bob's name: the key store signs for any key it keeps,
// so bob's key would sign a transaction alice's session put together. Or
// the signed-in person's own chain is refused.
#[test]
fn only_the_account_signed_in_here_signs_for_what_it_owns() {
    assert_eq!(
        NOT_SIGNED_IN_OWNER,
        "this account's owner is not the account signed in here"
    );
    let hash = vec![9u8; 32];
    // bobshop < bob (auth-sig); alice is signed in.
    let bob = answerer("bobshop", &chain(&["bob"], Some("auth-sig"), false)).unwrap();
    assert_eq!(bob, answers("bob", "auth-sig"));
    // The claim: refused.
    assert_eq!(
        signed_in_owner(&bob, Some("alice")).unwrap_err(),
        NOT_SIGNED_IN_OWNER
    );
    // The proof: refused, and NO ASK of auth-sig's plugin is made (there is
    // nothing to pass on: `proof_ask` gives none).
    assert_eq!(
        proof_ask(&bob, Some("alice"), &hash),
        Err(NOT_SIGNED_IN_OWNER.to_string())
    );
    // The same at the top of a longer chain, with nobody signed in, with the
    // OWNED account named as signed in (an app's call in a role), and for
    // names that only look alike.
    let deep = answerer(
        "kiosk",
        &chain(&["bobshop", "bob"], Some("auth-sig"), false),
    )
    .unwrap();
    for signed_in in [
        Some("alice"),
        None,
        Some("bobshop"),
        Some("kiosk"),
        Some(""),
        Some("bob "),
        Some("Bob"),
        Some("bob2"),
    ] {
        assert!(signed_in_owner(&deep, signed_in).is_err(), "{signed_in:?}");
        assert!(proof_ask(&deep, signed_in, &hash).is_err(), "{signed_in:?}");
    }
    // THE SIGNED-IN PERSON'S OWN CHAIN still answers: one deep and two.
    let alice = answerer("shop", &owner()).unwrap();
    assert_eq!(signed_in_owner(&alice, Some("alice")), Ok(&alice));
    assert_eq!(
        proof_ask(&alice, Some("alice"), &hash).unwrap().account,
        "alice"
    );
    let alice_deep =
        answerer("kiosk", &chain(&["shop", "alice"], Some("auth-sig"), false)).unwrap();
    assert_eq!(signed_in_owner(&alice_deep, Some("alice")), Ok(&alice_deep));
    assert_eq!(
        proof_ask(&alice_deep, Some("alice"), &hash).unwrap().hash,
        hash
    );
}

// FAULT: `wrap` answers for an account that was not entered through its
// own owner: the service says `parent` may act (or the answer to that is
// lost) while the chain of owners starts with somebody else.
#[test]
fn wrap_answers_only_through_the_accounts_own_owner() {
    let mint = act("kiosk", "nft", "mint", &[]);
    let through_shop = chain(&["shop", "alice"], Some("auth-sig"), false);
    assert!(entered_through(&through_shop, "shop"));
    assert_eq!(
        unsendable("kiosk", Some("shop"), &[mint.clone()], &through_shop),
        None
    );
    // Entered through the top owner, past the owner; or through a stranger.
    for parent in ["alice", "bob"] {
        assert!(!entered_through(&through_shop, parent));
        assert_eq!(
            unsendable("kiosk", Some(parent), &[mint.clone()], &through_shop).unwrap(),
            format!("{parent} does not own kiosk.")
        );
    }
    // No chain in the answer: nobody.
    assert!(!entered_through(&json!({ "mayAct": "approve" }), "shop"));
    assert!(unsendable(
        "kiosk",
        Some("shop"),
        &[mint],
        &json!({ "mayAct": "approve" })
    )
    .is_some());
}
