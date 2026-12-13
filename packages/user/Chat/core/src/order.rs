//! THE ORDER OF A CONVERSATION'S LINES, said once and the same on every
//! device, so that two devices of one account show one thread.
//!
//! A line's place is `(at, said, id)`, ascending: its time; between two
//! lines of one time the one whose sender said the earlier time first (see
//! the exception below: only there do the two differ); and then the lower id.
//!
//! `at` IS THE SENDER'S OWN TIME (`Message.sent_ms`; a group operation's
//! `at_ms`), so a message that arrives late (from the mailbox after direct
//! ones, or from another device of the account) is put where it was said,
//! not after what came since.
//!
//! EXCEPT THAT NOBODY'S CLOCK PUTS A LINE IN THE FUTURE. A sender whose
//! clock runs ahead would otherwise stay under everything said after it
//! until the world caught up with its clock. So: where a line says a time
//! LATER than the moment this account first received it (or made it), that
//! moment is its time. It is written down once ([`clamp`]: the state
//! entry `at/<conv>/<message>`, of which the earliest holds on every device
//! of the account, `crate::state`), so the devices agree on it too.
//!
//! WHAT A SENDER SAYS. A message made on a device says that device's time,
//! and at least a millisecond more than every one of the newest lines it
//! has of the conversation SAYS: so an answer stands after what it answers
//! on the other side too, whose clock may be the one that runs ahead (and
//! two messages made in one millisecond stand in the order they were
//! made). Where that makes a message say a later time than its own
//! device's now, now is written down as its moment as for anybody's line.
//! The moment written down is never earlier than the time the newest line
//! then stands at (a device's clock may have been set back).
//!
//! THE TIME SHOWN beside a line is the time it stands at: never one that
//! has not come yet.
//!
//! WHAT THIS DOES NOT DO. A message from a clock that runs BEHIND is taken
//! at its word and stands among older lines (its sender's own next answer
//! does not: it says more than what it answers). Two ACCOUNTS need not see
//! one order: each clamps to its own moments of arrival; the devices of
//! one account do.
//! Several lines of such a sender that arrive in one moment (a batch from
//! the mailbox) get that one moment as their time: among them the times
//! the sender said still decide, so what was said in order stays in order.

use crate::Id;

/// Where a line belongs.
pub type Place = (u64, u64, Id);

/// The place of a line: `sent_ms` as its sender said it, and `arrived`,
/// what the account's state holds as the moment it first arrived (only
/// there for a line whose sender's clock ran ahead).
pub fn place(sent_ms: u64, arrived: Option<u64>, id: &Id) -> Place {
    (
        arrived.map_or(sent_ms, |arrived| arrived.min(sent_ms)),
        sent_ms,
        *id,
    )
}

/// What is to be written down for a line of somebody else's that arrives
/// `now`: the moment, if the line says a later one; none otherwise (its
/// own time stands, and nothing is written).
pub fn clamp(sent_ms: u64, now: u64) -> Option<u64> {
    (sent_ms > now).then_some(now)
}

/// How many of the lines at the END of a thread come after `new`: where it
/// goes, counted from the end (0: it is the last). `newest_first`: the
/// places of the thread's lines from its end backwards; the search stops at
/// the first that does not come after `new`, so a line that belongs at the
/// end costs one look.
pub fn after(newest_first: impl IntoIterator<Item = Place>, new: &Place) -> usize {
    newest_first
        .into_iter()
        .take_while(|held| held > new)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        [n; 16]
    }

    #[test]
    fn a_line_is_placed_by_its_senders_time_and_then_by_its_id() {
        let thread = [
            place(10, None, &id(1)),
            place(20, None, &id(2)),
            place(20, None, &id(5)),
            place(30, None, &id(3)),
        ];
        let newest_first = || thread.iter().rev().copied();
        // At the end: one look.
        assert_eq!(after(newest_first(), &place(31, None, &id(0))), 0);
        // Late, among what is there: by its time.
        assert_eq!(after(newest_first(), &place(25, None, &id(9))), 1);
        assert_eq!(after(newest_first(), &place(5, None, &id(9))), 4);
        // The same time: by id.
        assert_eq!(after(newest_first(), &place(20, None, &id(3))), 2);
        assert_eq!(after(newest_first(), &place(20, None, &id(9))), 1);
        assert_eq!(after(std::iter::empty(), &place(1, None, &id(1))), 0);
    }

    #[test]
    fn a_clock_that_runs_ahead_does_not_pin_a_line_under_what_is_said_later() {
        let year = 365 * 86_400_000u64;
        let now = 1_700_000_000_000u64;
        // It says a time a year from now: the moment it arrived is written down, and is its time.
        assert_eq!(clamp(now + year, now), Some(now));
        let late = place(now + year, clamp(now + year, now), &id(7));
        assert_eq!(late.0, now);
        // What is said a minute later comes after it.
        assert!(place(now + 60_000, None, &id(1)) > late);
        // A clock that is right, or behind, is taken at its word, and nothing is written down.
        assert_eq!((clamp(now, now), clamp(now - 5, now)), (None, None));
        assert_eq!(place(now - 5, None, &id(7)).0, now - 5);
        // Whichever device heard it first, the EARLIEST arrival is what the state holds; a moment
        // written down that is later than the line's own time changes nothing.
        assert_eq!(place(now - 5, Some(now), &id(7)).0, now - 5);
        // Two of that sender's that arrive in ONE moment keep the order they were said in, whatever their ids.
        assert!(place(now + year, Some(now), &id(9)) < place(now + year + 1, Some(now), &id(2)));
    }

    #[test]
    fn two_devices_that_take_the_same_lines_in_different_orders_hold_one_thread() {
        let lines = [
            place(40, None, &id(4)),
            place(10, None, &id(1)),
            place(30, Some(25), &id(3)),
            place(20, None, &id(2)),
            place(20, None, &id(0)),
        ];
        let put = |order: &[usize]| {
            let mut thread: Vec<Place> = Vec::new();
            for at in order {
                let back = after(thread.iter().rev().copied(), &lines[*at]);
                thread.insert(thread.len() - back, lines[*at]);
            }
            thread
        };
        let one = put(&[0, 1, 2, 3, 4]);
        assert_eq!(one, put(&[4, 3, 2, 1, 0]));
        assert_eq!(one, put(&[2, 0, 4, 1, 3]));
        assert_eq!(
            one.iter().map(|place| place.2[0]).collect::<Vec<_>>(),
            [1, 0, 2, 3, 4]
        );
    }
}
