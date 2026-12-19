//! Who pays, with billing on (the resource service enabled as its own
//! tests enable it). EACH TRANSACTION IS BILLED TO WHOEVER SENT IT, by
//! the ordinary rule: a member's proposal and approval are the member's;
//! THE SEND IS THE ACCOUNT'S FIRST (its own unsigned transaction), and
//! where the account has no fuel for it, a member's who may propose or
//! approve (a transaction of the member's own).
//!
//! (What a transaction costs is not the same from run to run here: the
//! tests say who paid and who did not, not how much. That an account
//! whose transaction it is not pays nothing is the platform's rule,
//! which this service cannot change; what this service decides is whose
//! transaction the send may be.)

use super::*;
use psibase::services::token_types::{Precision, Quantity, TID};
use psibase::services::tokens::{self, Address, STATE_ACCEPT};
use psibase::services::virtual_server::fuel_address;
use psibase::tester::PRODUCER_ACCOUNT;

type Tokens = tokens::Wrapper;
type Billing = virtual_server::Wrapper;

const ISSUER: AccountNumber = account!("issuer");
const FEES: AccountNumber = account!("fees");
/// The fuel bought for each account, in the token's smallest unit.
const BOUGHT: u64 = 1000_0000;

fn pay(chain: &Chain, token: TID, from: AccountNumber, to: Address, amount: u64) {
    Tokens::push_from(chain, from)
        .transfer(
            token,
            Address::own(from),
            to,
            amount.into(),
            "".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()
        .unwrap();
}

fn buy_fuel(chain: &Chain, token: TID, buyer: AccountNumber, user: AccountNumber, amount: u64) {
    pay(chain, token, buyer, fuel_address(user, None), amount);
}

/// The account's fuel, as the resource service holds it.
fn fuel_of(chain: &Chain, account: AccountNumber) -> u64 {
    chain
        .open::<_, virtual_server::tables::tables::DiskAccountTable>()
        .get_index_pk()
        .get(&account)
        .map_or(0, |row| row.fuel)
}

/// A billing token, and billing on; fuel for alice, bob and carol.
fn billing_on(chain: &Chain) -> TID {
    for name in [ISSUER, FEES] {
        chain.new_account(name).unwrap();
    }
    let supply: u64 = 21_000_000_000_0000;
    let token = Tokens::push_from(chain, ISSUER)
        .create(Precision::new(4).unwrap(), Quantity::from(supply))
        .get()
        .unwrap();
    Tokens::push_from(chain, ISSUER)
        .mint(token, Quantity::from(supply), "".into())
        .get()
        .unwrap();
    for setting in [
        tokens::TokenSettings::UNRECALLABLE,
        tokens::TokenSettings::UNFREEZABLE,
        tokens::TokenSettings::UNCANCELLABLE,
    ] {
        Tokens::push_from(chain, ISSUER)
            .setTokenConf(token, setting)
            .get()
            .unwrap();
    }
    for account in [FEES, PRODUCER_ACCOUNT] {
        Tokens::push_from(chain, account)
            .accept(token)
            .get()
            .unwrap();
        Tokens::push_from(chain, account)
            .setState(token, STATE_ACCEPT)
            .get()
            .unwrap();
    }
    chain.finish_block();

    Billing::push(chain).init().get().unwrap();
    let session = chain.login(PRODUCER_ACCOUNT, Billing::SERVICE).unwrap();
    chain.finish_block();
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .init_billing(FEES, token)
        .get()
        .unwrap();
    let reply: serde_json::Value = chain
        .graphql_auth(
            Billing::SERVICE,
            &format!(
                r#"query {{ userResources(account: "{PRODUCER_ACCOUNT}") {{ bufferCapacityUnits }} }}"#
            ),
            &session,
        )
        .unwrap();
    let buffer: u64 = reply["data"]["userResources"]["bufferCapacityUnits"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    pay(
        chain,
        token,
        ISSUER,
        Address::own(PRODUCER_ACCOUNT),
        buffer + 50_000_0000,
    );
    buy_fuel(chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, buffer);
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .enable_billing()
        .get()
        .unwrap();
    buy_fuel(chain, token, PRODUCER_ACCOUNT, ISSUER, 1000_0000);
    for account in [ALICE, BOB, CAROL, ASKER] {
        buy_fuel(chain, token, ISSUER, account, BOUGHT);
        // What is bought waits in escrow and becomes the account's fuel
        // when a transaction of its own needs it: one here, so that from
        // now on its fuel only goes down by what it is billed.
        Wrapper::push_from(chain, account).sweep(0).get().unwrap();
        let fuel = fuel_of(chain, account);
        assert!(fuel > 0 && fuel < BOUGHT, "{account}: {fuel}");
    }
    token
}

// FAULT: the send is billed to whoever brought the last approval (the
// actions run in the approver's transaction), or to nobody; or a
// member's proposal or approval is billed to the account.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "VirtualServer",
    "StagedTx",
    "Tokens"
))]
fn each_pays_for_its_own_transaction_and_the_account_for_the_send(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let token = billing_on(&chain);
    let fuel = |who: AccountNumber| fuel_of(&chain, who);
    assert_eq!(fuel(BOARD), 0);

    // Alice proposes: alice pays, nobody else.
    let before = (fuel(ALICE), fuel(BOB), fuel(BOARD));
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 941)]);
    assert!(fuel(ALICE) < before.0, "alice paid for her proposal");
    assert_eq!((fuel(BOB), fuel(BOARD)), (before.1, before.2));

    // Bob approves: bob pays, nobody else.
    let before = (fuel(ALICE), fuel(BOB), fuel(BOARD));
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    assert!(fuel(BOB) < before.1, "bob paid for his approval");
    assert_eq!((fuel(ALICE), fuel(BOARD)), (before.0, before.2));

    // The send is the board's, and the board has no fuel: it does not
    // run, on anybody's fuel. The proposal stays approved.
    let before = (fuel(ALICE), fuel(BOB), fuel(CAROL), fuel(ASKER));
    let trace = send(&chain, BOARD, id);
    assert!(trace.error.is_some(), "a send the account cannot pay for");
    assert_eq!(
        (fuel(ALICE), fuel(BOB), fuel(CAROL), fuel(ASKER)),
        before,
        "nobody paid for the send that did not run"
    );
    assert_eq!(issuer_of(&chain, 941), None);
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // With fuel of its own the same send runs, billed to the board and
    // to nobody else.
    // (Bought, it waits in escrow: the board's fuel is still nothing.
    // The send is the board's first transaction: it takes the escrow,
    // and what is left afterwards is less than was bought.)
    buy_fuel(&chain, token, ISSUER, BOARD, BOUGHT);
    assert_eq!(fuel(BOARD), 0);
    let before = (fuel(ALICE), fuel(BOB), fuel(CAROL), fuel(ASKER));
    ok(send(&chain, BOARD, id));
    // (read before anything else is pushed: the asker pays for its asking)
    let after = (fuel(ALICE), fuel(BOB), fuel(CAROL), fuel(ASKER));
    assert_eq!(issuer_of(&chain, 941), Some(BOARD));
    let left = fuel(BOARD);
    assert!(
        left > 0 && left < BOUGHT,
        "the board paid for its send: {left} of {BOUGHT} left"
    );
    assert_eq!(after, before, "nobody else paid for the send");

    // A send that aborts in its action bills nobody.
    ok(push(&chain, vec![mint(ALICE, 942)], &[]));
    let failing = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 942)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(failing).get()?);
    let before = (fuel(ALICE), fuel(BOB), fuel(BOARD));
    assert!(send(&chain, BOARD, failing).error.is_some());
    assert_eq!((fuel(ALICE), fuel(BOB), fuel(BOARD)), before);
    Ok(())
}

