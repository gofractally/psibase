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
use psibase::services::auth_sig::{AuthSigUi, Change};
use psibase::{account, UiEvents};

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
                what
            }),
            (0, format!("0900b82a1b83aedf04{number:02x}"))
        );
    }
    // A number that is no change is not an event
    let mut data = AuthSigUi::Changed {
        account: account!("alice"),
        what: Change::RecoveryRejected,
    }
    .into_data();
    *data.last_mut().unwrap() += 1;
    assert_eq!(AuthSigUi::decode(1, &data), None);
}
