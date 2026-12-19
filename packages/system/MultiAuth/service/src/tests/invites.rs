//! Members are invited and accept: who is a member, and what the
//! account needs, while invites are open.

use super::queries::roles_of;
use super::*;
use crate::tables::{Invitation, InviteTable};
use crate::{Invite, Invited};

const TEAM: AccountNumber = account!("teamone");

fn invite_of(chain: &Chain, account: AccountNumber, person: AccountNumber) -> Option<Invitation> {
    chain
        .open::<_, InviteTable>()
        .get_index_pk()
        .get(&(account, person))
}

fn members_of(chain: &Chain, account: AccountNumber) -> Vec<(AccountNumber, u8)> {
    record_of(chain, account)
        .unwrap()
        .members
        .iter()
        .map(|m| (m.account.unwrap(), m.level))
        .collect()
}

fn numbers(chain: &Chain, account: AccountNumber) -> (u8, u8) {
    let record = record_of(chain, account).unwrap();
    (record.needed, record.control)
}

fn in_roles(chain: &Chain, who: AccountNumber, account: AccountNumber) -> bool {
    roles_of(chain, who)
        .iter()
        .any(|(name, _)| *name == account.to_string())
}

fn people() -> Vec<Invited> {
    vec![
        Invited {
            person: BOB,
            level: APPROVE,
        },
        Invited {
            person: CAROL,
            level: APPROVE,
        },
        Invited {
            person: DAVE,
            level: VIEW,
        },
    ]
}

// FAULT: a person named when the account is made is a member at once
// (written into the record, told to the registry, or counted).
// FAULT: the account needs what was asked before anybody accepted (it
// could then never act), or stays at 1 after they did.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_new_account_has_its_maker_alone_until_the_others_accept(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).newAccount(TEAM, 2, 3, people())],
        &[],
    ));
    assert_eq!(
        accounts::Wrapper::push_from(&chain, ASKER)
            .getAuthOf(TEAM)
            .get()?,
        Wrapper::SERVICE
    );
    assert_eq!(members_of(&chain, TEAM), [(ALICE, APPROVE)]);
    assert_eq!(numbers(&chain, TEAM), (1, 1));
    assert!(in_roles(&chain, ALICE, TEAM));
    for person in [BOB, CAROL, DAVE] {
        assert!(!in_roles(&chain, person, TEAM), "{person}");
        assert_eq!(invite_of(&chain, TEAM, person).unwrap().by, ALICE);
        assert_eq!(
            Wrapper::push_from(&chain, person)
                .mayAct(TEAM, person)
                .get()?,
            0
        );
    }
    // One who is only invited proposes and approves nothing.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).propose(TEAM, vec![mint(TEAM, 1)], "".into(), None)],
            &[],
        ),
        "only a member who may propose",
    );
    // The maker, alone, acts for it meanwhile: one approval is all there is.
    let id = propose(&chain, ALICE, TEAM, vec![mint(TEAM, 1)]);
    ok(send(&chain, TEAM, id));
    assert_eq!(issuer_of(&chain, 1), Some(TEAM));

    // Bob accepts: a member, told to the registry; two approvers, so 2.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).acceptInvite(TEAM)],
        &[],
    ));
    assert_eq!(members_of(&chain, TEAM), [(ALICE, APPROVE), (BOB, APPROVE)]);
    assert_eq!(numbers(&chain, TEAM), (2, 2));
    assert!(in_roles(&chain, BOB, TEAM));
    assert!(invite_of(&chain, TEAM, BOB).is_none());
    // Now the maker alone is not enough.
    let id = propose(&chain, ALICE, TEAM, vec![mint(TEAM, 2)]);
    refused(send(&chain, TEAM, id), &no_authority(TEAM));
    // A viewer accepts: nothing more is needed for it.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(DAVE).acceptInvite(TEAM)],
        &[],
    ));
    assert_eq!(numbers(&chain, TEAM), (2, 2));
    // Carol accepts: what was asked holds, 2 for a send and 3 for control.
    ok(push(
        &chain,
        vec![Wrapper::pack_from(CAROL).acceptInvite(TEAM)],
        &[],
    ));
    assert_eq!(numbers(&chain, TEAM), (2, 3));
    assert_eq!(members_of(&chain, TEAM).len(), 4);
    // An invite is accepted once.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(CAROL).acceptInvite(TEAM)],
            &[],
        ),
        "no such invite",
    );
    Ok(())
}

