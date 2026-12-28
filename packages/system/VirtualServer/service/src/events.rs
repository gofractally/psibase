//! Telling a payer what a transaction cost it and did to its disk
//! (gofractally/psibase#2408, gofractally/psibase#2445).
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

fn record(closed: &Closed) -> Billed {
    Billed {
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
        disk_from_reserve: closed.moved.from_reserve,
        disk_from_market: closed.moved.from_market,
        disk_bought: closed.moved.bought,
        disk_sold: closed.moved.sold,
        disk_freed: closed.moved.freed,
        disk_pooled: closed.moved.pooled,
        disk_redeemed: closed.moved.redeemed,
        disk_curve: closed.moved.curve,
        disk_surge: closed.moved.surge,
        reserved: closed.reserved,
        paid: closed.paid,
        cost_basis: closed.cost_basis,
        cost_in_use: closed.cost_in_use,
    }
}

/// ONE RECORD A PAYER A TRANSACTION, with what the transaction did to its
/// disk among its figures: nothing else is emitted for billing or for
/// disk in a transaction.
pub fn billed(closed: &Closed) {
    let quiet = closed.events & BILLING_QUIET != 0;
    let kept = closed.events & BILLING_HISTORY != 0;
    if quiet && !kept {
        return;
    }
    let b = record(closed);
    if !quiet {
        // The record `emitEvent` takes is the same for both kinds.
        let packed =
            psibase::pack_history_event(Some(&[closed.account]), UI_EVENT_BILLED, &b.pack());
        unsafe { psibase::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
    }
    if kept {
        // (The block and its time: one read of the node's status row, for
        // an account that has its billing kept.)
        let (block_num, time_sec) = crate::db::now();
        crate::Wrapper::emit().history().billed(
            b.account,
            b.reserve as u8,
            b.net_bytes,
            b.cpu_ns,
            b.disk_bytes,
            b.net_cost,
            b.cpu_cost,
            b.disk_cost,
            b.cost,
            b.credit,
            b.disk_added,
            b.disk_removed,
            b.write_only_bytes,
            // (Any billed byte written or removed, though as many were
            // removed as written and nothing moved; or a reserve, a
            // give-back or a redemption, which write no byte.)
            (closed.moved != Default::default() || b.disk_added != 0 || b.disk_removed != 0) as u8,
            psibase::services::virtual_server::DiskRecord {
                from_reserve: b.disk_from_reserve,
                from_market: b.disk_from_market,
                bought: b.disk_bought,
                sold: b.disk_sold,
                freed: b.disk_freed,
                pooled: b.disk_pooled,
                redeemed: b.disk_redeemed,
                curve: b.disk_curve,
                surge: b.disk_surge,
                reserved: b.reserved,
                paid: b.paid,
                cost_basis: b.cost_basis,
                cost_in_use: b.cost_in_use,
                block_num,
                time_sec,
            },
        );
    }
}

/// WHETHER THE BLOCK'S UI EVENT IS EMITTED. NOT YET: with a UI event
/// emitted at a block's start, the C++ node (psinode) does not deliver UI
/// events of the transactions that follow (measured:
/// `rust-node-live-ui-events`, the phase "for comparison, a C++ producer",
/// fails with "2 of 3 events did not arrive" with this on and passes with
/// it off; the Rust node delivers all of them either way). The event, its
/// layout and its test are in place; this is turned on when that node is
/// fixed (gofractally/psibase#2451). Until then a page reads `diskState`
/// again on its block floor.
pub const EMIT_BLOCK_SUMMARY: bool = false;

/// THE NETWORK'S RESOURCES NOW, to everybody, once in a block a
/// transaction is billed in (`figures::bring_up`): a UI event, stored
/// nowhere. Nothing on chain depends on its having been emitted.
pub fn summary(summary: &psibase::services::virtual_server::Summary) {
    let packed = psibase::pack_history_event(
        None,
        psibase::services::virtual_server::UI_EVENT_SUMMARY,
        &summary.pack(),
    );
    unsafe { psibase::native_raw::emitEvent(KIND_UI, packed.as_ptr(), packed.len() as u32) }
}
