//! The screen of Shared accounts on a terminal, as lines: what is in which
//! group, what `a` would approve (and whether it sends too), what `s` would
//! send, what is said afterwards, and that "not read" is never "nothing".

use auth_multi_cli_view::*;
use auth_multi_client_api::{Act, Approval, Approved, Proposal, Record};

fn proposal(id: u64, proposer: &str, approved: &[&str], can: &[&str], complete: bool) -> Proposal {
    Proposal {
        id,
        account: "larimerllc".to_string(),
        proposer: proposer.to_string(),
        reason: format!("reason {id}"),
        approved: approved
            .iter()
            .map(|m| Approval {
                member: m.to_string(),
                when: String::new(),
            })
            .collect(),
        can_still_approve: can.iter().map(|m| m.to_string()).collect(),
        approvals: approved.len() as u32,
        approvals_needed: 2,
        complete,
        proposed: "2026-12-14T02:15:00Z".to_string(),
        expires: "2026-12-21T02:15:00Z".to_string(),
        actions: vec![Act {
            sender: "larimerllc".to_string(),
            service: "union-vote".to_string(),
            method: "vote".to_string(),
            data: vec![1, 2, 3, 4, 5],
        }],
        ..Proposal::default()
    }
}

fn model(open: Vec<Proposal>) -> Model {
    Model {
        user: "bob".to_string(),
        accounts: Some(vec![Account {
            name: "larimerllc".to_string(),
            level: "approve".to_string(),
            via: String::new(),
            record: Some(Record {
                approvals_needed: 2,
                approvers: 3,
                control_needed: 3,
                lifetime: 604_800,
                ..Record::default()
            }),
            open: Ok(open),
        }]),
        ..Model::default()
    }
}

fn three() -> Vec<Proposal> {
    vec![
        // (In the service's order, which is not the screen's.)
        proposal(7, "bob", &["bob"], &["alice", "carol"], false),
        proposal(8, "alice", &["alice", "carol"], &[], true),
        proposal(9, "alice", &["alice"], &["bob", "carol"], false),
    ]
}

fn text(m: &Model) -> String {
    lines(m).join("\n")
}

#[test]
fn proposals_are_shown_in_three_groups_waiting_for_you_first() {
    let m = model(three());
    let shown_ids: Vec<u64> = shown(&m).iter().map(|p| p.id).collect();
    assert_eq!(shown_ids, vec![9, 8, 7]);
    let all = text(&m);
    let at = |needle: &str| {
        all.find(needle)
            .unwrap_or_else(|| panic!("no {needle:?} in:\n{all}"))
    };
    assert!(at("Waiting for you") < at("    9  union-vote · vote"));
    assert!(at("    9  union-vote · vote") < at("Ready to send"));
    assert!(at("Ready to send") < at("    8  union-vote · vote"));
    assert!(at("    8  union-vote · vote") < at("Waiting for others"));
    assert!(at("Waiting for others") < at("    7  union-vote · vote"));
    assert!(all.contains("Shared accounts: bob"));
    assert!(all.contains("larimerllc   you approve and propose; 2 of its 3 approvers must approve"));
    assert!(all.contains("proposed by alice   1 of 2 approvals"));
    assert!(all.contains("proposed by you   1 of 2 approvals"));
    assert!(all.contains("\"reason 9\""));
    // BEFORE A KEY IS PRESSED the screen says what it sends and who pays: under the proposal
    // bob's approval would complete (9: 1 of 2), that `a` approves AND sends; under what is ready,
    // that `s` sends. Each once: 7 (his own, waiting for others) says neither.
    assert_eq!(all.matches(LAST_APPROVAL).count(), 1);
    assert!(at("    9  union-vote · vote") < at(LAST_APPROVAL));
    assert!(at(LAST_APPROVAL) < at("Ready to send"));
    assert!(LAST_APPROVAL.contains("a approves it and sends it. Sending uses your fuel."));
    assert_eq!(all.matches(SEND_HINT).count(), 1);
    assert!(at("    8  union-vote · vote") < at(SEND_HINT));
    assert!(at(SEND_HINT) < at("Waiting for others"));
    assert!(SEND_HINT.contains("s sends the one selected. Sending uses your fuel."));
    assert!(HINT.contains("a: approve   s: send"));
    // An approval that is not the last says nothing of sending.
    let mut far = proposal(5, "alice", &["alice"], &["bob", "carol"], false);
    far.approvals_needed = 3;
    assert!(!text(&model(vec![far])).contains("sends"));
    assert!(all.contains("Live data from this network."));
    // The first shown is the one selected.
    assert!(all.contains("  >    9  union-vote"));
    assert!(!all.contains("  >    8"));
}

