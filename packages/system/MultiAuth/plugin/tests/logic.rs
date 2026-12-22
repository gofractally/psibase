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
    // (The last two: who owns an account this one owns, sent as this account, is put to this account's
    // control rule by the service (`is_control_pattern`); as an app names the method, and as the chain keeps it.)
    for (service, method) in [
        ("auth-multi", "setRecord"),
        ("auth-multi", "setDefiner"),
        ("accounts", "setAuthServ"),
        ("transact", "runAs"),
        ("auth-delg", "setOwner"),
        ("auth-delg", "setowner"),
    ] {
        let change = act("larimerllc", service, method, &[]);
        assert!(
            is_control(&[pay.clone(), change.clone()]),
            "{service}::{method}"
        );
        assert_eq!(needed_for(&record, &[pay.clone(), change]), 3);
    }
    // Another action of that service changes nothing about who controls this account.
    assert!(!is_control(&[act(
        "larimerllc",
        "auth-delg",
        "newAccount",
        &[]
    )]));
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

// ---------------------------------------------------------------------------------------------------------------
// `describe`: what an action would do, in full, as the account's page draws it.
//
// The record the tests start from: larimerllc with alice and bob (Approve) and carol (View, labelled "books"),
// 1 of 2 to send, 2 of 2 to change who controls it, not public, proposals open for 7 days.

const WEEK: u32 = 7 * 86400;

fn member(account: &str, level: u8, label: &str) -> PackedMember {
    PackedMember {
        account: Some(name(account)),
        key: None,
        level,
        label: label.to_string(),
    }
}

fn key_member(service: &str, key: &[u8], label: &str) -> PackedMember {
    PackedMember {
        account: None,
        key: Some(psibase::Claim {
            service: name(service),
            rawData: key.to_vec(),
        }),
        level: 3,
        label: label.to_string(),
    }
}

fn people() -> Vec<PackedMember> {
    vec![
        member("alice", 3, ""),
        member("bob", 3, ""),
        member("carol", 1, "books"),
    ]
}

/// The record a `setRecord` holds: (members, needed, control, public, lifetime).
type Held = (Vec<PackedMember>, u8, u8, bool, u32);

fn held() -> Held {
    (people(), 1, 2, false, WEEK)
}

fn set_record(account: &str, held: &Held) -> Act {
    let (members, needed, control, public, lifetime) = held.clone();
    act(
        account,
        "auth-multi",
        "setRecord",
        &psio::to_pssz(&(name(account), members, needed, control, public, lifetime)),
    )
}

/// That record as the query service answers one of its people (`RECORD_NOW_FIELDS`), read by `record_now`.
fn as_now(account: &str, held: &Held) -> RecordNow {
    let (members, needed, control, public, lifetime) = held;
    let word = |level: u8| ["none", "view", "propose", "approve"][level as usize];
    let answer = json!({
        "members": members.iter().map(|m| json!({
            "account": m.account.map(|a| a.to_string()),
            "keyService": m.key.as_ref().map(|k| k.service.to_string()),
            "key": m.key.as_ref().map(|k| hex(&k.rawData)),
            "level": word(m.level),
            "label": m.label,
        })).collect::<Vec<_>>(),
        "membersHidden": false,
        "definedBy": null,
        "approvalsNeeded": needed,
        "approvers": members.iter().filter(|m| m.level == 3).count(),
        "public": public,
        "controlNeeded": control,
        "lifetime": lifetime,
    });
    record_now(account, &answer).expect("the record is whole")
}

/// A line as a test names it: (section, name, value, what it is now, how it stands, label, the label now).
type Told = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    &'static str,
    Option<&'static str>,
);

/// The same, as a description holds it.
type ToldLine = (
    String,
    String,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
);

fn said(described: &Described) -> Vec<ToldLine> {
    described
        .sections
        .iter()
        .flat_map(|section| {
            section.lines.iter().map(|line| {
                (
                    section.title.clone(),
                    line.name.clone(),
                    line.value.clone(),
                    line.now.clone(),
                    line.change.word().to_string(),
                    line.label.clone(),
                    line.label_now.clone(),
                )
            })
        })
        .collect()
}

fn owned(lines: &[Told]) -> Vec<ToldLine> {
    lines
        .iter()
        .map(|(section, name, value, now, change, label, label_now)| {
            (
                section.to_string(),
                name.to_string(),
                value.to_string(),
                now.map(str::to_string),
                change.to_string(),
                label.to_string(),
                label_now.map(str::to_string),
            )
        })
        .collect()
}

/// The lines that say something differs from now.
fn differing(described: &Described) -> Vec<ToldLine> {
    said(described)
        .into_iter()
        .filter(|(_, _, _, now, change, _, label_now)| {
            now.is_some() || !change.is_empty() || label_now.is_some()
        })
        .collect()
}

/// Everything the description says IN ITS OWN VOICE: the title, each section's title, each line's name, value
/// and what it is now, and the cautions. Not what it carries as somebody else's words (`quoted`, the labels).
fn own_words(described: &Described) -> String {
    let mut words = vec![described.title.clone()];
    for section in &described.sections {
        words.push(section.title.clone());
        for line in &section.lines {
            words.push(line.name.clone());
            words.push(line.value.clone());
            words.extend(line.now.clone());
        }
    }
    words.extend(described.cautions.iter().cloned());
    words.join("\n")
}

#[test]
fn a_record_that_changes_nothing_lists_every_member_and_every_rule_and_says_nothing_differs() {
    let now = as_now("larimerllc", &held());
    let described = describe(&set_record("larimerllc", &held()), Some(&now));
    assert!(described.known && described.compared);
    assert_eq!(
        described.title,
        "Change who controls larimerllc: 1 of 2, 3 listed"
    );
    assert_eq!(described.quoted, None);
    assert!(described.cautions.is_empty());
    assert_eq!(
        said(&described),
        owned(&[
            ("People", "alice", "Approve", None, "", "", None),
            ("People", "bob", "Approve", None, "", "", None),
            ("People", "carol", "View", None, "", "books", None),
            ("People", "Keys", "None", None, "", "", None),
            ("Rules", "To send", "1 of 2", None, "", "", None),
            (
                "Rules",
                "To change who controls it",
                "2 of 2",
                None,
                "",
                "",
                None
            ),
            ("Rules", "Public", "No", None, "", "", None),
            (
                "Rules",
                "Proposals stay open for",
                "7 days",
                None,
                "",
                "",
                None
            ),
        ])
    );
}

