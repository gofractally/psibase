//! What each payer's fuel has been charged and refunded in the running
//! transaction, settled against the fuel escrows once, at its end.
//!
//! Fuel is bought by a `tokens2` transfer this service is not told about,
//! so what is known of a payer's balance is a reading, taken when a balance
//! was last needed. A reading can only be too low: nobody but this service
//! takes fuel out of an escrow, and what this service moves itself is
//! applied to the reading (`moved`). So a reading that covers the charges
//! proves they are covered, and one that does not is taken again before
//! anything is refused.
//!
//! Disk is charged while the service that writes is running, which may be
//! `tokens2` itself, and `tokens2` cannot be called from inside its own
//! action. So a disk charge never reads: it is added up here, and the
//! payer's ability to pay it is checked at the next point where reading is
//! safe, at the latest when the transaction is settled.

use crate::fuel;
use crate::tables::tables::UserSettings;
use psibase::services::token_types::TID;
use crate::tx_cache::{drain_cache, with_cache};
use psibase::services::token_types::Quantity;
use psibase::{AccountNumber, abort_message};
use std::cell::RefCell;
use std::collections::HashMap;

pub type Payer = (AccountNumber, Option<String>);

#[derive(Clone, Copy, Default)]
struct Balance {
    /// What the escrow held when it was last read.
    known: Option<u64>,
    /// Refunds less charges in this transaction.
    delta: i128,
}

impl Balance {
    fn covered(self) -> bool {
        self.delta >= 0 || self.known.is_some_and(|known| known as i128 + self.delta >= 0)
    }
}

thread_local! {
    static BALANCES: RefCell<Option<HashMap<Payer, Balance>>> =
        RefCell::new(Some(HashMap::new()));
}

fn with<R>(f: impl FnOnce(&mut HashMap<Payer, Balance>) -> R) -> R {
    with_cache(&BALANCES, f)
}

/// Reads the payer's fuel escrow. Calls `tokens2`: not for use while a
/// disk write is being billed. `token` is the billing token, from the
/// billing configuration the caller has already read.
fn live(token: TID, (account, sub): &Payer) -> u64 {
    fuel::balance(token, fuel::fuel(*account, sub))
}

pub fn insufficient(account: AccountNumber, sub: Option<String>) -> ! {
    let who = UserSettings::to_sub_account_key(account, sub);
    abort_message(&format!("{} has insufficient resource balance", who))
}

/// Adds a charge without asking whether the payer can pay it: for disk,
/// which is billed where `tokens2` may not be called.
pub fn charge(account: AccountNumber, sub: Option<String>, cost: u64) {
    with(|m| m.entry((account, sub)).or_default().delta -= cost as i128);
}

/// Adds a charge and aborts if the payer's fuel, read again if what is
/// known of it is not enough, does not cover everything charged so far.
pub fn charge_checked(token: TID, account: AccountNumber, sub: Option<String>, cost: u64) {
    charge(account, sub.clone(), cost);
    let payer = (account, sub);
    if with(|m| m[&payer].covered()) {
        return;
    }
    let known = live(token, &payer);
    let covered = with(|m| {
        let bal = m.get_mut(&payer).unwrap();
        bal.known = Some(known);
        bal.covered()
    });
    if !covered {
        insufficient(payer.0, payer.1);
    }
}

pub fn refund(account: AccountNumber, sub: Option<String>, amount: u64) {
    with(|m| m.entry((account, sub)).or_default().delta += amount as i128);
}

/// Returns whether the payer already has a pending accrual in this tx.
pub fn has_pending(account: AccountNumber, sub: Option<String>) -> bool {
    with(|m| m.contains_key(&(account, sub)))
}

/// What the payer can still spend, by the last reading of its fuel; the
/// fuel is read if it has not been in this transaction.
pub fn get_available(token: TID, account: AccountNumber, sub: Option<String>) -> Quantity {
    let payer = (account, sub);
    let known = match with(|m| m.get(&payer).and_then(|b| b.known)) {
        Some(known) => known,
        None => live(token, &payer),
    };
    with(|m| {
        let bal = m.entry(payer).or_default();
        bal.known = Some(known);
        Quantity::new((known as i128 + bal.delta).max(0) as u64)
    })
}

/// Reads the payer's fuel again: something may have been transferred into
/// it since it was last read.
pub fn refresh(token: TID, account: AccountNumber, sub: Option<String>) {
    let payer = (account, sub);
    let known = live(token, &payer);
    with(|m| m.entry(payer).or_default().known = Some(known));
}

/// This service moved `delta` into (or, negative, out of) the payer's fuel
/// itself, outside settlement: the reading follows.
pub fn moved(account: AccountNumber, sub: Option<String>, delta: i128) {
    with(|m| {
        if let Some(bal) = m.get_mut(&(account, sub)) {
            if let Some(known) = bal.known {
                bal.known = Some((known as i128 + delta).max(0) as u64);
            }
        }
    });
}

/// Every payer with what it is owed (positive) or owes (negative), and
/// whether the last reading of its fuel covers what it owes.
pub fn drain_balances() -> Vec<(Payer, i128, bool)> {
    drain_cache(&BALANCES)
        .into_iter()
        .map(|(payer, b)| (payer, b.delta, b.covered()))
        .collect()
}
