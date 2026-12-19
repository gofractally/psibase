//! The owner's story (2026-12-14): alice is a manager of an LLC (2 of 3
//! managers: alice, bob, carol) and the LLC is a member of a union (3 of
//! 5: the LLC, dave, erin, frank, harbor). Every step is a transaction
//! through transact; every send is a person's own transaction, as
//! themselves (who sends pays; the authority is the approvals).

use super::queries::proposal;
use super::*;
use serde_json::json;

const LLC: AccountNumber = account!("llc");
const UNION: AccountNumber = account!("union");
const FRANK: AccountNumber = account!("frank");
const HARBOR: AccountNumber = account!("harbor");

fn story(chain: &Chain) {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN, FRANK, HARBOR, ASKER] {
        open_account(chain, name);
    }
    role(chain, LLC, &[ALICE, BOB, CAROL], 2);
    role(chain, UNION, &[LLC, DAVE, ERIN, FRANK, HARBOR], 3);
}

/// Alice proposes, at the LLC, that the LLC approve the union's `outer`.
fn llc_agrees(chain: &Chain, outer: u64) -> u64 {
    propose(
        chain,
        ALICE,
        LLC,
        vec![Wrapper::pack_from(LLC).approve(outer)],
    )
}

fn approvers_of(chain: &Chain, id: u64) -> Vec<AccountNumber> {
    stored(chain, id)
        .unwrap()
        .approvals
        .iter()
        .map(|a| a.member)
        .collect()
}

// FAULT: (a) the LLC's agreement, met by its managers and sent by one
// of them, is not an approval at the union, or is more than one; (d)
// the LLC's seat counts twice when it agrees twice; (f) the steps do
// not show where each rung stands, from either rung.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_inner_accounts_agreement_is_one_seat_at_the_outer_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    story(&chain);
    let payment = propose(&chain, DAVE, UNION, vec![mint(UNION, 651)]);
    let agree = llc_agrees(&chain, payment);

    // What alice sees at the LLC: 1 of 2 managers, for the union's
    // payment. What dave sees at the union: the LLC deciding, then the
    // union at 1 of 3.
    let inner = proposal(&chain, ALICE, agree);
    assert_eq!(inner["account"], "llc");
    assert_eq!(inner["pointsAt"], payment);
    assert_eq!(inner["pointsAtOpen"], true);
    assert_eq!(inner["onBehalfOf"], json!(["union"]));
    assert_eq!(
        inner["steps"],
        json!([{"account": "llc", "have": 1, "needed": 2, "proposal": agree}])
    );
    assert_eq!(inner["canStillApprove"], json!(["bob", "carol"]));
    let outer = proposal(&chain, DAVE, payment);
    assert_eq!(
        outer["steps"],
        json!([
            {"account": "llc", "have": 1, "needed": 2, "proposal": agree},
            {"account": "union", "have": 1, "needed": 3, "proposal": payment},
        ])
    );
    assert_eq!(outer["pointsAt"], json!(null));
    // (Alice is a member of the LLC, not of the union: she reads the
    // union's proposal as the LLC does, not as herself.)
    super::queries::denied(
        &super::queries::ask(
            &chain,
            Some(ALICE),
            &format!("proposal(id: {payment}) {{ id }}"),
        ),
        "only a member of the account",
    );

    // The LLC is not at 2 of 2: its send is refused, and the union's
    // payment has dave alone.
    refused(send(&chain, ALICE, agree), &not_approved(1, 2));
    assert_eq!(approvers_of(&chain, payment), vec![DAVE]);

    // Bob completes the LLC's agreement. Its send (bob's, as himself) IS
    // the LLC's approval at the union: one seat.
    assert!(Wrapper::push_from(&chain, BOB).approve(agree).get()?);
    assert_eq!(proposal(&chain, BOB, agree)["complete"], true);
    ok(send(&chain, BOB, agree));
    assert_eq!(approvers_of(&chain, payment), vec![DAVE, LLC]);
    let outer = proposal(&chain, DAVE, payment);
    assert_eq!(
        outer["steps"],
        json!([{"account": "union", "have": 2, "needed": 3, "proposal": payment}])
    );
    assert_eq!(
        outer["approved"],
        json!([{"member": "dave"}, {"member": "llc"}])
    );
    assert_eq!(outer["canStillApprove"], json!(["erin", "frank", "harbor"]));
    refused(send(&chain, DAVE, payment), &not_approved(2, 3));

    // (d) The LLC agrees a second time (alice and carol): its send is
    // refused by the union's proposal, and the seat is still one.
    let again = llc_agrees(&chain, payment);
    assert!(Wrapper::push_from(&chain, CAROL).approve(again).get()?);
    refused(send(&chain, CAROL, again), "already approved");
    assert_eq!(approvers_of(&chain, payment), vec![DAVE, LLC]);
    assert_eq!(proposal(&chain, DAVE, payment)["approvals"], 2);
    refused(send(&chain, DAVE, payment), &not_approved(2, 3));

    // The third seat: erin. Then the union's send, hers.
    assert!(Wrapper::push_from(&chain, ERIN).approve(payment).get()?);
    ok(send(&chain, ERIN, payment));
    assert_eq!(issuer_of(&chain, 651), Some(UNION));
    Ok(())
}

