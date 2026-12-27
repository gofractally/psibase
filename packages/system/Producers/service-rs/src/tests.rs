//! The service on a tester chain (`cargo-psibase test`, started in this
//! folder): what the producers decide, who may, and what is said of it.
#![allow(non_snake_case)]

use psibase::services::accounts::{self, NewAccountMode};
use psibase::services::{auth_delegate, transact};
use psibase::*;

/// The service's own account.
const PRODUCERS: AccountNumber = account!("producers");
/// The joint account of the producers in force.
const STRONG: AccountNumber = account!("producers+3");
const TRANSACT: AccountNumber = account!("transact");
const ROOT: AccountNumber = account!("root");
const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
const AUTH_NONE: AccountNumber = account!("auth-none");
const NOT_AUTHORIZED: &str = "runAs: caller is not authorized";

/// Transact's record of the snapshots: its table 6, one record.
#[derive(Debug, psio::PsszPack, psio::PsszUnpack)]
struct SnapshotInfo {
    lastSnapshot: BlockTime,
    snapshotInterval: Seconds,
}

/// The snapshot interval Transact holds, in seconds (0: no snapshots,
/// which is what a boot leaves); `None`: no record.
fn snapshot_interval(chain: &Chain) -> Option<i64> {
    chain
        .kv_get::<SnapshotInfo, _>(DbId::Service, &(TRANSACT, 6u16, 0u8))
        .unwrap()
        .map(|row| row.snapshotInterval.ticks())
}

fn auth_service_of(chain: &Chain, account: AccountNumber) -> AccountNumber {
    accounts::Wrapper::push(chain)
        .getAccount(account)
        .get()
        .unwrap()
        .unwrap_or_else(|| panic!("{account} is not an account"))
        .authService
}

fn owner_of(chain: &Chain, account: AccountNumber) -> Option<AccountNumber> {
    auth_delegate::Wrapper::push(chain)
        .getOwner(account)
        .get()
        .unwrap()
}

/// `transact::setSnapTime(seconds)` as Transact itself, asked for by the
/// joint account of the producers.
fn as_the_joint_account(seconds: u32) -> Action {
    transact::Wrapper::pack_from(STRONG).runAs(
        transact::Wrapper::pack_from(TRANSACT).setSnapTime(seconds),
        vec![],
    )
}

/// THE ROUTE BY WHICH THE PRODUCERS CHANGE WHAT `root` OWNS
/// (gofractally/psibase#2484): this service's account asks Transact to
/// run, as the joint account `producers+3`, a second `runAs` that runs
/// Transact's own `setSnapTime` as `transact`. The first is not asked
/// about (this service is the joint account's base and its auth service);
/// the second holds because the joint account stands behind `transact`
/// through `root`. The outer action is sent here as `producers`, which is
/// the sender Transact sees when the service itself makes the call.
///
/// It can fail three ways, and each is held: one `runAs` alone is
/// refused (this service's account does not stand behind `transact`);
/// with `transact` owned by an account nobody stands behind the same two
/// are refused; and the interval is read before and after.
#[psibase::test_case(packages("Producers"))]
fn producers_reach_a_root_owned_account_by_two_run_as(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // What the route rests on, as the chain's boot left it.
    assert_eq!(auth_service_of(&chain, TRANSACT), AUTH_DELEGATE);
    assert_eq!(owner_of(&chain, TRANSACT), Some(ROOT));
    assert_eq!(auth_service_of(&chain, ROOT), AUTH_DELEGATE);
    assert_eq!(owner_of(&chain, ROOT), Some(STRONG));
    assert_eq!(auth_service_of(&chain, STRONG), PRODUCERS);
    assert_eq!(snapshot_interval(&chain), Some(0));

    // One `runAs`, as `transact` at once: this service's account is not
    // behind `transact`. (So authority is checked on this chain, and the
    // two below are not passing unasked.)
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(
            transact::Wrapper::pack_from(TRANSACT).setSnapTime(3_600),
            vec![],
        )
        .match_error(NOT_AUTHORIZED)?;
    assert_eq!(snapshot_interval(&chain), Some(0));

    // The two, one inside the other.
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(as_the_joint_account(3_600), vec![])
        .get()?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));

    // `transact` leaves `root`: its owner is an account nobody stands
    // behind. The same two are refused by Transact, and nothing changes.
    let nobody = account!("nobodys");
    accounts::Wrapper::push(&chain)
        .newAccount(nobody, AUTH_NONE, NewAccountMode::RequireNew)
        .get()?;
    auth_delegate::Wrapper::push_from(&chain, TRANSACT)
        .setOwner(nobody)
        .get()?;
    assert_eq!(owner_of(&chain, TRANSACT), Some(nobody));
    transact::Wrapper::push_from(&chain, PRODUCERS)
        .runAs(as_the_joint_account(7_200), vec![])
        .match_error(NOT_AUTHORIZED)?;
    assert_eq!(snapshot_interval(&chain), Some(3_600));
    Ok(())
}
