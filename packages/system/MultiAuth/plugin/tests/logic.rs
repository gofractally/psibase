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

/// The hashes of two checkers' code, as a key carries one: 32 bytes that are nobody's name (the first
/// byte of each is over 127, so nothing reads it as text).
const CHECKER: [u8; 32] = [
    0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8, 0x20,
    0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80, 0x3f, 0xb6,
];
const OTHER_CHECKER: [u8; 32] = [
    0xe2, 0x9a, 0x04, 0x51, 0x00, 0xb7, 0x66, 0x1c, 0x3b, 0xd0, 0x85, 0x12, 0xfa, 0x49, 0x6e, 0xa7,
    0x21, 0xcc, 0x58, 0x03, 0x9f, 0x74, 0xe6, 0x1d, 0xb0, 0x47, 0x8a, 0x35, 0xd2, 0x69, 0x0c, 0xf3,
];
/// The two in hex, as a line of a description shows a hash: whole, all 64 digits.
const CHECKER_HEX: &str = "8f11c000ff017a3d52e906b41c77d820934a650ef138ac5b07c2196de4803fb6";
const OTHER_CHECKER_HEX: &str = "e29a045100b7661c3bd08512fa496ea721cc58039f74e61db0478a35d2690cf3";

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
            checker: None,
            key: None,
            level: "approve".to_string(),
            label: "Alice".to_string(),
        },
        NewMember {
            account: None,
            checker: Some(CHECKER.to_vec()),
            key: Some(vec![4, 5, 6]),
            level: "view".to_string(),
            label: "the auditor".to_string(),
        },
        NewMember {
            account: Some("bob".to_string()),
            checker: None,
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
    // The key's claim names its checker by the 32 bytes that were handed in, as the service reads them.
    let key = packed[1].key.as_ref().unwrap();
    assert_eq!(key.verifier, CHECKER);
    assert_eq!(key.rawData, vec![4, 5, 6]);
    assert_eq!(
        (packed[1].level, packed[1].label.as_str()),
        (1, "the auditor")
    );
    assert_eq!(packed[2].level, 2);

    let mut both = members.to_vec();
    both[0].checker = Some(CHECKER.to_vec());
    both[0].key = Some(vec![1]);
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
    assert_eq!(needed_for(&record, &[pay.clone()]), Ok(2));
    for (service, method) in [
        ("auth-multi", "setRecord"),
        ("auth-multi", "setDefiner"),
        ("accounts", "setAuthServ"),
        ("accounts", "claimOwner"),
        ("setcode", "setCode"),
        ("setcode", "authCode"),
        ("setcode", "setCodeStaged"),
        ("setcode", "setFlags"),
        ("transact", "runAs"),
    ] {
        let change = act("larimerllc", service, method, &[]);
        assert!(
            is_control(&[pay.clone(), change.clone()]),
            "{service}::{method}"
        );
        assert_eq!(needed_for(&record, &[pay.clone(), change]), Ok(3));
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

/// A key is handed in with its checker as exactly the 32 bytes of a hash. Nothing else is packed: not a
/// key alone (no hash is made up for it), not a checker alone, not bytes of another length (the first 8
/// of a hash are no checker, and nothing fills them up), not an account's name as bytes that happen to be
/// given. Each refusal says what is wrong in plain words.
#[test]
fn a_key_is_taken_only_with_the_32_bytes_of_its_checkers_hash() {
    let key = |checker: Option<Vec<u8>>, key: Option<Vec<u8>>| {
        let member = NewMember {
            account: None,
            checker,
            key,
            level: "approve".to_string(),
            label: String::new(),
        };
        set_record_proposal("acme-llc", &[member], 1, 1, false, 0, "")
    };
    assert!(key(Some(CHECKER.to_vec()), Some(vec![4, 5, 6])).is_ok());
    assert_eq!(
        key(None, Some(vec![4, 5, 6])).unwrap_err(),
        "A key needs its checker: the 32 bytes that name the code that checks it."
    );
    assert_eq!(
        key(Some(CHECKER.to_vec()), None).unwrap_err(),
        "A checker was given without a key."
    );
    assert_eq!(
        key(Some(CHECKER[..31].to_vec()), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 bytes; this one is 31."
    );
    let mut one_more = CHECKER.to_vec();
    one_more.push(0);
    assert_eq!(
        key(Some(one_more), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 bytes; this one is 33."
    );
    assert_eq!(
        key(Some(CHECKER[..8].to_vec()), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 bytes; this one is 8."
    );
    assert_eq!(
        key(Some(Vec::new()), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 bytes; this one is 0."
    );
    // A name's letters are not a hash: "verify-384" is 10 bytes, and it is refused as any 10 are.
    assert_eq!(
        key(Some(b"verify-384".to_vec()), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 bytes; this one is 10."
    );
    assert_eq!(
        key(Some(CHECKER.to_vec()), Some(Vec::new())).unwrap_err(),
        "A member's key is empty."
    );
    // THE FAULT: 32 zero bytes packed as a key's checker. In a claim they mean "no code".
    assert_eq!(
        key(Some(vec![0; 32]), Some(vec![4, 5, 6])).unwrap_err(),
        "A key's checker is 32 zero bytes, which name no code."
    );
}

/// What a node answers `GET /common/checkers` in the named case of the vectors that hold every reader of
/// it (doc/consensus/vectors/checkers.json), read by the library's reader.
fn checkers(case: &str) -> psibase::Checkers {
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../doc/consensus/vectors/checkers.json"
    ))
    .unwrap();
    let case = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == case)
        .unwrap_or_else(|| panic!("no case {case:?} in the vectors"));
    let packed = case["packed"].as_str().unwrap();
    let bytes: Vec<u8> = (0..packed.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&packed[at..at + 2], 16).unwrap())
        .collect();
    psibase::Checkers::of_bytes(&bytes).unwrap()
}

/// The list in which each key type's default checker account holds code of its own.
const THREE: &str =
    "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
/// What `verify-r1` and `verify-k1` hold in it.
const R1_NOW: [u8; 32] = [
    0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72, 0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04, 0x39,
    0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a, 0xc1, 0x72, 0x84, 0x02, 0x18, 0xec, 0x82, 0x11,
];
const K1_NOW: [u8; 32] = [
    0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21, 0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1, 0x43,
    0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62, 0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f, 0x94, 0x76,
];

/// A key's DER SubjectPublicKeyInfo: the type's fixed head, and a point (which no reader here examines).
fn der(head: &[u8]) -> Vec<u8> {
    let mut der = head.to_vec();
    der.push(0x04);
    der.extend([0x5a; 64]);
    der
}

fn p256() -> Vec<u8> {
    der(&[
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ])
}

fn k1() -> Vec<u8> {
    der(&[
        0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
        0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
    ])
}

fn key_handed_in(checker: Option<Vec<u8>>, key: Vec<u8>) -> NewMember {
    NewMember {
        account: None,
        checker,
        key: Some(key),
        level: "approve".to_string(),
        label: String::new(),
    }
}

/// THE FAULT: a new key (handed in with no checker) refused, packed under a made-up hash (zeros, the
/// checker account's number, another type's entry), or under one a page worked out. It is given the hash
/// of the code that the checker account of ITS type holds now in the node's list, by the library's one
/// function for that; and what is then packed is the key as a claim under exactly that hash.
#[test]
fn a_new_key_is_given_the_hash_of_the_code_its_types_checker_account_holds_now() {
    let list = checkers(THREE);
    let mut members = vec![
        NewMember {
            account: Some("alice".to_string()),
            checker: None,
            key: None,
            level: "approve".to_string(),
            label: String::new(),
        },
        key_handed_in(None, p256()),
        key_handed_in(None, k1()),
    ];
    assert_eq!(
        members.iter().map(is_new_key).collect::<Vec<_>>(),
        [false, true, true]
    );
    settle_new_keys(&mut members, &list).unwrap();
    assert_eq!(members[0].checker, None, "an account is given no checker");
    assert_eq!(members[1].checker.as_deref(), Some(&R1_NOW[..]));
    assert_eq!(members[2].checker.as_deref(), Some(&K1_NOW[..]));
    // The library's function, and no other rule: the same hashes.
    assert_eq!(list.for_key(&p256()), Ok(R1_NOW));
    assert_eq!(list.for_key(&k1()), Ok(K1_NOW));
    // None of them is a new key any more, and what is packed is each key under its checker's hash.
    assert!(!members.iter().any(is_new_key));
    let args = set_record_proposal("acme-llc", &members, 1, 1, false, 0, "").unwrap();
    let (_, actions, _, _): Proposed = psio::from_pssz(&args).unwrap();
    let (_, packed, ..): Record = psio::from_pssz(&actions[0].rawData).unwrap();
    let claimed: Vec<_> = packed
        .iter()
        .filter_map(|member| member.key.as_ref())
        .map(|claim| (claim.verifier, claim.rawData.clone()))
        .collect();
    assert_eq!(claimed, [(R1_NOW, p256()), (K1_NOW, k1())]);
}

/// THE FAULT: the checker of a key that STAYS replaced by the hash of the code its type's checker account
/// holds now (the service would take that for a new key, and the key could never be given back the hash
/// it had). A key that came with 32 bytes is taken as it was read, whatever the list says of its type.
#[test]
fn a_key_that_came_with_its_checker_is_taken_as_it_was_read_and_never_replaced() {
    let list = checkers(THREE);
    // (The hash the record holds for the key is not what `verify-r1` holds now.)
    assert_ne!(CHECKER, R1_NOW);
    let mut members = vec![
        key_handed_in(Some(CHECKER.to_vec()), p256()),
        key_handed_in(None, p256()),
    ];
    assert_eq!(
        members.iter().map(is_new_key).collect::<Vec<_>>(),
        [false, true]
    );
    settle_new_keys(&mut members, &list).unwrap();
    assert_eq!(members[0].checker.as_deref(), Some(&CHECKER[..]));
    assert_eq!(members[1].checker.as_deref(), Some(&R1_NOW[..]));
    // Where no member is new, the list is not looked at: an empty one changes nothing.
    let mut stays = vec![key_handed_in(Some(CHECKER.to_vec()), p256())];
    settle_new_keys(&mut stays, &psibase::Checkers::default()).unwrap();
    assert_eq!(stays[0].checker.as_deref(), Some(&CHECKER[..]));
}

/// THE FAULT: a new key given a made-up hash where the list has no checker for its type (zeros, the
/// account's number, another type's entry), or the other members settled while one could not be. Nothing
/// is settled, and the words say why, in the library's words.
#[test]
fn a_new_key_is_refused_in_words_where_the_list_has_no_checker_for_its_type() {
    // Only `verify-r1` is listed: a secp256k1 key has no checker on this chain.
    let one = checkers("one entry");
    let mut members = vec![key_handed_in(None, p256()), key_handed_in(None, k1())];
    let before = members.clone();
    assert_eq!(
        settle_new_keys(&mut members, &one).unwrap_err(),
        "A new key cannot be made a member: this chain has no checker for that type of key (its \
         node lists no code for `verify-k1`): no transaction can be signed with such a key here."
    );
    assert_eq!(
        members, before,
        "nothing is settled where one key cannot be"
    );
    // No checker of keys at all.
    assert!(settle_new_keys(&mut members, &psibase::Checkers::default()).is_err());
    assert!(settle_new_keys(&mut members, &checkers("the empty list")).is_err());
    // Bytes that are no key of a type any checker takes.
    let mut not_a_key = vec![key_handed_in(None, vec![4, 5, 6])];
    assert_eq!(
        settle_new_keys(&mut not_a_key, &checkers(THREE)).unwrap_err(),
        "A new key cannot be made a member: no verify service takes this kind of key."
    );
    assert_eq!(not_a_key[0].checker, None);
}

/// What a description says, in a caution, where the record it would be compared with is not shown to
/// whoever is signed in: whole, and (a public record) without its people. In full, as a person reads them.
const NOT_SHOWN: &str =
    "What this would change could not be compared with acme's record (you are not shown it).";
const NOT_SHOWN_WHO: &str = "What this would change could not be compared with acme's record (you are not shown who is in it).";
/// And where nobody is signed in, and where the service has no record of the account.
const NOT_SIGNED_IN_CAUTION: &str = "acme's record as it is now was not shown, because you are not signed in to the shared-account service: what this would change is not compared with it.";
const NO_RECORD_CAUTION: &str = "The shared-account service has no record of acme: there is nothing to compare what this would change with.";

/// THE FAULT: a failed read of the record an action is compared with dropped, so that the action is
/// described with nothing compared and no word of why. The words the read failed with come back as a
/// caution. A record that is not shown, by the service's own word, is no failure: it is said in words
/// of its own, which are not those of a failed read.
#[test]
fn a_record_to_compare_with_that_could_not_be_read_is_a_caution_in_the_reads_words() {
    assert_eq!(
        record_to_compare(
            "acme",
            &Asked::Failed("Http request error: the node did not answer".to_string())
        ),
        Err(
            "acme's record as it is now could not be read (Http request error: the node did not \
             answer): what this would change is not compared with it."
                .to_string()
        )
    );
    let hidden = json!({ "members": [], "membersHidden": true });
    assert_eq!(
        record_to_compare("acme", &Asked::Public(hidden)),
        Err(NOT_SHOWN_WHO.to_string())
    );
    assert_eq!(
        record_to_compare("acme", &Asked::NotMember),
        Err(NOT_SHOWN.to_string())
    );
    let whole = json!({
        "members": [{ "account": "alice", "checker": null, "key": null, "level": "approve", "label": "" }],
        "membersHidden": false, "definedBy": null, "approvalsNeeded": 1, "approvers": 1,
        "public": false, "controlNeeded": 1, "lifetime": 604800,
    });
    let now = record_to_compare("acme", &Asked::Shown(whole));
    assert_eq!(now.expect("the record is whole").members.len(), 1);
}

#[test]
fn the_keys_of_a_record_are_its_approving_key_members() {
    let record = json!({ "members": [
        { "account": "alice", "level": "approve", "checker": null, "key": null },
        { "account": "bob", "level": "approve", "checker": null, "key": "" },
        { "level": "approve", "checker": CHECKER, "key": "0aff10" },
        // (Whoever may not approve is no key to sign with.)
        { "level": "view", "checker": CHECKER, "key": "0b" },
        { "level": "propose", "checker": CHECKER, "key": "0c" },
        { "level": "approve", "checker": OTHER_CHECKER, "key": "1b" },
    ]});
    assert_eq!(
        key_members(&record),
        Ok(vec![
            (CHECKER, vec![0x0a, 0xff, 0x10]),
            (OTHER_CHECKER, vec![0x1b])
        ])
    );
    assert_eq!(key_members(&json!({})), Ok(vec![]));
    assert_eq!(key_members(&json!(null)), Ok(vec![]));
}

/// THE FAULT: a member that cannot be read SKIPPED, so that the record is taken to have fewer keys than
/// it has and the send goes by proposal as if this device had been found not to hold enough of them. The
/// record is refused whole, and the words say which member (from 1, in the record's order) and what is
/// wrong with it.
///
/// A checker is the 32 bytes of a hash, and nothing else is read as one: not a name in text, not the hash
/// in hex text, not 31 numbers, not the first 8 of them, not a number that is no byte. And not 32 zero
/// bytes: they name no code.
#[test]
fn a_member_that_cannot_be_read_refuses_the_record_and_says_which_and_why() {
    // 32 numbers of which the last is no byte, and 32 zero bytes.
    let mut no_byte: Vec<u32> = CHECKER.iter().map(|&byte| byte.into()).collect();
    no_byte[31] = 256;
    let zeros = [0u8; 32];
    let after_two = |member: serde_json::Value| {
        key_members(&json!({ "members": [
            { "account": "alice", "level": "approve", "checker": null, "key": null },
            { "level": "approve", "checker": CHECKER, "key": "0aff10" },
            member,
        ]}))
    };
    for (member, why) in [
        (
            json!({ "level": "approve", "checker": CHECKER, "key": "0g" }),
            "its key is not bytes",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER, "key": 12 }),
            "its key is not bytes",
        ),
        (
            json!({ "level": "approve", "checker": null, "key": "0c" }),
            "it is a key without its checker",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER, "key": "" }),
            "it has a checker and no key",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER, "key": null }),
            "it has a checker and no key",
        ),
        (
            json!({ "level": "approve", "checker": "verify-k1", "key": "0d" }),
            "its checker is not 32 bytes",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER_HEX, "key": "0e" }),
            "its checker is not 32 bytes",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER[..31], "key": "0f" }),
            "its checker is not 32 bytes",
        ),
        (
            json!({ "level": "approve", "checker": CHECKER[..8], "key": "0f" }),
            "its checker is not 32 bytes",
        ),
        (
            json!({ "level": "approve", "checker": no_byte, "key": "1a" }),
            "its checker is not 32 bytes",
        ),
        (
            json!({ "level": "approve", "checker": zeros, "key": "1c" }),
            "its checker is 32 zero bytes, which name no code",
        ),
        (
            json!({ "checker": CHECKER, "key": "1d" }),
            "its level cannot be read",
        ),
        (
            json!({ "level": "owner", "checker": CHECKER, "key": "1e" }),
            "its level cannot be read",
        ),
    ] {
        assert_eq!(
            after_two(member.clone()),
            Err(format!("member 3: {why}")),
            "{member}"
        );
    }
    // (The same reader, where a record is compared: such a record is not whole.)
    assert_eq!(
        checker_of(&json!(vec![0; 32])),
        Err("its checker is 32 zero bytes, which name no code".to_string())
    );
    assert_eq!(checker_of(&json!(CHECKER)), Ok(CHECKER));
}

