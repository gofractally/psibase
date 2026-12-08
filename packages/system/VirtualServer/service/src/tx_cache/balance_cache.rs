//! Each payer's prepaid credit in the running transaction
//! (gofractally/psibase#2408).
//!
//! A payer's credit is a figure in this service's own row (`Credit`). A
//! transaction's charges and refunds are added up here and the row is
//! written once, when the transaction is settled: the token service is not
//! entered for a transaction that its payer's credit covers.
//!
//! Fuel is bought by a `tokens` transfer into the payer's fuel escrow,
//! which this service is not told about. What waits there is taken WHOLE,
//! in one transfer into this service's own balance, and added to the
//! credit (`take_escrow`), at three points and nowhere else:
//!
//! * before the transaction runs, when the credit is under the floor
//!   (`prepare`);
//! * when a charge is not covered by the credit, before anything is
//!   refused (`charge_checked`, `settle`);
//! * when the payer asks (`refresh_res`), or closes a reserve.
//!
//! The credit row is written through when an escrow is taken, in the same
//! action as the transfer: tokens never rest in this service's balance
//! without the row that says whose they are.
//!
//! Disk taken from the market by what a transaction stored is charged
//! when the transaction is settled (gofractally/psibase#2437,
//! gofractally/psibase#2445): the charge is added here (`charge`) and the
//! payer's ability to pay it is checked with the rest in `settle`.
//! `buy_disk` charges inside its action and asks at once
//! (`charge_disk_checked`); `sell_disk` credits (`refund`).
//!
//! WHO PAYS FOR A CREDIT ROW: nobody. Where an escrow somebody paid for is
//! taken while the transaction's actions run, the row and the transfer are
//! bracketed as the system's own (`Transact::systemWrite`), and a named
//! reserve's row is freed the same way: `Transact` leaves what is stored
//! between the two calls out of what the payer stored. What settlement
//! writes comes after `Transact` read the transaction's storage and is
//! nobody's either. So taking an escrow never changes what the
//! transaction costs its payer.

use crate::fuel;
use crate::resource_type::ResourceType;
use crate::tables::credit::{reserve_key, BILLING_HISTORY, BILLING_QUIET};
use crate::tables::tables::{BillingConfig, Credit, UserSettings};
use crate::tx_cache::{drain_cache, with_cache};
use psibase::services::token_types::TID;
use psibase::services::transact::Wrapper as Transact;
use psibase::{abort_message, AccountNumber, ServiceWrapper, StorageUsage};
use std::cell::RefCell;
use std::collections::BTreeMap;

pub type Payer = (AccountNumber, Option<String>);

