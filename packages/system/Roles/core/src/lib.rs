//! What the roles registry (`roles`) and its client plugin both say: the
//! registry's UI events. Declarations only: the service emits a value
//! (it names the type `roles::RolesUi`), the plugin decodes the same type
//! (packages/system/Roles/client-plugin, `picture::event`), and what each
//! does with it is its own code.
//!
//! Deployed plugins know an event by its number and its record. Two tests
//! hold both to the bytes the service's type wrote while the declaration
//! was in the service's crate: the service's own
//! (`an_event_is_its_number_and_these_bytes`) and the plugin's
//! (`tests/shape.rs`). Change a member or a number here and they fail.
#![allow(non_snake_case)]

/// THE REGISTRY'S UI EVENTS: declarations only. Each is sent to the USER
/// its row names, and to nobody else, after the row was written, and only
/// when the row changed.
///
/// An event carries what the service has. What an answer of `rolesOf`
/// says beyond it (`via`, `deeper`: the walk through roles of roles;
/// `public`, `waiting`, `ready`: the auth service's own) is the query's:
/// whoever shows a person their roles asks `rolesOf` again when an event
/// names that person (a read caused by an event, not by a clock).
///
/// NOT TOLD (see the top of the service's file): that an account selected
/// another auth service (a row whose service left the account is no
/// longer answered, a row of the service it selected is answered from
/// then on, and no event says either); and that an account was given an
/// owner in `auth-delg`, which keeps no row in the registry.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolesUi {
    /// The row is there now, at `level` (1 view, 2 propose, 3 approve):
    /// new, or its level changed. It is answered only while `authService`
    /// is the account's auth service, which this does not say. `owned`:
    /// the row is `auth-delg`'s (the service's `OWNED_BY`).
    #[bit(0)]
    Set {
        user: psibase::AccountNumber,
        account: psibase::AccountNumber,
        authService: psibase::AccountNumber,
        level: u8,
        owned: bool,
    },
    /// The row is gone: its key.
    #[bit(1)]
    Removed {
        user: psibase::AccountNumber,
        account: psibase::AccountNumber,
        authService: psibase::AccountNumber,
    },
}