/// THE FAULT: something of the account's own keys that could not be read taken for an answer, and the
/// send passed on to a proposal with no word of it: a record the service did not answer taken for a
/// record without keys, an unreadable member for a member that is no key, a vault that did not answer
/// for a vault that holds none. Each still ends in a proposal, and each is said, in the words it failed
/// with; "by proposal" with nothing said is kept for where everything was read.
#[test]
fn a_send_that_goes_by_proposal_because_something_was_not_read_says_what_and_why() {
    let acts = [act("acme", "tokens", "credit", &[1, 2, 3])];
    let record = json!({
        "members": [
            { "account": "alice", "level": "approve", "checker": null, "key": null },
            { "level": "approve", "checker": CHECKER, "key": "0aff10" },
            { "level": "approve", "checker": OTHER_CHECKER, "key": "1b" },
        ],
        "approvalsNeeded": 2, "controlNeeded": 3, "membersHidden": false,
    });
    let keys = vec![
        (CHECKER, vec![0x0a, 0xff, 0x10]),
        (OTHER_CHECKER, vec![0x1b]),
    ];
    let never = |_: &[(psibase::Checksum256, Vec<u8>)]| -> Result<u8, String> {
        panic!("the vault is asked only about a record that was read and has enough keys")
    };

    let shown = Asked::Shown(record.clone());

    // Everything read, and this device holds enough: signed here, with the record's keys under its hashes.
    assert_eq!(
        own_keys("acme", &shown, &acts, |asked| {
            assert_eq!(asked, &keys[..]);
            Ok(2)
        }),
        OwnKeys::Sign {
            keys: keys.clone(),
            needed: 2
        }
    );
    // Everything read, and it does not: by proposal, and nothing failed, so nothing is said.
    assert_eq!(
        own_keys("acme", &shown, &acts, |_| Ok(1)),
        OwnKeys::Propose { unread: None }
    );
    // (So is a record with fewer keys than it needs, and one that is not shown to whoever asks because
    // they are not one of its people: the vault is not asked.)
    assert_eq!(
        own_keys(
            "acme",
            &Asked::Shown(json!({ "members": [], "approvalsNeeded": 1 })),
            &acts,
            never
        ),
        OwnKeys::Propose { unread: None }
    );
    for not_shown in [
        Asked::NotMember,
        Asked::Public(json!({ "members": [], "approvalsNeeded": 1, "membersHidden": true })),
    ] {
        assert_eq!(
            own_keys("acme", &not_shown, &acts, never),
            OwnKeys::Propose { unread: None }
        );
    }

    // THE RECORD WAS NOT READ.
    assert_eq!(
        own_keys(
            "acme",
            &Asked::Failed("Http request error: the node did not answer".to_string()),
            &acts,
            never
        ),
        OwnKeys::Propose {
            unread: Some(
                "acme sends by proposal here: its record could not be read \
                 (Http request error: the node did not answer)"
                    .to_string()
            )
        }
    );
    // A MEMBER OF IT CANNOT BE READ: the other keys are not counted without it.
    let mut garbled = record.clone();
    garbled["members"][2]["checker"] = json!(vec![0; 32]);
    garbled["approvalsNeeded"] = json!(1);
    assert_eq!(
        own_keys("acme", &Asked::Shown(garbled), &acts, never),
        OwnKeys::Propose {
            unread: Some(
                "acme sends by proposal here: its record was answered and cannot be read \
                 (member 3: its checker is 32 zero bytes, which name no code)"
                    .to_string()
            )
        }
    );
    // IT DOES NOT SAY HOW MANY APPROVALS IT NEEDS, or says a number that is none: that is not "it needs
    // none" (no key would then be enough of them), and not "it has too few keys".
    for (number, why) in [
        (json!(null), "it gives no number for `approvalsNeeded`"),
        (json!("2"), "it gives no number for `approvalsNeeded`"),
        (json!(0), "`approvalsNeeded` is 0"),
        (json!(300), "`approvalsNeeded` is 300"),
    ] {
        let mut numberless = record.clone();
        numberless["approvalsNeeded"] = number;
        assert_eq!(
            own_keys("acme", &Asked::Shown(numberless), &acts, never),
            OwnKeys::Propose {
                unread: Some(format!(
                    "acme sends by proposal here: its record was answered and cannot be read \
                     ({why})"
                ))
            },
            "{why}"
        );
    }
    // Nothing where a record should be is not a record without keys either.
    assert_eq!(
        own_keys("acme", &Asked::Shown(json!(null)), &acts, never),
        OwnKeys::Propose {
            unread: Some(
                "acme sends by proposal here: its record was answered and cannot be read \
                 (it gives no number for `approvalsNeeded`)"
                    .to_string()
            )
        }
    );
    // THE VAULT DID NOT ANSWER.
    assert_eq!(
        own_keys("acme", &shown, &acts, |_| Err(
            "the vault is locked".to_string()
        )),
        OwnKeys::Propose {
            unread: Some(
                "acme sends by proposal here: which of its keys this device holds could not be \
                 read (the vault is locked)"
                    .to_string()
            )
        }
    );

    // Where nobody is there to propose, the refusal carries it too.
    assert_eq!(
        nobody_proposes("acme", None),
        "acme sends by proposal, and nobody is there to propose it."
    );
    assert_eq!(
        nobody_proposes(
            "acme",
            Some("acme sends by proposal here: its record could not be read (x)")
        ),
        "acme sends by proposal, and nobody is there to propose it. \
         (acme sends by proposal here: its record could not be read (x).)"
    );
}