#[test]
fn a_approves_only_what_still_waits_for_you() {
    let mut m = model(three());
    // (9 is at 1 of 2: his approval is the last, so `a` sends it too.)
    assert_eq!(to_approve(&m), Ok((9, true)));
    let mut far = proposal(5, "alice", &["alice"], &["bob", "carol"], false);
    far.approvals_needed = 3;
    assert_eq!(to_approve(&model(vec![far])), Ok((5, false)));
    m.selected = 1;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "Proposal 8 has the approvals it needs: s sends it."
    );
    m.selected = 2;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "You have approved proposal 7 already."
    );
    m.selected = 3;
    assert_eq!(
        to_approve(&m).unwrap_err(),
        "There is no proposal to approve."
    );
    // A viewer's: nobody's approval of theirs is asked.
    let mut other = model(vec![proposal(4, "alice", &["alice"], &["carol"], false)]);
    other.user = "dave".to_string();
    assert_eq!(
        to_approve(&other).unwrap_err(),
        "Proposal 4 is not yours to approve."
    );
    assert_eq!(
        to_approve(&model(vec![])).unwrap_err(),
        "There is no proposal to approve."
    );
}

#[test]
fn the_plumbings_words_are_behind_details() {
    let mut m = model(three());
    let plain = text(&m);
    for word in [
        "auth service",
        "auth-multi",
        "union-vote::vote",
        "bytes",
        "2026-12-21",
    ] {
        assert!(
            !plain.contains(word),
            "{word:?} is shown without Details:\n{plain}"
        );
    }
    m.details = true;
    let all = text(&m);
    assert!(all.contains("action union-vote::vote sent by larimerllc, 5 bytes of arguments"));
    assert!(all.contains("open until 2026-12-21T02:15:00Z"));
    assert!(all.contains("Governed by auth service auth-multi; 3 to change who controls it; a proposal stays open 604800 seconds"));
}

#[test]
fn not_read_is_never_shown_as_nothing() {
    let nobody = Model::default();
    assert!(text(&nobody).contains("Nobody is signed in in this terminal."));
    let reading = Model {
        user: "bob".to_string(),
        ..Model::default()
    };
    assert!(text(&reading).contains("Reading your shared accounts…"));
    assert!(!text(&reading).contains("You share no account."));
    let failed = Model {
        user: "bob".to_string(),
        failed: Some("the node did not answer".to_string()),
        ..Model::default()
    };
    assert!(
        text(&failed).contains("! Your shared accounts could not be read: the node did not answer")
    );
    assert!(!text(&failed).contains("You share no account."));
    let none = Model {
        user: "bob".to_string(),
        accounts: Some(vec![]),
        ..Model::default()
    };
    assert!(text(&none).contains("You share no account."));

    let mut refused = model(vec![]);
    assert!(text(&refused).contains("Nothing is waiting."));
    refused.accounts.as_mut().unwrap()[0].open = Err("not authorized".to_string());
    refused.accounts.as_mut().unwrap()[0].record = None;
    let all = text(&refused);
    assert!(all.contains("! Its proposals could not be read: not authorized"));
    assert!(!all.contains("Nothing is waiting."));
    assert!(all.contains("its rule is not shown to you"));
}

#[test]
fn a_role_through_another_says_so_and_what_was_done_is_said() {
    let mut m = model(three());
    m.accounts.as_mut().unwrap()[0].via = "partners".to_string();
    m.accounts.as_mut().unwrap()[0].level = "view".to_string();
    m.said = Some("You approved proposal 9. It still needs others.".to_string());
    let all = text(&m);
    assert!(all.contains("larimerllc   you may look (through partners); 2 of its 3"));
    assert!(all.contains("! You approved proposal 9. It still needs others."));
}

