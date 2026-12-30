//! Each payer's fuel in the running transaction
//! (gofractally/psibase#2408; the design book's `services/virtual-server.md`,
//! "Fuel").
//!
//! FUEL IS A NUMBER, not a balance of tokens: an account's is in its
//! account row (`DiskAccountRow::fuel`, the row that holds its disk), a
//! named reserve's in a row of its own (`Credit`). A transaction's charges
//! and credits are added up here and the row is written once, when the
//! transaction is settled. No token moves.
//!
//! Fuel is paid for by a `tokens` transfer into the payer's fuel escrow,
//! which this service is not told about. A REFILL takes what waits there
//! WHOLE, in one transfer into this service's own balance, and adds it to
//! the fuel (`take_escrow`). It happens at three points and the escrow is
//! read at no other time:
//!
//! * at the start of a transaction, when the fuel affords less CPU than
//!   a block holds (`prepare`);
//! * at the charge for the transaction's size, when the fuel does not
//!   cover it (`charge_rate`): the first thing of the transaction's end;
//! * at settlement, when the fuel does not cover what the transaction
//!   cost (`settle`);
//! * when the payer asks (`refresh_res`), or closes a reserve.
//!
//! The row is written through at a refill, in the same action as the
//! transfer: tokens never rest in this service's balance without the row
//! that says whose they are.
//!
//! Charges are added without asking whether the payer can pay; settlement
//! asks for everything at once and refuses the transaction if the fuel,
//! refilled, does not cover it. ONE CHARGE IS ASKED FOR BY ITSELF: the
//! charge for the transaction's size. A payer whose fuel on record does
//! not cover it has its escrow read there (if this transaction's start
//! did not read it) and is refused there if it still cannot pay.
//!
//! THAT CHARGE COMES AT THE TRANSACTION'S END, with the others
//! (`endTransaction`): `transact` tells the size when it starts the
//! transaction, before the first action's authority is checked, and who
//! pays (the account, or a reserve of it: one its auth service names in
//! that check, or one an action of its own names) is known only after:
//! the size is charged to whichever the transaction is billed to at its
//! end, as its time and its disk are. So a transaction whose payer
//! cannot pay for its
//! bytes is run and then refused; it stores nothing, and what bounds the
//! run is the limit this service answered the start with, which is what
//! the payer's fuel affords.
//!
//! WHO PAYS FOR A ROW OF FUEL: nobody. Where a refill makes a row while
//! the transaction's actions run, the row and the transfer are measured
//! as this service's own write (`started::OwnWrite`) and taken off what
//! the action stored, and a named reserve's row is freed the same way.
//! What settlement writes comes after `Transact` read the transaction's
//! storage and is nobody's either.

use crate::fuel;
use crate::math_utils::{add_or_fail, narrow_or_fail};
use crate::resource_type::ResourceType;
use crate::tables::credit::{BILLING_HISTORY, BILLING_QUIET};
use crate::tables::tables::{BillingConfig, Credit, UserSettings};
use crate::tx_cache::account::{self, Moved};
use crate::tx_cache::started::OwnWrite;
use crate::tx_cache::{drain_cache, with_cache};
use psibase::services::token_types::TID;
use psibase::services::virtual_server::res_sub_tag;
use psibase::{abort_message, AccountNumber, StorageUsage};
use std::cell::RefCell;
use std::collections::BTreeMap;

pub type Payer = (AccountNumber, Option<String>);

#[derive(Clone, Default)]
struct Balance {
    /// The payer's fuel as its row has it, with what was taken from its
    /// escrow since. `None`: the row has not been read in this transaction.
    credit: Option<u64>,
    /// A named reserve: whether its row is in the database.
    row: bool,
    /// The escrow was read in this transaction.
    looked: bool,
    /// The account did something to its disk by an action of its own
    /// (`buy_disk`, `sell_disk`).
    acted: bool,
    /// Refunds less charges in this transaction.
    delta: i128,
    /// What was used and what each cost, for the billing event. For
    /// disk: the billed bytes the transaction's writes added and removed
    /// and the one charge or refund for their net; and the bytes it wrote
    /// to the write-only database, which are not charged.
    net_bytes: u64,
    cpu_ns: u64,
    disk_added: u64,
    disk_removed: u64,
    write_only_bytes: u64,
    net_cost: u64,
    cpu_cost: u64,
    disk_cost: i128,
}

