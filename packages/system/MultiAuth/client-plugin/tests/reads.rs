//! The plugin's answer parsing and action packing, held to answers shaped as
//! `auth-multi+1` writes them (the fields of `RECORD_FIELDS`,
//! `PROPOSAL_FIELDS`, `CLOSED_FIELDS`) and to the arguments the service's
//! actions take.

use auth_multi_client_plugin::api::{Act, Invite, InvitedPerson, Member, WrapAsk};
use auth_multi_client_plugin::*;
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
type SetRecord = (AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);

#[test]
fn a_record_is_read_as_the_service_wrote_it() {
    let record = read_record(&json!({
        "account": "larimerllc", "status": "active",
        "members": [
            { "account": "alice", "keyService": "", "key": "", "level": "approve", "label": "Alice" },
            { "account": "", "keyService": "verify-sig", "key": "0aff10", "level": "view", "label": "auditor" },
        ],
        "membersHidden": true, "definedBy": "auth-multi",
        "invited": [{ "person": "erin", "level": 3, "by": "alice" }, { "person": "frank", "level": 1, "by": "bob" }],
        "approvalsNeeded": 2, "approvers": 3, "public": false, "controlNeeded": 3,
        "lifetime": 604800, "changes": 4, "changed": "2026-12-14T02:15:00Z", "yourLevel": "approve",
    }))
    .unwrap();
    assert_eq!(
        (record.account.as_str(), record.status.as_str()),
        ("larimerllc", "active")
    );
    assert_eq!(record.members.len(), 2);
    // Who is invited is said apart: no members.
    assert_eq!(
        record.invited,
        [
            InvitedPerson {
                account: "erin".into(),
                level: "approve".into(),
                by: "alice".into()
            },
            InvitedPerson {
                account: "frank".into(),
                level: "view".into(),
                by: "bob".into()
            },
        ]
    );
    assert_eq!(
        (
            record.members[0].account.as_str(),
            record.members[0].level.as_str(),
            record.members[0].label.as_str(),
            record.members[0].key.len()
        ),
        ("alice", "approve", "Alice", 0)
    );
    assert_eq!(
        (
            record.members[1].account.as_str(),
            record.members[1].key_service.as_str(),
            record.members[1].key.as_slice(),
            record.members[1].level.as_str()
        ),
        ("", "verify-sig", &[0x0a, 0xff, 0x10][..], "view")
    );
    assert_eq!(
        (
            record.members_hidden,
            record.defined_by.as_str(),
            record.approvals_needed,
            record.approvers,
            record.public,
            record.control_needed,
            record.lifetime,
            record.changes,
            record.changed.as_str(),
            record.your_level.as_str()
        ),
        (
            true,
            "auth-multi",
            2,
            3,
            false,
            3,
            604800,
            4,
            "2026-12-14T02:15:00Z",
            "approve"
        )
    );
    // A key that is not hex is not read as no key.
    assert!(read_record(&json!({ "members": [{ "key": "0g" }] })).is_err());
    assert!(read_record(&json!({ "members": [{ "key": "abc" }] })).is_err());
}

fn proposal() -> serde_json::Value {
    json!({
        "id": "34", "account": "larimerllc", "onBehalfOf": ["tradeunion"], "pointsAt": 7,
        "proposer": "alice", "reason": "posters", "proposed": "2026-12-14T02:15:00Z",
        "expires": "2026-12-21T02:15:00Z", "expired": false, "control": true,
        "approved": [{ "member": "alice", "when": "2026-12-14T02:15:00Z" }],
        "rejected": [{ "member": "carol", "when": "2026-12-14T02:16:00Z", "reason": "too dear" }],
        "canStillApprove": ["bob"], "approvalsNeeded": 2, "approvals": 1, "complete": false,
        "steps": [{ "account": "larimerllc", "have": 1, "needed": 2, "proposal": 34 }],
        "sentAs": "larimerllc",
        "actions": [{ "sender": "larimerllc", "service": "union-vote", "method": "vote", "rawData": "0700000001" }],
    })
}

