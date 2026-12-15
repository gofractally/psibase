//! FAULTS, for the client-state audit's negative tests: each is something a
//! plugin could get wrong, turned on by a test to see the check that is to
//! catch it fail. Compiled only with the feature `audit-faults`, which no
//! shipped build has.

use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    None,
    /// A compiled query goes to the node though the picture holds all it
    /// selects.
    ForwardsWhatItHolds,
    /// A token whose details are not held is answered with a default.
    DefaultsWhatItDoesNotHold,
    /// The fold leaves out a transfer that waits.
    FoldDropsWaitingTransfers,
    /// The node is read again after every block of events.
    ReadsAgainAfterEvents,
    /// The subscription is given up and made again at the first block.
    SubscribesAgain,
}

thread_local! {
    static FAULT: Cell<Fault> = const { Cell::new(Fault::None) };
}

pub fn set(fault: Fault) {
    FAULT.with(|f| f.set(fault));
}

pub fn is(fault: Fault) -> bool {
    FAULT.with(|f| f.get() == fault)
}
