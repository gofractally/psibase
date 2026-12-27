//! What the plugin decides and packs (`src/logic.rs`), asked directly on
//! the host: who may act as an owned account, the one `actAs` an owned
//! account's actions become, what such an action says, and which apps add
//! a new account without the person being asked. Each test names the fault
//! it is there to catch.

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

fn owner() -> serde_json::Value {
    json!({ "mayAct": "approve", "ownerAuth": "auth-sig" })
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
        r#"query { mayAct(role: "shop", person: "alice") ownerAuth(account: "shop") }"#
    );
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
    // Owned by a shared account: said why, and nothing is answered to send.
    assert_eq!(
        said(
            Some("larimerllc"),
            &[mint],
            &json!({ "mayAct": "approve", "ownerAuth": "auth-multi" })
        )
        .unwrap(),
        "shop is owned by the shared account larimerllc; acting for it through a shared account is not built yet."
    );
}

// FAULT: the action `wrap` answers is not `auth-delg::actAs(account,
// actions)` as the service reads it: another service or method (the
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

// FAULT: an app adds `newAccount` to a person's transaction unasked by a
// NAME that no package of the chain makes an account of. `workshop` was
// one: its package is not in the tree, the name has 8 characters, so
// anybody may register it, and the right came with the name
// (gofractally/psibase#3442). Home's dock is the one app that is not
// asked first; `workshop` is asked as any other app is.
#[test]
fn no_app_but_homes_dock_adds_a_new_account_unasked() {
    let unasked = |app: &str| NEW_ACCOUNT_CALLERS.contains(&app);
    assert!(unasked("home"));
    for app in [
        "workshop",
        "auth-rcovr",
        "shop",
        "home2",
        "Home",
        " home",
        "",
    ] {
        assert!(!unasked(app), "{app:?} adds newAccount unasked");
    }
    assert_eq!(NEW_ACCOUNT_CALLERS.to_vec(), ["home"]);
}
