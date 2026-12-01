use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, CapacityPricingTable, UserSettings};
use crate::tx_cache::{accrual, balance_cache};
use psibase::{
    ServiceWrapper, Table,
    services::transact::Wrapper as Transact,
};
use std::collections::HashMap;

/// Upper bound on the bytes of objective state allocated when fees are paid
/// into the fee receiver's escrow during settlement.
///
/// Only the first payment to a receiver allocates: the escrow cannot be opened
/// ahead of it (`tokens2` moves no zero amounts, and this service holds nothing
/// when billing is initialized), and it is kept when empty, so every payment
/// after the first rewrites rows that keep their size. What the first one
/// allocates depends on the receiver's balance record for the token, where an
/// escrow it may withdraw from is listed while there is room:
///
/// * the receiver has a record: it grows by one entry, `FEES_OPEN_INLINE_BYTES`;
/// * it has none (it has never had anything of the token): the record is
///   created with that entry in it, `FEES_OPEN_NEW_RECORD_BYTES`;
/// * its record is full (16 escrows listed): the escrow is a row of its own,
///   `FEES_OPEN_ROW_BYTES`.
///
/// The bound is the largest of the three. The allowance counts state rows
/// only: `tokens2`'s events are handed to the node with `emitEvent`, which is
/// not a database write.
///
/// Measured, not estimated: tests/chain.rs asserts each number against what
/// `Transact` attributed to the system account (`settlement_pays_fees_into_the_
/// receivers_escrow`, `settlement_opens_escrows_in_full_records`). Requalify
/// them when the rows of `tokens2` (its `RecordTable` and `EscrowTable`) or the
/// serialization format change.
pub(crate) const FEE_RECEIVER_CREDIT_MAX_BYTES: u64 = 106;
#[cfg(test)]
pub(crate) const FEES_OPEN_INLINE_BYTES: u64 = 23;
#[cfg(test)]
pub(crate) const FEES_OPEN_NEW_RECORD_BYTES: u64 = 95;
#[cfg(test)]
pub(crate) const FEES_OPEN_ROW_BYTES: u64 = 106;

/// The allowance under which a payer is charged. Charging allocates nothing,
/// so this is the smallest allowance there is: it is there because a named
/// reserve is not kept when it is empty, so charging one its last unit frees
/// its row, and what is freed during settlement has to be the system
/// account's as well (user billing is over).
const PAYER_CHARGE_MAX_BYTES: u64 = 1;

/// Pays the fees collected into the escrow held for the `fee_receiver`.
pub fn credit_fee_receiver(amount: u64) {
    if amount > 0 {
        let c = BillingConfig::get_assert();
        // [DB WRITE] The first payment to a receiver opens its escrow, which
        // allocates. User billing is over by now, so it is attributed to the
        // system account.
        Transact::call().systemWrite(FEE_RECEIVER_CREDIT_MAX_BYTES);
        fuel::transfer(c.token, fuel::own(), fuel::fees(c.fee_receiver), amount);
        Transact::call().systemWrite(0);
    }
}

/// End-of-tx settlement:
/// * one per-payer settlement
/// * one per-relay settlement
/// * one fee-receiver credit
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

    let Some(config) = BillingConfig::get().filter(|c| c.enabled) else {
        return;
    };
    let token = config.token;

    // 1. Charge payers first so the service balance funds the relay/fee payouts below.
    for ((account, sub), net, covered) in &payer_accruals {
        if *net < 0 {
            let cost = (-net) as u64;
            // What was last read of the payer's fuel may be older than a transfer
            // into it, and disk is charged without reading at all: read it now
            // before refusing.
            if !covered
                && UserSettings::get_resource_balance(*account, sub.clone()).value < cost
            {
                balance_cache::insufficient(*account, sub.clone());
            }
            // [DB WRITE] No allocation: the payer's escrow exists (it holds at
            // least `cost`), and this service's balance record exists since
            // `init_billing`, which stored its offers in it. Both keep their size.
            // An account's main fuel is kept when it reaches zero; a named reserve
            // is not, and its row is freed here on the system account.
            if sub.is_some() {
                Transact::call().systemWrite(PAYER_CHARGE_MAX_BYTES);
            }
            fuel::transfer(token, fuel::fuel(*account, sub), fuel::own(), cost);
            if sub.is_some() {
                Transact::call().systemWrite(0);
            }
        }
    }

    // 2. Rate-limited resources: entire fee goes to the fee receiver.
    let mut to_fee_receiver: u64 = rate_accruals.iter().map(|(_, r)| r.fee).sum();

    // 3. Capacity-limited resources
    let accrued: HashMap<ResourceType, (i128, u64)> = capacity_accruals
        .into_iter()
        .map(|(r, c)| (r, (c.relay_delta, c.fee)))
        .collect();
    let table = CapacityPricingTable::read();
    for pricing in &table.get_index_pk() {
        let resource = pricing.resource();
        let (relay_delta, fee) = accrued.get(&resource).copied().unwrap_or((0, 0));
        CapacityPricing::settle_relay(resource, relay_delta);

        // Settle drift with relay's own generated fee, leftovers go to the fee receiver
        to_fee_receiver += CapacityPricing::settle_drift(resource, fee);
    }

    // 4. Process payer resource refunds
    for ((account, sub), net, _) in &payer_accruals {
        if *net > 0 {
            // [DB WRITE] No allocation: a payer is refunded for bytes freed in a
            // transaction whose bandwidth it was charged for first, out of an
            // escrow that therefore exists and holds something; the refund is
            // added to it.
            fuel::transfer(token, fuel::own(), fuel::fuel(*account, sub), *net as u64);
        }
    }

    // 5. Credit the fee receiver
    credit_fee_receiver(to_fee_receiver);
}
