//! Telling a payer what a transaction cost it (gofractally/psibase#2408).
//!
//! * A UI EVENT, to the payer alone, for every transaction it is billed
//!   for: stored nowhere, and nothing when nobody is listening. A client
//!   that is listening keeps it: that is the account's statement, on that
//!   device. An account that wants none says so (`BILLING_QUIET`).
//! * A HISTORY EVENT with the same figures, only for an account that asked
//!   for it (`BILLING_HISTORY`) and pays for it: for an account used from
//!   several devices, or one that needs a record the network keeps.
//!
//! Nothing here depends on the transaction's trace, which a node need not
//! keep (gofractally/psibase#2311).

use crate::tx_cache::balance_cache::Closed;
use psibase::services::virtual_server::{Billed, BILLING_HISTORY, BILLING_QUIET, UI_EVENT_BILLED};

/// The UI kind of `emitEvent` (psibase/UiEvent.hpp: EventKind::ui).
const KIND_UI: u32 = 0;

/// The net of what the transaction stored: added less removed.
fn disk_bytes(closed: &Closed) -> i64 {
    let net = closed.disk_added as i128 - closed.disk_removed as i128;
    net.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

pub fn billed(closed: &Closed) {
    if closed.events & BILLING_QUIET == 0 {
        let data = Billed {
            account: closed.account,
            reserve: closed.reserve,
            net_bytes: closed.net_bytes,
            cpu_ns: closed.cpu_ns,
            disk_bytes: disk_bytes(closed),
            net_cost: closed.net_cost,
            cpu_cost: closed.cpu_cost,
            disk_cost: closed.disk_cost,
            cost: closed.cost,
            credit: closed.credit,
            disk_added: closed.disk_added,
            disk_removed: closed.disk_removed,
            write_only_bytes: closed.write_only_bytes,
        }
        .pack();
        // The record `emitEvent` takes is the same for both kinds.
        let packed = psibase::pack_history_event(Some(&[closed.account]), UI_EVENT_BILLED, &data);
        unsafe { psibase::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
    }
    if closed.events & BILLING_HISTORY != 0 {
        crate::Wrapper::emit().history().billed(
            closed.account,
            closed.reserve as u8,
            closed.net_bytes,
            closed.cpu_ns,
            disk_bytes(closed),
            closed.net_cost,
            closed.cpu_cost,
            closed.disk_cost,
            closed.cost,
            closed.credit,
            closed.disk_added,
            closed.disk_removed,
            closed.write_only_bytes,
        );
    }
}
