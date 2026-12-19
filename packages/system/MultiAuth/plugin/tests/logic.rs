//! What the plugin decides and packs (`src/logic.rs`), asked directly on
//! the host: what may be sent, what the person said on the ask page, the one
//! `propose` a shared account's actions become, and what an action says.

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

type Proposed = (AccountNumber, Vec<Action>, String, Option<u32>);
type Record = (AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);

#[test]
fn only_the_accounts_own_actions_can_be_sent_and_at_most_sixteen() {
    let one = act("larimerllc", "tokens", "credit", &[1, 2, 3]);
    assert_eq!(unsendable("larimerllc", &[one.clone()]), None);
    assert_eq!(unsendable("larimerllc", &vec![one.clone(); 16]), None);
    assert_eq!(
        unsendable("larimerllc", &[]).as_deref(),
        Some("There is nothing to send.")
    );
    assert_eq!(
        unsendable("larimerllc", &vec![one.clone(); 17]).as_deref(),
        Some("A proposal holds at most 16 actions; this is 17.")
    );
    let foreign = act("alice", "tokens", "credit", &[]);
    assert_eq!(
        unsendable("larimerllc", &[one.clone(), foreign]).as_deref(),
        Some("Every action must be sent by larimerllc; one is sent by alice.")
    );
    let nowhere = act("larimerllc", "Not A Service", "credit", &[]);
    assert_eq!(
        unsendable("larimerllc", &[one, nowhere]).as_deref(),
        Some("An action names something that is not an account.")
    );
}

#[test]
fn a_viewer_and_a_stranger_are_refused_in_different_words() {
    assert_eq!(level_refusal("propose", "larimerllc"), None);
    assert_eq!(level_refusal("approve", "larimerllc"), None);
    assert_eq!(
        level_refusal("view", "larimerllc").as_deref(),
        Some("You can view larimerllc but not act for it.")
    );
    assert_eq!(
        level_refusal("none", "larimerllc").as_deref(),
        Some("You are not one of the people of larimerllc.")
    );
    assert_eq!(
        level_refusal("", "larimerllc").as_deref(),
        Some("You are not one of the people of larimerllc.")
    );
}

#[test]
fn what_the_person_said_comes_back_as_said_within_the_limits() {
    let said = pack_said("  rent for March \n", 3600).unwrap();
    assert_eq!(
        read_said(&said),
        Ok(("rent for March".to_string(), Some(3600)))
    );
    // 0: the record's own setting, which the action takes as "none given".
    assert_eq!(
        read_said(&pack_said("", 0).unwrap()),
        Ok((String::new(), None))
    );
    assert_eq!(read_said(&pack_said("x", 60).unwrap()).unwrap().1, Some(60));
    assert_eq!(
        read_said(&pack_said("x", 2_592_000).unwrap()).unwrap().1,
        Some(2_592_000)
    );
    let span = "A proposal stays open from a minute to 30 days.";
    assert_eq!(pack_said("x", 59).unwrap_err(), span);
    assert_eq!(pack_said("x", 2_592_001).unwrap_err(), span);
    assert!(pack_said(&"r".repeat(512), 0).is_ok());
    assert_eq!(
        pack_said(&"r".repeat(513), 0).unwrap_err(),
        "The reason is too long (at most 512 bytes)."
    );
    // Bytes that this plugin did not pack are checked as well.
    let forged = psio::to_pssz(&SaidOnPage {
        reason: "x".to_string(),
        lifetime: 5,
    });
    assert_eq!(read_said(&forged).unwrap_err(), span);
    assert_eq!(
        read_said(&[7]).unwrap_err(),
        "The page's answer could not be read."
    );
}

