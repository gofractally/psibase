use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, FeesOwed, FeesOwedTable};
use crate::tx_cache::{accrual, balance_cache};
use psibase::{
    AccountNumber, ServiceWrapper, Table,
    services::transact::Wrapper as Transact,
};
use std::collections::HashMap;

/// The allowance under which a payer's named reserve is charged. Charging
/// allocates nothing, so this is the smallest allowance there is: it is there
/// because a named reserve is not kept when it is empty, so charging one its
/// last unit frees its row (106 bytes, measured in tests/chain.rs
/// `settlement_empties_a_named_reserve`), and what is freed during settlement
/// has to be the system account's as well (user billing is over).
const PAYER_CHARGE_MAX_BYTES: u64 = 1;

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

/// End-of-tx settlement: ONE token movement per payer, between the payer's fuel
/// and this service's own balance, in whichever direction the transaction's net
/// goes. Everything else is bookkeeping in this service's own rows, because the
/// tokens it concerns stay where that movement puts them, in this service's
/// balance: how much of it is each relay's collateral (a number in the
/// resource's pricing row) and how much is owed to the fee receiver (a number
/// in its `FeesOwed` row, paid out by `pay_fees`).
///
/// [DB_WRITE] WARNING:
/// As of this point in the lifecycle of the transaction, we can no longer service subsequent user billing events.
/// Therefore, all records that are updated from here on within this transaction must either have already been
/// created to avoid an allocation, or must be attributed to the system account which will cause its billing to
/// be handled as drift settlement.
pub fn reconcile() {
    let payer_accruals = balance_cache::drain_balances();
    let capacity_accruals = accrual::capacity_limited::drain();
    let rate_accruals = accrual::rate_limited::drain();

    let Some(config) = BillingConfig::get_enabled() else {
        return;
    };
    // The token is read once, here, and used for every payer below, across
    // the transfers made for the payers before it (the configuration used to
    // be read again for each uncovered payer). It cannot differ: the token
    // is written by `init_billing` alone, which refuses a second call.
    let token = config.token;

    // 1. Each payer's net, in one movement.
    for ((account, sub), net, covered) in &payer_accruals {
        if *net < 0 {
            let cost = (-net) as u64;
            // What was last read of the payer's fuel may be older than a transfer
            // into it, and disk is charged without reading at all: read it now
            // before refusing.
            if !covered && fuel::balance(token, fuel::fuel(*account, sub)) < cost {
                balance_cache::insufficient(*account, sub.clone());
            }
            // [DB WRITE] No allocation: the payer's escrow exists (it holds at
            // least `cost`), and this service's balance row exists since
            // `init_billing`, which accepted the token (a row that is kept at
            // zero). Both keep their size.
            // An account's main fuel is kept when it reaches zero; a named reserve
            // is not, and its row is freed here on the system account.
            if sub.is_some() {
                Transact::call().systemWrite(PAYER_CHARGE_MAX_BYTES);
            }
            fuel::transfer(token, fuel::fuel(*account, sub), fuel::own(), cost);
            if sub.is_some() {
                Transact::call().systemWrite(0);
            }
        } else if *net > 0 {
            // [DB WRITE] No allocation: a payer is refunded for bytes freed in a
            // transaction whose bandwidth it was charged for first, out of an
            // escrow that therefore exists and holds something; the refund is
            // added to it. It is paid from this service's balance, where the
            // relays' collateral rests.
            fuel::transfer(token, fuel::own(), fuel::fuel(*account, sub), *net as u64);
        }
    }

    // 2. Rate-limited resources: entire fee goes to the fee receiver.
    let mut to_fee_receiver: u64 = rate_accruals.iter().map(|(_, r)| r.fee).sum();

    // 3. Capacity-limited resources: the relay's collateral follows what was
    //    charged and refunded; its drift is settled out of the relay's own
    //    fee, and the leftovers go to the fee receiver.
    let accrued: HashMap<ResourceType, (i128, u64)> = capacity_accruals
        .into_iter()
        .map(|(r, c)| (r, (c.relay_delta, c.fee)))
        .collect();
    //    Every capacity-limited resource has one pricing row, under its own
    //    id, so each is fetched by that key and settled as read. The row is
    //    read here and not earlier: the payers' movements above write to disk,
    //    which moves the curve.
    for resource in ResourceType::CAPACITY_LIMITED {
        let Some(pricing) = CapacityPricing::get(resource) else {
            continue;
        };
        let (relay_delta, fee) = accrued.get(&resource).copied().unwrap_or((0, 0));
        to_fee_receiver += pricing.settle(relay_delta, fee);
    }

    // 4. What is owed to the fee receiver grows; `pay_fees` pays it out.
    FeesOwed::add(config.fee_receiver, to_fee_receiver);
}
