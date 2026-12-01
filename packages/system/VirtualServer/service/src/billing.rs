use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, CapacityPricingTable, UserSettings};
use crate::tx_cache::{accrual, balance_cache};
use psibase::{
    ServiceWrapper, Table,
    services::tokens2::Address,
    services::transact::Wrapper as Transact,
};
use std::collections::HashMap;

/// What a fee transfer that has to wait writes in `tokens2`: the row of the
/// pending transfer `vserver.<fee_receiver>.pending.<tag>` (key and value 103
/// bytes: its memo and data are empty) and its entry in the by-sender index
/// (84 bytes).
pub(crate) const FEE_WAITING_TRANSFER_BYTES: u64 = 103 + 84;

/// The fee receiver's balance record for the token, key and value, when the
/// waiting transfer is the first thing it has of the token: the record is
/// created to count what is held for it. It has no escrows listed in it and no
/// offers.
pub(crate) const FEE_RECEIVER_RECORD_BYTES: u64 = 72;

/// Upper bound on the bytes of objective state allocated when the fee receiver
/// is paid during settlement.
///
/// * A receiver that accepts the token: 0. Its balance record exists (its
///   accepting is stored in it) and keeps its size, as does this service's.
/// * A receiver that only asks: the fees wait, which allocates
///   `FEE_WAITING_TRANSFER_BYTES`, and `FEE_RECEIVER_RECORD_BYTES` more
///   whenever the receiver has nothing else of the token.
///
/// The allowance counts state rows only. `tokens2`'s history and UI events
/// are handed to the node with `emitEvent`, which is not a database write and
/// takes nothing from it.
///
/// Measured, not estimated: tests/chain.rs asserts each of these numbers
/// against what `Transact` attributed to the system account
/// (`settlement_fees_wait_for_a_receiver_that_only_asks`,
/// `settlement_pays_an_accepting_fee_receiver`). Requalify them when the rows
/// of `tokens2` (its `RecordTable` and `PendingTable`) or the serialization
/// format change.
pub(crate) const FEE_RECEIVER_CREDIT_MAX_BYTES: u64 =
    FEE_WAITING_TRANSFER_BYTES + FEE_RECEIVER_RECORD_BYTES;

/// Pays fees out to the configured `fee_receiver`: a transfer from this
/// service's balance to the receiver's.
pub fn credit_fee_receiver(amount: u64) {
    if amount > 0 {
        let c = BillingConfig::get_assert();
        // [DB WRITE] Allocates when the receiver has not accepted the token (the
        // fees then wait for it). User billing is over by now, so it is attributed
        // to the system account.
        Transact::call().systemWrite(FEE_RECEIVER_CREDIT_MAX_BYTES);
        fuel::transfer(c.token, fuel::own(), Address::own(c.fee_receiver), amount);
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
            // [DB WRITE] No allocation and nothing freed: the payer's fuel escrow
            // exists (it holds at least `cost`) and is kept when it reaches zero;
            // this service's balance record exists since `init_billing`, which
            // stored its offers in it. Both rows keep their size.
            fuel::transfer(token, fuel::fuel(*account, sub), fuel::own(), cost);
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
            // transaction whose bandwidth it was charged for first, out of a fuel
            // escrow that therefore exists; the escrow is kept when empty.
            fuel::transfer(token, fuel::own(), fuel::fuel(*account, sub), *net as u64);
        }
    }

    // 5. Credit the fee receiver
    credit_fee_receiver(to_fee_receiver);
}
