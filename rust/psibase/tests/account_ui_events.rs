//! The UI events of `accounts`, `auth-delg` and `auth-sig`
//! (gofractally/psibase#2593): each event's number and the bytes of its
//! data. The C++ services emit the same records
//! (`services/system/AccountsUi.hpp`, `AuthDelegateUi.hpp`,
//! `AuthSigUi.hpp`), and their tests hold the same vectors
//! (`packages/system/Transact/test/AccountEvents-test.cpp`,
//! `AuthDelegate-test.cpp`, `AuthSig-events-test.cpp`): a number or a
//! field that changes on one side only fails on that side.

use psibase::services::accounts::AccountsUi;
use psibase::services::auth_delegate::AuthDelegateUi;
use psibase::services::auth_sig::{
    AccountState, AuthSigUi, Change, ChangeKind, PendingNote, RequestNote, Snapshot,
};
use psibase::{account, TimePointSec, UiEvents};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The event's bit, its data in hex, and that the data reads back as it.
fn seen<E: UiEvents + Clone + PartialEq + std::fmt::Debug>(event: E) -> (u8, String) {
    let bit = event.ui_event_bit();
    let data = event.clone().into_data();
    assert_eq!(E::decode(1 << bit, &data), Some(event));
    (bit, hex(&data))
}

#[test]
fn accounts_events_their_numbers_and_bytes() {
    let alice = account!("alice");
    let sig = account!("auth-sig");
    assert_eq!(AccountsUi::MASK, 0b111);
    assert_eq!(
        seen(AccountsUi::Created {
            account: alice,
            manager: sig
        }),
        (0, "1000b82a1b83aedf04001f46a47b44fd04".into())
    );
    assert_eq!(
        seen(AccountsUi::ManagerSet {
            account: alice,
            manager: sig
        }),
        (1, "1000b82a1b83aedf04001f46a47b44fd04".into())
    );
    assert_eq!(
        seen(AccountsUi::OwnerSet {
            account: alice,
            owner: Some(sig)
        }),
        (2, "0900b82a1b83aedf0409001f46a47b44fd04".into())
    );
    assert_eq!(
        seen(AccountsUi::OwnerSet {
            account: alice,
            owner: None
        }),
        (2, "0800b82a1b83aedf04".into())
    );
}

#[test]
fn auth_delg_events_their_numbers_and_bytes() {
    assert_eq!(AuthDelegateUi::MASK, 0b1);
    assert_eq!(
        seen(AuthDelegateUi::OwnerSet {
            account: account!("alice"),
            owner: account!("bob")
        }),
        (0, "1000b82a1b83aedf040029a41b0b345e05".into())
    );
}

#[test]
fn auth_sig_events_their_numbers_and_bytes() {
    assert_eq!(AuthSigUi::MASK, 0b1);
    // The number of each change, in the order the C++ enum has them
    let changes = [
        Change::Keys,
        Change::Active,
        Change::OwnerChangeRequested,
        Change::PartnerChangeRequested,
        Change::DelaysRequested,
        Change::Paused,
        Change::Frozen,
        Change::RecoveryProposed,
        Change::ChangeConfirmed,
        Change::ChangeRejected,
        Change::PauseEnded,
        Change::Unfrozen,
        Change::RecoveryRejected,
    ];
    for (number, what) in changes.into_iter().enumerate() {
        assert_eq!(
            seen(AuthSigUi::Changed {
                account: account!("alice"),
                what,
                now: None
            }),
            (0, format!("0900b82a1b83aedf04{number:02x}"))
        );
    }
    // A number that is no change is not an event
    let mut data = AuthSigUi::Changed {
        account: account!("alice"),
        what: Change::RecoveryRejected,
        now: None,
    }
    .into_data();
    *data.last_mut().unwrap() += 1;
    assert_eq!(AuthSigUi::decode(1, &data), None);
}

/// The record an event carries, without keys: a pause with a change of
/// partner pending, as `requestPartnerChange` tells it.
fn partner_change_requested() -> Snapshot {
    Snapshot {
        time: TimePointSec::from_ticks(1000),
        state: AccountState::Paused,
        pauseSeconds: 86400,
        freezeSeconds: 604800,
        partner: Some(account!("bob")),
        stateSince: Some(TimePointSec::from_ticks(1000)),
        stateUntil: Some(TimePointSec::from_ticks(87400)),
        pending: Some(PendingNote {
            kind: ChangeKind::Partner,
            requested: TimePointSec::from_ticks(1000),
            partner: Some(account!("carol")),
            pauseSeconds: None,
            freezeSeconds: None,
        }),
        request: None,
    }
}

#[test]
fn auth_sig_events_carry_the_record_without_its_keys() {
    let changed = |what: Change, now: Snapshot| {
        seen(AuthSigUi::Changed {
            account: account!("alice"),
            what,
            now: Some(now),
        })
        .1
    };
    // A new account with no partner: the smallest
    let smallest = changed(
        Change::Keys,
        Snapshot {
            time: TimePointSec::from_ticks(1000),
            state: AccountState::Normal,
            pauseSeconds: 86400,
            freezeSeconds: 604800,
            partner: None,
            stateSince: None,
            stateUntil: None,
            pending: None,
            request: None,
        },
    );
    assert_eq!(
        smallest,
        "0a00b82a1b83aedf04000a11e8030000000000000080510100803a0900"
    );
    let requested = changed(Change::PartnerChangeRequested, partner_change_requested());
    assert_eq!(requested, "0a00b82a1b83aedf04030a15e8030000000000000180510100803a0900151d252d0029a41b0b345e05e80300000000000068550100000000000a01e8030000000000000a0023359cc3b7a805");
    // Every member there (no action makes this one): the largest
    let mut all = partner_change_requested();
    all.state = AccountState::Frozen;
    all.pending = Some(PendingNote {
        kind: ChangeKind::Delays,
        requested: TimePointSec::from_ticks(1000),
        partner: Some(account!("carol")),
        pauseSeconds: Some(7200),
        freezeSeconds: Some(172800),
    });
    all.request = Some(RequestNote {
        id: 7,
        time: TimePointSec::from_ticks(2000),
    });
    let largest = changed(Change::RecoveryProposed, all);
    assert_eq!(largest, "0a00b82a1b83aedf04070a16e8030000000000000280510100803a0900161e262e4b0029a41b0b345e05e80300000000000068550100000000000c02e8030000000000000c14180023359cc3b7a805201c000000a302000c07000000d007000000000000");
    // Bytes: 2 hex digits each. Far under the 2048 a UI event carries.
    assert_eq!(
        (smallest.len() / 2, requested.len() / 2, largest.len() / 2),
        (29, 76, 100)
    );
}