#[test]
fn the_accounts_actions_become_one_propose_sent_by_the_person() {
    let actions = [
        act("larimerllc", "tokens", "credit", &[9, 8, 7]),
        act("larimerllc", "profiles", "setProfile", &[]),
    ];
    let said = pack_said("posters", 7200).unwrap();
    let sent = proposal_for("larimerllc", "alice", &actions, &said).unwrap();
    assert_eq!(sent.sender, "alice");
    assert_eq!(sent.service, "auth-multi");
    assert_eq!(sent.method, "propose");
    let (role, list, reason, lifetime) = psio::from_pssz::<Proposed>(&sent.data).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!(reason, "posters");
    assert_eq!(lifetime, Some(7200));
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].sender, name("larimerllc"));
    assert_eq!(list[0].service, name("tokens"));
    assert_eq!(list[0].method, MethodNumber::from("credit"));
    assert_eq!(list[0].rawData, vec![9, 8, 7]);
    assert_eq!(list[1].service, name("profiles"));
    assert_eq!(list[1].method, MethodNumber::from("setProfile"));
    assert!(list[1].rawData.is_empty());

    let plain = proposal_for("larimerllc", "alice", &actions, &pack_said("", 0).unwrap()).unwrap();
    let (.., lifetime) = psio::from_pssz::<Proposed>(&plain.data).unwrap();
    assert_eq!(lifetime, None);

    assert!(proposal_for("larimerllc", "alice", &actions, &[7]).is_err());
    assert!(proposal_for("Not An Account", "alice", &actions, &said).is_err());
}

#[test]
fn a_change_of_the_people_is_one_set_record_inside_one_propose() {
    let members = [
        NewMember {
            account: Some("alice".to_string()),
            key: None,
            level: "approve".to_string(),
            label: "Alice".to_string(),
        },
        NewMember {
            account: None,
            key: Some(("verify-sig".to_string(), vec![4, 5, 6])),
            level: "view".to_string(),
            label: "the auditor".to_string(),
        },
        NewMember {
            account: Some("bob".to_string()),
            key: None,
            level: "propose".to_string(),
            label: String::new(),
        },
    ];
    let args =
        set_record_proposal("larimerllc", &members, 2, 3, true, 86_400, "new auditor").unwrap();
    let (role, list, reason, lifetime) = psio::from_pssz::<Proposed>(&args).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!(reason, "new auditor");
    assert_eq!(lifetime, None);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].sender, name("larimerllc"));
    assert_eq!(list[0].service, name("auth-multi"));
    assert_eq!(list[0].method, MethodNumber::from("setRecord"));
    let (role, packed, needed, control, public, lifetime) =
        psio::from_pssz::<Record>(&list[0].rawData).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!((needed, control, public, lifetime), (2, 3, true, 86_400));
    assert_eq!(packed.len(), 3);
    assert_eq!(packed[0].account, Some(name("alice")));
    assert_eq!(packed[0].key, None);
    assert_eq!((packed[0].level, packed[0].label.as_str()), (3, "Alice"));
    assert_eq!(packed[1].account, None);
    let key = packed[1].key.as_ref().unwrap();
    assert_eq!(key.service, name("verify-sig"));
    assert_eq!(key.rawData, vec![4, 5, 6]);
    assert_eq!(
        (packed[1].level, packed[1].label.as_str()),
        (1, "the auditor")
    );
    assert_eq!(packed[2].level, 2);

    let mut both = members.to_vec();
    both[0].key = Some(("verify-sig".to_string(), vec![1]));
    assert_eq!(
        set_record_proposal("larimerllc", &both, 2, 3, true, 0, "").unwrap_err(),
        "A member is a key or an account, one of the two."
    );
    let mut neither = members.to_vec();
    neither[0].account = None;
    assert!(set_record_proposal("larimerllc", &neither, 2, 3, true, 0, "").is_err());
    let mut owner = members.to_vec();
    owner[2].level = "owner".to_string();
    assert_eq!(
        set_record_proposal("larimerllc", &owner, 2, 3, true, 0, "").unwrap_err(),
        "\"owner\" is not a level"
    );
}

#[test]
fn a_change_of_control_needs_the_control_number() {
    let record = json!({ "approvalsNeeded": 2, "controlNeeded": 3 });
    let pay = act("larimerllc", "tokens", "credit", &[]);
    assert!(!is_control(&[pay.clone()]));
    assert_eq!(needed_for(&record, &[pay.clone()]), 2);
    for (service, method) in [
        ("auth-multi", "setRecord"),
        ("auth-multi", "setDefiner"),
        ("accounts", "setAuthServ"),
        ("transact", "runAs"),
    ] {
        let change = act("larimerllc", service, method, &[]);
        assert!(
            is_control(&[pay.clone(), change.clone()]),
            "{service}::{method}"
        );
        assert_eq!(needed_for(&record, &[pay.clone(), change]), 3);
    }
    // The same method name elsewhere changes nothing about control.
    assert!(!is_control(&[act(
        "larimerllc",
        "tokens",
        "setRecord",
        &[]
    )]));
    assert!(!is_control(&[act(
        "larimerllc",
        "auth-multi",
        "approve",
        &[]
    )]));
}

