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

/// A key's checker as a record holds one: the 32 bytes of the hash of its code. They are no account's
/// name. And the same bytes as hex digits, which are text and no checker.
const CHECKER: [u8; 32] = [
    0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8, 0x20,
    0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80, 0x3f, 0xb6,
];
const CHECKER_HEX: &str = "8f11c000ff017a3d52e906b41c77d820934a650ef138ac5b07c2196de4803fb6";

#[test]
fn a_record_is_read_as_the_service_wrote_it() {
    let record = read_record(&json!({
        "account": "larimerllc", "status": "active",
        "members": [
            { "account": "alice", "checker": null, "key": null, "level": "approve", "label": "Alice" },
            { "account": null, "checker": CHECKER, "key": "0aff10", "level": "view", "label": "auditor" },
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
            record.members[0].key.len(),
            record.members[0].checker.len()
        ),
        ("alice", "approve", "Alice", 0, 0)
    );
    // A key: its checker is the 32 bytes the service answered, as bytes. The read gives it no name.
    assert_eq!(
        (
            record.members[1].account.as_str(),
            record.members[1].checker.as_slice(),
            record.members[1].checker_account.as_deref(),
            record.members[1].key.as_slice(),
            record.members[1].level.as_str()
        ),
        ("", &CHECKER[..], None, &[0x0a, 0xff, 0x10][..], "view")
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
    for key in ["0g", "abc"] {
        let said =
            read_record(&json!({ "members": [{ "checker": CHECKER, "key": key }] })).unwrap_err();
        assert!(said.text().contains("not hex"), "{key}: {}", said.text());
    }
}

/// THE FAULT THIS CATCHES: a key's checker taken from anything but the 32 bytes of a hash. The service
/// answers the hash as its 32 bytes. Text (an account's name, hex digits), a list of another length
/// (the first 8 bytes of a hash among them: nothing fills them up), and a number that is no byte are no
/// hash, and the record is not read with one made up from them; nor is half a key (a key with no
/// checker, a checker with no key) read as a member.
#[test]
fn a_keys_checker_is_read_only_as_the_32_bytes_of_a_hash() {
    let with = |checker: serde_json::Value, key: serde_json::Value| {
        read_record(
            &json!({ "members": [{ "checker": checker, "key": key, "level": "approve", "label": "" }] }),
        )
    };
    let read = with(json!(CHECKER), json!("0aff10")).unwrap();
    assert_eq!(read.members[0].checker, CHECKER);
    let mut one_more = CHECKER.to_vec();
    one_more.push(9);
    let mut no_byte: Vec<u32> = CHECKER.iter().map(|&byte| byte.into()).collect();
    no_byte[31] = 256;
    for (what, checker) in [
        ("an account's name", json!("verify-k1")),
        ("hex digits", json!(CHECKER_HEX)),
        ("31 bytes", json!(&CHECKER[..31])),
        ("a hash cut to its first 8", json!(&CHECKER[..8])),
        ("33 bytes", json!(one_more)),
        ("no bytes", json!([])),
        ("a number that is no byte", json!(no_byte)),
        ("a number", json!(7)),
    ] {
        let said = with(checker, json!("0aff10"))
            .err()
            .map(|e| e.text().to_string());
        assert_eq!(
            said.as_deref(),
            Some("the shared-account service's answer: a checker that is not 32 bytes"),
            "{what}"
        );
    }
    for (what, checker, key) in [
        ("a key with no checker", json!(null), json!("0aff10")),
        ("a checker with no key", json!(CHECKER), json!(null)),
    ] {
        let said = with(checker, key).err().map(|e| e.text().to_string());
        assert_eq!(
            said.as_deref(),
            Some("the shared-account service's answer: a key without its checker, or a checker without a key"),
            "{what}"
        );
    }
}

fn key_member(checker: &[u8], key: &[u8]) -> Member {
    Member {
        checker: checker.to_vec(),
        key: key.to_vec(),
        level: "approve".to_string(),
        ..Member::default()
    }
}

/// The hashes of the code `verify-k1` holds, and of the code `verify-r1` and `verify-br1` both hold, in
/// the case of the vectors below.
const K1_NOW: [u8; 32] = [
    0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21, 0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1, 0x43,
    0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62, 0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f, 0x94, 0x76,
];
const R1_NOW: [u8; 32] = [
    0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72, 0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04, 0x39,
    0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a, 0xc1, 0x72, 0x84, 0x02, 0x18, 0xec, 0x82, 0x11,
];

/// The node's list of checkers: what a node answers `GET /common/checkers` in one case of the vectors
/// that hold every reader of it (doc/consensus/vectors/checkers.json), read by the library's reader,
/// the one reader of those bytes. Here: `verify-k1` with one code, `verify-r1` and `verify-br1` with one
/// and the same other code, `verify-384` with a third.
fn checkers() -> psibase::Checkers {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/checkers.json"
    ))
    .unwrap();
    let case = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| {
            case["name"] == "two accounts holding the same hash (verify-r1 and verify-br1)"
        })
        .expect("the case of the vectors");
    let packed = case["packed"].as_str().unwrap();
    let bytes: Vec<u8> = (0..packed.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&packed[at..at + 2], 16).unwrap())
        .collect();
    psibase::Checkers::of_bytes(&bytes).unwrap()
}