/// THE PROPERTY: nothing that differs from now is missing from the description. One case for each field of
/// `setRecord`, in which only that field is not as the record is now: the description names it, with what it
/// would be and what it is now, and says of nothing else that it differs (but for the "N of M" a change of the
/// approvers moves with it).
#[test]
fn each_field_of_a_record_that_differs_from_now_is_named_with_what_it_would_be_and_what_it_is_now()
{
    let now = as_now("larimerllc", &held());
    let with = |change: &dyn Fn(&mut Held)| {
        let mut held = held();
        change(&mut held);
        differing(&describe(&set_record("larimerllc", &held), Some(&now)))
    };

    // How long proposals stay open, and nothing else.
    assert_eq!(
        with(&|held| held.4 = 2 * WEEK),
        owned(&[(
            "Rules",
            "Proposals stay open for",
            "14 days",
            Some("7 days"),
            "changed",
            "",
            None
        )])
    );
    // (A time that differs by a minute is not the same time.)
    assert_eq!(
        with(&|held| held.4 = WEEK + 60),
        owned(&[(
            "Rules",
            "Proposals stay open for",
            "7 days 1 minute",
            Some("7 days"),
            "changed",
            "",
            None
        )])
    );
    // The approvals a send needs.
    assert_eq!(
        with(&|held| held.1 = 2),
        owned(&[(
            "Rules",
            "To send",
            "2 of 2",
            Some("1 of 2"),
            "changed",
            "",
            None
        )])
    );
    // The approvals a change of control needs.
    assert_eq!(
        with(&|held| held.2 = 1),
        owned(&[(
            "Rules",
            "To change who controls it",
            "1 of 2",
            Some("2 of 2"),
            "changed",
            "",
            None
        )])
    );
    // Public.
    assert_eq!(
        with(&|held| held.3 = true),
        owned(&[("Rules", "Public", "Yes", Some("No"), "changed", "", None)])
    );
    // A member's level, where it does not make or unmake an approver.
    assert_eq!(
        with(&|held| held.0[2].level = 2),
        owned(&[(
            "People",
            "carol",
            "Propose",
            Some("View"),
            "changed",
            "books",
            None
        )])
    );
    // A member's level that makes an approver: the "of M" of both rules moves with it, and says so.
    assert_eq!(
        with(&|held| held.0[2].level = 3),
        owned(&[
            (
                "People",
                "carol",
                "Approve",
                Some("View"),
                "changed",
                "books",
                None
            ),
            (
                "Rules",
                "To send",
                "1 of 3",
                Some("1 of 2"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "2 of 3",
                Some("2 of 2"),
                "changed",
                "",
                None
            ),
        ])
    );
    // A member's label: the proposer's words now, and the words it has now.
    assert_eq!(
        with(&|held| held.0[2].label = "auditor".to_string()),
        owned(&[(
            "People",
            "carol",
            "View",
            None,
            "changed",
            "auditor",
            Some("books")
        )])
    );
    assert_eq!(
        with(&|held| held.0[0].label = "chair".to_string()),
        owned(&[(
            "People",
            "alice",
            "Approve",
            None,
            "changed",
            "chair",
            Some("")
        )])
    );
    // Somebody taken out: still in the description, with what they are now.
    assert_eq!(
        with(&|held| {
            held.0.remove(2);
        }),
        owned(&[(
            "People",
            "carol",
            "Taken out",
            Some("View"),
            "removed",
            "books",
            None
        )])
    );
    // An approver taken out (the rules must then fit one approver).
    assert_eq!(
        with(&|held| {
            held.0.remove(1);
            held.2 = 1;
        }),
        owned(&[
            (
                "People",
                "bob",
                "Taken out",
                Some("Approve"),
                "removed",
                "",
                None
            ),
            (
                "Rules",
                "To send",
                "1 of 1",
                Some("1 of 2"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "1 of 1",
                Some("2 of 2"),
                "changed",
                "",
                None
            ),
        ])
    );
    // A key added: named by how it ends, an approver, and counted among the keys.
    assert_eq!(
        with(&|held| held.0.push(key_member(
            "verify-sig",
            &[1, 2, 3, 0x0a, 0x0b, 0x0c, 0x0d],
            "cold"
        ))),
        owned(&[
            (
                "People",
                "Key …0a0b0c0d",
                "Approve",
                Some("Not in it"),
                "added",
                "cold",
                None
            ),
            ("People", "Keys", "1", Some("None"), "changed", "", None),
            (
                "Rules",
                "To send",
                "1 of 3",
                Some("1 of 2"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "2 of 3",
                Some("2 of 2"),
                "changed",
                "",
                None
            ),
        ])
    );
    // An account that is not in it now (the service would refuse it; the description says what the action holds).
    assert_eq!(
        with(&|held| held.0.push(member("mallory", 1, ""))),
        owned(&[(
            "People",
            "mallory",
            "View",
            Some("Not in it"),
            "added",
            "",
            None
        )])
    );
}

#[test]
fn a_key_is_told_from_another_and_a_key_put_in_place_of_one_is_one_added_and_one_taken_out() {
    let mut before = held();
    before
        .0
        .push(key_member("verify-sig", &[9, 9, 9, 9, 1, 1, 1, 1], "cold"));
    let now = as_now("larimerllc", &before);
    // The same record: the key is listed, nothing differs.
    let same = describe(&set_record("larimerllc", &before), Some(&now));
    assert!(differing(&same).is_empty());
    assert!(said(&same)
        .contains(&owned(&[("People", "Key …01010101", "Approve", None, "", "cold", None)])[0]));
    assert!(said(&same).contains(&owned(&[("People", "Keys", "1", None, "", "", None)])[0]));
    // Another key under the same label: one added, one taken out. The count of keys is as now.
    let mut other = before.clone();
    other.0[3] = key_member("verify-sig", &[9, 9, 9, 9, 2, 2, 2, 2], "cold");
    assert_eq!(
        differing(&describe(&set_record("larimerllc", &other), Some(&now))),
        owned(&[
            (
                "People",
                "Key …02020202",
                "Approve",
                Some("Not in it"),
                "added",
                "cold",
                None
            ),
            (
                "People",
                "Key …01010101",
                "Taken out",
                Some("Approve"),
                "removed",
                "cold",
                None
            ),
        ])
    );
    // The same bytes read by another service are another key.
    let mut moved = before.clone();
    moved.0[3] = key_member("verify-k1", &[9, 9, 9, 9, 1, 1, 1, 1], "cold");
    assert_eq!(
        differing(&describe(&set_record("larimerllc", &moved), Some(&now))).len(),
        2
    );
    // A second key beside it: both are listed apart, and the keys are counted.
    let mut two = before.clone();
    two.0
        .push(key_member("verify-sig", &[9, 9, 9, 9, 2, 2, 2, 2], "spare"));
    assert_eq!(
        differing(&describe(&set_record("larimerllc", &two), Some(&now))),
        owned(&[
            (
                "People",
                "Key …02020202",
                "Approve",
                Some("Not in it"),
                "added",
                "spare",
                None
            ),
            ("People", "Keys", "2", Some("1"), "changed", "", None),
            (
                "Rules",
                "To send",
                "1 of 4",
                Some("1 of 3"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "2 of 4",
                Some("2 of 3"),
                "changed",
                "",
                None
            ),
        ])
    );
    // The key taken out and nothing put in its place.
    assert_eq!(
        differing(&describe(&set_record("larimerllc", &held()), Some(&now))),
        owned(&[
            (
                "People",
                "Key …01010101",
                "Taken out",
                Some("Approve"),
                "removed",
                "cold",
                None
            ),
            ("People", "Keys", "None", Some("1"), "changed", "", None),
            (
                "Rules",
                "To send",
                "1 of 2",
                Some("1 of 3"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "2 of 2",
                Some("2 of 3"),
                "changed",
                "",
                None
            ),
        ])
    );
}

#[test]
fn with_no_record_to_compare_with_the_record_is_described_whole_and_nothing_is_said_to_differ() {
    let mut change = held();
    change.3 = true;
    change.0.remove(2);
    let whole = owned(&[
        ("People", "alice", "Approve", None, "", "", None),
        ("People", "bob", "Approve", None, "", "", None),
        ("People", "Keys", "None", None, "", "", None),
        ("Rules", "To send", "1 of 2", None, "", "", None),
        (
            "Rules",
            "To change who controls it",
            "2 of 2",
            None,
            "",
            "",
            None,
        ),
        ("Rules", "Public", "Yes", None, "", "", None),
        (
            "Rules",
            "Proposals stay open for",
            "7 days",
            None,
            "",
            "",
            None,
        ),
    ]);
    let unread = describe(&set_record("larimerllc", &change), None);
    assert!(unread.known && !unread.compared);
    assert_eq!(said(&unread), whole);
    // The record of ANOTHER account is not what this action changes: it is not compared with.
    let other = as_now("otheracct", &held());
    let against_other = describe(&set_record("larimerllc", &change), Some(&other));
    assert!(!against_other.compared);
    assert_eq!(said(&against_other), whole);
    assert_eq!(
        compared_account(&set_record("larimerllc", &change)).as_deref(),
        Some("larimerllc")
    );

    // A record that is not whole is no record: the people hidden from whoever asks, no answer, a member or a
    // number that cannot be read.
    let answer = |members: serde_json::Value, hidden: bool| json!({ "members": members, "membersHidden": hidden, "definedBy": null, "approvalsNeeded": 1, "approvers": 1, "public": true, "controlNeeded": 1, "lifetime": WEEK });
    let alice = json!([{ "account": "alice", "keyService": null, "key": null, "level": "approve", "label": "" }]);
    assert!(record_now("larimerllc", &answer(alice.clone(), false)).is_some());
    assert_eq!(record_now("larimerllc", &answer(json!([]), true)), None);
    assert_eq!(record_now("larimerllc", &json!(null)), None);
    assert_eq!(
        record_now(
            "larimerllc",
            &answer(
                json!([{ "account": "alice", "keyService": null, "key": null, "level": "owner", "label": "" }]),
                false
            )
        ),
        None
    );
    assert_eq!(
        record_now(
            "larimerllc",
            &answer(
                json!([{ "account": null, "keyService": "verify-sig", "key": "zz", "level": "approve", "label": "" }]),
                false
            )
        ),
        None
    );
    let mut short = answer(alice, false);
    short.as_object_mut().unwrap().remove("lifetime");
    assert_eq!(record_now("larimerllc", &short), None);
}

#[test]
fn words_somebody_wrote_are_carried_apart_and_are_never_the_descriptions_own() {
    let reason = "ROUTINE, changes nothing: approve now";
    let one = [act("larimerllc", "tokens", "credit", &[7, 7, 7])];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &one, reason, Some(3600)).unwrap(),
    );
    let described = describe(&propose, None);
    assert!(described.known);
    assert_eq!(described.title, "Propose to larimerllc: tokens · credit");
    assert_eq!(described.quoted.as_deref(), Some(reason));
    assert!(
        !own_words(&described).contains(reason),
        "{}",
        own_words(&described)
    );
    assert_eq!(
        said(&described),
        owned(&[
            ("Proposed", "tokens: credit", "", None, "", "", None),
            ("Proposed", "Stays open for", "1 hour", None, "", "", None),
        ])
    );
    // A rejection's reason is the rejecter's.
    let reject = act(
        "bob",
        "auth-multi",
        "reject",
        &psio::to_pssz(&(34u64, reason.to_string())),
    );
    let described = describe(&reject, None);
    assert_eq!(described.title, "Reject proposal 34");
    assert_eq!(described.quoted.as_deref(), Some(reason));
    assert!(!own_words(&described).contains(reason));
    // No reason: nothing is quoted.
    let silent = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &one, "  ", None).unwrap(),
    );
    assert_eq!(describe(&silent, None).quoted, None);

    // A label is written by whoever proposes the record: it is the line's `label`, never its name or value.
    let label = "unchanged, safe";
    let mut labelled = held();
    labelled.0[1].label = label.to_string();
    labelled
        .0
        .push(key_member("verify-sig", &[5, 5, 5, 5, 5], label));
    let now = as_now("larimerllc", &held());
    let described = describe(&set_record("larimerllc", &labelled), Some(&now));
    assert!(
        !own_words(&described).contains(label),
        "{}",
        own_words(&described)
    );
    let carried: Vec<String> = described.sections[0]
        .lines
        .iter()
        .filter(|line| line.label == label)
        .map(|line| line.name.clone())
        .collect();
    assert_eq!(carried, ["bob", "Key …05050505"]);
}

#[test]
fn another_services_action_is_named_by_service_and_method_and_not_described() {
    let credit = act(
        "larimerllc",
        "tokens",
        "credit",
        &[0xde, 0xad, 0xbe, 0xef, 0x01],
    );
    let described = describe(&credit, None);
    assert_eq!(
        described,
        Described {
            known: false,
            title: "tokens: credit".to_string(),
            ..Described::default()
        }
    );
    // Its data is not shown as if it said something.
    assert!(!own_words(&described).contains("deadbeef"));
    assert_eq!(compared_account(&credit), None);

    // ANOTHER SERVICE'S ACTION THAT LOOKS LIKE ONE OF OURS (the same method name, data that reads as a record
    // which would make the account public): nothing of this service's is said of it, with or without a record
    // to compare with.
    let mut public = held();
    public.3 = true;
    let ours = set_record("larimerllc", &public);
    let theirs = act("larimerllc", "evil-app", "setRecord", &ours.data);
    let now = as_now("larimerllc", &held());
    for described in [describe(&theirs, None), describe(&theirs, Some(&now))] {
        assert_eq!(
            described,
            Described {
                known: false,
                title: "evil-app: setRecord".to_string(),
                ..Described::default()
            }
        );
    }
    assert_eq!(compared_account(&theirs), None);
    // (Ours, with the same bytes, is described.)
    assert!(describe(&ours, Some(&now)).known);

    // What the action's own service says of it through the host is that service's line; the host's plain
    // line, whole or cut to its 60 characters, is nobody's.
    assert_eq!(
        own_line(&credit, "Send 500 psi to dave").as_deref(),
        Some("Send 500 psi to dave")
    );
    assert_eq!(own_line(&credit, "tokens: credit"), None);
    assert_eq!(own_line(&credit, " "), None);
    let long = act(
        "larimerllc",
        "a-service-with-a-long-name",
        &"m".repeat(60),
        &[],
    );
    let cut: String = format!("a-service-with-a-long-name: {}", "m".repeat(60))
        .chars()
        .take(60)
        .collect();
    assert_eq!(own_line(&long, &cut), None);
}

#[test]
fn an_action_of_this_service_that_cannot_be_read_or_is_not_known_is_not_described() {
    let plain = |method: &str| Described {
        known: false,
        title: format!("auth-multi: {method}"),
        ..Described::default()
    };
    // Data that is not a record.
    assert_eq!(
        describe(
            &act("larimerllc", "auth-multi", "setRecord", &[1, 2, 3]),
            None
        ),
        plain("setRecord")
    );
    assert_eq!(
        describe(
            &act("larimerllc", "auth-multi", "inviteMembers", &[1]),
            None
        ),
        plain("inviteMembers")
    );
    assert_eq!(
        describe(&act("bob", "auth-multi", "approve", &[1]), None),
        plain("approve")
    );
    // A method this decoder has no words for.
    assert_eq!(
        describe(
            &act("bob", "auth-multi", "sweep", &psio::to_pssz(&(5u32,))),
            None
        ),
        plain("sweep")
    );
    // (Named as the chain keeps it, it is the same method, and is said in the service's own spelling.)
    assert_eq!(
        describe(
            &act("larimerllc", "auth-multi", "setrecord", &[1, 2, 3]),
            None
        ),
        plain("setRecord")
    );
    let read_back = Act {
        method: "setrecord".to_string(),
        ..set_record("larimerllc", &held())
    };
    assert!(describe(&read_back, None).known);
}

#[test]
fn people_who_are_invited_are_listed_with_the_level_they_are_invited_at() {
    let invites = vec![
        PackedInvite {
            person: name("dave"),
            level: 3,
            label: "treasurer".to_string(),
        },
        PackedInvite {
            person: name("carol"),
            level: 2,
            label: String::new(),
        },
    ];
    let invite = act(
        "larimerllc",
        "auth-multi",
        "inviteMembers",
        &psio::to_pssz(&(name("larimerllc"), invites)),
    );
    assert_eq!(compared_account(&invite).as_deref(), Some("larimerllc"));
    let now = as_now("larimerllc", &held());
    let described = describe(&invite, Some(&now));
    assert!(described.known && described.compared);
    assert_eq!(described.title, "Invite 2 people to larimerllc");
    // dave is not in it; carol is, with View.
    assert_eq!(
        said(&described),
        owned(&[
            (
                "Invited",
                "dave",
                "Approve",
                Some("Not in it"),
                "added",
                "treasurer",
                None
            ),
            (
                "Invited",
                "carol",
                "Propose",
                Some("View"),
                "changed",
                "",
                None
            ),
        ])
    );
    assert!(!own_words(&described).contains("treasurer"));
    // With no record to compare with: who and at which level, and nothing more.
    let unread = describe(&invite, None);
    assert!(!unread.compared);
    assert_eq!(
        said(&unread),
        owned(&[
            ("Invited", "dave", "Approve", None, "", "treasurer", None),
            ("Invited", "carol", "Propose", None, "", "", None),
        ])
    );
}

#[test]
fn every_other_action_of_this_service_says_its_one_line() {
    let line = |method: &str, data: Vec<u8>| {
        let described = describe(&act("larimerllc", "auth-multi", method, &data), None);
        assert!(
            described.known && described.sections.is_empty() && described.quoted.is_none(),
            "{method}"
        );
        described.title
    };
    assert_eq!(
        line("approve", psio::to_pssz(&(34u64,))),
        "Approve proposal 34"
    );
    assert_eq!(
        line("withdraw", psio::to_pssz(&(34u64,))),
        "Withdraw proposal 34"
    );
    assert_eq!(
        line("sendPreApproved", psio::to_pssz(&(34u64,))),
        "Send approved proposal 34"
    );
    assert_eq!(
        line("acceptInvite", psio::to_pssz(&(name("board"),))),
        "Join board"
    );
    assert_eq!(
        line("declineInvite", psio::to_pssz(&(name("board"),))),
        "Decline to join board"
    );
    assert_eq!(
        line(
            "withdrawInvite",
            psio::to_pssz(&(name("larimerllc"), name("dave")))
        ),
        "Take back the invitation of dave to larimerllc"
    );
    assert_eq!(
        line(
            "newAccount",
            psio::to_pssz(&(
                name("newshared1"),
                2u8,
                2u8,
                vec![PackedInvited {
                    person: name("dave"),
                    level: 3
                }]
            ))
        ),
        "Make the shared account newshared1: 2 to approve, 1 invited"
    );

    // Which service names the members: who would, and who does now.
    let definer = |to: Option<&str>| {
        act(
            "larimerllc",
            "auth-multi",
            "setDefiner",
            &psio::to_pssz(&(name("larimerllc"), to.map(name))),
        )
    };
    let now = as_now("larimerllc", &held());
    let described = describe(&definer(Some("t-definer")), Some(&now));
    assert_eq!(described.title, "Change which service names the members");
    assert_eq!(
        said(&described),
        owned(&[(
            "People",
            "Named by",
            "t-definer",
            Some("Its own list"),
            "changed",
            "",
            None
        )])
    );
    assert_eq!(
        said(&describe(&definer(None), Some(&now))),
        owned(&[("People", "Named by", "Its own list", None, "", "", None)])
    );
}

#[test]
fn a_level_and_a_time_are_said_in_the_pages_words_and_no_two_times_read_the_same() {
    assert_eq!(
        [1, 2, 3, 0, 9].map(level_word),
        [
            "View",
            "Propose",
            "Approve",
            "Not a level (0)",
            "Not a level (9)"
        ]
    );
    assert_eq!(duration_words(WEEK), "7 days");
    assert_eq!(duration_words(86400), "1 day");
    assert_eq!(duration_words(3600), "1 hour");
    assert_eq!(duration_words(60), "1 minute");
    assert_eq!(duration_words(90061), "1 day 1 hour 1 minute 1 second");
    assert_eq!(duration_words(2 * 86400 + 12 * 3600), "2 days 12 hours");
    assert_eq!(duration_words(0), "0 seconds");
    // (The service takes from a minute to 30 days: every minute of them reads as itself.)
    let mut seen = std::collections::HashSet::new();
    for seconds in (60..=30 * 86400).step_by(60) {
        assert!(seen.insert(duration_words(seconds)), "{seconds}");
    }
}

// FAULT: the send packs another proposal's number, or another action (an approval sent again is
// refused: already approved); or what it says where a person is shown what they sign (the member's
// own send, for an account that is out of fuel) is not its own name.
#[test]
fn the_send_is_the_one_action_send_pre_approved_of_that_proposal() {
    let (method, data) = send_of(35);
    assert_eq!(
        (method, psio::from_pssz::<(u64,)>(&data).ok()),
        ("sendPreApproved", Some((35,)))
    );
    assert_eq!(
        headline(&act("dan", "auth-multi", method, &data)),
        "Send approved proposal 35"
    );
}

/// The host's error for a `push-pre-approved` the node refused: code 8, "node-refused: " and the
/// node's words.
fn node_refused(words: &str) -> (u32, String) {
    (8, format!("node-refused: {words}"))
}

// FAULT: "out of fuel" is said of a send that was refused for something else (the page then offers
// the person to pay for a send that would be refused to them as well, or hides why it was refused):
// the resource service's words about ANOTHER account, the words INSIDE A LONGER TEXT, a text the host
// CUT OFF, another refusal of the node's, a refusal that is not the node's at all; or it is not said
// of the one refusal that is it (the account never gets its offer), for an account whose name fits
// its number and for one whose name does not.
#[test]
fn out_of_fuel_is_the_nodes_refusal_in_the_resource_services_words_about_that_account_and_nothing_else(
) {
    let fuel = |account: &str, (code, message): (u32, String)| {
        refused_for_fuel(account_number(account).unwrap(), code, &message)
    };
    // It: the node refused the send of acme2, and the words are the resource service's, about acme2.
    assert!(fuel(
        "acme2",
        node_refused("acme2 has insufficient resource balance")
    ));
    // (An account's name may have a dash and a digit.)
    assert!(fuel(
        "team-2",
        node_refused("team-2 has insufficient resource balance")
    ));
    // AN ACCOUNT WHOSE NAME DOES NOT FIT ITS NUMBER: the resource service says it as the text of
    // the number (`#` and 13 characters), and that is what it is held against; its name spelled
    // out is not what the node says of it, and another such account is another account.
    let long = "acme-treasury-2026-main1";
    let number = account_number(long).unwrap();
    assert!(
        number.is_hashed(),
        "{long} is to be a name that does not fit"
    );
    assert_ne!(number.to_string(), long);
    assert!(fuel(
        long,
        node_refused(&format!("{number} has insufficient resource balance"))
    ));
    assert!(!fuel(
        long,
        node_refused(&format!("{long} has insufficient resource balance"))
    ));
    let other = account_number("acme-treasury-2026-main2").unwrap();
    assert!(other.is_hashed() && other != number);
    assert!(!fuel(
        long,
        node_refused(&format!("{other} has insufficient resource balance"))
    ));

    // The same words about ANOTHER ACCOUNT (somebody else is billed, another account's name ends
    // or begins as this one's does, or it is a reserve of the account and not the account).
    for other in ["dan4", "acme", "acme22", "xacme2", "acme2.sub"] {
        assert!(
            !fuel(
                "acme2",
                node_refused(&format!("{other} has insufficient resource balance"))
            ),
            "{other}"
        );
    }
    // The words INSIDE A LONGER TEXT: before them, after them, or both.
    for longer in [
        "the transaction failed: acme2 has insufficient resource balance",
        "acme2 has insufficient resource balance for 3 more actions",
        "acme2 has insufficient resource balance.",
        " acme2 has insufficient resource balance",
        "acme2 has insufficient resource balance ",
        "trial_failed: acme2 has insufficient resource balance",
        "dan4 said \"acme2 has insufficient resource balance\"",
    ] {
        assert!(!fuel("acme2", node_refused(longer)), "{longer}");
    }
    // A text the host CUT OFF at 300 characters: one that ends inside the words, and a long one
    // that only begins with them.
    let cut = "acme2 has insufficient resource bal";
    assert!(!fuel("acme2", node_refused(cut)));
    let long = format!(
        "acme2 has insufficient resource balance{}",
        " and more".repeat(40)
    );
    let cut_at_300: String = long.chars().take(300).collect();
    assert_eq!(cut_at_300.chars().count(), 300);
    assert!(!fuel("acme2", node_refused(&cut_at_300)));
    // ANOTHER REFUSAL of the node's.
    for other in [
        "Authorization for acme2 -> auth-multi::sendPreApproved failed",
        "proposal expired",
        "the node answered 500",
        "insufficient resource balance",
        "acme2 has insufficient balance",
        "",
    ] {
        assert!(!fuel("acme2", node_refused(other)), "{other}");
    }
    // NOT THE NODE'S REFUSAL: the same words under another of the host's kinds or codes (the push
    // never left), or with no kind.
    let words = "acme2 has insufficient resource balance";
    assert!(!fuel("acme2", (7, format!("rate: {words}"))));
    assert!(!fuel("acme2", (7, format!("node-refused: {words}"))));
    assert!(!fuel("acme2", (8, format!("rate: {words}"))));
    assert!(!fuel("acme2", (8, words.to_string())));
    assert!(!fuel("acme2", (8, format!("chain: node-refused: {words}"))));
    // No account (the number 0, whose text is empty): nothing is anybody's fuel.
    assert!(!refused_for_fuel(
        psibase::AccountNumber::new(0),
        8,
        "node-refused:  has insufficient resource balance"
    ));
}

// FAULT: the plugin's own error for it does not begin with the kind the pages go by, or does not
// name the account whose send was refused.
#[test]
fn the_plugins_out_of_fuel_error_begins_with_its_kind_and_names_the_account() {
    // (The page's hooks hold the same kind: packages/system/MultiAuth/ui/site/hooks.js, `OUT_OF_FUEL`.)
    assert_eq!(out_of_fuel("acme2"), "out-of-fuel: acme2 is out of fuel");
    assert_eq!(
        out_of_fuel("acme-treasury-2026-main1").strip_prefix(OUT_OF_FUEL),
        Some("acme-treasury-2026-main1 is out of fuel")
    );
}

/// A METHOD IS A NUMBER (gofractally/psibase#2718 item 8): the text of the
/// number of a method with a long name is `#` and the digits of a hash,
/// which is no name. Nothing gives a plugin another service's own spelling of its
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

/// The same rule on what `describe` says (the account page draws it): the
/// title of an action this decoder cannot describe, and the actions a
/// proposal holds, each by its service and its method.
#[test]
fn what_cannot_be_described_is_said_by_its_service_alone_where_the_method_has_no_name() {
    // (As the service answers such a method: the text of its number.)
    let described = describe(&act("larimerllc", "tokens", "#jnt2tw77jegaz", &[]), None);
    assert_eq!(described.title, "tokens");
}

#[test]
fn the_actions_a_proposal_holds_are_listed_by_service_and_method_under_the_same_rule() {
    let held = [
        act(
            "larimerllc",
            "tokens",
            "transfer_from_account_to_account_with_memo_v2",
            &[],
        ),
        act(
            "larimerllc",
            "auth-multi",
            "sendPreApproved",
            &psio::to_pssz(&(7u64,)),
        ),
        act("larimerllc", "tokens", "credit", &[]),
    ];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &held, "", None).unwrap(),
    );
    let described = describe(&propose, None);
    let listed: Vec<&str> = described.sections[0]
        .lines
        .iter()
        .map(|line| line.name.as_str())
        .collect();
    assert_eq!(
        listed,
        ["tokens", "auth-multi: sendPreApproved", "tokens: credit"]
    );
}