#[test]
fn the_keys_of_a_record_are_its_approving_key_members() {
    let record = json!({ "members": [
        { "account": "alice", "level": "approve", "keyService": null, "key": null },
        { "level": "approve", "keyService": "verify-sig", "key": "0aff10" },
        { "level": "view", "keyService": "verify-sig", "key": "0b" },
        { "level": "approve", "keyService": "verify-sig", "key": "0g" },
        { "level": "approve", "keyService": "", "key": "0c" },
        { "level": "approve", "keyService": "verify-sig", "key": "" },
    ]});
    assert_eq!(
        key_members(&record),
        vec![("verify-sig".to_string(), vec![0x0a, 0xff, 0x10])]
    );
    assert_eq!(key_members(&json!({})), vec![]);
}

#[test]
fn an_action_is_asked_about_by_the_hash_of_service_method_and_arguments() {
    // sha256 of: "tokens" as its number (8 bytes, least significant first),
    // "credit" as its number (the same way), then the arguments 01 02 03 -
    // worked out apart from this code (python3 hashlib over those bytes).
    let pay = act("larimerllc", "tokens", "credit", &[1, 2, 3]);
    let mut bytes = name("tokens").value.to_le_bytes().to_vec();
    bytes.extend_from_slice(&MethodNumber::from("credit").value.to_le_bytes());
    assert_eq!(hex(&bytes), PINNED_NAMES);
    assert_eq!(action_hash(&pay).as_deref(), Some(PINNED_HASH));
    // The sender is no part of it; the arguments are.
    let other = act("alice", "tokens", "credit", &[1, 2, 3]);
    assert_eq!(action_hash(&other), action_hash(&pay));
    let more = act("larimerllc", "tokens", "credit", &[1, 2, 4]);
    assert_ne!(action_hash(&more), action_hash(&pay));
    assert_eq!(action_hash(&act("a", "Not A Service", "credit", &[])), None);
}

const PINNED_NAMES: &str = "00000000f46aa61f000000000000483b";
const PINNED_HASH: &str = "d9d2398cd6835e6efdfb0d4c0fc3715e11626c514bc1b2107ebbb8d1edea7ef2";

#[test]
fn a_working_answer_gives_its_state_line_and_newest_deciding_proposal() {
    let working = json!({
        "state": "deciding",
        "line": "x".repeat(80),
        "proposals": [
            { "proposal": "12", "state": "deciding" },
            { "proposal": 31, "state": "deciding" },
            { "proposal": 40, "state": "sent" },
        ],
    });
    assert_eq!(
        working_of(&working),
        ("deciding".to_string(), "x".repeat(60), Some(31))
    );
    assert_eq!(
        working_of(&json!({})),
        ("none".to_string(), String::new(), None)
    );
}