/// A method is a number, and the plugin answers the text of it: `#` and 13
/// characters for a method with a long name (gofractally/psibase#2718 item 8).
/// That is no name: the line says the service alone, and the number is
/// said where the action is shown whole, behind Details.
#[test]
fn an_action_whose_methods_number_gives_no_name_is_said_by_its_service_alone() {
    let mut p = proposal(9, "alice", &["alice"], &["bob"], false);
    p.actions[0].method = "#jnt2tw77jegaz".to_string();
    assert_eq!(what(&p), "union-vote");
    p.actions.push(p.actions[0].clone());
    assert_eq!(what(&p), "union-vote and 1 more");
    let mut m = model(vec![p]);
    m.details = true;
    assert!(text(&m).contains("action union-vote::#jnt2tw77jegaz sent by larimerllc"));
}

#[test]
fn several_actions_are_counted_and_none_is_said() {
    let mut p = proposal(1, "alice", &["alice"], &["bob"], false);
    assert_eq!(what(&p), "union-vote · vote");
    p.actions.push(p.actions[0].clone());
    p.actions.push(p.actions[0].clone());
    assert_eq!(what(&p), "union-vote · vote and 2 more");
    p.actions.clear();
    assert_eq!(what(&p), "nothing");
}

#[test]
fn what_public_opens_is_said_with_the_account_and_with_the_proposal_not_behind_details() {
    const MEANS: &str = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
    // A proposal whose record would be public: the caution is under it, with Details off.
    let mut p = proposal(7, "alice", &["alice"], &["bob", "carol"], false);
    p.cautions = vec![format!("larimerllc would be public. {MEANS}")];
    let m = model(vec![p]);
    assert!(!m.details);
    let screen = text(&m);
    assert!(
        screen.contains(&format!("        ! larimerllc would be public. {MEANS}")),
        "{screen}"
    );
    // An account that is not public says nothing of it; one that is says the whole sentence.
    assert!(!screen.contains("  Public."));
    let mut m = model(vec![]);
    m.accounts.as_mut().unwrap()[0]
        .record
        .as_mut()
        .unwrap()
        .public = true;
    assert!(
        text(&m).contains(&format!("  Public. {MEANS}")),
        "{}",
        text(&m)
    );
}

// FAULT: `s` sends a proposal that lacks approvals (a transaction the person pays for and the chain
// refuses), or one that is not selected; or what is said after `a` says "sent" when it was not, "not
// sent" for a proposal that simply needs others still, or loses the approval that did count.
#[test]
fn s_sends_only_what_is_ready_and_what_became_of_an_approval_with_its_send_is_said_as_it_is() {
    let mut m = model(three());
    assert_eq!(
        to_send(&m).unwrap_err(),
        "Proposal 9 does not have the approvals it needs yet: 1 of 2."
    );
    m.selected = 1;
    assert_eq!(to_send(&m), Ok(8));
    m.selected = 2;
    assert_eq!(
        to_send(&m).unwrap_err(),
        "Proposal 7 does not have the approvals it needs yet: 1 of 2."
    );
    m.selected = 3;
    assert_eq!(to_send(&m).unwrap_err(), "There is no proposal to send.");

    let became = |sent: bool, complete: bool, not_sent: &str| Approved {
        sent,
        complete,
        not_sent: not_sent.to_string(),
    };
    assert_eq!(
        approved_words(9, &became(true, true, "")),
        "You approved proposal 9, and it was sent."
    );
    assert_eq!(
        approved_words(9, &became(false, true, "the matter is closed")),
        "You approved proposal 9. Not sent: the matter is closed. Select it and press s to send it."
    );
    // (What the screen showed was behind: it needs others still. Nothing failed.)
    assert_eq!(
        approved_words(9, &became(false, false, "")),
        "You approved proposal 9. It still needs others."
    );
}

