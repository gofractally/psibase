//! What a tie shows the one who looks at it: plain arithmetic, in ONE
//! place.
//!
//! The query service answers a tie from the stored row and the client
//! plugin answers the same tie from what it holds; both get these four
//! figures from [`seen`], so the two cannot disagree about them.
//!
//! A tie has one standing: how far it stands in the favor of the one who
//! looks ("you"), positive where you have shown the other more than they
//! have shown you. Each of the two says for itself how much good will it
//! extends the other: how much favor it is willing to show before any
//! comes back.

/// The four figures of a tie, in the unit's smallest steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// Favors they have shown you. Zero where the tie stands in your favor.
    pub shown_to_you: u64,
    /// Favors you have shown them. Zero where it stands in theirs.
    pub shown_by_you: u64,
    /// How much more favor they can show you now: the good will they
    /// extend you, and what you have shown them (which can come back);
    /// less what they have shown you already.
    pub can_flow_to_you: u64,
    /// How much favor can flow back to them now: the same, seen from
    /// the other side.
    pub can_flow_to_them: u64,
}

/// The figures of a tie that stands `in_your_favor` (negative: in
/// theirs), where you extend the other `you_extend` and they extend you
/// `they_extend`.
///
/// Nothing overflows and nothing goes below zero: a standing beyond a
/// limit that was lowered since leaves no room that way, and the room
/// the other way is all of it.
pub fn seen(in_your_favor: i64, you_extend: u64, they_extend: u64) -> Seen {
    let standing = i128::from(in_your_favor);
    let room =
        |limit: u64, used: i128| (i128::from(limit) - used).clamp(0, i128::from(u64::MAX)) as u64;
    Seen {
        shown_to_you: (-standing).max(0) as u64,
        shown_by_you: standing.max(0) as u64,
        // They may show you favor until the tie stands `they_extend` in
        // THEIR favor: that is, until your standing is `-they_extend`.
        can_flow_to_you: room(they_extend, -standing),
        can_flow_to_them: room(you_extend, standing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_side_of_the_standing_is_ever_shown() {
        for standing in [-7i64, 0, 7] {
            let s = seen(standing, 10, 10);
            assert!(s.shown_to_you == 0 || s.shown_by_you == 0);
            assert_eq!(s.shown_to_you + s.shown_by_you, standing.unsigned_abs());
            // What can flow either way is the two extents, moved by the standing.
            assert_eq!(s.can_flow_to_you + s.can_flow_to_them, 20);
        }
    }

    /// An invite of 200: the inviter extended 200 and all of it stands in
    /// the inviter's favor.
    #[test]
    fn an_invites_tie_as_each_of_the_two_sees_it() {
        let inviter = seen(200, 200, 0);
        assert_eq!((inviter.shown_by_you, inviter.shown_to_you), (200, 0));
        // The newcomer can show 200 in return, and can be shown no more until then.
        assert_eq!(
            (inviter.can_flow_to_you, inviter.can_flow_to_them),
            (200, 0)
        );
        let newcomer = seen(-200, 0, 200);
        assert_eq!((newcomer.shown_to_you, newcomer.shown_by_you), (200, 0));
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 200)
        );
        // The newcomer extends the same back: twice as much can flow back.
        let newcomer = seen(-200, 200, 200);
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 400)
        );
    }

    #[test]
    fn a_standing_beyond_a_lowered_limit_leaves_no_room_and_nothing_overflows() {
        // You lowered what you extend to 1 while 5 stands in your favor.
        let s = seen(5, 1, 0);
        assert_eq!((s.can_flow_to_them, s.can_flow_to_you), (0, 5));
        let s = seen(i64::MIN, 0, 0);
        assert_eq!((s.shown_to_you, s.shown_by_you), (1 << 63, 0));
        assert_eq!((s.can_flow_to_you, s.can_flow_to_them), (0, 1 << 63));
        let s = seen(i64::MAX, u64::MAX, u64::MAX);
        assert_eq!(s.shown_by_you, i64::MAX as u64);
        assert_eq!(s.can_flow_to_you, u64::MAX);
    }
}