#[test]
fn each_of_the_services_actions_says_what_it_is_in_sixty_characters() {
    let one = [act("larimerllc", "tokens", "credit", &[])];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &one, "", None).unwrap(),
    );
    assert_eq!(headline(&propose), "Propose to larimerllc: tokens · credit");
    assert_eq!(detail(&propose).as_deref(), Some("/#/larimerllc/waiting"));
    let two = [one[0].clone(), one[0].clone()];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &two, "", None).unwrap(),
    );
    assert_eq!(headline(&propose), "Propose to larimerllc: 2 actions");

    let id = psio::to_pssz(&(34u64,));
    assert_eq!(
        headline(&act("bob", "auth-multi", "approve", &id)),
        "Approve proposal 34"
    );
    assert_eq!(
        headline(&act("bob", "auth-multi", "withdraw", &id)),
        "Withdraw proposal 34"
    );
    assert_eq!(
        headline(&act(
            "bob",
            "auth-multi",
            "reject",
            &psio::to_pssz(&(34u64, "no".to_string()))
        )),
        "Reject proposal 34"
    );
    assert_eq!(
        headline(&act("bob", "auth-multi", "approve", &[1])),
        "Approve a proposal"
    );
    assert_eq!(detail(&act("bob", "auth-multi", "approve", &id)), None);

    let members = [
        NewMember {
            account: Some("alice".to_string()),
            key: None,
            level: "approve".to_string(),
            label: String::new(),
        },
        NewMember {
            account: Some("bob".to_string()),
            key: None,
            level: "approve".to_string(),
            label: String::new(),
        },
        NewMember {
            account: Some("carol".to_string()),
            key: None,
            level: "view".to_string(),
            label: String::new(),
        },
    ];
    let args = set_record_proposal("larimerllc", &members, 2, 2, false, 0, "").unwrap();
    let (_, list, ..) = psio::from_pssz::<Proposed>(&args).unwrap();
    let change = act("larimerllc", "auth-multi", "setRecord", &list[0].rawData);
    assert_eq!(
        headline(&change),
        "Change who controls larimerllc: 2 of 2, 3 listed"
    );
    assert_eq!(detail(&change).as_deref(), Some("/#/larimerllc/people"));

    let long = headline(&act("bob", "auth-multi", &"m".repeat(80), &[]));
    assert_eq!(long.chars().count(), 60);
    assert!(long.ends_with('…'));
}