impl Balance {
    fn spendable(&self) -> i128 {
        self.credit.unwrap_or(0) as i128 + self.delta
    }
    fn covered(&self) -> bool {
        self.delta >= 0 || (self.credit.is_some() && self.spendable() >= 0)
    }
    /// Whether the transaction charged, refunded or used anything.
    fn touched(&self) -> bool {
        self.delta != 0
            || self.acted
            || self.net_bytes != 0
            || self.cpu_ns != 0
            || self.disk_added != 0
            || self.disk_removed != 0
            || self.write_only_bytes != 0
    }
}

thread_local! {
    // Ordered: settlement goes through the payers, and what it writes and
    // emits must come in the same order on every node.
    static BALANCES: RefCell<Option<BTreeMap<Payer, Balance>>> =
        RefCell::new(Some(BTreeMap::new()));
}

fn with<R>(f: impl FnOnce(&mut BTreeMap<Payer, Balance>) -> R) -> R {
    with_cache(&BALANCES, f)
}

pub fn insufficient(account: AccountNumber, sub: Option<String>) -> ! {
    let who = UserSettings::to_sub_account_key(account, sub);
    abort_message(&format!("{} has insufficient resource balance", who))
}

/// Reads the payer's fuel, once a transaction: an account's from its
/// account row (which the transaction has read already, for its disk); a
/// named reserve's with one get of its own row.
fn load(payer: &Payer) {
    if with(|m| m.get(payer).is_some_and(|b| b.credit.is_some())) {
        return;
    }
    let (credit, row) = match &payer.1 {
        None => (account::get(payer.0).fuel, account::stored(payer.0)),
        Some(sub) => {
            let row = Credit::get(payer.0, sub);
            (row.as_ref().map_or(0, |r| r.credit), row.is_some())
        }
    };
    with(|m| {
        let bal = m.entry(payer.clone()).or_default();
        bal.row = row;
        bal.credit = Some(credit);
    });
}

/// A REFILL: takes ALL that waits in the payer's fuel escrow into its
/// fuel: one read of the escrow's row and, if it holds anything, one
/// `tokens` transfer into this service's own balance. Returns what was
/// taken.
///
/// [DB WRITE] The row of the fuel is written here, as the system's own
/// when it is new (see the head of this file). The fuel escrow of an
/// account keeps its row at zero; a named reserve's goes with its last
/// unit, and is freed as the system's own as well.
pub fn take_escrow(token: TID, payer: &Payer) -> u64 {
    load(payer);
    with(|m| m.get_mut(payer).unwrap().looked = true);
    let address = fuel::fuel(payer.0, &payer.1);
    let amount = fuel::balance(token, address.clone());
    if amount == 0 {
        return 0;
    }
    let (credit, had_row) = with(|m| {
        let bal = m.get_mut(payer).unwrap();
        let credit = bal
            .credit
            .unwrap()
            .checked_add(amount)
            .unwrap_or_else(|| abort_message("fuel overflow"));
        let had_row = bal.row;
        bal.credit = Some(credit);
        bal.row = true;
        (credit, had_row)
    });
    // A REFILL PAYS THE COMMISSION DUE to the account's inviter, all of
    // it, and the figure goes to zero in the same write as the fuel.
    // (The account's row is the one the transaction has read already; a
    // reserve has its account's inviter.)
    let due = account::get(payer.0);
    let due = (due.commission > 0 && due.inviter.value != 0).then_some((
        due.inviter,
        due.inviter2,
        due.commission,
    ));
    // A new row, a reserve's escrow row that the transfer frees, and the
    // rows a payment to the inviter and to its own inviter may make (two
    // escrows each, the first time) are the system's own: measured, to
    // the end of this function. (Inside `startTransaction`, and at
    // settlement, `Transact` counts everything as the system's already,
    // and nothing is measured.)
    let system = !had_row || payer.1.is_some() || due.is_some();
    let _own = system.then(OwnWrite::begin);
    if due.is_some() {
        account::update(payer.0, |row| row.commission = 0);
    }
    match &payer.1 {
        None => {
            account::update(payer.0, |row| row.fuel = credit);
            account::write(payer.0, false);
        }
        Some(sub) => {
            Credit {
                account: payer.0,
                reserve: res_sub_tag(sub),
                credit,
            }
            .put();
            if due.is_some() {
                account::write(payer.0, false);
            }
        }
    }
    fuel::transfer(token, address, fuel::own(), amount);
    if let Some((inviter, inviter2, commission)) = due {
        // DIVIDED ONCE, ON THE WHOLE SUM: the commission rate of it,
        // rounded down, is for the inviter's own inviter, where it has
        // one, and the rest for the inviter. It goes no further.
        let rate = BillingConfig::get().map_or(0, |config| config.commission_ppm);
        // (Nothing is dropped and the difference is not below zero: the
        // rate is at most 1,000,000, `BillingConfig::set_commission`, so
        // `second` is at most `commission`.)
        let second = if inviter2.value != 0 {
            (commission as u128 * rate as u128 / 1_000_000) as u64
        } else {
            0
        };
        fuel::pay_commission(token, inviter, commission - second);
        fuel::pay_commission(token, inviter2, second);
    }
    amount
}

