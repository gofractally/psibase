use crate::events;
use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, FeesOwed, FeesOwedTable};
use crate::tx_cache::{accrual, balance_cache, billable};
use psibase::{AccountNumber, StorageUsage, Table};
use std::collections::HashMap;

impl FeesOwed {
    /// The row of fees owed to `receiver`, created empty. `init_billing` does
    /// this for the fee receiver, so that adding to it in settlement rewrites a
    /// row that exists.
    pub fn open(receiver: AccountNumber) {
        let table = crate::db::write::<FeesOwedTable, _>();
        if table.get_index_pk().get(&receiver).is_none() {
            table.put(&FeesOwed { receiver, amount: 0 }).unwrap();
        }
    }

    pub fn owed(receiver: AccountNumber) -> u64 {
        crate::db::read::<FeesOwedTable, _>()
            .get_index_pk()
            .get(&receiver)
            .map_or(0, |row| row.amount)
    }

    /// Adds what one transaction collected for the fee receiver.
    ///
    /// [DB WRITE] No allocation: the receiver's row exists since `init_billing`
    /// and its fields are fixed-size.
    fn add(receiver: AccountNumber, amount: u64) {
        if amount == 0 {
            return;
        }
        let table = crate::db::write::<FeesOwedTable, _>();
        let mut row = table
            .get_index_pk()
            .get(&receiver)
            .unwrap_or(FeesOwed { receiver, amount: 0 });
        row.amount = row
            .amount
            .checked_add(amount)
            .unwrap_or_else(|| psibase::abort_message("fees owed overflow"));
        table.put(&row).unwrap();
    }

    /// Pays every account what is owed to it, into the escrow held for it: one
    /// transfer each. The row of an account that is no longer the fee receiver
    /// goes once it is paid.
    pub fn pay_all() {
        let Some(config) = BillingConfig::get() else {
            return;
        };
        let table = crate::db::write::<FeesOwedTable, _>();
        let index = table.get_index_pk();
        let rows: Vec<FeesOwed> = (&index).into_iter().collect();
        for mut row in rows {
            if row.amount > 0 {
                fuel::transfer(config.token, fuel::own(), fuel::fees(row.receiver), row.amount);
            }
            if row.receiver == config.fee_receiver {
                if row.amount > 0 {
                    row.amount = 0;
                    table.put(&row).unwrap();
                }
            } else {
                table.remove(&row);
            }
        }
    }
}

/// The net change of objective state: added less removed.
pub fn objective_net(usage: &StorageUsage) -> i128 {
    usage.objectiveAdded as i128 - usage.objectiveRemoved as i128
}