/// THE FAULT THIS CATCHES: a key's checker shown under a name that the node's list does not give for
/// its hash. The name is that of the entry whose hash is the key's checker, and of nothing else: not of
/// an entry whose ACCOUNT NUMBER is handed in as bytes (a hash is no account's number), not of the first
/// entry, and none where no entry has the hash (the key is checked by code no checker account holds any
/// more).
#[test]
fn a_keys_checker_is_named_by_the_account_that_holds_its_code_now() {
    let list = checkers();
    assert_eq!(list.entries().len(), 4);
    assert_eq!(checker_account(&list, &K1_NOW), Some(name("verify-k1")));
    // Two accounts hold the same code: the first of the list, which is in the order of the table of
    // verifiers (the default checker of a type of key before another that is allowed for it).
    assert_eq!(checker_account(&list, &R1_NOW), Some(name("verify-r1")));
    // Code that no account of the list holds: no name.
    assert_eq!(checker_account(&list, &CHECKER), None);
    // The NUMBER of a checker's account, handed in as bytes, is not the hash of its code.
    assert_eq!(
        checker_account(&list, &name("verify-k1").value.to_le_bytes()),
        None
    );
    // What is no hash names nobody: nothing, 31 bytes of a hash, its first 8, a hash and one byte more.
    assert_eq!(checker_account(&list, &[]), None);
    assert_eq!(checker_account(&list, &K1_NOW[..31]), None);
    assert_eq!(checker_account(&list, &K1_NOW[..8]), None);
    let mut one_more = K1_NOW.to_vec();
    one_more.push(0);
    assert_eq!(checker_account(&list, &one_more), None);
    // A chain with no checker of keys: nobody holds anything.
    assert_eq!(
        checker_account(&psibase::Checkers::default(), &K1_NOW),
        None
    );

    // A record's members, for a page: each key with the name, an account with none, and a name that
    // came with a member is not kept.
    let mut members = vec![
        key_member(&K1_NOW, &[4, 5, 6]),
        key_member(&R1_NOW, &[7, 8, 9]),
        Member {
            checker_account: Some("verify-k1".to_string()),
            ..key_member(&CHECKER, &[1, 1, 1])
        },
        Member {
            account: "alice".to_string(),
            checker_account: Some("verify-k1".to_string()),
            level: "approve".to_string(),
            ..Member::default()
        },
    ];
    name_checkers(&mut members, &list);
    let named: Vec<Option<&str>> = members
        .iter()
        .map(|m| m.checker_account.as_deref())
        .collect();
    assert_eq!(
        named,
        [Some("verify-k1"), Some("verify-r1"), Some(""), Some("")]
    );
    // Naming changes nothing that is handed back: the 32 bytes and the key are as they were.
    assert_eq!(members[0].checker, K1_NOW);
    assert_eq!(members[2].checker, CHECKER);
    assert_eq!(members[1].key, [7, 8, 9]);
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
    assert!(data(r#"{"errors":[{}]}"#).is_err());
    assert!(data("<html>").is_err());
    assert!(data("{}").is_err());
    assert!(data(r#"{"data":[]}"#).is_err());
}

/// THE FAULT: "NOT SHOWN TO YOU" TAKEN FROM WORDS. A read that failed was
/// looked through for the service's sentence for "not a member", and where
/// it held the phrase the read answered none. The service said that one
/// sentence where nobody was signed in too, and any failure can carry the
/// phrase: both then read as "nothing here for you". What a read that was
/// not answered comes to is the service's ANSWER to how whoever asks
/// stands, a value: `not-member` and `no-record` are none, each as itself;
/// nobody signed in is a failure of its own kind; and everything else is
/// the failure as it came, whatever its words hold.
#[test]
fn a_read_is_none_only_by_the_services_own_answer_and_never_by_the_words_of_a_failure() {
    use auth_multi_core::Standing;
    use psibase_client_plugin::{kind, Error};
    let phrase = "not authorized: only a member of the account";
    let carries = "the node answered 500: service 'board-rules' aborted with message: not \
                   authorized: only a member of the account";
    let failed = |words: &str| Error::new(words.to_string());
    let said = |answer: psibase_client_plugin::Result<NotAnswered>| {
        answer.map_err(|e| (e.kind().to_string(), e.text().to_string()))
    };

    // The service's own answer.
    assert_eq!(
        said(not_answered(failed(phrase), Ok(Some(Standing::NotMember)))),
        Ok(NotAnswered::NotMember)
    );
    assert_eq!(
        said(not_answered(failed(phrase), Ok(Some(Standing::NoRecord)))),
        Ok(NotAnswered::NoRecord)
    );
    // NOBODY SIGNED IN is not "not shown": it is said, as its own kind.
    assert_eq!(
        said(not_answered(failed(phrase), Ok(Some(Standing::NoSession)))),
        Err((
            kind::NOT_SIGNED_IN.to_string(),
            "the shared-account service was asked with nobody signed in".to_string()
        ))
    );
    // A FAILURE THAT MERELY CONTAINS THE PHRASE, or is the very sentence,
    // IS A FAILED READ: where the service gave no standing, one under
    // which the thing is shown, or a word that is none.
    for words in [carries, phrase, "the node did not answer (504)"] {
        for standing in [
            Err(failed("the node did not answer (504)")),
            Err(failed(phrase)),
            Ok(None),
            Ok(Some(Standing::Member)),
            Ok(Some(Standing::Public)),
        ] {
            let was = failed(words);
            let kind_was = was.kind().to_string();
            assert_eq!(
                said(not_answered(was, standing)),
                Err((kind_was, words.to_string())),
                "{words:?}"
            );
        }
    }

    // The word is read from the answer's own field, whole.
    for (word, standing) in [
        ("no-session", Standing::NoSession),
        ("no-record", Standing::NoRecord),
        ("not-member", Standing::NotMember),
        ("public", Standing::Public),
        ("member", Standing::Member),
    ] {
        assert_eq!(
            standing_said(&json!({ "standing": word }), "standing"),
            Some(standing)
        );
        assert_eq!(
            standing_said(&json!({ "proposalStanding": word }), "proposalStanding"),
            Some(standing)
        );
    }
    for none in [
        json!({ "standing": "Not-Member" }),
        json!({ "standing": "not a member" }),
        json!({ "standing": phrase }),
        json!({ "standing": null }),
        json!({ "standing": ["not-member"] }),
        json!({ "proposalStanding": "not-member" }),
        json!({}),
    ] {
        assert_eq!(standing_said(&none, "standing"), None, "{none}");
    }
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
            checker: CHECKER.to_vec(),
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
    // The key is packed as a claim that names its checker BY ITS HASH: the 32 bytes handed in, as they
    // are (the claim's first member).
    let key = packed[1].key.as_ref().unwrap();
    assert_eq!(key.verifier, CHECKER);
    assert_eq!(key.rawData, vec![4, 5, 6]);
    assert_eq!(packed[2].level, 2);

    let mut owner = members.to_vec();
    owner[0].level = "owner".to_string();
    assert!(set_record_args("larimerllc", &owner, 2, 3, true, 0).is_err());
    assert!(set_record_args("Not An Account", &members, 2, 3, true, 0).is_err());
}

/// THE FAULT THIS CATCHES: a member's key sent with something for a checker that is not the 32 bytes
/// of a hash, or a member that is half a key. Each is refused here, in words that say what is wrong,
/// and nothing is packed: the service would store none of them, and an account's name written as
/// bytes must never reach it as a hash.
#[test]
fn a_key_is_packed_only_with_the_32_bytes_of_its_checkers_hash() {
    let refusal = |member: Member| {
        set_record_args("acme-llc", &[member], 1, 1, false, 86_400)
            .err()
            .map(|e| e.text().to_string())
    };
    assert_eq!(refusal(key_member(&CHECKER, &[4, 5, 6])), None);
    assert_eq!(
        refusal(key_member(&[], &[4, 5, 6])).as_deref(),
        Some(
            "a key was listed without its checker: the 32 bytes that name the code that checks it"
        )
    );
    assert_eq!(
        refusal(key_member(&CHECKER, &[])).as_deref(),
        Some("a checker was listed without a key")
    );
    assert_eq!(
        refusal(key_member(&CHECKER[..31], &[4, 5, 6])).as_deref(),
        Some("a key's checker is 32 bytes, and this one is 31")
    );
    // (The first 8 bytes of a hash: nothing fills them up.)
    assert_eq!(
        refusal(key_member(&CHECKER[..8], &[4, 5, 6])).as_deref(),
        Some("a key's checker is 32 bytes, and this one is 8")
    );
    // (The letters of a checker account's name, as bytes: 9 of them.)
    assert_eq!(
        refusal(key_member(b"verify-k1", &[4, 5, 6])).as_deref(),
        Some("a key's checker is 32 bytes, and this one is 9")
    );
    assert_eq!(
        refusal(Member {
            account: "alice".to_string(),
            ..key_member(&CHECKER, &[4, 5, 6])
        })
        .as_deref(),
        Some("alice is listed as an account and as a key: a member is one of the two")
    );
    assert_eq!(
        refusal(Member {
            account: "alice".to_string(),
            ..key_member(&CHECKER, &[])
        })
        .as_deref(),
        Some("alice is listed as an account and as a key: a member is one of the two")
    );
    assert_eq!(
        refusal(Member {
            level: "approve".to_string(),
            ..Member::default()
        })
        .as_deref(),
        Some("a member is an account or a key, and this one is neither")
    );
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

/// THE FAULT THIS CATCHES: the `wrap` answer packed with a member beside
/// its three (a list of keys to sign with, a count of them: this plugin
/// answers neither, and nothing reads either). A host reads the answer by
/// the plugin's schema: `kind`, `actions`, `reason`, in that order, and
/// nothing else.
#[test]
fn a_wrap_answer_is_its_kind_its_actions_and_its_reason_and_nothing_else() {
    let no = refused("There is nothing to send.");
    assert_eq!(
        psio::to_pssz(&no),
        psio::to_pssz(&(
            "refused".to_string(),
            Vec::<Act>::new(),
            "There is nothing to send.".to_string()
        ))
    );
    let ask = WrapAsk {
        account: "acme-llc".to_string(),
        proposer: "alice".to_string(),
        actions: vec![act("acme-llc", "tokens", "credit", &[1])],
        ..WrapAsk::default()
    };
    let yes = wrapped(&ask, "posters", 3600).unwrap();
    assert_eq!(yes.actions.len(), 1);
    assert_eq!(
        psio::to_pssz(&yes),
        psio::to_pssz(&(
            "parent-actions".to_string(),
            yes.actions.clone(),
            String::new()
        ))
    );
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
            format!(
                "A shared account cannot be named {hashed} yet. Try a shorter or simpler name."
            ),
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