// FAULT: somebody who was invited nothing joins by accepting.
// FAULT: a declined or withdrawn invite can still be accepted.
// FAULT: anybody withdraws an invite.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_invite_is_the_persons_to_accept_or_decline_and_its_makers_to_withdraw(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, ASKER] {
        open_account(&chain, name);
    }
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).newAccount(TEAM, 1, 1, people())],
        &[],
    ));
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).acceptInvite(TEAM)],
            &[],
        ),
        "no such invite",
    );
    ok(push(
        &chain,
        vec![Wrapper::pack_from(BOB).declineInvite(TEAM)],
        &[],
    ));
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).acceptInvite(TEAM)],
            &[],
        ),
        "no such invite",
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).withdrawInvite(TEAM, CAROL)],
            &[],
        ),
        "only who made the invite",
    );
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).withdrawInvite(TEAM, CAROL)],
        &[],
    ));
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(CAROL).acceptInvite(TEAM)],
            &[],
        ),
        "no such invite",
    );
    assert_eq!(members_of(&chain, TEAM), [(ALICE, APPROVE)]);
    assert!(!in_roles(&chain, BOB, TEAM) && !in_roles(&chain, CAROL, TEAM));
    // More asked than could ever approve; the maker among the invited.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ALICE).newAccount(account!("teamtwo"), 4, 4, people())],
            &[],
        ),
        "the approvals needed are from 1",
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).newAccount(account!("teamtwo"), 1, 1, people())],
            &[],
        ),
        "you are a member already",
    );
    Ok(())
}

// FAULT: an account under this service adds a member without its control
// rule (one member invites alone), or the member it adds is one at once.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_invites_by_its_control_rule(chain: psibase::Chain) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let invite_dave = || {
        Wrapper::pack_from(BOARD).inviteMembers(
            BOARD,
            vec![Invite {
                person: DAVE,
                level: APPROVE,
                label: "".into(),
            }],
        )
    };
    refused(push(&chain, vec![invite_dave()], &[]), &no_authority(BOARD));
    let id = propose(&chain, ALICE, BOARD, vec![invite_dave()]);
    assert!(stored(&chain, id).unwrap().control);
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    ok(push(&chain, vec![Wrapper::pack_from(BOB).approve(id)], &[]));
    ok(send(&chain, BOARD, id));
    // Invited by the proposer; no member yet, and the record as it was.
    assert_eq!(invite_of(&chain, BOARD, DAVE).unwrap().by, ALICE);
    assert_eq!(members_of(&chain, BOARD).len(), 3);
    assert!(!in_roles(&chain, DAVE, BOARD));
    ok(push(
        &chain,
        vec![Wrapper::pack_from(DAVE).acceptInvite(BOARD)],
        &[],
    ));
    assert_eq!(members_of(&chain, BOARD).len(), 4);
    // A record that was set keeps its numbers: nothing more was asked.
    assert_eq!(numbers(&chain, BOARD), (2, 2));
    assert!(in_roles(&chain, DAVE, BOARD));
    Ok(())
}

/// The UI events of auth-multi since the last call that are of invites:
/// (the event, who it was sent to, sorted).
fn invite_events(chain: &Chain) -> Vec<(auth_multi_core::ui::AuthMultiUi, Vec<u64>)> {
    use auth_multi_core::ui::AuthMultiUi;
    use psibase::UiEvents;
    chain.finish_block();
    let mut list = Vec::new();
    for e in chain.take_events() {
        if e.service != Wrapper::SERVICE {
            continue;
        }
        let (audience, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (_, index, data) = event_wire::unpack_body(body).expect("an event body");
        let mut readers = match audience {
            event_wire::Audience::Accounts(readers) => readers,
            event_wire::Audience::Public => panic!("a public event"),
        };
        readers.sort();
        if let Some(event @ (AuthMultiUi::Invited { .. } | AuthMultiUi::InviteClosed { .. })) =
            AuthMultiUi::decode(1u64 << index, data)
        {
            list.push((event, readers));
        }
    }
    list
}

fn readers(accounts: &[AccountNumber]) -> Vec<u64> {
    let mut list: Vec<u64> = accounts.iter().map(|a| a.value).collect();
    list.sort();
    list
}

// FAULT: only the first of several people is invited, or all of them are
// told one invite (each is told its own; nobody is told another's).
// FAULT: some of a list are invited though one of them cannot be.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_invites_several_people_at_once_and_each_is_told(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let invite = |people: &[(AccountNumber, u8, &str)]| {
        Wrapper::pack_from(BOARD).inviteMembers(
            BOARD,
            people
                .iter()
                .map(|(person, level, label)| Invite {
                    person: *person,
                    level: *level,
                    label: label.to_string(),
                })
                .collect(),
        )
    };
    let by_the_board = |action: Action| {
        let id = propose(&chain, ALICE, BOARD, vec![action]);
        ok(push(&chain, vec![Wrapper::pack_from(BOB).approve(id)], &[]));
        send(&chain, BOARD, id)
    };
    // One of them is a member already: neither is invited.
    assert!(
        by_the_board(invite(&[(DAVE, APPROVE, ""), (CAROL, VIEW, "")]))
            .error
            .is_some()
    );
    assert!(invite_of(&chain, BOARD, DAVE).is_none());
    // The same person twice in one list.
    assert!(
        by_the_board(invite(&[(DAVE, APPROVE, ""), (DAVE, VIEW, "")]))
            .error
            .is_some()
    );
    assert!(invite_of(&chain, BOARD, DAVE).is_none());
    invite_events(&chain);

    ok(by_the_board(invite(&[
        (DAVE, APPROVE, "treasurer"),
        (ERIN, VIEW, "auditor"),
    ])));
    let dave = invite_of(&chain, BOARD, DAVE).unwrap();
    let erin = invite_of(&chain, BOARD, ERIN).unwrap();
    assert_eq!(
        (dave.level, dave.label.as_str(), dave.by),
        (APPROVE, "treasurer", ALICE)
    );
    assert_eq!(
        (erin.level, erin.label.as_str(), erin.by),
        (VIEW, "auditor", ALICE)
    );
    // Two invites, two events: each to its person, the members and the
    // account, and not to the other who was invited.
    let events = invite_events(&chain);
    let told: Vec<(AccountNumber, u8, Vec<u64>)> = events
        .iter()
        .filter_map(|(event, to)| match event {
            auth_multi_core::ui::AuthMultiUi::Invited { person, level, .. } => {
                Some((*person, *level, to.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [
            (DAVE, APPROVE, readers(&[DAVE, ALICE, BOB, CAROL, BOARD])),
            (ERIN, VIEW, readers(&[ERIN, ALICE, BOB, CAROL, BOARD])),
        ]
    );
    // A member reads who is invited beside the members; a stranger does not.
    let invited = |who: AccountNumber| {
        super::queries::data(
            &super::queries::ask(
                &chain,
                Some(who),
                &format!(r#"record(account: "{BOARD}") {{ invited {{ person level by }} }}"#),
            ),
            "record",
        )
    };
    assert_eq!(
        invited(BOB),
        serde_json::json!({"invited": [
            {"person": "dave", "level": 3, "by": "alice"},
            {"person": "erin", "level": 1, "by": "alice"},
        ]})
    );
    // Neither is a member; each accepts for itself.
    assert_eq!(members_of(&chain, BOARD).len(), 3);
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ERIN).acceptInvite(BOARD)],
        &[],
    ));
    assert!(in_roles(&chain, ERIN, BOARD) && !in_roles(&chain, DAVE, BOARD));
    assert!(invite_of(&chain, BOARD, DAVE).is_some());
    Ok(())
}