/// THE ONE STORAGE SETTLEMENT OF A TRANSACTION (gofractally/psibase#2437).
///
/// `storage` is what the transaction's own actions stored and `system`
/// what the system's bookkeeping stored in it, both as the node counted
/// them (`Transact` reads the counters and subtracts; nothing is told
/// write by write).
///
/// * The payer is charged for the NET of objective bytes: added less
///   removed. Positive: one charge on the capacity curve. Negative: one
///   refund from the curve, less the refund fee (`fee_ppm`, a setting:
///   `set_storage_refund_fee`; it
///   applies to a transaction's net decrease and to nothing else). Zero:
///   nothing, however much was written and freed on the way.
/// * The curve moves once, by that net and the system's.
/// * The write-only bytes are recorded for the payer's billing event.
///   They are not charged: the write-only database has no price yet.
/// * With no payer (a transaction of the boot, or billing not enabled)
///   everything is accounted on the curve alone.
///
/// The charge is added to the payer's account without asking whether it
/// can pay; `reconcile`, which follows, takes its escrow if its credit
/// does not cover the transaction and refuses the transaction if that is
/// not enough.
pub fn settle_storage(storage: &StorageUsage, system: &StorageUsage) {
    let Some(mut pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    let before = pricing.remaining_capacity;
    let payer = BillingConfig::get_enabled().and_then(|_| billable::billed());
    let net = objective_net(storage);
    let Some((user, sub)) = payer else {
        pricing.account(net + objective_net(system));
        if pricing.remaining_capacity != before {
            pricing.put();
        }
        return;
    };

    // The payer's net first, at the price the curve had when the
    // transaction began to be settled (what `diskCost` and `diskRefund`
    // quote); then the system's, which nobody pays.
    let (charge, refund) = if net > 0 {
        (pricing.charge(u64::try_from(net).unwrap_or(u64::MAX)), None)
    } else if net < 0 {
        (0, Some(pricing.release(u64::try_from(-net).unwrap_or(u64::MAX))))
    } else {
        (0, None)
    };
    pricing.account(objective_net(system));
    if pricing.remaining_capacity != before {
        // [DB WRITE] No allocation: the row exists and its fields are
        // fixed-size. (And it is written after the reading `Transact`
        // took of the transaction's storage: it is nobody's charge.)
        pricing.put();
    }

    if charge > 0 {
        accrual::capacity_limited::consume(ResourceType::Disk, user, sub.clone(), charge);
    }
    if let Some((refund, fee)) = refund {
        // `pricing` is the row as it was just written.
        accrual::capacity_limited::free(&pricing, user, sub.clone(), refund, fee);
    }
    balance_cache::stored(user, sub, storage);
}

/// What the system stored outside any transaction (the start of a block):
/// on the curve alone.
pub fn account_system_storage(net: i128) {
    if net == 0 {
        return;
    }
    let Some(mut pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    let before = pricing.remaining_capacity;
    pricing.account(net);
    if pricing.remaining_capacity != before {
        pricing.put();
    }
}

/// End-of-tx settlement (gofractally/psibase#2408). NO TOKENS MOVE for a
/// payer whose credit covers what the transaction cost it: its credit row,
/// in this service's own table, is written once with the cost taken off.
/// The token service is entered only for a payer whose credit does not
/// cover it, to take ALL that waits in its fuel escrow into this service's
/// own balance (`balance_cache::settle`).
///
/// Everything else is bookkeeping in this service's own rows, because the
/// tokens it concerns are already in this service's balance, where an
/// escrow's contents arrive when it is taken: how much of that balance is
/// each payer's unspent credit (its `Credit` row), how much is each
/// relay's collateral (a number in the resource's pricing row) and how
/// much is owed to the fee receiver (a number in its `FeesOwed` row, paid
/// out by `pay_fees`). The three always add up to the balance.
///
/// Each payer is then told what the transaction cost it: a UI event,
/// which is stored nowhere, and, for an account that asked for it, a
/// history event.
///
/// [DB_WRITE] What is written from here on is nobody's charge: `Transact`
/// took its reading of the transaction's storage before it called
/// settlement (gofractally/psibase#2437). It is not on the capacity curve
/// either, so settlement keeps to rows that exist and keep their size; the
/// exceptions (a credit row made for a payer that had none, a named
/// reserve's row freed) are a row each.
pub fn reconcile() {
    let config = BillingConfig::get_enabled();
    // 1. Each payer's net, off its credit. The accounts of the resources
    //    are closed after it: taking an escrow may free a reserve's row.
    let settled = balance_cache::settle(config.as_ref());
    let capacity_accruals = accrual::capacity_limited::drain();
    let rate_accruals = accrual::rate_limited::drain();

    let Some(config) = config else {
        return;
    };

    // 2. Rate-limited resources: entire fee goes to the fee receiver, with
    //    what was charged for records in the history, less what accounts
    //    that are sent no billing event were let off.
    let mut to_fee_receiver: u64 = rate_accruals.iter().map(|(_, r)| r.fee).sum::<u64>()
        + settled.history_fees
        - settled.discounts;

    // 3. Capacity-limited resources: the relay's collateral follows what was
    //    charged and refunded; its drift is settled out of the relay's own
    //    fee, and the leftovers go to the fee receiver.
    let accrued: HashMap<ResourceType, (i128, u64)> = capacity_accruals
        .into_iter()
        .map(|(r, c)| (r, (c.relay_delta, c.fee)))
        .collect();
    //    Every capacity-limited resource has one pricing row, under its own
    //    id, so each is fetched by that key and settled as read. The row is
    //    read here, as `settle_storage` wrote it.
    for resource in ResourceType::CAPACITY_LIMITED {
        let Some(pricing) = CapacityPricing::get(resource) else {
            continue;
        };
        let (relay_delta, fee) = accrued.get(&resource).copied().unwrap_or((0, 0));
        to_fee_receiver += pricing.settle(relay_delta, fee);
    }

    // 4. What is owed to the fee receiver grows; `pay_fees` pays it out.
    FeesOwed::add(config.fee_receiver, to_fee_receiver);

    // 5. Each payer is told. Emitting writes no row.
    for closed in &settled.closed {
        events::billed(closed);
    }
}