#[test]
fn a_proposal_is_read_as_the_service_wrote_it() {
    let p = read_proposal(&proposal()).unwrap();
    // (The service writes 64-bit numbers as text.)
    assert_eq!((p.id, p.points_at), (34, 7));
    assert_eq!(
        (
            p.account.as_str(),
            p.proposer.as_str(),
            p.reason.as_str(),
            p.sent_as.as_str()
        ),
        ("larimerllc", "alice", "posters", "larimerllc")
    );
    assert_eq!(p.on_behalf_of, vec!["tradeunion"]);
    assert_eq!(
        (p.proposed.as_str(), p.expires.as_str()),
        ("2026-12-14T02:15:00Z", "2026-12-21T02:15:00Z")
    );
    assert_eq!((p.expired, p.control, p.complete), (false, true, false));
    assert_eq!((p.approvals, p.approvals_needed), (1, 2));
    assert_eq!(p.approved.len(), 1);
    assert_eq!(
        (p.approved[0].member.as_str(), p.approved[0].when.as_str()),
        ("alice", "2026-12-14T02:15:00Z")
    );
    assert_eq!(p.rejected.len(), 1);
    assert_eq!(
        (
            p.rejected[0].member.as_str(),
            p.rejected[0].reason.as_str(),
            p.rejected[0].when.as_str()
        ),
        ("carol", "too dear", "2026-12-14T02:16:00Z")
    );
    assert_eq!(p.can_still_approve, vec!["bob"]);
    assert_eq!(p.steps.len(), 1);
    assert_eq!(
        (
            p.steps[0].account.as_str(),
            p.steps[0].have,
            p.steps[0].needed,
            p.steps[0].proposal
        ),
        ("larimerllc", 1, 2, 34)
    );
    assert_eq!(
        p.actions,
        vec![act("larimerllc", "union-vote", "vote", &[7, 0, 0, 0, 1])]
    );

    // Complete and expired are two things.
    let mut ready = proposal();
    ready["complete"] = json!(true);
    let ready = read_proposal(&ready).unwrap();
    assert_eq!((ready.complete, ready.expired), (true, false));
    let mut late = proposal();
    late["expired"] = json!(true);
    let late = read_proposal(&late).unwrap();
    assert_eq!((late.complete, late.expired), (false, true));

    // No number, or no account: not a proposal, and said so.
    let mut none = proposal();
    none["id"] = json!(0);
    assert!(read_proposal(&none).is_err());
    let mut nowhere = proposal();
    nowhere["account"] = json!("");
    assert!(read_proposal(&nowhere).is_err());
    let mut garbled = proposal();
    garbled["actions"][0]["rawData"] = json!("zz");
    assert!(read_proposal(&garbled).is_err());

    assert_eq!(
        read_proposals(&json!([proposal(), proposal()]))
            .unwrap()
            .len(),
        2
    );
    assert!(read_proposals(&json!([])).unwrap().is_empty());
    // "No list" is not "an empty list".
    assert!(read_proposals(&json!(null)).is_err());
    assert!(read_proposals(&json!([proposal(), none])).is_err());
}

#[test]
fn a_closed_proposal_is_read_as_the_service_wrote_it() {
    let c = read_closed(&json!({
        "id": 34, "account": "larimerllc", "outcome": "executed", "by": "bob",
        "when": "2026-12-14T02:20:00Z", "proposer": "alice", "reason": "posters",
        "closeReason": "sent", "proposed": "2026-12-14T02:15:00Z", "control": false,
        "approved": [{ "member": "alice", "when": "a" }, { "member": "bob", "when": "b" }],
        "rejected": [],
        "methods": [{ "service": "union-vote", "method": "vote" }],
    }));
    assert_eq!(
        (
            c.id,
            c.account.as_str(),
            c.outcome.as_str(),
            c.by.as_str(),
            c.when.as_str()
        ),
        (34, "larimerllc", "executed", "bob", "2026-12-14T02:20:00Z")
    );
    assert_eq!(
        (
            c.proposer.as_str(),
            c.reason.as_str(),
            c.close_reason.as_str(),
            c.proposed.as_str(),
            c.control
        ),
        ("alice", "posters", "sent", "2026-12-14T02:15:00Z", false)
    );
    assert_eq!(
        c.approved
            .iter()
            .map(|a| a.member.as_str())
            .collect::<Vec<_>>(),
        vec!["alice", "bob"]
    );
    assert!(c.rejected.is_empty());
    assert_eq!(
        (
            c.methods.len(),
            c.methods[0].service.as_str(),
            c.methods[0].method.as_str()
        ),
        (1, "union-vote", "vote")
    );
}