// FAULT: `s` sends for somebody who may only look (a transaction they pay for and the chain refuses), or
// the screen offers them the key; or it is kept from a member who may propose but not approve, or from
// one who has not approved: who may send is who may propose, whoever approved.
#[test]
fn s_and_its_line_are_for_who_may_propose_or_approve_and_not_for_who_may_only_look() {
    // 8 is ready (alice and carol approved). Bob approves in the account and has not approved 8.
    let ready = || vec![proposal(8, "alice", &["alice", "carol"], &[], true)];
    let at = |level: &str| {
        let mut m = model(ready());
        m.accounts.as_mut().unwrap()[0].level = level.to_string();
        m
    };
    for level in ["approve", "propose"] {
        let m = at(level);
        assert_eq!(to_send(&m), Ok(8), "{level}");
        assert_eq!(text(&m).matches(SEND_HINT).count(), 1, "{level}");
        assert!(may_send(level));
    }
    // Who may only look sees that it is ready, is offered no key for it, and `s` sends nothing.
    for (level, why) in [
        (
            "view",
            "Proposal 8 is not yours to send: you can view larimerllc but not act for it.",
        ),
        ("none", "Proposal 8 is not yours to send."),
        ("", "Proposal 8 is not yours to send."),
    ] {
        let m = at(level);
        assert_eq!(to_send(&m).unwrap_err(), why, "{level:?}");
        let all = text(&m);
        assert!(all.contains("Ready to send"), "{level:?}\n{all}");
        assert!(all.contains("    8  union-vote · vote"), "{level:?}\n{all}");
        assert!(!all.contains(SEND_HINT), "{level:?}\n{all}");
        assert!(!may_send(level));
    }
    // The level is the one of the proposal's OWN account: another account the person approves in,
    // before it on the screen or after it, lends nothing to this one.
    let partners = || Account {
        name: "partners".to_string(),
        level: "approve".to_string(),
        via: String::new(),
        record: None,
        open: Ok(vec![]),
    };
    let mut before = at("view");
    before.accounts.as_mut().unwrap().insert(0, partners());
    let mut after = at("view");
    after.accounts.as_mut().unwrap().push(partners());
    for two in [before, after] {
        assert_eq!(
            to_send(&two).unwrap_err(),
            "Proposal 8 is not yours to send: you can view larimerllc but not act for it."
        );
        assert_eq!(text(&two).matches(SEND_HINT).count(), 0);
    }
}

/// The person is the member with their NUMBER (gofractally/psibase#2718
/// item 8): the host says who is signed in by name, and the service says a
/// member whose name does not fit the number as the text of the number
/// (`#` and 13 characters). They are one account.
#[test]
fn a_person_whose_name_the_service_says_as_a_number_is_that_member() {
    // tkbznonku, as the service says them.
    let (person, said) = ("tkbznonku", "#lahl5g6q6hxia");
    let waiting = proposal(9, "alice", &["alice"], &[said, "carol"], false);
    let mut theirs = proposal(7, said, &[said], &["alice"], false);
    theirs.reason = "rent for May".to_string();
    let mut m = model(vec![theirs, waiting]);
    m.user = person.to_string();
    // What they may still approve is for them, first; their own approval is not asked again.
    assert_eq!(shown(&m).iter().map(|p| p.id).collect::<Vec<_>>(), [9, 7]);
    // What they proposed is said as theirs.
    assert!(text(&m).contains("proposed by you"), "{}", text(&m));
    // `a` on the one they approved says so.
    m.selected = 1;
    assert_eq!(
        to_approve(&m),
        Err("You have approved proposal 7 already.".to_string())
    );
}

/// WHO MAY SEND is the person's level in the proposal's OWN account, and
/// that account is found by its NUMBER (gofractally/psibase#2718 item 8):
/// an account whose name does not fit its number has two texts, its name
/// and the text of the number (`#` and 13 characters), and the screen's
/// row and the service's proposal need not say it with the same one.
fn ready_of_the_team(level: &str) -> Model {
    // our-team-of-2026-treasur, as the service says it.
    let mut ready = proposal(8, "alice", &["alice", "carol"], &[], true);
    ready.account = "#kqeh35ftkuwaa".to_string();
    let mut m = model(vec![ready]);
    let row = &mut m.accounts.as_mut().unwrap()[0];
    row.name = "our-team-of-2026-treasur".to_string();
    row.level = level.to_string();
    m
}

#[test]
fn s_sends_what_is_ready_in_an_account_the_screen_names_and_the_service_numbers() {
    assert_eq!(to_send(&ready_of_the_team("approve")), Ok(8));
}

#[test]
fn who_may_only_look_is_told_so_of_the_account_as_the_screen_names_it() {
    assert_eq!(
        to_send(&ready_of_the_team("view")).unwrap_err(),
        "Proposal 8 is not yours to send: you can view our-team-of-2026-treasur but not act for it."
    );
}