/// THE FAULT: two states of a read printed as ONE sentence. On a send, a read that failed and a record
/// that was answered and cannot be read were both "its record could not be read (...)", while the
/// caution of a description and the rule told the two apart. A person who is told "could not be read"
/// tries again; a record that cannot be read does not get better by that. On each of the three surfaces
/// every state that is said has a sentence of its own, also where what stands in the brackets is the same.
#[test]
fn a_read_that_failed_and_a_record_that_cannot_be_read_are_two_sentences_on_every_surface() {
    let acts = [act("acme", "tokens", "credit", &[1, 2, 3])];
    let never = |_: &[(psibase::Checksum256, Vec<u8>)]| -> Result<u8, String> {
        panic!("the vault is not asked about a record that was not read")
    };
    // THE SAME WORDS IN THE BRACKETS FOR BOTH: a read that failed with them, and a record that came
    // without the number, of which each of the three readers says them.
    let why = "it gives no number for `approvalsNeeded`";
    let failed = Asked::Failed(why.to_string());
    let broken = Asked::Shown(
        json!({ "members": [], "membersHidden": false, "approvers": 1, "lifetime": WEEK }),
    );
    let on_a_send = |asked: &Asked| match own_keys("acme", asked, &acts, never) {
        OwnKeys::Propose { unread: Some(said) } => said,
        other => panic!("{asked:?} says nothing on a send: {other:?}"),
    };
    let in_a_caution = |asked: &Asked| record_to_compare("acme", asked).unwrap_err();
    let of_the_rule = |asked: &Asked| rule_of("acme", asked).unwrap_err();

    assert_eq!(
        [on_a_send(&failed), on_a_send(&broken)],
        [
            format!("acme sends by proposal here: its record could not be read ({why})"),
            format!(
                "acme sends by proposal here: its record was answered and cannot be read ({why})"
            ),
        ]
    );
    assert_eq!(
        [in_a_caution(&failed), in_a_caution(&broken)],
        [
            format!(
                "acme's record as it is now could not be read ({why}): what this would change is \
                 not compared with it."
            ),
            format!(
                "acme's record as it is now was answered and cannot be read ({why}): what this \
                 would change is not compared with it."
            ),
        ]
    );
    assert_eq!(
        [of_the_rule(&failed), of_the_rule(&broken)],
        [
            format!("acme's rule could not be read: {why}"),
            format!("acme's rule was answered and cannot be read: {why}"),
        ]
    );

    // EVERY STATE THAT A SURFACE SAYS, IT SAYS IN A SENTENCE NO OTHER STATE HAS THERE.
    let said = [failed, broken, Asked::NoSession, Asked::NoRecord];
    let each_its_own = |sentences: Vec<String>| {
        let different: std::collections::BTreeSet<&String> = sentences.iter().collect();
        assert_eq!(different.len(), sentences.len(), "{sentences:?}");
    };
    each_its_own(said.iter().map(on_a_send).collect());
    each_its_own(said.iter().map(of_the_rule).collect());
    // (A caution says the two kinds of "not shown" as well.)
    let hidden = json!({ "members": [], "membersHidden": true });
    each_its_own(
        said.iter()
            .chain(&[Asked::NotMember, Asked::Public(hidden)])
            .map(in_a_caution)
            .collect(),
    );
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
            checker: None,
            key: None,
            level: "approve".to_string(),
            label: String::new(),
        },
        NewMember {
            account: Some("bob".to_string()),
            checker: None,
            key: None,
            level: "approve".to_string(),
            label: String::new(),
        },
        NewMember {
            account: Some("carol".to_string()),
            checker: None,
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
        checker: None,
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
        checker: None,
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
    for kept in ["setauthserv", "claimowner"] {
        assert!(is_control(&[act("larimerllc", "accounts", kept, &[])]));
    }
    for name in ["setCode", "authCode", "setCodeStaged", "setFlags"] {
        let kept = MethodNumber::from(name).to_string();
        assert!(
            is_control(&[act("larimerllc", "setcode", &kept, &[])]),
            "{name}"
        );
    }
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

fn key_member(checker: [u8; 32], key: &[u8], label: &str) -> PackedMember {
    PackedMember {
        account: None,
        key: Some(key_claim(&checker, key)),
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

/// That record as the query service answers one of its people (`RECORD_NOW_FIELDS`).
fn answer_of(held: &Held) -> serde_json::Value {
    let (members, needed, control, public, lifetime) = held;
    let word = |level: u8| ["none", "view", "propose", "approve"][level as usize];
    json!({
        "members": members.iter().map(|m| json!({
            "account": m.account.map(|a| a.to_string()),
            "checker": m.key.as_ref().map(|k| k.verifier),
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
    })
}

/// The same, read by `record_now`.
fn as_now(account: &str, held: &Held) -> RecordNow {
    record_now(account, &answer_of(held)).expect("the record can be read")
}

/// A line as a test names it: (section, name, value, what it is now, how it stands, label, the label now).
type Told<'a> = (
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    &'a str,
    &'a str,
    Option<&'a str>,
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

fn owned(lines: &[Told<'_>]) -> Vec<ToldLine> {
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
            CHECKER,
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
        .push(key_member(CHECKER, &[9, 9, 9, 9, 1, 1, 1, 1], "cold"));
    let now = as_now("larimerllc", &before);
    // The same record: the key is listed, nothing differs.
    let same = describe(&set_record("larimerllc", &before), Some(&now));
    assert!(differing(&same).is_empty());
    assert!(said(&same)
        .contains(&owned(&[("People", "Key …01010101", "Approve", None, "", "cold", None)])[0]));
    assert!(said(&same).contains(&owned(&[("People", "Keys", "1", None, "", "", None)])[0]));
    // Another key under the same label: one added, one taken out. The count of keys is as now.
    let mut other = before.clone();
    other.0[3] = key_member(CHECKER, &[9, 9, 9, 9, 2, 2, 2, 2], "cold");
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
    // (The same bytes under another checker's code: the test below this one.)
    // A second key beside it: both are listed apart, and the keys are counted.
    let mut two = before.clone();
    two.0
        .push(key_member(CHECKER, &[9, 9, 9, 9, 2, 2, 2, 2], "spare"));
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

/// THE FAULT: a change of record that takes a key out and brings THE SAME KEY in under another checker's
/// code told as two lines that name the same key ("Key …01010101", not in it; "Key …01010101", taken
/// out). Whoever approves reads that nothing happens to the key, while other code would decide whether
/// its signatures hold. It is ONE line, which says so, with the hash of the code it would be and of the
/// code it is now. And where the same key does stand on more than one line, each of them names its code.
#[test]
fn the_same_key_under_other_code_is_one_line_that_says_so_and_never_two_that_read_alike() {
    const KEY: [u8; 8] = [9, 9, 9, 9, 1, 1, 1, 1];
    const THIRD_CHECKER: [u8; 32] = [0x5c; 32];
    const THIRD_CHECKER_HEX: &str =
        "5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c";
    assert_eq!(
        [hex(&CHECKER), hex(&OTHER_CHECKER), hex(&THIRD_CHECKER)],
        [CHECKER_HEX, OTHER_CHECKER_HEX, THIRD_CHECKER_HEX]
    );
    // What a line says of code: its hash WHOLE, in hex, and never a shorter form of it.
    let key_by = |hash: &str| format!("Key …01010101 (checked by code {hash})");
    let key_by_code = key_by(CHECKER_HEX);
    let key_by_other = key_by(OTHER_CHECKER_HEX);
    let key_by_third = key_by(THIRD_CHECKER_HEX);
    let now_by_code = format!("Approve. Checked by code {CHECKER_HEX}");
    let to_be_by = |level: &str, hash: &str| {
        format!("{level}. The same key, to be checked by other code than now: {hash}")
    };
    let approve_by_other = to_be_by("Approve", OTHER_CHECKER_HEX);
    let propose_by_other = to_be_by("Propose", OTHER_CHECKER_HEX);
    let approve_by_third = to_be_by("Approve", THIRD_CHECKER_HEX);
    // alice, bob (Approve), carol (View), and these keys.
    let with = |keys: &[PackedMember]| {
        let mut record = held();
        record.0.extend(keys.iter().cloned());
        record
    };
    let before = with(&[key_member(CHECKER, &KEY, "cold")]);
    let now = as_now("acme", &before);
    let told = |record: &Held| differing(&describe(&set_record("acme", record), Some(&now)));

    // IN PLACE OF IT, UNDER OTHER CODE: one line, "changed". Nothing else differs: one key, as now.
    assert_eq!(
        told(&with(&[key_member(OTHER_CHECKER, &KEY, "cold")])),
        owned(&[(
            "People",
            "Key …01010101",
            approve_by_other.as_str(),
            Some(now_by_code.as_str()),
            "changed",
            "cold",
            None
        )])
    );
    // With another level and another label at once: the line says each, and what it is now.
    let mut weaker = key_member(OTHER_CHECKER, &KEY, "warm");
    weaker.level = 2;
    assert_eq!(
        told(&with(&[weaker])),
        owned(&[
            (
                "People",
                "Key …01010101",
                propose_by_other.as_str(),
                Some(now_by_code.as_str()),
                "changed",
                "warm",
                Some("cold")
            ),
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

    // ANOTHER KEY under other code is another key: one brought in, one taken out, as for any two keys.
    assert_eq!(
        told(&with(&[key_member(
            OTHER_CHECKER,
            &[9, 9, 9, 9, 2, 2, 2, 2],
            "cold"
        )])),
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

    // KEPT, AND BROUGHT IN UNDER OTHER CODE AS WELL: two lines about one key, and each names its code.
    let both = with(&[
        key_member(CHECKER, &KEY, "cold"),
        key_member(OTHER_CHECKER, &KEY, "spare"),
    ]);
    assert!(
        said(&describe(&set_record("acme", &both), Some(&now))).contains(
            &owned(&[(
                "People",
                key_by_code.as_str(),
                "Approve",
                None,
                "",
                "cold",
                None
            )])[0]
        )
    );
    assert_eq!(
        told(&both),
        owned(&[
            (
                "People",
                key_by_other.as_str(),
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

    // HELD UNDER TWO NOW, AND UNDER A THIRD AFTER: the first is the one it is in place of; the other is
    // taken out, and both lines name their code.
    let now_two = as_now("acme", &both);
    assert_eq!(
        differing(&describe(
            &set_record("acme", &with(&[key_member(THIRD_CHECKER, &KEY, "cold")])),
            Some(&now_two)
        )),
        owned(&[
            (
                "People",
                key_by_third.as_str(),
                approve_by_third.as_str(),
                Some(now_by_code.as_str()),
                "changed",
                "cold",
                None
            ),
            (
                "People",
                key_by_other.as_str(),
                "Taken out",
                Some("Approve"),
                "removed",
                "spare",
                None
            ),
            ("People", "Keys", "1", Some("2"), "changed", "", None),
            (
                "Rules",
                "To send",
                "1 of 3",
                Some("1 of 4"),
                "changed",
                "",
                None
            ),
            (
                "Rules",
                "To change who controls it",
                "2 of 3",
                Some("2 of 4"),
                "changed",
                "",
                None
            ),
        ])
    );

    // WITH NO RECORD TO COMPARE WITH, a record that lists the key under two codes still tells them apart.
    let unread: Vec<ToldLine> = said(&describe(&set_record("acme", &both), None))
        .into_iter()
        .filter(|(_, name, ..)| name.starts_with("Key "))
        .collect();
    assert_eq!(
        unread,
        owned(&[
            (
                "People",
                key_by_code.as_str(),
                "Approve",
                None,
                "",
                "cold",
                None
            ),
            (
                "People",
                key_by_other.as_str(),
                "Approve",
                None,
                "",
                "spare",
                None
            ),
        ])
    );
}

/// THE FAULT: an action that changes a record described with nothing compared and NOT A WORD SAYING SO. It
/// was so, by choice, where the record is not shown to whoever approves ("that is no failure"): a key
/// could then go out or come in under a change that nobody set against what is there, and the person was
/// not told. `compared` is false ONLY together with a caution that says nothing was compared, and why:
/// for every reason there is. And the record is read only for an action that changes one.
#[test]
fn where_nothing_was_compared_the_description_says_so_and_why_in_every_case() {
    let did_not_answer = "Http request error: the node did not answer";
    let hidden = json!({ "members": [], "membersHidden": true });
    // What the read of acme's record came to, and what the description then says of it. None: compared.
    let states = [
        (Asked::Shown(answer_of(&held())), None),
        (
            Asked::Shown(json!(null)),
            Some(
                "acme's record as it is now was answered and cannot be read (no record was \
                 answered): what this would change is not compared with it.",
            ),
        ),
        (Asked::NotMember, Some(NOT_SHOWN)),
        (Asked::Public(hidden), Some(NOT_SHOWN_WHO)),
        (Asked::NoSession, Some(NOT_SIGNED_IN_CAUTION)),
        (Asked::NoRecord, Some(NO_RECORD_CAUTION)),
        (
            Asked::Failed(did_not_answer.to_string()),
            Some(
                "acme's record as it is now could not be read (Http request error: the node did \
                 not answer): what this would change is not compared with it.",
            ),
        ),
    ];
    // Each of the three actions that change a record.
    let mut public = held();
    public.3 = true;
    let changes = [
        set_record("acme", &held()),
        // (One that carries a caution of its own keeps it: the other is said beside it.)
        set_record("acme", &public),
        act(
            "acme",
            "auth-multi",
            "inviteMembers",
            &psio::to_pssz(&(
                name("acme"),
                vec![PackedInvite {
                    person: name("dave"),
                    level: 3,
                    label: String::new(),
                }],
            )),
        ),
        act(
            "acme",
            "auth-multi",
            "setDefiner",
            &psio::to_pssz(&(name("acme"), Some(name("board-rules")))),
        ),
    ];
    assert_eq!(
        changes.each_ref().map(|change| cautions(change).len()),
        [0, 1, 0, 0]
    );
    let now = as_now("acme", &held());
    for change in &changes {
        for (state, why) in &states {
            let described = describe_asked(change, |account| {
                assert_eq!(account, "acme");
                state.clone()
            });
            let mut said = cautions(change);
            said.extend(why.map(str::to_string));
            assert_eq!(
                (described.known, described.compared, &described.cautions),
                (true, why.is_none(), &said),
                "{} {state:?}",
                change.method
            );
            // The lines are the action's own, set against the record only where there is one.
            assert_eq!(
                described.sections,
                describe(change, why.is_none().then_some(&now)).sections
            );
        }
    }

    // AN ACTION THAT CHANGES NO RECORD: none is read, nothing is left uncompared, nothing is said.
    let no_record_changed = [
        act("bob", "auth-multi", "approve", &psio::to_pssz(&(7u64,))),
        act("acme", "tokens", "credit", &[1, 2, 3]),
        act("acme", "auth-multi", "setRecord", &[1, 2, 3]),
        act("acme", "auth-multi", "sweep", &[]),
    ];
    for other in &no_record_changed {
        let described = describe_asked(other, |account| {
            panic!("{account}'s record is not read for {}", other.method)
        });
        assert!(
            described.compared && described.cautions.is_empty(),
            "{}: {}",
            other.service,
            other.method
        );
    }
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

    // (What is no record to compare with, and what is a broken one: the test below.)
}

/// What a query service answers for a record of one member, `alice`, with the people shown or hidden.
fn answered(members: serde_json::Value, hidden: bool) -> serde_json::Value {
    json!({ "members": members, "membersHidden": hidden, "definedBy": null, "approvalsNeeded": 1, "approvers": 1, "public": true, "controlNeeded": 1, "lifetime": WEEK })
}

/// THE FAULT: a record that was answered and CANNOT BE READ taken for one that is NOT SHOWN (both were
/// "not whole", and read the same: nothing compared, nothing said). Whoever approves a change of control
/// was then told nothing of a record the plugin could not make sense of. Not shown is the service's own
/// word (`asked`), and nothing is wrong; a broken record is said, with what of it is broken: which
/// member, counted from 1, or which number. And the caution for it is not the caution for a read that
/// failed.
#[test]
fn a_record_that_cannot_be_read_is_told_from_one_that_is_not_shown() {
    let alice = json!([{ "account": "alice", "checker": null, "key": null, "level": "approve", "label": "" }]);
    // Read.
    assert!(record_now("acme", &answered(alice.clone(), false)).is_ok());

    // BROKEN, each in its words.
    let broken = |record: &serde_json::Value| record_now("acme", record).unwrap_err();
    // A record that came as shown, and is none, or has its people hidden: neither is "not shown" here
    // (what is not shown never reaches this reader).
    assert_eq!(broken(&json!(null)), "no record was answered");
    assert_eq!(broken(&answered(json!([]), true)), "its people are hidden");
    let member = |member: serde_json::Value| {
        let bob =
            json!({ "account": "bob", "checker": null, "key": null, "level": "view", "label": "" });
        broken(&answered(json!([bob, member]), false))
    };
    assert_eq!(
        member(
            json!({ "account": "alice", "checker": null, "key": null, "level": "owner", "label": "" })
        ),
        "member 2: its level cannot be read"
    );
    assert_eq!(
        member(json!({ "account": "alice", "checker": null, "key": null, "level": "approve" })),
        "member 2: its label cannot be read"
    );
    assert_eq!(
        member(
            json!({ "account": null, "checker": null, "key": null, "level": "approve", "label": "" })
        ),
        "member 2: it is neither an account nor a key"
    );
    assert_eq!(
        member(
            json!({ "account": "alice", "checker": CHECKER, "key": "0a0b", "level": "approve", "label": "" })
        ),
        "member 2: it is both an account and a key"
    );
    let key = |checker: serde_json::Value, key: serde_json::Value| {
        record_now(
            "acme",
            &answered(
                json!([{ "account": null, "checker": checker, "key": key, "level": "approve", "label": "" }]),
                false,
            ),
        )
    };
    // A key member: its checker is the 32 bytes of a hash beside the key, and is kept as those 32 bytes.
    assert_eq!(
        key(json!(CHECKER), json!("0a0b")).unwrap().members[0].who,
        Who {
            account: None,
            key: Some((CHECKER, vec![0x0a, 0x0b]))
        }
    );
    // Not one: a key that is not hex, a checker that is a name or hex in text, one of 31 bytes, the
    // first 8 of one, one of 32 zero bytes, a key without its checker, a checker without a key.
    let not_bytes = Err("member 1: its key is not bytes".to_string());
    let not_32 = Err("member 1: its checker is not 32 bytes".to_string());
    let no_key = Err("member 1: it has a checker and no key".to_string());
    assert_eq!(key(json!(CHECKER), json!("zz")), not_bytes);
    assert_eq!(key(json!("verify-k1"), json!("0a0b")), not_32);
    assert_eq!(key(json!(CHECKER_HEX), json!("0a0b")), not_32);
    assert_eq!(key(json!(CHECKER[..31]), json!("0a0b")), not_32);
    assert_eq!(key(json!(CHECKER[..8]), json!("0a0b")), not_32);
    assert_eq!(
        key(json!(vec![0; 32]), json!("0a0b")),
        Err("member 1: its checker is 32 zero bytes, which name no code".to_string())
    );
    assert_eq!(
        key(json!(null), json!("0a0b")),
        Err("member 1: it is a key without its checker".to_string())
    );
    assert_eq!(key(json!(CHECKER), json!(null)), no_key);
    assert_eq!(key(json!(CHECKER), json!("")), no_key);
    // The record's own members and numbers.
    let without = |field: &str| {
        let mut record = answered(alice.clone(), false);
        record.as_object_mut().unwrap().remove(field);
        broken(&record)
    };
    assert_eq!(without("lifetime"), "it gives no number for `lifetime`");
    assert_eq!(
        without("approvalsNeeded"),
        "it gives no number for `approvalsNeeded`"
    );
    assert_eq!(without("approvers"), "it gives no number for `approvers`");
    assert_eq!(
        without("controlNeeded"),
        "it gives no number for `controlNeeded`"
    );
    assert_eq!(without("public"), "it does not say whether it is public");
    assert_eq!(without("members"), "it has no list of members");
    assert_eq!(
        without("membersHidden"),
        "it does not say whether its people are hidden"
    );

    // What whoever approves is told: a broken record in a caution of its own, which is not the one for
    // a record that is not shown.
    let mut half = answered(alice.clone(), false);
    half["members"][0]["level"] = json!("owner");
    assert_eq!(
        record_to_compare("acme", &Asked::Shown(half)),
        Err(
            "acme's record as it is now was answered and cannot be read (member 1: its level \
             cannot be read): what this would change is not compared with it."
                .to_string()
        )
    );
    assert_eq!(
        record_to_compare("acme", &Asked::Public(answered(json!([]), true))),
        Err(NOT_SHOWN_WHO.to_string())
    );
    assert_eq!(
        record_to_compare("acme", &Asked::Shown(json!(null))),
        Err(
            "acme's record as it is now was answered and cannot be read (no record was \
             answered): what this would change is not compared with it."
                .to_string()
        )
    );
}

/// The host's sentence for a query the service refused because whoever asks is no member of the account
/// (packages/user/Host/plugin/http, `post-graphql-get-json`: the answer's `errors`, as JSON text).
const NOT_A_MEMBER: &str = r#"Graphql query error: [{"message":"not authorized: only a member of the account","path":["record"]}]"#;

/// What the service answers to `standing(account)`: the `data` of it.
fn stands(word: &str) -> Result<serde_json::Value, String> {
    Ok(json!({ "standing": word }))
}

fn never_asked() -> Result<serde_json::Value, String> {
    panic!("how whoever asks stands is asked only where the record did not come in full")
}

/// THE FAULT: "THIS IS NOT SHOWN TO YOU" TAKEN FROM WORDS. The words of a read that failed were looked
/// through for the service's sentence for "not a member", and where they held it nothing was said. But
/// the service said that one sentence in three states (no record, not a member, and a query that came
/// with nobody's session), and ANY failure can carry the phrase: a definer that aborts with it reaches
/// the plugin as the host's "Http request error: ..." with the phrase inside. A member whose session was
/// not sent, and a real failure, were then told nothing before approving.
///
/// What a read came to is decided by the service's ANSWER to `standing`, a value, and by nothing else:
/// the words a read failed with are passed on as a failed read whatever they contain; only the answers
/// `not-member` and `public` are "not shown"; `no-session` and `no-record` are themselves; and where the
/// service does not say, or says the record is shown though it did not come, the read failed.
#[test]
fn what_is_not_shown_is_the_services_own_answer_and_never_the_words_of_a_failure() {
    let refused = || Err(NOT_A_MEMBER.to_string());
    let full = json!({ "members": [], "membersHidden": false, "approvalsNeeded": 1 });
    let hidden = json!({ "members": [], "membersHidden": true, "approvalsNeeded": 1 });

    // The record came in full: that is the answer, and nothing more is asked.
    assert_eq!(asked(Ok(full.clone()), never_asked), Asked::Shown(full));
    // (So does a record that was not asked whether its people are hidden: the rule of an account.)
    let rule = json!({ "approvalsNeeded": 2, "approvers": 3, "lifetime": WEEK });
    assert_eq!(asked(Ok(rule.clone()), never_asked), Asked::Shown(rule));

    // IT DID NOT COME, and the service says why.
    assert_eq!(asked(refused(), || stands("not-member")), Asked::NotMember);
    assert_eq!(asked(refused(), || stands("no-record")), Asked::NoRecord);
    assert_eq!(asked(refused(), || stands("no-session")), Asked::NoSession);

    // A FAILURE THAT MERELY CONTAINS THE PHRASE IS A FAILED READ. The service answers no standing to a
    // run that failed; and where it answers one under which the record is shown, the read failed too.
    let carries =
        "Http request error: service 'board-rules' aborted with message: not authorized: \
                   only a member of the account";
    for standing in [
        Err("Http request error: the node did not answer".to_string()),
        Err(carries.to_string()),
        Err(NOT_A_MEMBER.to_string()),
        stands("member"),
        stands("public"),
        stands("Not-Member"),
        stands("not shown"),
        stands(""),
        Ok(json!({ "standing": null })),
        Ok(json!({ "standing": ["not-member"] })),
        Ok(json!({})),
    ] {
        for words in [
            carries,
            NOT_A_MEMBER,
            "the node answered 503 and said nothing",
        ] {
            assert_eq!(
                asked(Err(words.to_string()), || standing.clone()),
                Asked::Failed(words.to_string()),
                "{words:?} {standing:?}"
            );
        }
    }

    // IT CAME WITHOUT ITS PEOPLE: a public record, to somebody who is not one of them; or to nobody,
    // where no session was sent. The second is not "not shown".
    assert_eq!(
        asked(Ok(hidden.clone()), || stands("public")),
        Asked::Public(hidden.clone())
    );
    assert_eq!(
        asked(Ok(hidden.clone()), || stands("no-session")),
        Asked::NoSession
    );
    // Why it came so is not guessed.
    assert_eq!(
        asked(Ok(hidden.clone()), || stands("member")),
        Asked::Failed(
            "it came without its people, and the service does not say why (standing: \"member\")"
                .to_string()
        )
    );
    assert_eq!(
        asked(Ok(hidden.clone()), || Err(
            "the node answered 502 and said nothing".to_string()
        )),
        Asked::Failed(
            "it came without its people, and why could not be read (the node answered 502 and \
             said nothing)"
                .to_string()
        )
    );

    // The five words are the query service's (`auth_multi_core::Standing::word`): this copy is held to
    // that text, word for word.
    let core = include_str!("../../core/src/lib.rs");
    for (word, standing) in Standing::WORDS {
        assert!(
            core.contains(&format!("Standing::{standing:?} => \"{word}\"")),
            "{standing:?} is not {word:?} there"
        );
        assert_eq!(
            Standing::of_answer(&json!({ "standing": word })),
            Some(standing)
        );
    }
    assert_eq!(Standing::WORDS.len(), 5);

    // What is asked, as text.
    assert_eq!(
        record_query("acme", RULE_FIELDS),
        "query { record(account: \"acme\") { approvalsNeeded approvers lifetime } }"
    );
    assert_eq!(
        standing_query("acme"),
        "query { standing(account: \"acme\") }"
    );
}

/// THE FAULT: one of the states a record is not read in said as another, in any of the three reads.
/// Nobody signed in, and no record, were "not shown" (nothing said: the send went by proposal with no
/// word, the description carried no caution, the ask page said "its approvers decide"). Each is said as
/// what it is. "Not shown" is kept for whoever is not one of the account's people: a send and the rule
/// say nothing of it, and a description says that nothing was compared, in the words for that.
#[test]
fn each_state_a_record_is_not_read_in_is_said_as_what_it_is() {
    let acts = [act("acme", "tokens", "credit", &[1, 2, 3])];
    let never = |_: &[(psibase::Checksum256, Vec<u8>)]| -> Result<u8, String> {
        panic!("the vault is not asked about a record that was not read")
    };
    let proposal = |unread: Option<&str>| OwnKeys::Propose {
        unread: unread.map(str::to_string),
    };
    let hidden = json!({ "members": [], "membersHidden": true, "approvalsNeeded": 1, "approvers": 1, "lifetime": WEEK });

    // NOT ONE OF ITS PEOPLE: nothing failed. A send and the rule say nothing; a description says that
    // nothing was compared, and that it is because the record is not shown.
    assert_eq!(
        own_keys("acme", &Asked::NotMember, &acts, never),
        proposal(None)
    );
    assert_eq!(
        record_to_compare("acme", &Asked::NotMember),
        Err(NOT_SHOWN.to_string())
    );
    assert_eq!(rule_of("acme", &Asked::NotMember), Ok(None));

    // NOBODY IS SIGNED IN where the service was asked.
    assert_eq!(
        own_keys("acme", &Asked::NoSession, &acts, never),
        proposal(Some(
            "acme sends by proposal here: its record was not shown, because you are not signed in \
             to the shared-account service"
        ))
    );
    assert_eq!(
        record_to_compare("acme", &Asked::NoSession),
        Err(NOT_SIGNED_IN_CAUTION.to_string())
    );
    assert_eq!(
        rule_of("acme", &Asked::NoSession),
        Err(
            "acme's rule was not shown: you are not signed in to the shared-account service"
                .to_string()
        )
    );

    // THE SERVICE HAS NO RECORD OF THE ACCOUNT.
    assert_eq!(
        own_keys("acme", &Asked::NoRecord, &acts, never),
        proposal(Some(
            "acme sends by proposal here: the shared-account service has no record of it"
        ))
    );
    assert_eq!(
        record_to_compare("acme", &Asked::NoRecord),
        Err(NO_RECORD_CAUTION.to_string())
    );
    assert_eq!(
        rule_of("acme", &Asked::NoRecord),
        Err("acme has no rule here: the shared-account service has no record of it".to_string())
    );

    // A PUBLIC ACCOUNT'S RECORD, to somebody who is not one of its people: its rule is anybody's to
    // read, and its keys and people are not shown.
    let public = Asked::Public(hidden);
    assert_eq!(own_keys("acme", &public, &acts, never), proposal(None));
    assert_eq!(
        rule_of("acme", &public),
        Ok(Some(RuleNow {
            needed: 1,
            approvers: 1,
            lifetime: WEEK
        }))
    );
}

/// THE FAULT: a rule that COULD NOT BE READ answered as "no rule is shown to you" (`account-rule` gave
/// none for a failed read, and for a record without its numbers): the ask page then tells the person
/// "its approvers decide" about a rule nobody read. A failed read is a failure in the words it failed
/// with; a record answered without a number is a failure that names the number; none is kept for a rule
/// that is not shown.
#[test]
fn a_rule_that_could_not_be_read_is_a_failure_in_words_and_never_no_rule() {
    let whole = json!({ "approvalsNeeded": 2, "approvers": 3, "lifetime": WEEK });
    assert_eq!(
        rule_of("acme", &Asked::Shown(whole.clone())),
        Ok(Some(RuleNow {
            needed: 2,
            approvers: 3,
            lifetime: WEEK
        }))
    );
    // THE READ FAILED.
    assert_eq!(
        rule_of(
            "acme",
            &Asked::Failed("Http request error: the node did not answer".to_string())
        ),
        Err(
            "acme's rule could not be read: Http request error: the node did not answer"
                .to_string()
        )
    );
    // THE RECORD CAME WITHOUT A NUMBER, or with one that is none of its kind.
    for field in ["approvalsNeeded", "approvers", "lifetime"] {
        let mut record = whole.clone();
        record.as_object_mut().unwrap().remove(field);
        assert_eq!(
            rule_of("acme", &Asked::Shown(record)),
            Err(format!(
                "acme's rule was answered and cannot be read: it gives no number for `{field}`"
            ))
        );
    }
    // (Nothing where a record should be is such a record too, and never "no rule".)
    assert_eq!(
        rule_of("acme", &Asked::Shown(json!(null))),
        Err(
            "acme's rule was answered and cannot be read: it gives no number for `lifetime`"
                .to_string()
        )
    );
    let mut many = whole.clone();
    many["approvers"] = json!(300);
    assert_eq!(
        rule_of("acme", &Asked::Shown(many)),
        Err("acme's rule was answered and cannot be read: `approvers` is 300".to_string())
    );
    let mut long = whole.clone();
    long["lifetime"] = json!(5_000_000_000u64);
    assert_eq!(
        rule_of("acme", &Asked::Shown(long)),
        Err("acme's rule was answered and cannot be read: `lifetime` is 5000000000".to_string())
    );
    assert_eq!(RULE_FIELDS, "approvalsNeeded approvers lifetime");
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
        .push(key_member(CHECKER, &[5, 5, 5, 5, 5], label));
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
            compared: true,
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
                compared: true,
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
        compared: true,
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
    // (The page's hooks hold the same kind: packages/system/MultiAuth/ui/new/src/account-hooks.js, `OUT_OF_FUEL`.)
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
        checker: None,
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