#[derive(Clone, Default)]
struct Balance {
    /// The figure in the payer's credit row, with what was taken from its
    /// escrow since. `None`: the row has not been read in this transaction.
    credit: Option<u64>,
    /// Whether the row is in the database.
    row: bool,
    /// The row's `events`.
    events: u8,
    /// The escrow was looked at because the credit was under the floor:
    /// that is done once a transaction.
    looked: bool,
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

/// Reads the payer's credit row, once a transaction: ONE GET of this
/// service's own table.
fn load(payer: &Payer) {
    if with(|m| m.get(payer).is_some_and(|b| b.credit.is_some())) {
        return;
    }
    let row = Credit::get(payer.0, &payer.1);
    with(|m| {
        let bal = m.entry(payer.clone()).or_default();
        bal.row = row.is_some();
        bal.events = row.as_ref().map_or(0, |r| r.events);
        bal.credit = Some(row.map_or(0, |r| r.credit));
    });
}

/// Takes ALL that waits in the payer's fuel escrow into its credit: one
/// read of the escrow's row and, if it holds anything, one `tokens`
/// transfer into this service's own balance. Returns what was taken.
///
/// [DB WRITE] The credit row is written here, as the system's own when
/// it is new (see the head of this file). The fuel escrow of an account
/// keeps its row at zero; a named reserve's goes with its last unit, and
/// is freed as the system's own as well.
pub fn take_escrow(token: TID, payer: &Payer) -> u64 {
    load(payer);
    with(|m| m.get_mut(payer).unwrap().looked = true);
    let address = fuel::fuel(payer.0, &payer.1);
    let amount = fuel::balance(token, address.clone());
    if amount == 0 {
        return 0;
    }
    let (credit, events, had_row) = with(|m| {
        let bal = m.get_mut(payer).unwrap();
        let credit = bal
            .credit
            .unwrap()
            .checked_add(amount)
            .unwrap_or_else(|| abort_message("credit overflow"));
        let had_row = bal.row;
        bal.credit = Some(credit);
        bal.row = true;
        (credit, bal.events, had_row)
    });
    let row = Credit {
        account: payer.0,
        reserve: reserve_key(&payer.1),
        credit,
        events,
    };
    // A new credit row, and a reserve's escrow row that the transfer
    // frees, are the system's own. (Inside `setBillableAcc` and
    // `useNetSys`, and at settlement, `Transact` counts everything as the
    // system's already, and the two calls change nothing.)
    let system = !had_row || payer.1.is_some();
    if system {
        Transact::call().systemWrite(true);
    }
    row.put();
    fuel::transfer(token, address, fuel::own(), amount);
    if system {
        Transact::call().systemWrite(false);
    }
    amount
}

/// Before the payer's transaction runs: its credit is read, and if that is
/// under the floor its escrow is looked at, once, and taken.
pub fn prepare(config: &BillingConfig, payer: &Payer) {
    load(payer);
    let look = with(|m| {
        let bal = &m[payer];
        !bal.looked && bal.spendable() < config.floor as i128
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

/// Adds a charge for bandwidth or CPU and aborts if the payer's credit,
/// with what waits in its escrow if the credit alone is not enough, does
/// not cover everything charged so far.
pub fn charge_checked(
    token: TID,
    resource: ResourceType,
    account: AccountNumber,
    sub: Option<String>,
    cost: u64,
) {
    let payer = (account, sub);
    with(|m| {
        let bal = m.entry(payer.clone()).or_default();
        bal.delta -= cost as i128;
        match resource {
            ResourceType::Net => bal.net_cost += cost,
            ResourceType::Cpu => bal.cpu_cost += cost,
            ResourceType::Disk => abort_message("disk is charged where no escrow can be taken"),
        }
    });
    load(&payer);
    if with(|m| m[&payer].covered()) {
        return;
    }
    take_escrow(token, &payer);
    if !with(|m| m[&payer].covered()) {
        insufficient(payer.0, payer.1);
    }
}

/// A charge for disk bought inside an action (`buy_disk`): added, and the
/// payer's ability to pay everything charged so far is asked at once, its
/// escrow taken first if its credit alone does not cover it.
pub fn charge_disk_checked(token: TID, account: AccountNumber, sub: Option<String>, cost: u64) {
    let payer = (account, sub);
    charge(payer.0, payer.1.clone(), cost);
    load(&payer);
    if with(|m| m[&payer].covered()) {
        return;
    }
    take_escrow(token, &payer);
    if !with(|m| m[&payer].covered()) {
        insufficient(payer.0, payer.1);
    }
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
pub fn used(account: AccountNumber, sub: Option<String>, resource: ResourceType, amount: i64) {
    with(|m| {
        let bal = m.entry((account, sub)).or_default();
        match resource {
            ResourceType::Net => bal.net_bytes = bal.net_bytes.saturating_add(amount as u64),
            ResourceType::Cpu => bal.cpu_ns = bal.cpu_ns.saturating_add(amount as u64),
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
    with(|m| m[payer].spendable().max(0) as u64)
}

/// The account's choice of billing events is being changed to `events`,
/// in its main row, which the caller writes.
pub fn set_events(account: AccountNumber, events: u8) -> Credit {
    let payer = (account, None);
    load(&payer);
    with(|m| {
        let bal = m.get_mut(&payer).unwrap();
        bal.events = events;
        bal.row = true;
        Credit {
            account,
            reserve: String::new(),
            credit: bal.credit.unwrap(),
            events,
        }
    })
}

/// Empties the account's reserve named `sub` into its main credit: what
/// waits in the reserve's escrow and what is in its credit row, which goes.
/// The reserve must have nothing pending in this transaction. Returns what
/// was moved.
///
/// [DB WRITE] Rows of credit and the reserve's escrow row are the
/// system's own, written and freed (see the head of this file).
pub fn close_reserve(token: TID, account: AccountNumber, sub: String) -> u64 {
    let sub = Some(sub);
    let address = fuel::fuel(account, &sub);
    let waiting = fuel::balance(token, address.clone());
    let reserve = Credit::get(account, &sub);
    if waiting == 0 && reserve.is_none() {
        return 0;
    }
    let total = waiting
        .checked_add(reserve.as_ref().map_or(0, |r| r.credit))
        .unwrap_or_else(|| abort_message("credit overflow"));
    // (The reserve's row is as the database has it: the caller has seen
    // that it is not one of this transaction's payers, `has_pending`.)

    let main = (account, None);
    load(&main);
    let row = with(|m| {
        let bal = m.get_mut(&main).unwrap();
        let credit = bal
            .credit
            .unwrap()
            .checked_add(total)
            .unwrap_or_else(|| abort_message("credit overflow"));
        if total > 0 {
            bal.credit = Some(credit);
            bal.row = true;
        }
        Credit {
            account,
            reserve: String::new(),
            credit,
            events: bal.events,
        }
    });
    Transact::call().systemWrite(true);
    if total > 0 {
        row.put();
    }
    if waiting > 0 {
        fuel::transfer(token, address, fuel::own(), waiting);
    }
    if let Some(reserve) = reserve {
        reserve.remove();
    }
    Transact::call().systemWrite(false);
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
    /// The credit that remains.
    pub credit: u64,
    /// The account's choice of billing events.
    pub events: u8,
}

#[derive(Default)]
pub struct Settled {
    pub closed: Vec<Closed>,
    /// Charged for records in the history: the fee receiver's.
    pub history_fees: u64,
    /// Taken off bandwidth and CPU charges: not the fee receiver's.
    pub discounts: u64,
}

/// Closes the transaction's accounts: every payer's credit row is written
/// once, with what the transaction cost it taken off. A payer whose credit
/// does not cover its charges has its escrow taken first; one that still
/// cannot pay stops the transaction.
///
/// After this nothing can be charged to a user in this transaction.
pub fn settle(config: Option<&BillingConfig>) -> Settled {
    let Some(config) = config else {
        drain_cache(&BALANCES);
        return Settled::default();
    };
    let mut settled = Settled::default();
    let payers: Vec<Payer> =
        with(|m| m.iter().filter(|(_, b)| b.touched()).map(|(p, _)| p.clone()).collect());

    // 1. What depends on the account's choice of billing events: the
    //    price of a record in the history, and the discount for none.
    let mut events_of = Vec::with_capacity(payers.len());
    for payer in &payers {
        let main = (payer.0, None);
        load(&main);
        let events = with(|m| m[&main].events);
        events_of.push(events);
        if events & BILLING_HISTORY != 0 && config.history_price > 0 {
            with(|m| m.get_mut(payer).unwrap().delta -= config.history_price as i128);
            settled.history_fees += config.history_price;
        }
        if events & BILLING_QUIET != 0 && config.quiet_discount_ppm > 0 {
            let off = with(|m| {
                let bal = m.get_mut(payer).unwrap();
                let rate = bal.net_cost as u128 + bal.cpu_cost as u128;
                let off = (rate * config.quiet_discount_ppm as u128 / 1_000_000) as u64;
                bal.delta += off as i128;
                off
            });
            settled.discounts += off;
        }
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
    //    (`touched` payers only: one that was merely looked at keeps its row.)
    let mut balances = drain_cache(&BALANCES);
    for (payer, events) in payers.into_iter().zip(events_of) {
        let bal = balances.remove(&payer).unwrap();
        let credit = bal.spendable() as u64;
        let row = Credit {
            account: payer.0,
            reserve: reserve_key(&payer.1),
            credit,
            events: bal.events,
        };
        // (All of this is after `Transact` read what the transaction
        // stored: nobody is charged for these rows.)
        if payer.1.is_some() && credit == 0 {
            // A named reserve is not kept when it is empty.
            if bal.row {
                row.remove();
            }
        } else if bal.row {
            // The row exists and keeps its size.
            if bal.delta != 0 {
                row.put();
            }
        } else if credit > 0 {
            // Refunded more than it was charged, with no row yet.
            row.put();
        }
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
            disk_cost: i64::try_from(bal.disk_cost).unwrap_or_else(|_| abort_message("billed cost overflow")),
            cost: i64::try_from(-bal.delta).unwrap_or_else(|_| abort_message("billed cost overflow")),
            credit,
            events,
        });
    }
    settled
}