/// The fuel of alice, bob, carol, the asker and the board.
fn fuels(chain: &Chain) -> [u64; 5] {
    [ALICE, BOB, CAROL, ASKER, BOARD].map(|who| fuel_of(chain, who))
}

/// What the resource service refuses a transaction with when the account
/// that is billed for it has no fuel. (auth-multi's plugin tells "out of
/// fuel" from every other refusal by these words: plugin/src/logic.rs.)
fn out_of_fuel(account: AccountNumber) -> String {
    format!("{account} has insufficient resource balance")
}

// FAULT: the account's own send is no longer taken (an account with fuel
// never pays for what it does), or is billed to a person; or where the
// account has no fuel its send goes through on somebody else's, or uses
// up the proposal or its approvals; or a member's send is then refused
// (an account with no fuel never acts), or is billed to the account or
// to a member whose transaction does not carry it; or somebody who is no
// member may pay for it; or what one of the two sent, the other sends
// again.
#[psibase::test_case(packages(
    "MultiAuth",
    "TestDefiner",
    "AuthSig",
    "AuthDelegate",
    "Nft",
    "VirtualServer",
    "StagedTx",
    "Tokens"
))]
fn the_account_pays_for_its_send_and_where_it_has_no_fuel_a_member_who_sends_it_pays(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let token = billing_on(&chain);
    assert_eq!(fuel_of(&chain, BOARD), 0);
    let ready = |nft: u32| -> Result<u64, psibase::Error> {
        let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, nft)]);
        assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
        Ok(id)
    };

    // THE ACCOUNT FIRST, AND IT HAS NO FUEL: its own send is refused for
    // want of resources, in the resource service's words. Nobody paid,
    // nothing ran, and the proposal is as ready as it was.
    let id = ready(951)?;
    let before = fuels(&chain);
    refused(send(&chain, BOARD, id), &out_of_fuel(BOARD));
    assert_eq!(fuels(&chain), before);
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);
    assert!(closed(&chain, BOARD, id).is_none());

    // Somebody who is no member pays for nothing: refused, and neither
    // the account nor a member paid for the try.
    let before = fuels(&chain);
    refused(send(&chain, ASKER, id), NOT_SENDER);
    let after = fuels(&chain);
    // (alice, bob, carol, the board: not the asker, whose own refused
    // transaction is its own affair)
    for i in [0, 1, 2, 4] {
        assert_eq!(after[i], before[i]);
    }
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // A MEMBER PAYS INSTEAD: carol, who approved nothing, sends it in a
    // transaction of her own. The board's action ran, as the board;
    // carol paid and nobody else did: not the board, not alice or bob.
    let before = fuels(&chain);
    let trace = send(&chain, CAROL, id);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    let after = fuels(&chain);
    assert!(after[2] < before[2], "carol paid: {before:?} -> {after:?}");
    for i in [0, 1, 3, 4] {
        assert_eq!(after[i], before[i], "nobody else paid");
    }
    // (read after the fuel: the asker pays for its asking)
    assert_eq!(issuer_of(&chain, 951), Some(BOARD));
    assert_eq!(closed(&chain, BOARD, id).unwrap().by, CAROL);
    assert_eq!(fuel_of(&chain, BOARD), 0);
    // Once: what the member sent, the account does not send again (with
    // fuel or without: it is let in no more), nor another member.
    refused(send(&chain, BOARD, id), &no_authority(BOARD));
    refused(send(&chain, BOB, id), "no such proposal");

    // THE ACCOUNT HAS FUEL (bought for it: it waits in escrow until a
    // transaction of the account's needs it): its own send is taken,
    // the account is billed, and no person is.
    let id = ready(952)?;
    buy_fuel(&chain, token, ISSUER, BOARD, BOUGHT);
    assert_eq!(fuel_of(&chain, BOARD), 0);
    let before = fuels(&chain);
    let trace = send(&chain, BOARD, id);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![BOARD]);
    ok(trace);
    let after = fuels(&chain);
    assert!(
        after[4] > 0 && after[4] < BOUGHT,
        "the board paid for its send: {} of {BOUGHT} left",
        after[4]
    );
    assert_eq!(after[..4], before[..4], "no person paid for the send");
    assert_eq!(issuer_of(&chain, 952), Some(BOARD));
    // (The account's own send names nobody, as it always has; the member
    // who paid above is named.)
    let nobody = AccountNumber::new(0);
    assert_eq!(closed(&chain, BOARD, id).unwrap().by, nobody);
    // Once: what the account sent, no member sends again, and the
    // account's fuel is not touched by the try.
    let left = fuel_of(&chain, BOARD);
    for who in [CAROL, BOB] {
        refused(send(&chain, who, id), "no such proposal");
    }
    assert_eq!(fuel_of(&chain, BOARD), left);
    assert_eq!(closed(&chain, BOARD, id).unwrap().by, nobody);
    Ok(())
}