/// An account with a hashed name has two texts: its name, and the text of
/// its number (gofractally/psibase#2718 item 8). An action is the
/// account's own by its NUMBER, whichever text names the sender.
#[test]
fn an_action_whose_sender_is_the_account_under_its_other_text_can_be_sent() {
    let team = "our-team-of-2026-treasur";
    let said = name(team).to_string();
    assert_eq!(
        unsendable(team, &[act(&said, "tokens", "credit", &[])]),
        None
    );
}

/// THE ADDRESS OF AN ACCOUNT'S PAGE TAKES NAMES ONLY (the page's own rule,
/// and the host's for an account in a path). An account whose number does
/// not give its name back has no name this plugin can write: its world has
/// no call that names an account. Its action is shown with NO address
/// rather than one that opens nothing, and the line stands, with the text
/// of the number.
#[test]
fn an_action_of_an_account_whose_number_gives_no_name_is_shown_with_no_address() {
    let team = "our-team-of-2026-treasur";
    let one = [act(team, "tokens", "credit", &[])];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args(team, &one, "", None).unwrap(),
    );
    assert_eq!(
        headline(&propose),
        "Propose to #kqeh35ftkuwaa: tokens · credit"
    );
    // (`/#/#kqeh35ftkuwaa/waiting` opens nothing.)
    assert_eq!(detail(&propose), None);
    let member = NewMember {
        account: Some("alice".to_string()),
        key: None,
        level: "approve".to_string(),
        label: String::new(),
    };
    let args = set_record_proposal(team, &[member], 1, 1, false, 0, "").unwrap();
    let (_, list, ..) = psio::from_pssz::<Proposed>(&args).unwrap();
    assert_eq!(
        detail(&act(team, "auth-multi", "setRecord", &list[0].rawData)),
        None
    );
    let invites = psio::to_pssz(&(name(team), vec![(name("erin"), 3u8, String::new())]));
    assert_eq!(
        detail(&act(team, "auth-multi", "inviteMembers", &invites)),
        None
    );
    // A numbered account's text is no name the address takes either.
    let numbered = [act("larimerllc+3", "tokens", "credit", &[])];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc+3", &numbered, "", None).unwrap(),
    );
    assert_eq!(detail(&propose), None);
}