/// THE START OF A TRANSACTION, for its payer: when the fuel on record is
/// under `needs` (what a block's CPU costs) its escrow is read, once, and
/// taken.
pub fn prepare(config: &BillingConfig, payer: &Payer, needs: u64) {
    load(payer);
    let look = with(|m| {
        let bal = &m[payer];
        !bal.looked && bal.spendable() < needs as i128
    });
    if look {
        take_escrow(config.token, payer);
    }
}

/// Adds a charge for disk taken from the market without asking whether
/// the payer can pay it: `settle`, which follows, asks for everything at
/// once.
pub fn charge(account: AccountNumber, sub: Option<String>, cost: u64) {
    with(|m| {
        let bal = m.entry((account, sub)).or_default();
        bal.delta -= cost as i128;
        bal.disk_cost += cost as i128;
    });
}

/// Adds a charge for bandwidth or CPU.
///
/// THE CHARGE FOR THE TRANSACTION'S SIZE IS ASKED FOR AT ONCE: it is the
/// first charge of the transaction's end, and a payer that cannot pay
/// for its bytes is refused there. When the fuel on record does not
/// cover it and the escrow was not read at this transaction's start,
/// the escrow is read here, once (a refill). The CPU charge is not
/// asked for here: settlement asks for everything.
pub fn charge_rate(
    token: TID,
    resource: ResourceType,
    account: AccountNumber,
    sub: Option<String>,
    cost: u64,
) {
    let payer = (account, sub);
    with(|m| {
        let bal = m.entry(payer.clone()).or_default();
        // (`delta` is the true sum, in 128 bits. The two costs are what
        // the payer's billing event says, in 64: one that passes them
        // fails the transaction.)
        bal.delta -= cost as i128;
        match resource {
            ResourceType::Net => bal.net_cost = add_or_fail(bal.net_cost, cost, "billed cost"),
            ResourceType::Cpu => bal.cpu_cost = add_or_fail(bal.cpu_cost, cost, "billed cost"),
            ResourceType::Disk => abort_message("disk is charged at settlement"),
        }
    });
    if resource != ResourceType::Net {
        return;
    }
    load(&payer);
    if with(|m| m[&payer].covered()) {
        return;
    }
    if !with(|m| m[&payer].looked) {
        take_escrow(token, &payer);
    }
    if !with(|m| m[&payer].covered()) {
        insufficient(payer.0, payer.1);
    }
}