// FAULT: setting the record makes an account a member that never accepted:
// a stranger, or one who is invited and has not answered.
// FAULT: the rule also stops what adds nobody: leaving a member out,
// another level for a member, a key.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_record_adds_no_account_but_removes_relevels_and_takes_keys(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let by_the_board = |members: Vec<Member>, needed: u8, control: u8| {
        let id = propose(
            &chain,
            ALICE,
            BOARD,
            vec![set_record(BOARD, members, needed, control, false)],
        );
        ok(push(&chain, vec![Wrapper::pack_from(BOB).approve(id)], &[]));
        send(&chain, BOARD, id)
    };
    let before = record_of(&chain, BOARD).unwrap();
    // A stranger.
    refused(
        by_the_board(approvers(&[ALICE, BOB, CAROL, DAVE]), 2, 2),
        "dave is not a member: invite them",
    );
    // One who is invited and has not accepted: still no member, and the
    // approvals asked cannot count on it.
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).inviteMembers(
            BOARD,
            vec![Invite {
                person: DAVE,
                level: APPROVE,
                label: "".into(),
            }],
        )],
    );
    ok(push(&chain, vec![Wrapper::pack_from(BOB).approve(id)], &[]));
    ok(send(&chain, BOARD, id));
    refused(
        by_the_board(approvers(&[ALICE, BOB, CAROL, DAVE]), 4, 4),
        "dave is not a member: invite them",
    );
    assert_eq!(record_of(&chain, BOARD).unwrap(), before);
    assert!(!in_roles(&chain, DAVE, BOARD));

    // Another level for a member, and a key: nobody is added.
    let hardware = key(9);
    ok(by_the_board(
        vec![
            member(ALICE, APPROVE),
            member(BOB, APPROVE),
            member(CAROL, VIEW),
            key_member(&hardware, "hardware key"),
        ],
        2,
        2,
    ));
    let record = record_of(&chain, BOARD).unwrap();
    assert_eq!(record.members.len(), 4);
    assert_eq!(
        roles_of(&chain, CAROL),
        vec![("board".to_string(), "view".to_string())]
    );
    // Members left out.
    let fewer = vec![
        member(ALICE, APPROVE),
        key_member(&hardware, "hardware key"),
    ];
    ok(by_the_board(fewer.clone(), 1, 2));
    let record = record_of(&chain, BOARD).unwrap();
    assert_eq!(record.members, fewer);
    assert_eq!((record.needed, record.control), (1, 2));
    assert!(in_roles(&chain, ALICE, BOARD));
    assert!(!in_roles(&chain, BOB, BOARD) && !in_roles(&chain, CAROL, BOARD));
    // Who was left out is no member: to be one again it is invited.
    refused(
        push(
            &chain,
            vec![set_record(BOARD, approvers(&[ALICE, BOB]), 1, 2, false)],
            &[&hardware, &key(1)],
        ),
        "bob is not a member: invite them",
    );
    Ok(())
}
