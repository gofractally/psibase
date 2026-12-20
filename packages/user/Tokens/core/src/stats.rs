//! A TOKEN'S PUBLIC TOTALS (gofractally/psibase#2470): how much it is
//! used, kept in the token's own record and written with each movement
//! that counts. They are exact lifetime totals. Once per day on which
//! the token moves, the totals as they stood at the close of the last
//! active day are put into one history event, so that a day's figures
//! are the difference between two consecutive events. No counter per
//! day, no row of their own, no event per transfer.
//!
//! WHAT COUNTS is decided here and nowhere else: [`counted`].

use crate::ledger::Addr;
use crate::{kind, Amount};

/// The totals, as the token's record keeps them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// TRANSFERS: movements after which the funds are another account's
    /// (the beneficiary changed), and their volume in the token's
    /// smallest unit.
    pub transfers: u64,
    pub volume: u128,
    /// CUSTODY MOVES: movements after which the funds are still the same
    /// account's and somebody else keeps them (the trustee changed):
    /// into an app's keeping or out of it. Apart from transfers.
    pub moves: u64,
    pub moved: u128,
    /// HOLDERS: the accounts whose own balance of the token is not zero.
    /// (Not what is kept for an account by somebody else: that is not
    /// counted per account anywhere, and counting it would be a row per
    /// account and token.)
    pub holders: u32,
    /// The day (days since 1 January 1970, by the block's time) of the
    /// last movement that counted; 0 before the first.
    pub day: u16,
}

/// What a movement is, for the totals.
/// A TOKEN'S TOTALS AT THE CLOSE OF A DAY ON WHICH IT MOVED (cumulative):
/// the value of a day's row (`Ledger::close_day`). A day's own figures
/// are the difference between two consecutive days' rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayTotals {
    pub transfers: u64,
    pub volume: u128,
    pub moves: u64,
    pub moved: u128,
    pub holders: u32,
    pub issued: Amount,
    pub retired: Amount,
}

/// How many of a token's expired day rows each newly closed day removes.
pub const PRUNE_DAYS_PER_CLOSE: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// The funds are another account's now.
    Transfer,
    /// The same account's, in another's keeping.
    Custody,
    /// Not in any total.
    No,
}

/// DECIDED (the owner, 10 December 2026): a movement is a TRANSFER only
/// when the beneficiary changes, whoever the trustees are; with the same
/// beneficiary and another trustee it is a CUSTODY MOVE, counted apart;
/// with both the same (one sub-address to another) it is counted nowhere.
/// ISSUING AND RETIRING ARE MOVEMENTS LIKE ANY OTHER, with no rule of
/// their own: the unissued and the retired address are the issuer's
/// (`{issuer, issuer, kind}`), so a mint into the issuer's own balance
/// is the issuer's funds staying the issuer's (counted nowhere), an
/// issue straight to another account is a transfer, and a holder
/// retiring its tokens is a transfer to the issuer's retired address.
///
/// PROPOSED, its own rule below, listed in DECISIONS-FOR-REVIEW.md:
/// [`A_CLAIM_IS_CUSTODY`].
pub fn counted(from: &Addr, to: &Addr) -> Counted {
    if from.beneficiary != to.beneficiary {
        return Counted::Transfer;
    }
    if from.trustee == to.trustee {
        return Counted::No;
    }
    let claim = from.kind == kind::WAITING || to.kind == kind::WAITING;
    if claim && !A_CLAIM_IS_CUSTODY {
        return Counted::No;
    }
    Counted::Custody
}

/// PROPOSED: a transfer that waits is counted ONCE, as a transfer, when
/// it is sent (the funds are the receiver's from then, held by the
/// sender). The receiver taking it into their balance is the same
/// account's funds leaving the sender's keeping: by the letter a custody
/// move, and not counted as one, since nobody chose to have them kept.
/// (Sent back or taken back, the funds are the sender's again: a second
/// transfer, counted.)
pub const A_CLAIM_IS_CUSTODY: bool = false;

/// The day of a time in seconds, as the totals keep it. (It does not
/// run out before the year 2149.)
pub const fn day_of(seconds: u32) -> u16 {
    let day = seconds / 86_400;
    if day > u16::MAX as u32 {
        u16::MAX
    } else {
        day as u16
    }
}