// FAULT: (b) a rejection or an expiry at the LLC rejects or closes the
// union's proposal; or the LLC cannot propose again afterwards.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_inner_rejection_or_expiry_leaves_the_outer_proposal_open(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    story(&chain);
    let payment = propose(&chain, DAVE, UNION, vec![mint(UNION, 661)]);

    // The managers say no.
    let agree = llc_agrees(&chain, payment);
    Wrapper::push_from(&chain, BOB)
        .reject(agree, "no".into())
        .get()?;
    Wrapper::push_from(&chain, CAROL)
        .reject(agree, "no".into())
        .get()?;
    assert_eq!(closed(&chain, LLC, agree).unwrap().outcome, REJECTED);
    let outer = stored(&chain, payment).unwrap();
    assert_eq!(approvers_of(&chain, payment), vec![DAVE]);
    assert!(outer.rejections.is_empty());

    // The managers let one run out.
    let late = Wrapper::push_from(&chain, ALICE)
        .propose(
            LLC,
            vec![Wrapper::pack_from(LLC).approve(payment)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )
        .get()?;
    assert!(Wrapper::push_from(&chain, BOB).approve(late).get()?);
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    refused(send(&chain, BOB, late), "proposal expired");
    assert_eq!(Wrapper::push_from(&chain, ASKER).sweep(10).get()?, 1);
    assert!(stored(&chain, payment).is_some());
    assert_eq!(approvers_of(&chain, payment), vec![DAVE]);

    // The LLC proposes again, and this time agrees.
    let third = llc_agrees(&chain, payment);
    assert!(Wrapper::push_from(&chain, CAROL).approve(third).get()?);
    ok(send(&chain, CAROL, third));
    assert_eq!(approvers_of(&chain, payment), vec![DAVE, LLC]);
    Ok(())
}

// WHAT THE SERVICE DOES when the outer proposal ends first (c): the
// inner proposals that point at it are NOT closed with it. They can no
// longer be sent (the send is refused in plain words and bills nobody),
// the queries show them pointing at a proposal that is no longer open,
// and they stay until they expire or their proposer withdraws them.
//
// FAULT: an inner proposal whose outer one ended is sent anyway (it
// would approve some other proposal, or leave a row behind), or is
// shown as still pointing at an open proposal.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_inner_proposal_whose_outer_one_ended_cannot_be_sent_and_says_so(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    story(&chain);
    // Withdrawn; sent; expired and swept.
    let withdrawn = propose(&chain, DAVE, UNION, vec![mint(UNION, 671)]);
    let sent = propose(&chain, DAVE, UNION, vec![mint(UNION, 672)]);
    let expired = Wrapper::push_from(&chain, DAVE)
        .propose(
            UNION,
            vec![mint(UNION, 673)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )
        .get()?;
    let inner: Vec<u64> = [withdrawn, sent, expired]
        .into_iter()
        .map(|outer| {
            let id = llc_agrees(&chain, outer);
            assert!(Wrapper::push_from(&chain, BOB).approve(id).get().unwrap());
            id
        })
        .collect();

    Wrapper::push_from(&chain, DAVE).withdraw(withdrawn).get()?;
    for who in [ERIN, FRANK] {
        Wrapper::push_from(&chain, who).approve(sent).get()?;
    }
    ok(send(&chain, FRANK, sent));
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));

    // Before the sweep the expired one is still a row: the LLC's
    // approval of it is refused because it expired.
    refused(send(&chain, BOB, inner[2]), "proposal expired");
    assert_eq!(Wrapper::push_from(&chain, ASKER).sweep(10).get()?, 1);

    for (outer, inner) in [withdrawn, sent, expired].into_iter().zip(&inner) {
        // Approved at the LLC, and unsendable: the union has no such
        // proposal.
        refused(send(&chain, BOB, *inner), "no such proposal");
        let kept = stored(&chain, *inner).expect("the inner proposal stays");
        assert_eq!(kept.approvals.len(), 2);
        let view = proposal(&chain, ALICE, *inner);
        assert_eq!(view["pointsAt"], outer);
        assert_eq!(view["pointsAtOpen"], false);
        assert_eq!(view["onBehalfOf"], json!([]));
        assert_eq!(view["complete"], true);
    }
    // Its proposer clears it away.
    Wrapper::push_from(&chain, ALICE).withdraw(inner[0]).get()?;
    assert_eq!(closed(&chain, LLC, inner[0]).unwrap().outcome, WITHDRAWN);
    Ok(())
}

