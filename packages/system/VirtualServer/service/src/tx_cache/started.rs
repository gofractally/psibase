//! The transaction this service was started with (`startTransaction`),
//! and what the service stores itself while that transaction's actions
//! run.
//!
//! THE STRETCH is from the return of `startTransaction` to the call of
//! `endTransaction`. Inside it the transaction's actions run, with the
//! checks of their authority, and `transact` takes the one call back of
//! the billing interface (`transact::setTransactionLimits`) from this
//! service. A transaction this service was not started with (a boot's,
//! the one that names it) has no stretch: nothing here is kept for it.
//!
//! WHAT THIS SERVICE STORES ITSELF INSIDE A USER'S ACTION IS NOBODY'S
//! CHARGE: a row of fuel made when an escrow is taken, the escrow's row a
//! transfer frees, the rows a commission makes, an account row made for
//! an inviter. `transact` tells what each root action stored and marks
//! nothing of it as the system's (the two calls of the billing interface
//! are all it makes), so those bytes arrive in their action's figure.
//! This service MEASURES EACH SUCH WRITE ITSELF, with the node's counters
//! before it and after it (`OwnWrite`), and at the end takes each off the
//! figure of the root action it was made in and adds it to the system's
//! (`taken_off`). The token service's rows a transfer of this service
//! writes are inside the measure, as they were inside the bracket
//! `transact` kept before.
//!
//! WHICH ROOT ACTION a write was made in is worked out from the readings
//! alone: the counters at the return of `startTransaction` (`begin`), and
//! what `transact` says each root action stored, give the counters at
//! the return of each root action; a write belongs to the first action
//! whose return is not before the write's end. One reading a transaction
//! for that, and two for each write measured; no call and no row.
//!
//! READING THE COUNTERS IS A PRIVILEGE of this service
//! (`kvGetStorageUsage`). A billing service without it counts its own
//! rows with `psibase::storage_cost` instead.

use psibase::{kv_get_storage_usage, AccountNumber, StorageUsage};
use std::cell::{Cell, RefCell};

/// What `startTransaction` was handed and the end needs.
#[derive(Clone, Copy)]
pub struct Started {
    pub payer: AccountNumber,
    /// The length of the packed transaction
    pub net_bytes: u32,
    /// The gas the transaction states for the checks of its claims
    pub claim_gas: u64,
    /// The node's counters at the return of `startTransaction`
    at: StorageUsage,
}

/// A write of this service's own, measured: the counters when it was
/// done, and what it stored.
struct Measured {
    end: StorageUsage,
    stored: StorageUsage,
}

thread_local! {
    static STARTED: Cell<Option<Started>> = const { Cell::new(None) };
    static OWN: RefCell<Vec<Measured>> = const { RefCell::new(Vec::new()) };
    // Measures open, one inside another, and the reading the first began at
    static OPEN: Cell<u32> = const { Cell::new(0) };
    static OPENED_AT: Cell<Option<StorageUsage>> = const { Cell::new(None) };
}

fn since(now: &StorageUsage, earlier: &StorageUsage) -> StorageUsage {
    StorageUsage {
        objectiveAdded: now.objectiveAdded.wrapping_sub(earlier.objectiveAdded),
        objectiveRemoved: now.objectiveRemoved.wrapping_sub(earlier.objectiveRemoved),
        writeOnlyAdded: now.writeOnlyAdded.wrapping_sub(earlier.writeOnlyAdded),
        writeOnlyRemoved: now.writeOnlyRemoved.wrapping_sub(earlier.writeOnlyRemoved),
    }
}

fn plus(a: &StorageUsage, b: &StorageUsage) -> StorageUsage {
    StorageUsage {
        objectiveAdded: a.objectiveAdded.wrapping_add(b.objectiveAdded),
        objectiveRemoved: a.objectiveRemoved.wrapping_add(b.objectiveRemoved),
        writeOnlyAdded: a.writeOnlyAdded.wrapping_add(b.writeOnlyAdded),
        writeOnlyRemoved: a.writeOnlyRemoved.wrapping_add(b.writeOnlyRemoved),
    }
}

fn nothing(stored: &StorageUsage) -> bool {
    stored.objectiveAdded == 0
        && stored.objectiveRemoved == 0
        && stored.writeOnlyAdded == 0
        && stored.writeOnlyRemoved == 0
}