impl Stats {
    /// Adds one movement. `supply`: it issued or retired (the token's
    /// two totals of that are in the day's event too, so such a movement
    /// is of its day even where it is in no other total). `Some(day)`:
    /// the totals as they stood before it are those of the close of
    /// `day`, an earlier day on which the token moved: to be put into
    /// the day's event.
    pub fn add(
        &mut self,
        what: Counted,
        amount: Amount,
        today: u16,
        supply: bool,
    ) -> Option<(u16, Stats)> {
        if what == Counted::No && !supply {
            return None;
        }
        // (Day 0 with nothing counted is "before the first movement": a
        // test chain's clock starts at 1970, where day 0 is a day too.)
        let begun = self.day != 0 || self.transfers != 0 || self.moves != 0;
        let closed = (begun && self.day != today).then_some((self.day, *self));
        self.day = today;
        match what {
            Counted::Transfer => {
                self.transfers = self.transfers.saturating_add(1);
                self.volume = self.volume.saturating_add(amount as u128);
            }
            Counted::Custody => {
                self.moves = self.moves.saturating_add(1);
                self.moved = self.moved.saturating_add(amount as u128);
            }
            Counted::No => {}
        }
        closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 10;
    const B: u64 = 11;
    const APP: u64 = 20;
    const OTHER: u64 = 21;
    fn held(trustee: u64, beneficiary: u64, kind: u8, tag: u64) -> Addr {
        Addr {
            trustee,
            beneficiary,
            kind,
            tag,
        }
    }

    #[test]
    fn a_movement_is_a_transfer_only_when_the_beneficiary_changes() {
        // Balance to balance; into what an app keeps for somebody else;
        // between two accounts' holdings at one app (a trade).
        assert_eq!(counted(&Addr::own(A), &Addr::own(B)), Counted::Transfer);
        assert_eq!(
            counted(&Addr::own(A), &held(APP, B, 16, 0)),
            Counted::Transfer
        );
        assert_eq!(
            counted(&held(APP, A, 16, 0), &held(APP, B, 16, 0)),
            Counted::Transfer
        );
        assert_eq!(
            counted(&held(APP, A, 16, 0), &held(OTHER, B, 16, 0)),
            Counted::Transfer
        );
        // A transfer that waits: the receiver's from when it is sent.
        assert_eq!(
            counted(&Addr::own(A), &held(A, B, kind::WAITING, 7)),
            Counted::Transfer
        );
        // Sent back: the sender's again.
        assert_eq!(
            counted(&held(A, B, kind::WAITING, 7), &Addr::own(A)),
            Counted::Transfer
        );
    }

    #[test]
    fn the_same_accounts_funds_in_anothers_keeping_are_a_custody_move() {
        // A deposit with an app, a withdrawal, and from one app to another.
        assert_eq!(
            counted(&Addr::own(A), &held(APP, A, 16, 0)),
            Counted::Custody
        );
        assert_eq!(
            counted(&held(APP, A, 16, 0), &Addr::own(A)),
            Counted::Custody
        );
        assert_eq!(
            counted(&held(APP, A, 16, 0), &held(OTHER, A, 16, 0)),
            Counted::Custody
        );
    }

    #[test]
    fn one_sub_address_to_another_of_the_same_two_accounts_is_counted_nowhere() {
        assert_eq!(counted(&Addr::own(A), &held(A, A, 16, 5)), Counted::No);
        assert_eq!(counted(&held(A, A, 16, 5), &held(A, A, 17, 6)), Counted::No);
        assert_eq!(
            counted(&held(APP, A, 16, 0), &held(APP, A, 17, 9)),
            Counted::No
        );
    }

    #[test]
    fn issuing_and_retiring_are_movements_like_any_other() {
        // The unissued and the retired address are the issuer's own.
        // A mint into the issuer's balance: the issuer's, kept by the issuer: nowhere.
        assert_eq!(counted(&Addr::unissued(A), &Addr::own(A)), Counted::No);
        // Issued straight to another account: a transfer.
        assert_eq!(
            counted(&Addr::unissued(A), &Addr::own(B)),
            Counted::Transfer
        );
        // A holder retires its tokens: a transfer, to the issuer's retired address.
        assert_eq!(counted(&Addr::own(B), &Addr::retired(A)), Counted::Transfer);
        // The issuer retires its own: nowhere.
        assert_eq!(counted(&Addr::own(A), &Addr::retired(A)), Counted::No);
        // Retired out of what an app keeps for the issuer: a custody move.
        assert_eq!(
            counted(&held(APP, A, 16, 0), &Addr::retired(A)),
            Counted::Custody
        );
    }

    #[test]
    fn taking_what_waited_is_counted_when_it_was_sent() {
        assert_eq!(
            counted(&held(A, B, kind::WAITING, 7), &Addr::own(B)),
            Counted::No
        );
    }

    #[test]
    fn the_totals_of_a_closed_day_are_given_once_at_the_first_movement_of_another() {
        let mut s = Stats::default();
        // The first movement ever: nothing closed before it.
        assert_eq!(s.add(Counted::Transfer, 5, 100, false), None);
        assert_eq!(s.add(Counted::Custody, 7, 100, false), None);
        assert_eq!(
            s.add(Counted::No, 9, 101, false),
            None,
            "what is not counted closes no day"
        );
        assert_eq!(
            (s.transfers, s.volume, s.moves, s.moved, s.day),
            (1, 5, 1, 7, 100)
        );
        // Day 103 (nothing moved on 101 and 102): day 100's close, once.
        let before = s;
        assert_eq!(s.add(Counted::Transfer, 2, 103, false), Some((100, before)));
        assert_eq!(s.add(Counted::Transfer, 2, 103, false), None);
        assert_eq!((s.transfers, s.volume, s.day), (3, 9, 103));
        // A mint into the issuer's own balance is in no total, and is of its day all the same.
        let before = s;
        assert_eq!(s.add(Counted::No, 50, 104, true), Some((103, before)));
        assert_eq!((s.transfers, s.volume, s.moves, s.day), (3, 9, 1, 104));
        assert_eq!(
            (day_of(0), day_of(86_399), day_of(86_400), day_of(u32::MAX)),
            (0, 0, 1, 49_710)
        );
    }
}