#[test]
fn a_refusal_is_the_services_sentence_and_never_an_empty_answer() {
    assert_eq!(
        data(r#"{"data":{"waitingCount":3}}"#).unwrap()["waitingCount"],
        3
    );
    let refusal = data(
        r#"{"data":{"record":null},"errors":[{"message":"not authorized: only a member of the account is shown it"}]}"#,
    )
    .unwrap_err();
    assert_eq!(
        refusal.text(),
        "not authorized: only a member of the account is shown it"
    );
    // That sentence, and only that one, is "not shown to you / no such thing".
    assert!(is_not_shown(&refusal));
    let other =
        data(r#"{"errors":[{"message":"not authorized: a person is answered about itself"}]}"#)
            .unwrap_err();
    assert!(!is_not_shown(&other));
    assert!(data(r#"{"errors":[{}]}"#).is_err());
    assert!(data("<html>").is_err());
    assert!(data("{}").is_err());
    assert!(data(r#"{"data":[]}"#).is_err());
}

#[test]
fn names_are_checked_before_they_go_into_a_query_or_an_action() {
    assert_eq!(account("larimerllc").unwrap(), name("larimerllc"));
    for bad in ["", "Larimer LLC", "a\"b"] {
        assert!(account(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn people_to_invite_are_packed_as_invite_members_takes_them() {
    let invite = |person: &str, level: &str| Invite {
        person: person.to_string(),
        level: level.to_string(),
    };
    let args = invite_members_args(
        "larimerllc",
        &[invite("erin", "approve"), invite("frank", "view")],
    )
    .unwrap();
    // (account, [(person, level, label)]) as the service's `inviteMembers(account, invites)` reads it.
    let (role, invites) =
        psio::from_pssz::<(AccountNumber, Vec<(AccountNumber, u8, String)>)>(&args).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!(
        invites,
        [
            (name("erin"), 3, String::new()),
            (name("frank"), 1, String::new())
        ]
    );
    // What it says where an approver reads it.
    assert_eq!(
        headline(&act("larimerllc", "auth-multi", "inviteMembers", &args)),
        "Invite 2 people to larimerllc"
    );
    let one = invite_members_args("larimerllc", &[invite("erin", "approve")]).unwrap();
    assert_eq!(
        headline(&act("larimerllc", "auth-multi", "inviteMembers", &one)),
        "Invite erin to larimerllc"
    );
    // Nobody; somebody twice; the account itself; no level.
    assert!(invite_members_args("larimerllc", &[]).is_err());
    assert!(invite_members_args(
        "larimerllc",
        &[invite("erin", "approve"), invite("erin", "view")]
    )
    .is_err());
    assert!(invite_members_args("larimerllc", &[invite("larimerllc", "approve")]).is_err());
    assert!(invite_members_args("larimerllc", &[invite("erin", "owner")]).is_err());
}

#[test]
fn a_change_of_the_people_is_packed_as_set_record_takes_it() {
    let members = [
        Member {
            account: "alice".to_string(),
            level: "approve".to_string(),
            label: "Alice".to_string(),
            ..Member::default()
        },
        Member {
            key_service: "verify-sig".to_string(),
            key: vec![4, 5, 6],
            level: "view".to_string(),
            label: "auditor".to_string(),
            ..Member::default()
        },
        Member {
            account: "bob".to_string(),
            level: "propose".to_string(),
            ..Member::default()
        },
    ];
    let args = set_record_args("larimerllc", &members, 2, 3, true, 86_400).unwrap();
    let (role, packed, needed, control, public, lifetime) =
        psio::from_pssz::<SetRecord>(&args).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!((needed, control, public, lifetime), (2, 3, true, 86_400));
    assert_eq!(packed.len(), 3);
    assert_eq!(
        (packed[0].account, packed[0].key.is_none(), packed[0].level),
        (Some(name("alice")), true, 3)
    );
    assert_eq!(packed[0].label, "Alice");
    assert_eq!((packed[1].account, packed[1].level), (None, 1));
    let key = packed[1].key.as_ref().unwrap();
    assert_eq!(key.service, name("verify-sig"));
    assert_eq!(key.rawData, vec![4, 5, 6]);
    assert_eq!(packed[2].level, 2);

    let mut owner = members.to_vec();
    owner[0].level = "owner".to_string();
    assert!(set_record_args("larimerllc", &owner, 2, 3, true, 0).is_err());
    let mut nobody = members.to_vec();
    nobody[1].key_service = String::new();
    assert!(set_record_args("larimerllc", &nobody, 2, 3, true, 0).is_err());
    assert!(set_record_args("Not An Account", &members, 2, 3, true, 0).is_err());
}

#[test]
fn a_proposal_holds_only_the_accounts_own_actions() {
    let actions = [
        act("larimerllc", "tokens", "credit", &[9, 8, 7]),
        act("larimerllc", "profiles", "setProfile", &[]),
    ];
    let args = propose_args("larimerllc", &actions, "posters", Some(7200)).unwrap();
    let (role, list, reason, lifetime) = psio::from_pssz::<Proposed>(&args).unwrap();
    assert_eq!(role, name("larimerllc"));
    assert_eq!((reason.as_str(), lifetime), ("posters", Some(7200)));
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[0].sender, list[0].service, list[0].method),
        (
            name("larimerllc"),
            name("tokens"),
            MethodNumber::from("credit")
        )
    );
    assert_eq!(list[0].rawData, vec![9, 8, 7]);
    assert_eq!(list[1].method, MethodNumber::from("setProfile"));

    let foreign = [actions[0].clone(), act("alice", "tokens", "credit", &[])];
    let error = propose_args("larimerllc", &foreign, "", None).unwrap_err();
    assert!(
        error.text().contains("alice is not larimerllc"),
        "{}",
        error.text()
    );
    assert!(propose_args(
        "larimerllc",
        &[act("larimerllc", "No Service", "x", &[])],
        "",
        None
    )
    .is_err());
}

#[test]
fn a_send_through_a_shared_account_becomes_the_proposers_one_propose() {
    let ask = WrapAsk {
        account: "larimerllc".to_string(),
        proposer: "alice".to_string(),
        actions: vec![act("larimerllc", "tokens", "credit", &[1])],
        ..WrapAsk::default()
    };
    let w = wrapped(&ask, "posters", 3600).unwrap();
    assert_eq!(w.kind, "parent-actions");
    assert_eq!(w.actions.len(), 1);
    assert_eq!(
        (
            w.actions[0].sender.as_str(),
            w.actions[0].service.as_str(),
            w.actions[0].method.as_str()
        ),
        ("alice", "auth-multi", "propose")
    );
    let (role, list, reason, lifetime) = psio::from_pssz::<Proposed>(&w.actions[0].data).unwrap();
    assert_eq!(
        (role, list.len(), reason.as_str(), lifetime),
        (name("larimerllc"), 1, "posters", Some(3600))
    );
    assert_eq!(list[0].sender, name("larimerllc"));
    // 0 seconds: the record's own setting, which the action takes as none.
    let plain = wrapped(&ask, "", 0).unwrap();
    let (.., lifetime) = psio::from_pssz::<Proposed>(&plain.actions[0].data).unwrap();
    assert_eq!(lifetime, None);

    let no = refused("You chose not to propose it.");
    assert_eq!(
        (no.kind.as_str(), no.reason.as_str(), no.actions.len()),
        ("refused", "You chose not to propose it.", 0)
    );
}

#[test]
fn the_same_send_asked_again_is_the_same_request() {
    let actions = [act("larimerllc", "tokens", "credit", &[1, 2, 3])];
    let id = wrap_id("larimerllc", "alice", &actions);
    assert_eq!(id.len(), 24);
    assert_eq!(id, wrap_id("larimerllc", "alice", &actions));
    assert_ne!(id, wrap_id("larimerllc", "bob", &actions));
    assert_ne!(id, wrap_id("tradeunion", "alice", &actions));
    let other = [act("larimerllc", "tokens", "credit", &[1, 2, 4])];
    assert_ne!(id, wrap_id("larimerllc", "alice", &other));
    // The two names do not run into each other.
    assert_ne!(wrap_id("ab", "c", &actions), wrap_id("a", "bc", &actions));
}

#[test]
fn a_viewer_and_a_stranger_are_refused_before_anybody_is_asked() {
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
}

#[test]
fn an_action_is_asked_about_by_the_hash_of_service_method_and_arguments() {
    // A pinned value, the same as the page-side plugin's test has (../plugin/tests/logic.rs, PINNED_HASH),
    // worked out apart from this code (Python's hashlib): sha256 over these 19 bytes,
    //   00 00 00 00 f4 6a a6 1f   "tokens" as its number 0x1fa66af400000000, least significant byte first
    //                             (doc/consensus/vectors/account-names.json, the row of `tokens`)
    //   00 00 00 00 00 00 48 3b   "credit" as its number 0x3b48000000000000, least significant byte first
    //                             (psio's Python coder: external/psio/python/src/psio/_names.py,
    //                             `method_to_number`)
    //   01 02 03                  the arguments
    let pay = act("larimerllc", "tokens", "credit", &[1, 2, 3]);
    assert_eq!(
        action_hash(&pay).unwrap(),
        "d9d2398cd6835e6efdfb0d4c0fc3715e11626c514bc1b2107ebbb8d1edea7ef2"
    );
    assert_eq!(
        action_hash(&act("alice", "tokens", "credit", &[1, 2, 3])).unwrap(),
        action_hash(&pay).unwrap()
    );
    assert!(action_hash(&act("a", "No Service", "credit", &[])).is_err());
}

#[test]
fn the_services_own_actions_say_what_they_are() {
    let one = [act("larimerllc", "tokens", "credit", &[])];
    let propose = act(
        "alice",
        "auth-multi",
        "propose",
        &propose_args("larimerllc", &one, "", None).unwrap(),
    );
    assert_eq!(headline(&propose), "Propose to larimerllc: tokens · credit");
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
        headline(&act("bob", "auth-multi", "sendPreApproved", &id)),
        "Send approved proposal 34"
    );
    assert_eq!(
        headline(&act("bob", "auth-multi", "withdraw", &[1])),
        "Withdraw a proposal"
    );
    let long = headline(&act("bob", "auth-multi", &"m".repeat(80), &[]));
    assert_eq!(long.chars().count(), 60);
    assert!(long.ends_with('…'));
    assert_eq!(page_of("larimerllc", "waiting"), "/#/larimerllc/waiting");
}

#[test]
fn only_this_services_accounts_are_shared_accounts() {
    let rows = vec![
        roles_client_api::Role {
            account: "tradeunion".to_string(),
            auth_service: "union-vote".to_string(),
            level: "approve".to_string(),
            via: "larimerllc".to_string(),
            ..Default::default()
        },
        roles_client_api::Role {
            account: "larimerllc".to_string(),
            auth_service: "auth-multi".to_string(),
            level: "propose".to_string(),
            via: "partners".to_string(),
            waiting: 2,
            ready: 1,
            ..Default::default()
        },
    ];
    let shared = shared_of(rows);
    assert_eq!(shared.len(), 1);
    assert_eq!(
        (
            shared[0].account.as_str(),
            shared[0].level.as_str(),
            shared[0].via.as_str(),
            shared[0].waiting,
            shared[0].ready
        ),
        ("larimerllc", "propose", "partners", 2, 1)
    );
}

#[test]
fn a_record_that_leaves_the_account_public_says_what_public_opens_to_every_approver() {
    let members = [Member {
        account: "alice".to_string(),
        level: "approve".to_string(),
        ..Member::default()
    }];
    let change = |public: bool| {
        let args = set_record_args("larimerllc", &members, 1, 1, public, 86_400).unwrap();
        act("larimerllc", "auth-multi", "setRecord", &args)
    };
    assert_eq!(
        caution(&change(true)).as_deref(),
        Some("larimerllc would be public. Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.")
    );
    assert_eq!(caution(&change(false)), None);
    let public = change(true);
    assert_eq!(
        caution(&act("larimerllc", "auth-multi", "setDefiner", &public.data)),
        None
    );
    assert_eq!(
        caution(&act("larimerllc", "other", "setRecord", &public.data)),
        None
    );
    // A proposal read from the service carries the caution of its actions.
    let mut value = proposal();
    value["actions"] = json!([{ "sender": "larimerllc", "service": "auth-multi", "method": "setRecord", "rawData": hex(&public.data) }]);
    assert_eq!(read_proposal(&value).unwrap().cautions.len(), 1);
    // As the chain names the method when the proposal is read back ("setrecord": found on the demo chain, where
    // the line read "auth-multi · setrecord" with no caution): the same method, the same words.
    let kept = act("larimerllc", "auth-multi", "setrecord", &public.data);
    assert_eq!(caution(&kept), caution(&public));
    assert_eq!(
        headline(&kept),
        "Change who controls larimerllc: 1 of 1, 1 listed, public"
    );
    value["actions"] = json!([{ "sender": "larimerllc", "service": "auth-multi", "method": "setrecord", "rawData": hex(&public.data) }]);
    assert_eq!(read_proposal(&value).unwrap().cautions.len(), 1);
    let id = psio::to_pssz(&(7u64,));
    let long = psibase::MethodNumber::from("sendPreApproved").to_string();
    assert_ne!(long, "sendPreApproved");
    assert_eq!(
        headline(&act("bob", "auth-multi", &long, &id)),
        "Send approved proposal 7"
    );
}

/// THE NAME OF A NEW SHARED ACCOUNT, as the services enforce it
/// (gofractally/psibase#2718 item 8). `auth-multi::newAccount(name, ..)`
/// takes the account's NUMBER and makes it by `accounts::newAccount(name,
/// auth-multi, RequireNew)` (packages/system/MultiAuth/service/src/lib.rs),
/// where the name is the text of that number
/// (packages/system/Accounts/service-rs/src/lib.rs, `newAccount` and
/// `create_account`): a name of up to 24 characters whose number gives it
/// back, of 8 characters or more, not `x-...`. A name whose number does NOT
/// give it back (a hashed one) is "invalid account name" there, whatever
/// its length: it is refused here before anything is sent.
#[test]
fn a_new_shared_accounts_name_is_held_to_what_the_services_take() {
    let made = |name: &str| new_account_args("alice", name, 1, 1, &[]);
    type NewAccount = (AccountNumber, u8, u8, Vec<PackedInvited>);
    // The length is the one of a name: 24, not 10.
    assert_eq!(name_rule().max, 24);
    // A name of more than 10 characters that its number gives back is made, by that number.
    for good in [
        "ourteam12",
        "teamaccount",
        "shared-team",
        "ourteam2026",
        "1ourteam",
    ] {
        let (number, ..) = psio::from_pssz::<NewAccount>(&made(good).unwrap()).unwrap();
        assert_eq!(number, name(good), "{good}");
    }
    // A name its number does not give back is not sent: of 9 characters, of 24, and one a person would choose.
    for hashed in ["tkbznonku", "our-team-of-2026-treasur", "acme-treasury"] {
        assert_eq!(
            made(hashed).unwrap_err().text(),
            format!("An account cannot be named {hashed} yet. Try a shorter or simpler name."),
        );
    }
    // What the services refuse of any name is refused as before: under 8 characters, x-, 25 characters.
    for bad in ["ourteam", "x-ourteam1", "a234567890123456789012345"] {
        assert_eq!(
            made(bad).unwrap_err().text(),
            format!("{bad:?} cannot be a new account's name"),
        );
    }
}

/// WHAT A PAGE IS TOLD OF A NAME AS IT IS TYPED (`name_refusal`): nothing
/// for a name that can be made, and for one that cannot the sentence a
/// person is shown. It is the very sentence `create` refuses the name with
/// before anything is sent (`new_account_args`): the two are one.
#[test]
fn what_is_said_of_a_name_as_it_is_typed_is_what_its_making_would_be_refused_with() {
    let good = [
        "ourteam12",
        "teamaccount",
        "shared-team",
        "ourteam2026",
        "1ourteam",
    ];
    // (Of 9 characters, of 24, and one a person would choose: each a name its number does not give back.)
    let hashed = ["tkbznonku", "our-team-of-2026-treasur", "acme-treasury"];
    // (Under 8 characters, x-, 25 characters, a capital, nothing typed.)
    let bad = [
        "ourteam",
        "x-ourteam1",
        "a234567890123456789012345",
        "OurTeam12",
        "",
    ];
    for name in good {
        assert_eq!(name_refusal(name), None, "{name}");
    }
    for name in hashed {
        assert_eq!(
            name_refusal(name),
            Some(format!(
                "An account cannot be named {name} yet. Try a shorter or simpler name."
            )),
        );
    }
    for name in bad {
        assert_eq!(
            name_refusal(name),
            Some(format!("{name:?} cannot be a new account's name")),
        );
    }
    // And of every one of them it is what the making says.
    for name in good.iter().chain(&hashed).chain(&bad) {
        assert_eq!(
            name_refusal(name),
            new_account_args("alice", name, 1, 1, &[])
                .err()
                .map(|refused| refused.text().to_string()),
            "{name}"
        );
    }
}

/// A METHOD IS A NUMBER (gofractally/psibase#2718 item 8). What a proposal
/// holds of an action, and what the service answers of it, is the method's
/// number; the text of the number of a method with a long name is `#` and
/// 13 characters, which is no name and tells a person nothing. No call of the
/// host gives a plugin another service's own spelling of its method (the
/// node's tools read it from the service's installed schema), so the line
/// of such an action says its service alone: the number is said where the
/// action is shown whole.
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

/// ACCOUNTS ARE COMPARED BY NUMBER (gofractally/psibase#2718 item 8). An
/// account with a hashed name has two texts: its name, which the host and
/// a person say, and the text of its number (`#` and 13 characters), which
/// the service says. What is checked before an action is sent is checked
/// of the ACCOUNT, whichever text names it.
#[test]
fn an_account_named_by_the_text_of_its_number_is_the_same_account() {
    // tkbznonku, and the team whose own name is long.
    let (person, team) = ("tkbznonku", "our-team-of-2026-treasur");
    let said = |account: &str| name(account).to_string();
    let invite = |who: &str| Invite {
        person: who.to_string(),
        level: "approve".to_string(),
    };
    // Whoever makes an account is not invited to it, by either text.
    assert_eq!(
        new_account_args(person, "ourteam12", 1, 1, &[invite(&said(person))])
            .unwrap_err()
            .text(),
        format!("{} is named twice", said(person))
    );
    // Nobody is invited twice, by either text.
    assert_eq!(
        invite_members_args("larimerllc", &[invite(person), invite(&said(person))])
            .unwrap_err()
            .text(),
        format!("{} is named twice", said(person))
    );
    // An account is not invited to itself, by either text.
    assert_eq!(
        invite_members_args(team, &[invite(&said(team))])
            .unwrap_err()
            .text(),
        format!("{} is named twice", said(team))
    );
    // A proposal's actions are the account's own, whichever text each is said by.
    let own = [act(team, "tokens", "credit", &[1])];
    assert_eq!(
        propose_args(&said(team), &own, "", None).map(|_| ()),
        Ok(())
    );
}