// WHAT THE SERVICE DOES when the outer layer is ANOTHER auth service,
// of which it knows nothing, and the LLC's agreement is sent too late:
// the LLC's send runs its action, the other service refuses it, and the
// whole send aborts. The LLC's proposal is STILL APPROVED AND
// RETRYABLE until it expires: nothing of it was used up, nothing was
// half applied, and an aborted transaction bills nobody.
//
// FAULT: a send whose action another service refuses uses up the
// proposal or its approvals; or the queries claim to know the other
// service's side (a `pointsAt`, steps that are not this account's own).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_agreement_sent_too_late_to_another_auth_service_fails_and_can_be_sent_again(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    story(&chain);
    let other = t_definer::Wrapper::push_from(&chain, ASKER);
    let agreed = |chain: &Chain| {
        chain
            .open::<_, t_definer::tables::MatterTable>()
            .get_index_pk()
            .get(&7)
            .map(|matter| matter.agreed)
    };
    other.open(7).get()?;
    let agree = || t_definer::Wrapper::pack_from(LLC).agree(7);
    let id = propose(&chain, ALICE, LLC, vec![agree()]);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);

    // The page is told only what this service holds.
    let view = proposal(&chain, ALICE, id);
    assert_eq!(view["pointsAt"], json!(null));
    assert_eq!(view["pointsAtOpen"], false);
    assert_eq!(view["onBehalfOf"], json!([]));
    assert_eq!(view["sentAs"], "llc");
    assert_eq!(
        view["steps"],
        json!([{"account": "llc", "have": 2, "needed": 2, "proposal": id}])
    );

    // The other service closes its matter before the LLC's send.
    other.close(7).get()?;
    refused(send(&chain, BOB, id), "the matter is closed");
    let kept = stored(&chain, id).expect("still there");
    assert_eq!(kept.approvals.len(), 2);
    assert!(closed(&chain, LLC, id).is_none());
    assert_eq!(
        super::queries::working(&chain, LLC, &agree())["state"],
        "deciding"
    );
    // Again, and again refused: still nothing used up.
    refused(send(&chain, BOB, id), "the matter is closed");
    assert!(stored(&chain, id).is_some());

    // The matter is open again: the same approved proposal is sent.
    other.open(7).get()?;
    ok(send(&chain, BOB, id));
    assert_eq!(agreed(&chain), Some(vec![LLC]));
    assert_eq!(closed(&chain, LLC, id).unwrap().outcome, EXECUTED);
    assert_eq!(
        super::queries::working(&chain, LLC, &agree())["state"],
        "sent"
    );

    // One seat once is the other service's rule: a second agreement of
    // the LLC is refused there, and stays approved here.
    let second = propose(&chain, ALICE, LLC, vec![agree()]);
    assert!(Wrapper::push_from(&chain, CAROL).approve(second).get()?);
    refused(send(&chain, CAROL, second), "this seat has agreed already");
    assert_eq!(agreed(&chain), Some(vec![LLC]));
    assert!(stored(&chain, second).is_some());
    Ok(())
}
