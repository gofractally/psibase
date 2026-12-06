use crate::events;
use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, FeesOwed, FeesOwedTable};
use crate::tx_cache::{accrual, balance_cache};
use psibase::{AccountNumber, Table};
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
/// [DB_WRITE] WARNING:
/// As of this point in the lifecycle of the transaction, we can no longer service subsequent user billing events.
/// Therefore, all records that are updated from here on within this transaction must either have already been
/// created to avoid an allocation, or must be attributed to the system account which will cause its billing to
/// be handled as drift settlement.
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
    //    read here and not earlier: closing the payers' accounts above may
    //    write to disk, which moves the curve.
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
