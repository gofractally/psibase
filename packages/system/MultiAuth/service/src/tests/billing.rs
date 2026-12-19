//! Who pays, with billing on (the resource service enabled as its own
//! tests enable it). EACH TRANSACTION IS BILLED TO WHOEVER SENT IT, by
//! the ordinary rule: a member's proposal and approval are the member's,
//! and so is the send, which is an action of the sender's own
//! transaction. THE ACCOUNT NEEDS NO FUEL for what its members send: a
//! new shared account has none.
//!
//! (What a transaction costs is not the same from run to run here: the
//! tests say who paid and who did not, not how much. That an account
//! whose transaction it is not pays nothing is the platform's rule,
//! which this service cannot change; what this service decides is whose
//! transaction the send is.)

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

const ALL_THREE: AccountNumber = account!("allthree");

/// The fuel of alice, bob, carol, the asker, the board and all-three.
fn fuels(chain: &Chain) -> [u64; 6] {
    [ALICE, BOB, CAROL, ASKER, BOARD, ALL_THREE].map(|who| fuel_of(chain, who))
}

/// Exactly `payer`, of those six, has less fuel than `before`; the
/// others have what they had.
#[track_caller]
fn only_paid(chain: &Chain, before: [u64; 6], payer: AccountNumber) {
    let after = fuels(chain);
    for (i, who) in [ALICE, BOB, CAROL, ASKER, BOARD, ALL_THREE]
        .into_iter()
        .enumerate()
    {
        if who == payer {
            assert!(after[i] < before[i], "{who} paid: {before:?} -> {after:?}");
        } else {
            assert_eq!(after[i], before[i], "{who} did not pay");
        }
    }
}

// FAULT: the send is the account's own transaction (a shared account
// with no fuel never sends what its members approved); or the send is
// billed to the account, or to a member whose transaction does not carry
// it; or an approval sends by itself.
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
fn the_member_whose_transaction_carries_the_send_pays_and_the_account_needs_no_fuel(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    role(&chain, ALL_THREE, &[ALICE, BOB, CAROL], 3);
    billing_on(&chain);
    // The two shared accounts have no fuel, and are given none.
    assert_eq!((fuel_of(&chain, BOARD), fuel_of(&chain, ALL_THREE)), (0, 0));

    // Alice proposes at the account that needs all three: alice pays.
    let before = fuels(&chain);
    let id = propose(&chain, ALICE, ALL_THREE, vec![mint(ALL_THREE, 941)]);
    only_paid(&chain, before, ALICE);

    // Bob approves: two of three. His approval does not complete it:
    // it costs him an approval, nothing is sent, and his sending it too
    // is refused.
    let before = fuels(&chain);
    assert!(!Wrapper::push_from(&chain, BOB).approve(id).get()?);
    only_paid(&chain, before, BOB);
    refused(send(&chain, BOB, id), &not_approved(2, 3));
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // Carol's approval completes it: her one transaction carries the
    // approval and the send. The account's action ran, as the account;
    // carol paid, and nobody else: not the account, not alice or bob.
    let before = fuels(&chain);
    let trace = push(&chain, approve_and_send(CAROL, id), &[]);
    assert_eq!(called(&trace, nft::SERVICE, "mint"), vec![ALL_THREE]);
    ok(trace);
    only_paid(&chain, before, CAROL);
    // (read after the fuel: the asker pays for its asking)
    assert_eq!(issuer_of(&chain, 941), Some(ALL_THREE));
    assert_eq!(closed(&chain, ALL_THREE, id).unwrap().by, CAROL);
    assert_eq!(fuel_of(&chain, ALL_THREE), 0);

    // An approval that completes a proposal and is sent alone sends
    // nothing: bob pays for his approval. Whoever then sends it pays for
    // the send: carol, who approved nothing here.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 942)]);
    let before = fuels(&chain);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    only_paid(&chain, before, BOB);
    assert!(stored(&chain, id).is_some());
    let before = fuels(&chain);
    ok(send(&chain, CAROL, id));
    only_paid(&chain, before, CAROL);
    assert_eq!(issuer_of(&chain, 942), Some(BOARD));

    // Somebody who is no member sends nothing, whatever they would pay:
    // refused, and neither the account nor a member paid for the try.
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 943)]);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    let before = fuels(&chain);
    refused(send(&chain, ASKER, id), NOT_SENDER);
    let after = fuels(&chain);
    // (alice, bob, carol, the board, all-three: not the asker, whose own
    // refused transaction is its own affair)
    for i in [0, 1, 2, 4, 5] {
        assert_eq!(after[i], before[i]);
    }
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);
    assert_eq!(issuer_of(&chain, 943), None);
    assert_eq!(fuel_of(&chain, BOARD), 0);
    Ok(())
}