#[test]
fn an_answer_with_errors_is_the_services_refusal_in_its_words() {
    match answer_data(r#"{"data":{"record":{"approvalsNeeded":2}}}"#) {
        Ok(data) => assert_eq!(data["record"]["approvalsNeeded"], 2),
        Err(_) => panic!("a plain answer was not read"),
    }
    match answer_data(
        r#"{"data":{"record":null},"errors":[{"message":"not authorized: a person is answered about itself"}]}"#,
    ) {
        Err(Said::Refusal(words)) => {
            assert_eq!(words, "not authorized: a person is answered about itself")
        }
        _ => panic!("an answer with errors was not a refusal"),
    }
    assert!(matches!(
        answer_data(r#"{"errors":[{}]}"#),
        Err(Said::Refusal(_))
    ));
    assert!(matches!(answer_data("{}"), Err(Said::Garbled(_))));
    assert!(matches!(answer_data("<html>"), Err(Said::Garbled(_))));
}

#[test]
fn a_record_that_leaves_the_account_public_says_what_public_opens_to_every_approver() {
    let members = [NewMember {
        account: Some("alice".to_string()),
        key: None,
        level: "approve".to_string(),
        label: String::new(),
    }];
    let change = |public: bool| {
        let args = set_record_proposal("larimerllc", &members, 1, 1, public, 0, "").unwrap();
        let (_, list, ..) = psio::from_pssz::<Proposed>(&args).unwrap();
        act("larimerllc", "auth-multi", "setRecord", &list[0].rawData)
    };
    // The whole sentence: everything a member with View sees, every app, an audit, who pays. No lesser public.
    assert_eq!(
        cautions(&change(true)),
        ["larimerllc would be public. Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading."]
    );
    // Turning it off, or leaving it off, is plain.
    assert_eq!(cautions(&change(false)), Vec::<String>::new());
    // Another action with the same bytes, and another service's setRecord, say nothing.
    let public = change(true);
    assert!(cautions(&act("larimerllc", "auth-multi", "setDefiner", &public.data)).is_empty());
    assert!(cautions(&act("larimerllc", "other", "setRecord", &public.data)).is_empty());
}

/// An action READ BACK FROM THE CHAIN names its method as the chain keeps it ("setrecord"; found on the demo
/// chain, where the proposal's line read "auth-multi · setrecord" and carried no caution). It is the same method.
#[test]
fn a_method_named_as_the_chain_keeps_it_is_the_same_method() {
    let members = [NewMember {
        account: Some("alice".to_string()),
        key: None,
        level: "approve".to_string(),
        label: String::new(),
    }];
    let args = set_record_proposal("larimerllc", &members, 1, 1, true, 0, "").unwrap();
    let (_, list, ..) = psio::from_pssz::<Proposed>(&args).unwrap();
    let sent = act("larimerllc", "auth-multi", "setRecord", &list[0].rawData);
    let kept = act("larimerllc", "auth-multi", "setrecord", &list[0].rawData);
    assert_eq!(
        headline(&kept),
        "Change who controls larimerllc: 1 of 1, 1 listed, public"
    );
    assert_eq!(headline(&kept), headline(&sent));
    assert_eq!(cautions(&kept), cautions(&sent));
    assert_eq!(cautions(&kept).len(), 1);
    assert!(is_control(&[kept.clone()]));
    assert_eq!(detail(&kept), detail(&sent));
    assert!(detail(&kept).is_some());
    // (A long name is kept as a number, and comes back as that number's text.)
    let id = psio::to_pssz(&(7u64,));
    let long = MethodNumber::from("sendPreApproved").to_string();
    assert_ne!(long, "sendPreApproved");
    assert_eq!(
        headline(&act("bob", "auth-multi", &long, &id)),
        "Send approved proposal 7"
    );
    assert!(is_control(&[act(
        "larimerllc",
        "accounts",
        "setauthserv",
        &[]
    )]));
}

#[test]
fn people_to_invite_become_one_proposal_of_invite_members_that_needs_the_control_rule() {
    let invites = [
        ("erin".to_string(), "approve".to_string()),
        ("frank".to_string(), "view".to_string()),
    ];
    let args = invite_members_proposal("larimerllc", &invites, "new people").unwrap();
    let (role, actions, reason, lifetime) =
        psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&args).unwrap();
    assert_eq!(
        (role, reason.as_str(), lifetime),
        (name("larimerllc"), "new people", None)
    );
    assert_eq!(actions.len(), 1);
    assert_eq!(
        (actions[0].sender, actions[0].service, actions[0].method),
        (
            name("larimerllc"),
            name("auth-multi"),
            MethodNumber::from("inviteMembers")
        )
    );
    // (account, [(person, level, label)]) as the service's `inviteMembers(account, invites)` reads it.
    let (account, packed) =
        psio::from_pssz::<(AccountNumber, Vec<(AccountNumber, u8, String)>)>(&actions[0].rawData)
            .unwrap();
    assert_eq!(account, name("larimerllc"));
    assert_eq!(
        packed,
        [
            (name("erin"), 3, String::new()),
            (name("frank"), 1, String::new())
        ]
    );
    // It changes who controls the account, as the service counts it; and says what it is.
    let invite = act(
        "larimerllc",
        "auth-multi",
        "inviteMembers",
        &actions[0].rawData,
    );
    assert!(is_control(&[invite.clone()]));
    assert_eq!(headline(&invite), "Invite 2 people to larimerllc");
    assert_eq!(detail(&invite).as_deref(), Some("/#/larimerllc/people"));
    // Nobody; somebody twice; the account itself; no such level.
    assert!(invite_members_proposal("larimerllc", &[], "").is_err());
    let twice = [invites[0].clone(), ("erin".to_string(), "view".to_string())];
    assert!(invite_members_proposal("larimerllc", &twice, "").is_err());
    assert!(invite_members_proposal(
        "larimerllc",
        &[("larimerllc".to_string(), "approve".to_string())],
        ""
    )
    .is_err());
    assert!(invite_members_proposal(
        "larimerllc",
        &[("erin".to_string(), "owner".to_string())],
        ""
    )
    .is_err());
}

/// A METHOD IS A NUMBER (gofractally/psibase#2718 item 8): the text of the
/// number of a method with a long name is `#` and 16 digits, which is no
/// name. Nothing gives a plugin another service's own spelling of its
/// method, so the line of such an action says its service alone; this
/// service's own methods are said by its own spelling.
fn proposing(service: &str, method: &str) -> String {
    let one = [act("larimerllc", service, method, &[])];
    headline(&act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &one, "", None).unwrap(),
    ))
}

#[test]
fn an_action_whose_methods_number_gives_no_name_is_said_by_its_service_alone() {
    assert_eq!(
        proposing("tokens", "transfer_from_account_to_account_with_memo_v2"),
        "Propose to larimerllc: tokens"
    );
}

#[test]
fn this_services_own_method_is_said_by_its_own_spelling() {
    assert_eq!(
        proposing("auth-multi", "sendPreApproved"),
        "Propose to larimerllc: auth-multi · sendPreApproved"
    );
}
