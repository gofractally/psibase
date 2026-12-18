//! What the roles registry (`roles`) and its client plugin both say: the
//! registry's UI events. Declarations only: the service emits a value
//! (it names the type `roles::RolesUi`), the plugin decodes the same type
//! (packages/system/Roles/client-plugin, `picture::event`), and what each
//! does with it is its own code.
//!
//! Deployed plugins know an event by its number and its record: the
//! plugin's test `tests/shape.rs` holds both to the bytes the service
//! wrote before this crate was made. Change a member or a number here and
//! that test fails.
#![allow(non_snake_case)]

/// THE REGISTRY'S UI EVENTS (gofractally/psibase#2593): declarations only.
/// Each is sent to the USER its row names, and to nobody else, after the
/// row was written, and only when the row changed.
///
/// An event carries what the service has. What an answer of `rolesOf`
/// says beyond it (`via`, `deeper`: the walk through roles of roles;
/// `public`, `waiting`, `ready`: the auth service's own) is the query's:
/// whoever shows a person their roles asks `rolesOf` again for the
/// account an event names (a read caused by an event, not by a clock).
///
/// NOT TOLD: that an account changed a slot (see the top of the service's
/// file). A row whose service left the account is no longer answered, and
/// no event says so.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolesUi {
    /// The row is there now, at `level` (1 view, 2 propose, 3 approve):
    /// new, or its level changed. `slot` is which of the account's slots
    /// `authService` holds as this is emitted (the service's
    /// `SLOT_MANAGER`, `SLOT_OWNER`, both; 0: none yet, the row is not
    /// answered until the account puts the service in a slot, which no
    /// event tells). `owned`: a row of ownership.
    #[bit(0)]
    Set {
        user: psibase::AccountNumber,
        account: psibase::AccountNumber,
        authService: psibase::AccountNumber,
        slot: u8,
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
