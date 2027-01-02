//! Who pays: EACH TRANSACTION IS ITS SENDER'S, by the ordinary rule, and
//! the payer `transact` names to the service that bills is that sender. A
//! member's proposal and approval are the member's; THE SEND IS THE
//! ACCOUNT'S FIRST (its own unsigned transaction), and a member's who may
//! propose or approve where that member sends it (a transaction of the
//! member's own).
//!
//! What this service decides is whose transaction the send may be. Whom a
//! transaction is billed to is then `transact`'s word to the service that
//! bills. The base has no billing service: the cases here have `transact`
//! name a stand-in that bills nothing, and read from each transaction's
//! trace the payer `transact` named to it. What a billing service does
//! with that word (fuel taken; a send refused for want of fuel, and then
//! carried by a member) is not held here
//! (tools/basesdk/untested-in-the-base.txt).

use super::*;
use psibase::services::billing::TransactionStart;
use psibase::tester::PRODUCER_ACCOUNT;

const BILLER: AccountNumber = account!("biller");

/// A billing service that answers every call and calls no service, as its
/// bytes. Mirrored: the stand-in `storesInItsEnd` of
/// packages/system/Transact/test/Transact-test.cpp, byte for byte (its text
/// is beside the bytes there): 212 bytes, sha256
/// ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561.
const BILLING_STAND_IN: [u8; 212] = [
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60, 0x06, 0x7f, 0x7f, 0x7f,
    0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60,
    0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
    0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52, 0x65,
    0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03, 0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01,
    0x07, 0x23, 0x03, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
    0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x06, 0x63, 0x61, 0x6c,
    0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00,
    0x20, 0x02, 0x42, 0x80, 0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
    0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a,
    0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b, 0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40,
    0x41, 0x20, 0x41, 0x01, 0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
    0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72, 0x65, 0x64, 0x00, 0x41,
    0x20, 0x0b, 0x01, 0x01,
];
// The bytes name two methods by their numbers.
const _: () = {
    assert!(psibase::method_raw!("endTransaction") == 751193765800050688);
    assert!(psibase::method_raw!("canPushTransaction") == 326819000312659968);
};

/// `transact` is told that the account holding the stand-in bills, by a
/// transaction the producer stages as `transact`.
fn a_stand_in_bills(chain: &Chain) {
    chain.deploy_service(BILLER, &BILLING_STAND_IN).unwrap();
    chain
        .propose::<transact::Wrapper>(PRODUCER_ACCOUNT, transact::SERVICE)
        .setBillingService(BILLER)
        .get()
        .unwrap();
    assert_eq!(
        transact::Wrapper::push(chain)
            .getBillingService()
            .get()
            .unwrap(),
        BILLER,
        "`transact` was told who bills"
    );
}

/// The payer `transact` named to the service that bills at the start of a
/// transaction, read from the transaction's trace: the one call of
/// `startTransaction` in it.
#[track_caller]
fn payer(trace: &TransactionTrace) -> AccountNumber {
    fn walk(action: &ActionTrace, found: &mut Vec<AccountNumber>) {
        if action.action.service == BILLER
            && action.action.method == MethodNumber::from("startTransaction")
        {
            assert_eq!(action.action.sender, transact::SERVICE);
            let (start,) = psio::from_pssz::<(TransactionStart,)>(&action.action.rawData).unwrap();
            found.push(start.payer);
        }
        for inner in &action.inner_traces {
            if let InnerTraceEnum::ActionTrace(below) = &inner.inner {
                walk(below, found);
            }
        }
    }
    let mut found = Vec::new();
    for action in &trace.action_traces {
        walk(action, &mut found);
    }
    assert_eq!(found.len(), 1, "the starts told in one transaction");
    found[0]
}

// FAULT: the send is the transaction of whoever brought the last approval
// (the actions run in the approver's transaction), so that person is
// named as its payer; or a member's proposal or approval is the account's.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx",
    "Tokens"
))]
fn each_is_named_payer_of_its_own_transaction_and_the_account_of_its_send(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    a_stand_in_bills(&chain);

    // Alice proposes: the transaction is alice's.
    let proposed = Wrapper::push_from(&chain, ALICE).propose(
        BOARD,
        vec![mint(BOARD, 941)],
        "because".into(),
        None,
    );
    assert_eq!(payer(&proposed.trace), ALICE, "alice's proposal");
    let id = proposed.get()?;

    // Bob approves: the transaction is bob's.
    let approved = Wrapper::push_from(&chain, BOB).approve(id);
    assert_eq!(payer(&approved.trace), BOB, "bob's approval");
    assert!(approved.get()?);

    // The send is the board's own transaction, whoever approved last: the
    // board is named, and the action ran as the board.
    let trace = send(&chain, BOARD, id);
    assert_eq!(payer(&trace), BOARD, "the board's own send");
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 941), Some(BOARD));
    Ok(())
}

// FAULT: a member's send is named as the account's transaction, or as
// that of a member whose transaction does not carry it; or the try of
// somebody who is no member is the account's or a member's.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "StagedTx",
    "Tokens"
))]
fn a_member_who_sends_is_named_payer_of_that_send_and_nobody_else_is(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    a_stand_in_bills(&chain);
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 951)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);

    // Somebody who is no member: refused, and the try is that account's
    // own transaction, not the board's and not a member's.
    let trace = send(&chain, ASKER, id);
    assert_eq!(payer(&trace), ASKER, "the try of somebody who is no member");
    refused(trace, NOT_SENDER);
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // A MEMBER SENDS: carol, who approved nothing, in a transaction of her
    // own. The board's action ran, as the board; the transaction is
    // carol's: not the board's, not alice's or bob's.
    let trace = send(&chain, CAROL, id);
    assert_eq!(payer(&trace), CAROL, "carol's send");
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    assert_eq!(issuer_of(&chain, 951), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, id).unwrap().by, CAROL);
    Ok(())
}