/// The account did something to its disk by an action of its own: it is
/// one of this transaction's payers, and is told.
pub fn acted(account: AccountNumber, sub: Option<String>) {
    with(|m| m.entry((account, sub)).or_default().acted = true);
}

/// What giving reserved disk back paid (`sell_disk`).
pub fn refund(account: AccountNumber, sub: Option<String>, amount: u64) {
    with(|m| {
        let bal = m.entry((account, sub)).or_default();
        bal.delta += amount as i128;
        bal.disk_cost -= amount as i128;
    });
}

/// What the payer used of a rate-limited resource, for its billing event.
///
/// NEITHER SUM CAN PASS 64 BITS, so each is a plain one. This is called
/// from one place (`bill_rate_limited`), and every amount it is handed
/// was first added to the use of its block, a checked sum of 64 bits
/// (`RateLimitPricing::consume`: nanoseconds as they are, bytes as bits,
/// 8 times as many). These sums live for one transaction, which is in
/// one block: each is at most that block's sum. (`amount` is not below
/// zero: it is an unsigned figure that fitted 63 bits, `to_i64`.)
pub fn used(account: AccountNumber, sub: Option<String>, resource: ResourceType, amount: i64) {
    with(|m| {
        let bal = m.entry((account, sub)).or_default();
        match resource {
            ResourceType::Net => bal.net_bytes += amount as u64,
            ResourceType::Cpu => bal.cpu_ns += amount as u64,
            ResourceType::Disk => abort_message("storage is told once, at settlement"),
        }
    });
}

/// What the payer's transaction stored, as the node counted it, for its
/// billing event.
pub fn stored(account: AccountNumber, sub: Option<String>, storage: &StorageUsage) {
    with(|m| {
        let bal = m.entry((account, sub)).or_default();
        bal.disk_added = storage.objectiveAdded;
        bal.disk_removed = storage.objectiveRemoved;
        bal.write_only_bytes = storage.writeOnlyAdded;
    });
}

/// Returns whether the payer is one of this transaction's: it was billed
/// to (its credit was read, its escrow perhaps taken) or charged.
pub fn has_pending(account: AccountNumber, sub: Option<String>) -> bool {
    with(|m| m.contains_key(&(account, sub)))
}

/// What the payer can still spend in this transaction: its credit less
/// what the transaction has cost so far.
pub fn get_available(payer: &Payer) -> u64 {
    load(payer);
    // (A refund can take it past the 64 bits fuel is kept in.)
    with(|m| narrow_or_fail(m[payer].spendable().max(0) as u128, "fuel"))
}

/// Empties the account's reserve named `sub` into its main fuel: what
/// waits in the reserve's escrow and what is in its row, which goes. The
/// reserve must have nothing pending in this transaction. Returns what
/// was moved.
///
/// [DB WRITE] The rows of fuel and the reserve's escrow row are the
/// system's own, written and freed (see the head of this file).
pub fn close_reserve(token: TID, account: AccountNumber, sub: String) -> u64 {
    let reserve = Credit::get(account, &sub);
    let sub = Some(sub);
    let address = fuel::fuel(account, &sub);
    let waiting = fuel::balance(token, address.clone());
    if waiting == 0 && reserve.is_none() {
        return 0;
    }
    let total = waiting
        .checked_add(reserve.as_ref().map_or(0, |r| r.credit))
        .unwrap_or_else(|| abort_message("fuel overflow"));
    // (The reserve's row is as the database has it: the caller has seen
    // that it is not one of this transaction's payers, `has_pending`.)

    let main = (account, None);
    load(&main);
    let credit = with(|m| {
        let bal = m.get_mut(&main).unwrap();
        let credit = bal
            .credit
            .unwrap()
            .checked_add(total)
            .unwrap_or_else(|| abort_message("fuel overflow"));
        if total > 0 {
            bal.credit = Some(credit);
            bal.row = true;
        }
        credit
    });
    let _own = OwnWrite::begin();
    if total > 0 {
        account::update(account, |row| row.fuel = credit);
        account::write(account, false);
    }
    if waiting > 0 {
        fuel::transfer(token, address, fuel::own(), waiting);
    }
    if let Some(reserve) = reserve {
        reserve.remove();
    }
    total
}