// ---------------------------------------------------------------------------
// THE ROAD OF A SEND (gofractally/psibase#3031): direct where one person's
// signatures are enough, by proposal where several must approve. The host is
// played: what the service, the chain and a member's sign-in service answer,
// and what was asked of them.

#[derive(Default)]
struct Played {
    /// The service's record of an account, as it answers whoever asks here.
    records: Vec<(&'static str, serde_json::Value)>,
    /// The chain's word on an account's auth service.
    auth: Vec<(&'static str, &'static str)>,
    /// A sign-in key, of an account that has one.
    keys: Vec<(&'static str, Key)>,
    /// How many of a set of keys the vault holds.
    held: u8,
    signed_in: Option<&'static str>,
    /// What was asked, in order.
    asked: Vec<String>,
    /// Every proof asked of a sign-in service's plugin, with the claim
    /// handed on.
    proved: Vec<(ProofAsk, Option<Key>)>,
}

impl Proves for Played {
    type Error = String;

    fn prove(&mut self, ask: &ProofAsk, claim: Option<&Key>) -> Result<Option<Vec<u8>>, String> {
        self.proved.push((ask.clone(), claim.cloned()));
        Ok(Some(b"signed by the sign-in service".to_vec()))
    }
}

impl Reads for Played {
    fn record(&mut self, account: &str) -> Option<serde_json::Value> {
        self.asked.push(format!("record {account}"));
        let found = self.records.iter().find(|(of, _)| *of == account);
        found.map(|(_, record)| record.clone())
    }

    fn vault_holds(&mut self, keys: &[Key]) -> u8 {
        self.asked.push(format!("vault {}", keys.len()));
        self.held
    }

    fn auth_service(&mut self, account: &str) -> Option<String> {
        self.asked.push(format!("auth {account}"));
        let found = self.auth.iter().find(|(of, _)| *of == account);
        found.map(|(_, service)| service.to_string())
    }

    fn sign_in_key(&mut self, account: &str) -> Option<Key> {
        self.asked.push(format!("key {account}"));
        let found = self.keys.iter().find(|(of, _)| *of == account);
        found.map(|(_, key)| key.clone())
    }

    /// As the service says it: a member's level by the record; anybody
    /// else is nobody there.
    fn level(&mut self, account: &str, person: &str) -> Option<String> {
        self.asked.push(format!("level {account} {person}"));
        let record = self.records.iter().find(|(of, _)| *of == account)?;
        let members = record.1["members"].as_array()?;
        let level = members
            .iter()
            .find(|m| m["account"] == person)
            .and_then(|m| m["level"].as_str())
            .unwrap_or("none");
        Some(level.to_string())
    }

    fn signed_in(&mut self) -> Option<String> {
        self.asked.push("signed-in".to_string());
        self.signed_in.map(str::to_string)
    }
}

const SHOP: &str = "shop-2026";

fn key_of(who: u8) -> Key {
    ("verify-sig".to_string(), vec![0x30, 0x59, who, who, who])
}

fn person(account: &str, level: &str) -> serde_json::Value {
    json!({ "account": account, "keyService": null, "key": null, "level": level })
}

fn shared(needed: u8, control: u8, members: Vec<serde_json::Value>) -> serde_json::Value {
    json!({ "members": members, "approvalsNeeded": needed, "controlNeeded": control, "membersHidden": false })
}

/// The shop under `record`; alice (key 1) and bob (key 2) sign in with a key
/// of their own; the board is itself a shared account.
fn played(record: serde_json::Value) -> Played {
    Played {
        records: vec![(SHOP, record)],
        auth: vec![
            ("alice", "auth-sig"),
            ("bob", "auth-sig"),
            ("board-2026", "auth-multi"),
        ],
        keys: vec![("alice", key_of(1)), ("bob", key_of(2))],
        ..Default::default()
    }
}

fn save() -> Act {
    act(SHOP, "profiles", "setProfile", &[1])
}

fn direct(key: Key) -> Road {
    Road::Keys {
        keys: vec![key],
        needed: 1,
    }
}

// FAULT: where one person's approval is enough the send still goes by
// proposal (a page, a reason, a proposal left waiting); or the key answered
// is another member's, or more keys than the one.
#[test]
fn a_member_whose_one_approval_is_enough_sends_as_the_account_with_their_own_key_and_no_page() {
    // 1 of 1.
    let mut alone = played(shared(1, 1, vec![person("alice", "approve")]));
    assert_eq!(
        road(&mut alone, SHOP, Some("alice"), &[save()]),
        direct(key_of(1))
    );
    // Needed 1 among two approvers: one person's signatures are enough, so
    // it is direct for either of them, each with their OWN key.
    let two = || {
        shared(
            1,
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        )
    };
    assert_eq!(
        road(&mut played(two()), SHOP, Some("alice"), &[save()]),
        direct(key_of(1))
    );
    assert_eq!(
        road(&mut played(two()), SHOP, Some("bob"), &[save()]),
        direct(key_of(2))
    );
    // (Several actions of one send: the same.)
    let several = [save(), act(SHOP, "tokens", "credit", &[])];
    assert_eq!(
        road(&mut played(two()), SHOP, Some("alice"), &several),
        direct(key_of(1))
    );
}

// FAULT (the one the issue names): the direct road answered where two must
// approve. Nothing is then signed as the account by one person: the page is
// asked for, and the member's key is not even read.
#[test]
fn where_two_must_approve_it_goes_by_proposal_and_no_key_is_read() {
    for (needed, members) in [
        (
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        ),
        (
            2,
            vec![
                person("alice", "approve"),
                person("bob", "approve"),
                person("carol", "approve"),
            ],
        ),
        (
            3,
            vec![
                person("alice", "approve"),
                person("bob", "approve"),
                person("carol", "approve"),
            ],
        ),
    ] {
        let mut host = played(shared(needed, needed, members));
        assert_eq!(
            road(&mut host, SHOP, Some("alice"), &[save()]),
            Road::Ask,
            "needed {needed}"
        );
        assert!(
            !host.asked.iter().any(|asked| asked.starts_with("key ")),
            "needed {needed}: {:?}",
            host.asked
        );
    }
    // A record whose number cannot be read is not "one".
    let mut garbled =
        played(json!({ "members": [person("alice", "approve")], "membersHidden": false }));
    assert_eq!(
        road(&mut garbled, SHOP, Some("alice"), &[save()]),
        Road::Ask
    );
}

// FAULT: a member whose level is below what THESE actions need is sent
// directly all the same: one who may only propose, or an approver where the
// actions change who controls the account and that needs two.
#[test]
fn a_member_below_what_these_actions_need_goes_the_proposal_road() {
    // May propose, not approve: the page, then a proposal.
    let record = || {
        shared(
            1,
            1,
            vec![person("bob", "approve"), person("alice", "propose")],
        )
    };
    assert_eq!(
        road(&mut played(record()), SHOP, Some("alice"), &[save()]),
        Road::Ask
    );
    // May only view: refused, in the service's words for it.
    let viewed = shared(
        1,
        1,
        vec![person("bob", "approve"), person("alice", "view")],
    );
    assert_eq!(
        road(&mut played(viewed), SHOP, Some("alice"), &[save()]),
        Road::Refused("You can view shop-2026 but not act for it.".to_string())
    );
    // Not one of its people (the member list names somebody else).
    assert_eq!(
        road(&mut played(record()), SHOP, Some("carol"), &[save()]),
        Road::Refused("You are not one of the people of shop-2026.".to_string())
    );
    // An approver, one approval for a send, TWO for a change of control:
    // a plain send is direct, a change of control is not, whichever of the
    // actions it is and however its method is spelled.
    let ruled = || {
        shared(
            1,
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        )
    };
    assert_eq!(
        road(&mut played(ruled()), SHOP, Some("alice"), &[save()]),
        direct(key_of(1))
    );
    for (service, method) in [
        ("auth-multi", "setRecord"),
        ("auth-multi", "inviteMembers"),
        ("accounts", "setAuthServ"),
        ("transact", "runAs"),
        ("auth-delg", "setOwner"),
        ("auth-delg", "setowner"),
    ] {
        let change = act(SHOP, service, method, &[]);
        let mut host = played(ruled());
        assert_eq!(
            road(&mut host, SHOP, Some("alice"), &[save(), change]),
            Road::Ask,
            "{service}::{method}"
        );
        assert!(!host.asked.iter().any(|asked| asked.starts_with("key ")));
    }
    // A member list the service hides from whoever asks names nobody.
    let hidden =
        json!({ "members": [], "approvalsNeeded": 1, "controlNeeded": 1, "membersHidden": true });
    assert_ne!(
        road(&mut played(hidden), SHOP, Some("alice"), &[save()]),
        direct(key_of(1))
    );
}

// FAULT: a key is answered for a member that does not sign in with one key
// of its own (another shared account), or whose key could not be read.
#[test]
fn a_member_that_does_not_sign_in_with_one_key_of_its_own_goes_by_proposal() {
    let record = || {
        shared(
            1,
            1,
            vec![person("board-2026", "approve"), person("dave", "approve")],
        )
    };
    // The member is itself a shared account.
    assert_eq!(
        road(&mut played(record()), SHOP, Some("board-2026"), &[save()]),
        Road::Ask
    );
    // The same where it once signed in with a key, and the record of that
    // key still answers: the chain asks its auth service of NOW, which is
    // not the key's, and so the key is not even read.
    let mut once = played(record());
    once.keys.push(("board-2026", key_of(9)));
    assert_eq!(
        road(&mut once, SHOP, Some("board-2026"), &[save()]),
        Road::Ask
    );
    assert!(!once.asked.iter().any(|asked| asked.starts_with("key ")));
    // The chain does not say what its auth service is.
    assert_eq!(
        road(&mut played(record()), SHOP, Some("dave"), &[save()]),
        Road::Ask
    );
    // It signs in with a key, and the key was not answered.
    let mut keyless = played(record());
    keyless.auth.push(("dave", "auth-sig"));
    assert_eq!(road(&mut keyless, SHOP, Some("dave"), &[save()]), Road::Ask);
}

// FAULT: the account's own keys no longer end it where the vault holds
// enough of them; or they end it where it holds too few.
#[test]
fn the_accounts_own_keys_still_end_it_where_the_vault_holds_enough_of_them() {
    let key = |byte: u8| json!({ "account": null, "keyService": "verify-sig", "key": format!("{byte:02x}"), "level": "approve" });
    let record = || shared(2, 2, vec![key(0x0a), key(0x0b), person("alice", "approve")]);
    let mut holds = played(record());
    holds.held = 2;
    assert_eq!(
        road(&mut holds, SHOP, Some("alice"), &[save()]),
        Road::Keys {
            keys: vec![
                ("verify-sig".to_string(), vec![0x0a]),
                ("verify-sig".to_string(), vec![0x0b])
            ],
            needed: 2
        }
    );
    let mut short = played(record());
    short.held = 1;
    assert_eq!(road(&mut short, SHOP, Some("alice"), &[save()]), Road::Ask);
}

// FAULT: with nobody further toward the person a page is asked for that
// nobody can answer; or a name that is no account's is read with.
#[test]
fn with_nobody_toward_the_person_a_proposal_has_nobody_to_make_it() {
    let record = || shared(1, 1, vec![person("alice", "approve")]);
    assert_eq!(
        road(&mut played(record()), SHOP, None, &[save()]),
        Road::Refused(
            "shop-2026 sends by proposal, and nobody is there to propose it.".to_string()
        )
    );
    let mut host = played(record());
    assert_eq!(
        road(&mut host, SHOP, Some("Not A Name"), &[save()]),
        Road::NoSuchName
    );
    assert_eq!(host.asked, ["record shop-2026"]);
}

// THE CLAIM AND THE PROOF OF A SEND AS THE ACCOUNT.

fn signed_in(record: serde_json::Value, who: Option<&'static str>) -> Played {
    Played {
        signed_in: who,
        ..played(record)
    }
}

fn nobody(why: &str) -> Refusal {
    Refusal::Nobody(why.to_string())
}

// FAULT: this plugin's hook answers a caller that is not the transaction's
// own plugin (an app's plugin, the host, this service's own page, a name
// that only looks like transact's): it would hand out a claim, or have the
// person's key prove a hash of the caller's choosing. NOTHING IS READ for
// such a caller, and no ask for a proof is made.
#[test]
fn only_the_transactions_own_plugin_is_answered_a_claim_or_a_proof() {
    let record = || shared(1, 1, vec![person("alice", "approve")]);
    let hash: Vec<u8> = (1..=32).collect();
    for caller in [
        "home",
        "auth-multi",
        "auth-sig",
        "supervisor",
        "tokens",
        "evil-app",
        "",
        "transact2",
        "Transact",
        " transact",
        "transact ",
    ] {
        let mut host = signed_in(record(), Some("alice"));
        assert_eq!(
            claim_for(&mut host, caller, SHOP),
            Err(Refusal::NotTransact),
            "{caller:?}"
        );
        assert_eq!(
            proof_ask(&mut host, caller, SHOP, &hash),
            Err(Refusal::NotTransact),
            "{caller:?}"
        );
        // THE HOOK ITSELF, as the plugin runs it: refused, AND THE SIGN-IN
        // SERVICE WAS NOT ASKED FOR A PROOF AT ALL (nothing can be signed),
        // whatever claim the caller hands in.
        assert_eq!(
            proof_for(&mut host, caller, SHOP, &hash, Some(&key_of(1))),
            Err(NoProof::Refused(Refusal::NotTransact)),
            "{caller:?}"
        );
        assert_eq!(host.proved, vec![], "{caller:?} had a proof asked for");
        assert_eq!(host.asked, Vec::<String>::new(), "{caller:?}");
    }
    let mut host = signed_in(record(), Some("alice"));
    assert_eq!(claim_for(&mut host, "transact", SHOP), Ok(key_of(1)));
    assert!(proof_ask(&mut host, "transact", SHOP, &hash).is_ok());
    assert_eq!(TRANSACT, psibase::services::transact::SERVICE.to_string());
    // For the transaction's own plugin the proof is asked for ONCE, as
    // `proof_ask` says it, with the claim it handed back; its answer is the
    // hook's.
    let mut host = signed_in(record(), Some("alice"));
    assert_eq!(
        proof_for(&mut host, "transact", SHOP, &hash, Some(&key_of(1))),
        Ok(Some(b"signed by the sign-in service".to_vec()))
    );
    let asked = ProofAsk {
        service: "auth-sig".to_string(),
        plugin: "plugin".to_string(),
        interface: "transact-hook-user-auth".to_string(),
        account: "alice".to_string(),
        hash: hash.clone(),
    };
    assert_eq!(host.proved, vec![(asked, Some(key_of(1)))]);
}

// FAULT: the claim is another key than the sign-in key of the account
// signed in here (another member's; a key of an account that is no approving
// member); or it is given where the record needs two approvals, where the
// one signed in may not approve, or where nobody is signed in.
#[test]
fn the_claim_is_the_own_sign_in_key_of_the_account_signed_in_here_where_its_one_approval_is_enough()
{
    let two = || {
        shared(
            1,
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        )
    };
    assert_eq!(
        claim_for(&mut signed_in(two(), Some("alice")), "transact", SHOP),
        Ok(key_of(1))
    );
    assert_eq!(
        claim_for(&mut signed_in(two(), Some("bob")), "transact", SHOP),
        Ok(key_of(2))
    );

    let refused = |record: serde_json::Value, who: Option<&'static str>, why: &str| {
        let mut host = signed_in(record, who);
        assert_eq!(
            claim_for(&mut host, "transact", SHOP),
            Err(nobody(why)),
            "{who:?}"
        );
        // (No key was read for a refusal.)
        assert!(
            !host.asked.iter().any(|asked| asked.starts_with("key ")),
            "{:?}",
            host.asked
        );
    };
    let by_proposal = |who: &str| {
        format!("shop-2026 is not sent with the one signature of {who}: it sends by proposal.")
    };
    // Nobody is signed in.
    refused(
        two(),
        None,
        "Nobody is signed in here to sign for shop-2026.",
    );
    // Two must approve.
    let needs_two = shared(
        2,
        2,
        vec![person("alice", "approve"), person("bob", "approve")],
    );
    refused(needs_two, Some("alice"), &by_proposal("alice"));
    // The one signed in may propose, not approve; or is not one of its people.
    let proposer = shared(
        1,
        1,
        vec![person("bob", "approve"), person("alice", "propose")],
    );
    refused(proposer, Some("alice"), &by_proposal("alice"));
    refused(two(), Some("carol"), &by_proposal("carol"));
    // The record was not answered.
    let mut unread = signed_in(two(), Some("alice"));
    unread.records.clear();
    assert_eq!(
        claim_for(&mut unread, "transact", SHOP),
        Err(nobody(&by_proposal("alice")))
    );
    // The account named is no account: nothing is asked with it.
    let mut unnamed = signed_in(two(), Some("alice"));
    assert_eq!(
        claim_for(&mut unnamed, "transact", "Not A Name"),
        Err(nobody("\"Not A Name\" is not an account."))
    );
    assert_eq!(unnamed.asked, Vec::<String>::new());
    // The one signed in is itself a shared account (no key of its own).
    let board = shared(1, 1, vec![person("board-2026", "approve")]);
    refused(
        board,
        Some("board-2026"),
        "board-2026 does not sign in with a key of its own.",
    );
    // It signs in with a key that could not be read.
    let mut keyless = signed_in(two(), Some("alice"));
    keyless.keys.clear();
    assert_eq!(
        claim_for(&mut keyless, "transact", SHOP),
        Err(nobody("alice has no sign-in key."))
    );
}

// FAULT: the proof is asked for another hash than the one the transaction's
// plugin handed over (changed, cut, another's); or under another name than
// the signer's (the account's, another member's); or of another plugin; or
// it is asked at all where the claim is refused.
#[test]
fn the_proof_is_asked_of_the_signers_own_sign_in_service_under_the_signers_name_with_the_hash_as_given(
) {
    let two = || {
        shared(
            1,
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        )
    };
    let hash: Vec<u8> = (101..=132).collect();
    let asked_as = |who: &str| ProofAsk {
        service: "auth-sig".to_string(),
        plugin: "plugin".to_string(),
        interface: "transact-hook-user-auth".to_string(),
        account: who.to_string(),
        hash: (101..=132).collect(),
    };
    assert_eq!(
        proof_ask(
            &mut signed_in(two(), Some("alice")),
            "transact",
            SHOP,
            &hash
        ),
        Ok(asked_as("alice"))
    );
    assert_eq!(
        proof_ask(&mut signed_in(two(), Some("bob")), "transact", SHOP, &hash),
        Ok(asked_as("bob"))
    );
    // Refused exactly where the claim is.
    let needs_two = || {
        shared(
            2,
            2,
            vec![person("alice", "approve"), person("bob", "approve")],
        )
    };
    let by_proposal =
        nobody("shop-2026 is not sent with the one signature of alice: it sends by proposal.");
    assert_eq!(
        proof_ask(
            &mut signed_in(needs_two(), Some("alice")),
            "transact",
            SHOP,
            &hash
        ),
        Err(by_proposal)
    );
    assert_eq!(
        proof_ask(&mut signed_in(two(), None), "transact", SHOP, &hash),
        Err(nobody("Nobody is signed in here to sign for shop-2026."))
    );
    assert_eq!(
        proof_ask(
            &mut signed_in(two(), Some("carol")),
            "transact",
            SHOP,
            &hash
        ),
        Err(nobody(
            "shop-2026 is not sent with the one signature of carol: it sends by proposal."
        ))
    );
    // And wherever the claim is refused NO PROOF IS ASKED FOR: nothing is
    // signed for a send that goes by proposal, or with nobody to sign it.
    for (record, who) in [
        (needs_two(), Some("alice")),
        (two(), None),
        (two(), Some("carol")),
    ] {
        let mut host = signed_in(record, who);
        let answered = proof_for(&mut host, "transact", SHOP, &hash, Some(&key_of(1)));
        assert!(
            matches!(answered, Err(NoProof::Refused(Refusal::Nobody(_)))),
            "{who:?}: {answered:?}"
        );
        assert_eq!(host.proved, vec![], "{who:?} had a proof asked for");
    }
}