/// Whether every counter of `a` is at most that of `b`: `a` was read no
/// later than `b`, where anything was stored between the two.
fn not_after(a: &StorageUsage, b: &StorageUsage) -> bool {
    a.objectiveAdded <= b.objectiveAdded
        && a.objectiveRemoved <= b.objectiveRemoved
        && a.writeOnlyAdded <= b.writeOnlyAdded
        && a.writeOnlyRemoved <= b.writeOnlyRemoved
}

/// THE STRETCH BEGINS: the last thing `startTransaction` does. One
/// reading of the node's counters.
pub fn begin(payer: AccountNumber, net_bytes: u32, claim_gas: u64) {
    OWN.with_borrow_mut(|own| own.clear());
    OPEN.with(|open| open.set(0));
    OPENED_AT.with(|at| at.set(None));
    STARTED.with(|started| {
        started.set(Some(Started {
            payer,
            net_bytes,
            claim_gas,
            at: kv_get_storage_usage(),
        }))
    });
}

/// Whether the transaction's actions are running, in a transaction this
/// service was started with: then, and only then, `transact` takes
/// `setTransactionLimits` from it, and its own writes are measured.
pub fn in_stretch() -> bool {
    STARTED.with(|started| started.get().is_some())
}

/// THE STRETCH ENDS: the first thing `endTransaction` does. What the
/// transaction was started with, or nothing where this service was not
/// started in it.
pub fn end() -> Option<Started> {
    STARTED.with(|started| started.take())
}

/// A WRITE OF THIS SERVICE'S OWN, from `begin` until it is dropped. Inside
/// the stretch it is measured; outside (in `startTransaction` and in
/// `endTransaction`, where `transact` counts everything as the system's
/// already) it does nothing and reads nothing.
pub struct OwnWrite(bool);

impl OwnWrite {
    pub fn begin() -> OwnWrite {
        if !in_stretch() {
            return OwnWrite(false);
        }
        let open = OPEN.with(|open| open.replace(open.get() + 1));
        if open == 0 {
            OPENED_AT.with(|at| at.set(Some(kv_get_storage_usage())));
        }
        OwnWrite(true)
    }
}

impl Drop for OwnWrite {
    fn drop(&mut self) {
        if !self.0 {
            return;
        }
        let open = OPEN.with(|open| {
            open.set(open.get() - 1);
            open.get()
        });
        if open != 0 {
            return;
        }
        let Some(begin) = OPENED_AT.with(|at| at.take()) else {
            return;
        };
        let end = kv_get_storage_usage();
        let stored = since(&end, &begin);
        if !nothing(&stored) {
            OWN.with_borrow_mut(|own| own.push(Measured { end, stored }));
        }
    }
}

/// WHAT THE TRANSACTION'S ACTIONS STORED WITHOUT THIS SERVICE'S OWN
/// WRITES, and the system's bytes with them: `by_action` and `system`
/// are what `transact` told (`endTransaction`), `started` what `end`
/// returned. Each measured write is taken off the figure of the root
/// action it was made in, never below nothing, and what was taken is
/// added to the system's: no byte is counted twice and none is lost.
pub fn taken_off(
    started: &Started,
    mut by_action: Vec<StorageUsage>,
    mut system: StorageUsage,
) -> (Vec<StorageUsage>, StorageUsage) {
    let own = OWN.with_borrow_mut(std::mem::take);
    if own.is_empty() || by_action.is_empty() {
        return (by_action, system);
    }
    // The counters at the return of each root action. (Everything
    // `transact` counts as the system's inside its window is stored
    // before the return of `startTransaction`.)
    let mut returned = Vec::with_capacity(by_action.len());
    let mut at = started.at;
    for part in &by_action {
        at = plus(&at, part);
        returned.push(at);
    }
    for write in own {
        // (A write made after the last root action returned, in a call
        // `transact` makes before the end, is the system's by
        // `transact`'s own count: nothing to take off.)
        let Some(index) = returned.iter().position(|at| not_after(&write.end, at)) else {
            continue;
        };
        let part = &mut by_action[index];
        let taken = StorageUsage {
            objectiveAdded: write.stored.objectiveAdded.min(part.objectiveAdded),
            objectiveRemoved: write.stored.objectiveRemoved.min(part.objectiveRemoved),
            writeOnlyAdded: write.stored.writeOnlyAdded.min(part.writeOnlyAdded),
            writeOnlyRemoved: write.stored.writeOnlyRemoved.min(part.writeOnlyRemoved),
        };
        *part = since(part, &taken);
        system = plus(&system, &taken);
    }
    (by_action, system)
}