/// What settling did to one payer, for its billing event.
pub struct Closed {
    pub account: AccountNumber,
    /// Charged to one of the account's named reserves.
    pub reserve: bool,
    pub net_bytes: u64,
    pub cpu_ns: u64,
    /// The billed bytes its writes added to objective state and removed,
    /// and those it wrote to the write-only database.
    pub disk_added: u64,
    pub disk_removed: u64,
    pub write_only_bytes: u64,
    /// What each cost; for disk, the one charge for a net increase or
    /// (negative) the one refund for a net decrease.
    pub net_cost: u64,
    pub cpu_cost: u64,
    pub disk_cost: i64,
    /// What the transaction cost the payer in all; negative when it was
    /// refunded more than it was charged.
    pub cost: i64,
    /// The fuel that remains.
    pub credit: u64,
    /// The account's choice of billing events.
    pub events: u8,
    /// What the transaction did to the account's disk, and the account's
    /// disk after it: bytes reserved, bytes paid for, the cost basis and
    /// the cost in use.
    pub moved: Moved,
    pub reserved: u64,
    pub paid: u64,
    pub cost_basis: u64,
    pub cost_in_use: u64,
}

#[derive(Default)]
pub struct Settled {
    pub closed: Vec<Closed>,
    // (The three sums are over the transaction's payers, of 64-bit
    // figures: in 128 bits they cannot wrap. `billing::reconcile` narrows
    // what they come to.)
    /// Charged for records in the history: the fee receiver's.
    pub history_fees: u128,
    /// Taken off bandwidth and CPU charges: not the fee receiver's.
    pub discounts: u128,
    /// Added to what payers owe their inviters: not the fee receiver's.
    pub commissions: u128,
}

