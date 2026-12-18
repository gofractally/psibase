//! Membership is offered and accepted: who is a member, and what the
//! account needs, while offers are open.

use super::queries::roles_of;
use super::*;
use crate::tables::{Offer, OfferTable};
use crate::Invited;

const TEAM: AccountNumber = account!("teamone");

fn offer_of(chain: &Chain, account: AccountNumber, person: AccountNumber) -> Option<Offer> {
    chain
        .open::<_, OfferTable>()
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
        assert_eq!(offer_of(&chain, TEAM, person).unwrap().by, ALICE);
        assert_eq!(
            Wrapper::push_from(&chain, person).mayAct(TEAM, person).get()?,
            0
        );
    }
    // One who is only offered membership proposes and approves nothing.
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOB).propose(
                TEAM,
                vec![mint(TEAM, 1)],
                "".into(),
                None,
            )],
            &[],
        ),
        "only a member who may propose",
    );
    // The maker, alone, acts for it meanwhile: one approval is all there is.
    let id = propose(&chain, ALICE, TEAM, vec![mint(TEAM, 1)]);
    ok(send(&chain, TEAM, id));
    assert_eq!(issuer_of(&chain, 1), Some(TEAM));

    // Bob accepts: a member, told to the registry; two approvers, so 2.
    ok(push(&chain, vec![Wrapper::pack_from(BOB).accept(TEAM)], &[]));
    assert_eq!(members_of(&chain, TEAM), [(ALICE, APPROVE), (BOB, APPROVE)]);
    assert_eq!(numbers(&chain, TEAM), (2, 2));
    assert!(in_roles(&chain, BOB, TEAM));
    assert!(offer_of(&chain, TEAM, BOB).is_none());
    // Now the maker alone is not enough.
    let id = propose(&chain, ALICE, TEAM, vec![mint(TEAM, 2)]);
    refused(send(&chain, TEAM, id), &no_authority(TEAM));
    // A viewer accepts: nothing more is needed for it.
    ok(push(&chain, vec![Wrapper::pack_from(DAVE).accept(TEAM)], &[]));
    assert_eq!(numbers(&chain, TEAM), (2, 2));
    // Carol accepts: what was asked holds, 2 for a send and 3 for control.
    ok(push(&chain, vec![Wrapper::pack_from(CAROL).accept(TEAM)], &[]));
    assert_eq!(numbers(&chain, TEAM), (2, 3));
    assert_eq!(members_of(&chain, TEAM).len(), 4);
    // An offer is accepted once.
    refused(
        push(&chain, vec![Wrapper::pack_from(CAROL).accept(TEAM)], &[]),
        "no such offer",
    );
    Ok(())
}

// FAULT: somebody who was offered nothing joins by accepting.
// FAULT: a declined or withdrawn offer can still be accepted.
// FAULT: anybody withdraws an offer.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_offer_is_the_persons_to_accept_or_decline_and_its_makers_to_withdraw(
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
        push(&chain, vec![Wrapper::pack_from(ERIN).accept(TEAM)], &[]),
        "no such offer",
    );
    ok(push(&chain, vec![Wrapper::pack_from(BOB).decline(TEAM)], &[]));
    refused(
        push(&chain, vec![Wrapper::pack_from(BOB).accept(TEAM)], &[]),
        "no such offer",
    );
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(ERIN).withdrawOffer(TEAM, CAROL)],
            &[],
        ),
        "only who made the offer",
    );
    ok(push(
        &chain,
        vec![Wrapper::pack_from(ALICE).withdrawOffer(TEAM, CAROL)],
        &[],
    ));
    refused(
        push(&chain, vec![Wrapper::pack_from(CAROL).accept(TEAM)], &[]),
        "no such offer",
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
// rule (one member offers alone), or the member it adds is one at once.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_account_offers_membership_by_its_control_rule(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    refused(
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).offer(BOARD, DAVE, APPROVE, "".into())],
            &[],
        ),
        &no_authority(BOARD),
    );
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![Wrapper::pack_from(BOARD).offer(BOARD, DAVE, APPROVE, "".into())],
    );
    assert!(stored(&chain, id).unwrap().control);
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    ok(push(&chain, vec![Wrapper::pack_from(BOB).approve(id)], &[]));
    ok(send(&chain, BOARD, id));
    // Offered by the proposer; no member yet, and the record as it was.
    assert_eq!(offer_of(&chain, BOARD, DAVE).unwrap().by, ALICE);
    assert_eq!(members_of(&chain, BOARD).len(), 3);
    assert!(!in_roles(&chain, DAVE, BOARD));
    ok(push(&chain, vec![Wrapper::pack_from(DAVE).accept(BOARD)], &[]));
    assert_eq!(members_of(&chain, BOARD).len(), 4);
    // A record that was set keeps its numbers: nothing more was asked.
    assert_eq!(numbers(&chain, BOARD), (2, 2));
    assert!(in_roles(&chain, DAVE, BOARD));
    Ok(())
}
