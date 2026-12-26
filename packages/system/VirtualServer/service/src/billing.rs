use crate::events;
use crate::fuel;
use crate::math_utils::add_or_fail;
use crate::resource_type::ResourceType;
use crate::tables::disk::{self, Disk};
use crate::tables::tables::{BillingConfig, CapacityPricing, FeesOwed, FeesOwedTable};
use crate::tx_cache::{accrual, balance_cache, billable};
use psibase::{AccountNumber, StorageUsage, Table};

impl FeesOwed {
    /// The row of fees owed to `receiver`, created empty. `init_billing` does
    /// this for the fee receiver, so that adding to it in settlement rewrites a
    /// row that exists.
    pub fn open(receiver: AccountNumber) {
        let table = crate::db::write::<FeesOwedTable, _>();
        if table.get_index_pk().get(&receiver).is_none() {
            table
                .put(&FeesOwed {
                    receiver,
                    amount: 0,
                })
                .unwrap();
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
        let mut row = table.get_index_pk().get(&receiver).unwrap_or(FeesOwed {
            receiver,
            amount: 0,
        });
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
                fuel::transfer(
                    config.token,
                    fuel::own(),
                    fuel::fees(row.receiver),
                    row.amount,
                );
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

/// THE STORAGE SETTLEMENT OF A TRANSACTION (gofractally/psibase#2437,
/// gofractally/psibase#2445).
///
/// `storage` has what each ROOT ACTION of the transaction stored, in
/// order, and `system` what the system's bookkeeping stored in it, all as
/// the node counted them (`Transact` reads the counters and subtracts;
/// nothing is told write by write).
///
/// * Each root action is settled in turn for the payer
///   (`Disk::settle_root_action`): of the bytes it removed, those up to
///   the payer's bytes paid for are the payer's own and the rest return
///   to the market; the bytes it added less the payer's own removed are a
///   use of disk (reservation first, then the market) or a free into the
///   payer's reservation.
/// * What the market charged is added to the payer's account, once, for
///   the sum.
/// * The system's bytes move the bytes left alone: nobody pays for them.
/// * The write-only bytes are recorded for the payer's billing event.
///   They are not charged: the write-only database has no price yet.
/// * With no payer (a transaction of the boot, or billing not enabled)
///   everything is bytes nobody paid for.
///
/// The charge is added to the payer's account without asking whether it
/// can pay; `reconcile`, which follows, takes its escrow if its credit
/// does not cover the transaction and refuses the transaction if that is
/// not enough.
pub fn settle_storage(storage: &[StorageUsage], system: &StorageUsage) {
    let Some(mut pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    let whole = disk::total(storage);
    let payer = BillingConfig::get_enabled()
        .and_then(|_| billable::billed())
        .filter(|(user, _)| *user != AccountNumber::new(0));
    let Some((user, sub)) = payer else {
        let before = (pricing.remaining_capacity, pricing.unpaid);
        pricing.account(objective_net(&whole) + objective_net(system));
        if (pricing.remaining_capacity, pricing.unpaid) != before {
            pricing.put();
        }
        return;
    };

    let mut disk = Disk::open(pricing, false);
    // (What the payer is charged for disk, summed over the transaction's
    // root actions: money, so a checked sum and never one held at the
    // largest number. `billed cost overflow`.)
    let mut charge: u64 = 0;
    for part in storage {
        charge = add_or_fail(
            charge,
            disk.settle_root_action(user, part.objectiveAdded, part.objectiveRemoved),
            "billed cost",
        );
    }
    // The system's, which nobody pays, after the payer's: the payer is
    // charged at the price the curve had when the transaction began to
    // be settled (what `diskQuote` quotes).
    disk.pricing.account(objective_net(system));
    // [DB WRITE] Rows that exist and keep their size, and at most one new
    // disk account row; all after the reading `Transact` took of the
    // transaction's storage: nobody's charge.
    disk.close();

    if charge > 0 {
        balance_cache::charge(user, sub.clone(), charge);
    }
    balance_cache::stored(user, sub, &whole);
}

/// What the system stored after settlement, or outside any transaction:
/// bytes nobody paid for.
pub fn account_system_storage(net: i128) {
    if net == 0 {
        return;
    }
    let Some(mut pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    let before = (pricing.remaining_capacity, pricing.unpaid);
    pricing.account(net);
    if (pricing.remaining_capacity, pricing.unpaid) != before {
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
/// each payer's unspent credit (its `Credit` row), how much is the disk
/// curve's collateral (a number in its pricing row) and how
/// much is owed to the fee receiver (a number in its `FeesOwed` row, paid
/// out by `pay_fees`), and how much is commission due to payers' inviters
/// (a number in each payer's own row, paid at the payer's next refill).
/// They always add up to the balance.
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
    // 1. Each payer's net, off its fuel. The accounts of the resources
    //    are closed after it: a refill may free a reserve's row.
    let settled = balance_cache::settle(config.as_ref());
    let disk_fees = disk::drain_fees();
    let rate_accruals = accrual::rate_limited::drain();

    let Some(config) = config else {
        return;
    };

    // 2. Rate-limited resources: entire fee goes to the fee receiver, with
    //    what was charged for records in the history, less what accounts
    //    that are sent no billing event were let off.
    //    (All of it is added up in 128 bits, signed: sums of 64-bit
    //    figures over one transaction's charges and payers, which cannot
    //    wrap there. It is narrowed once, in step 4.)
    let mut to_fee_receiver: i128 = rate_accruals.iter().map(|(_, r)| r.fee).sum::<u128>() as i128
        + settled.history_fees as i128
        - settled.discounts as i128;

    // 3. Disk: the curve's collateral is a figure in its row, moved as
    //    bytes were taken and returned. What the fee receiver gets of disk
    //    is the surge fees and what the curve released beyond what
    //    accounts were paid.
    to_fee_receiver += disk_fees as i128;

    // 3a. Less the commission: what payers with an inviter now owe their
    //     inviters, a figure in each payer's own row (`settle`). It is
    //     never more than the fees it is a part of.
    to_fee_receiver -= settled.commissions as i128;

    // 4. What is owed to the fee receiver grows; `pay_fees` pays it out.
    //    A figure that does not fit the 64 bits it is kept in fails the
    //    transaction; so would one below zero, which the discount and the
    //    commission, each a part of the fees, do not make.
    let to_fee_receiver = u64::try_from(to_fee_receiver)
        .unwrap_or_else(|_| psibase::abort_message("fees owed overflow"));
    FeesOwed::add(config.fee_receiver, to_fee_receiver);

    // 5. Each payer is told. Emitting writes no row.
    for closed in &settled.closed {
        events::billed(closed);
    }
}