/// Closes the transaction's accounts: every payer's row is written once,
/// with what the transaction cost it taken off its fuel and what it did
/// to its disk. A payer whose fuel does not cover its charges is refilled
/// from its escrow first; one that still cannot pay stops the transaction.
///
/// After this nothing can be charged to a user in this transaction.
pub fn settle(config: Option<&BillingConfig>) -> Settled {
    let Some(config) = config else {
        drain_cache(&BALANCES);
        return Settled::default();
    };
    let mut settled = Settled::default();
    let payers: Vec<Payer> = with(|m| {
        m.iter()
            .filter(|(_, b)| b.touched())
            .map(|(p, _)| p.clone())
            .collect()
    });

    // 1. What depends on the account's choice of billing events: the
    //    price of a record in the history, and the discount for none.
    //    (Kept for each payer: its events, the price of its record,
    //    what it was let off.)
    let mut events_of = Vec::with_capacity(payers.len());
    for payer in &payers {
        let events = account::get(payer.0).events;
        let (mut record, mut off) = (0u64, 0u64);
        if events & BILLING_HISTORY != 0 && config.history_price > 0 {
            with(|m| m.get_mut(payer).unwrap().delta -= config.history_price as i128);
            settled.history_fees += config.history_price as u128;
            record = config.history_price;
        }
        if events & BILLING_QUIET != 0 && config.quiet_discount_ppm > 0 {
            off = with(|m| {
                let bal = m.get_mut(payer).unwrap();
                let rate = bal.net_cost as u128 + bal.cpu_cost as u128;
                // (At most `rate`, the discount's rate being at most
                // 1,000,000, `BillingConfig::set_params`; and `rate`, a
                // sum of two 64-bit costs, can pass 64 bits.)
                let off = narrow_or_fail(
                    rate * config.quiet_discount_ppm as u128 / 1_000_000,
                    "billed cost",
                );
                bal.delta += off as i128;
                off
            });
            settled.discounts += off as u128;
        }
        events_of.push((events, record, off));
    }

    // 2. A payer its credit does not cover: what was bought for it since
    //    it was last looked at is taken now.
    for payer in &payers {
        load(payer);
        if !with(|m| m[payer].covered()) {
            take_escrow(config.token, payer);
        }
    }
    if let Some(payer) = with(|m| m.iter().find(|(_, b)| !b.covered()).map(|(p, _)| p.clone())) {
        insufficient(payer.0, payer.1);
    }

    // 3. The accounts are closed, and each row is written.
    //    (`touched` payers only: one that was merely looked at keeps its
    //    fuel. All of this is after `Transact` read what the transaction
    //    stored: nobody is charged for these rows.)
    let mut balances = drain_cache(&BALANCES);
    for (payer, (events, record, off)) in payers.into_iter().zip(events_of) {
        let bal = balances.remove(&payer).unwrap();
        // (Not below zero: step 2 refused a payer that is not covered.
        // Past 64 bits, after a refund: the fuel is not written short.)
        let credit =
            u64::try_from(bal.spendable()).unwrap_or_else(|_| abort_message("fuel overflow"));
        // (Told once for the account, with the first of its payers.)
        let moved = account::take_moved(payer.0);
        // THE COMMISSION, for a payer whose account has an inviter: the
        // commission rate of the FEES this payer's transaction adds to
        // what the fee receiver is owed (bandwidth and CPU less what it
        // was let off, the price of its record, the surge fee on the
        // disk it took), rounded down. Never of the curve's price for
        // disk, which is collateral and comes back on a give-back. It is
        // a figure in the account's own row, the row this transaction
        // read at its start and writes below: no row more, no token.
        if config.commission_ppm > 0 && account::get(payer.0).inviter.value != 0 {
            // (`off` is a part of the two costs it is taken from, see
            // step 1. The sum of four 64-bit figures can pass 64 bits, and
            // the commission is at most that sum, its rate being at most
            // 1,000,000.)
            let fees = bal.net_cost as u128 + bal.cpu_cost as u128 - off as u128
                + record as u128
                + moved.surge as u128;
            let commission = narrow_or_fail(
                fees * config.commission_ppm as u128 / 1_000_000,
                "commission",
            );
            if commission > 0 {
                account::update(payer.0, |row| {
                    row.commission = row
                        .commission
                        .checked_add(commission)
                        .unwrap_or_else(|| abort_message("commission overflow"))
                });
                settled.commissions += commission as u128;
            }
        }
        match &payer.1 {
            // An account's fuel is in its account row, written below
            // with whatever else of it changed.
            None => account::update(payer.0, |row| row.fuel = credit),
            Some(sub) => {
                let row = Credit {
                    account: payer.0,
                    reserve: res_sub_tag(sub),
                    credit,
                };
                if credit == 0 {
                    // A named reserve is not kept when it is empty.
                    if bal.row {
                        row.remove();
                    }
                } else if !bal.row || bal.delta != 0 {
                    row.put();
                }
            }
        }
        let disk = account::get(payer.0);
        settled.closed.push(Closed {
            account: payer.0,
            reserve: payer.1.is_some(),
            net_bytes: bal.net_bytes,
            cpu_ns: bal.cpu_ns,
            disk_added: bal.disk_added,
            disk_removed: bal.disk_removed,
            write_only_bytes: bal.write_only_bytes,
            net_cost: bal.net_cost,
            cpu_cost: bal.cpu_cost,
            disk_cost: i64::try_from(bal.disk_cost)
                .unwrap_or_else(|_| abort_message("billed cost overflow")),
            cost: i64::try_from(-bal.delta)
                .unwrap_or_else(|_| abort_message("billed cost overflow")),
            credit,
            events,
            moved,
            reserved: disk.reserved,
            paid: disk.paid,
            cost_basis: disk.cost_basis,
            cost_in_use: disk.cost_in_use,
        });
    }
    // 4. Every account row that changed: once.
    account::write_all();
    settled
}