// FAULT: the approval sent with a send that fails is kept though its
// transaction was refused, or can no longer be given alone; a send that
// fails uses up the proposal or its approvals; a proposal is sent twice.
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
fn a_send_that_fails_takes_its_transaction_with_it_and_the_approval_alone_still_lands(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    billing_on(&chain);
    let other = t_definer::Wrapper::push_from(&chain, ASKER);
    let agreed = |chain: &Chain| {
        chain
            .open::<_, t_definer::tables::MatterTable>()
            .get_index_pk()
            .get(&7)
            .map(|matter| matter.agreed)
    };
    let approvers = |id: u64| -> Vec<AccountNumber> {
        stored(&chain, id)
            .unwrap()
            .approvals
            .iter()
            .map(|a| a.member)
            .collect()
    };
    // The board would mint and then agree to a matter of another
    // service, which that service has closed.
    other.open(7).get()?;
    other.close(7).get()?;
    let id = propose(
        &chain,
        ALICE,
        BOARD,
        vec![
            mint(BOARD, 951),
            t_definer::Wrapper::pack_from(BOARD).agree(7),
        ],
    );

    // Bob's approval would complete it: his transaction carries the
    // approval and the send. The second action of the proposal aborts,
    // so the send does, so the transaction does: nothing of it is
    // recorded, his approval neither, and the board paid nothing.
    refused(
        push(&chain, approve_and_send(BOB, id), &[]),
        "the matter is closed",
    );
    assert_eq!(approvers(id), vec![ALICE]);
    assert!(closed(&chain, BOARD, id).is_none());
    assert_eq!(issuer_of(&chain, 951), None);
    assert_eq!(fuel_of(&chain, BOARD), 0);

    // His approval alone lands: approved, and waiting.
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    assert_eq!(approvers(id), vec![ALICE, BOB]);
    // The send alone fails as before, and uses nothing up.
    refused(send(&chain, BOB, id), "the matter is closed");
    assert_eq!(approvers(id), vec![ALICE, BOB]);
    assert!(closed(&chain, BOARD, id).is_none());
    assert_eq!(issuer_of(&chain, 951), None);

    // Later the matter is open: the same approved proposal is sent, by
    // carol, who pays for it. Both actions ran, as the board.
    other.open(7).get()?;
    let before = fuels(&chain);
    ok(send(&chain, CAROL, id));
    only_paid(&chain, before, CAROL);
    assert_eq!(issuer_of(&chain, 951), Some(BOARD));
    assert_eq!(agreed(&chain), Some(vec![BOARD]));
    assert_eq!(
        {
            let ended = closed(&chain, BOARD, id).unwrap();
            (ended.outcome, ended.by)
        },
        (EXECUTED, CAROL)
    );
    // Once.
    for who in [CAROL, BOB] {
        refused(send(&chain, who, id), "no such proposal");
    }

    // An approved proposal that runs out of time is not sent.
    let late = Wrapper::push_from(&chain, ALICE)
        .propose(
            BOARD,
            vec![mint(BOARD, 952)],
            "soon".into(),
            Some(MIN_LIFETIME),
        )
        .get()?;
    assert!(Wrapper::push_from(&chain, BOB).approve(late).get()?);
    chain.start_block_after(MicroSeconds::from_ticks(
        (MIN_LIFETIME as i64 + 5) * 1_000_000,
    ));
    refused(send(&chain, BOB, late), "proposal expired");
    assert_eq!(issuer_of(&chain, 952), None);
    Ok(())
}

// FAULT: a transaction of the account that carries no key is still
// taken when it is the send of an approved proposal: with fuel of its
// own the account would send, and be billed, on anybody's push.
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
fn the_account_sends_nothing_itself_with_no_key_whatever_fuel_it_has(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let token = billing_on(&chain);
    let the_accounts = |id: u64| {
        push(
            &chain,
            vec![Wrapper::pack_from(BOARD).sendPreApproved(id)],
            &[],
        )
    };
    let id = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 961)]);

    // With no fuel: not approved, then approved. Refused both times,
    // and nobody paid.
    let before = fuels(&chain);
    refused(the_accounts(id), &no_authority(BOARD));
    assert_eq!(fuels(&chain), before);
    assert!(Wrapper::push_from(&chain, BOB).approve(id).get()?);
    let before = fuels(&chain);
    refused(the_accounts(id), &no_authority(BOARD));
    assert_eq!(fuels(&chain), before);

    // With fuel of its own (bought for it: it waits in escrow until a
    // transaction of the account's needs it): refused for what it is, a
    // transaction of the account that its members did not sign. Its
    // fuel is not touched.
    buy_fuel(&chain, token, ISSUER, BOARD, BOUGHT);
    let before = fuels(&chain);
    refused(the_accounts(id), &no_authority(BOARD));
    let short = propose(&chain, ALICE, BOARD, vec![mint(BOARD, 962)]);
    let before_short = fuels(&chain);
    refused(the_accounts(short), &no_authority(BOARD));
    assert_eq!(fuels(&chain), before_short);
    assert_eq!(fuel_of(&chain, BOARD), before[4]);
    assert_eq!(issuer_of(&chain, 961), None);
    assert_eq!(stored(&chain, id).unwrap().approvals.len(), 2);

    // A member sends it, and the member pays: the account's fuel stays
    // where it was.
    let before = fuels(&chain);
    ok(send(&chain, BOB, id));
    only_paid(&chain, before, BOB);
    assert_eq!(issuer_of(&chain, 961), Some(BOARD));
    Ok(())
}
