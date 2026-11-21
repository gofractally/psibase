use crate::resource_type::ResourceType;
use crate::tables::tables::{BillingConfig, CapacityPricing, CapacityPricingTable, UserSettings};
use crate::tx_cache::{accrual, balance_cache};
use psibase::{
    AccountNumber, ServiceWrapper, Table,
    services::tokens::{Quantity, Wrapper as Tokens},
    services::transact::Wrapper as Transact,
};
use std::collections::HashMap;

/// Upper bound on the bytes written when crediting the fee receiver during
/// settlement.
/// Includes keys and values for two pending-balance records (2 * 53), the
/// SharedBalance secondary index (40), the SharedBalance primary record (63),
/// and a new receiver primary balance when auto-debit is enabled (53).
/// Transact also consumes the allowance for the two history-event writes:
/// debited (at most 123) and credited (at most 124). Decimal quantities use at
/// most 21 characters (u64 digits plus a decimal point); the memo is empty.
/// Freed records do not replenish the system-write allowance. Requalify these
/// wire-layout sizes when changing Tokens tables or the serialization format.
const FEE_RECEIVER_CREDIT_MAX_BYTES: u64 = 262 + 123 + 124;

#[cfg(test)]
mod tests {
    use psibase::fracpack::Pack;
    use psibase::services::tokens::{Decimal, Precision, event_structs::history::balChanged};

    #[test]
    fn fee_event_allocation_bound() {
        // Events' fixed record envelope and full primary key occupy 49 bytes.
        for precision in 0..=8 {
            let amount = Decimal::new(u64::MAX.into(), Precision::new(precision).unwrap()).to_string();
            for (action, bound) in [("debited", 123), ("credited", 124)] {
                let event = balChanged {
                    token_id: 1,
                    account: psibase::account!("vserver"),
                    counter_party: psibase::account!("fees"),
                    action: action.into(),
                    amount: amount.clone(),
                    memo: "".into(),
                };
                assert!(49 + event.packed().len() <= bound);
            }
        }
    }
}

/// Pays fees out to the configured `fee_receiver`.
pub fn credit_fee_receiver(amount: u64) {
    if amount > 0 {
        // [DB WRITE] Possible allocation - Therefore must be attributed to the system account.
        // Consider finding a way to guarantee avoiding this allocation, which would avoid the need to
        // attribute it to the system account.
        Transact::call().systemWrite(FEE_RECEIVER_CREDIT_MAX_BYTES);
        let c = BillingConfig::get_assert();
        Tokens::call().credit(c.sys, c.fee_receiver, amount.into(), "".into());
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
    let sys = config.sys;
    let key = |account: &AccountNumber, sub: &Option<String>| {
        UserSettings::to_sub_account_key(*account, sub.clone())
    };

    // 1. Charge payers first so the service balance funds the relay/fee payouts below.
    for ((account, sub), net) in &payer_accruals {
        if *net < 0 {
            // [DB WRITE] No allocation - primary balance record for vserver already exists, it is created
            // by the first resource purchase, which must be done before billing is enabled.
            Tokens::call().fromSub(sys, key(account, sub), Quantity::new((-net) as u64));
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
    for ((account, sub), net) in &payer_accruals {
        if *net > 0 {
            // [DB WRITE] No allocation - primary balance record for vserver already exists, it is created
            // by the first resource purchase, which must be done before billing is enabled.
            Tokens::call().toSub(sys, key(account, sub), Quantity::new(*net as u64));
        }
    }

    // 5. Credit the fee receiver
    credit_fee_receiver(to_fee_receiver);
}
