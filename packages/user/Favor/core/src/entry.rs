//! The kinds of a history entry, and what an entry says to the one whose
//! history it is: its kind, the one other person it is about, the favor's
//! size and what was kept, in ONE place.
//!
//! A KIND IS A NUMBER wherever it is stored or given: the service writes
//! it into each receipt and into each event, the query service and the
//! client plugin give it as it is, and a view says its words. Nothing
//! tells a kind from text, and nothing tells one from a note.
//!
//! THERE ARE SEVEN, and a number that is none of theirs is NO KIND
//! ([`Kind::of_number`] gives none): whoever reads one fails with words
//! ([`NO_SUCH_KIND`]). Nothing is told as an entry of some other kind.
//!
//! The query service tells an entry from the stored receipt and the
//! client plugin tells the same entry from the event it was sent; both
//! get these from [`told`], so the two cannot disagree.

#[cfg(feature = "chain")]
use psibase::AccountNumber;

/// The kinds of a history entry, each with its number ([`Kind::number`]).
/// A number is never given to another kind and never changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// You recorded a favor somebody showed you.
    ShownToYou = 1,
    /// Somebody recorded a favor you showed them.
    ShownByYou = 2,
    /// A favor between two others went by way of you.
    PassedOn = 3,
    /// You recorded that the peer returned a favor.
    ReturnRecorded = 4,
    /// The peer recorded that you returned a favor.
    Returned = 5,
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    InviteShownToYou = 6,
    /// The favor you showed an account you invited.
    InviteShownByYou = 7,
}

/// Every kind, in the order of its number: the first is 1.
pub const KINDS: [Kind; 7] = [
    Kind::ShownToYou,
    Kind::ShownByYou,
    Kind::PassedOn,
    Kind::ReturnRecorded,
    Kind::Returned,
    Kind::InviteShownToYou,
    Kind::InviteShownByYou,
];

impl Kind {
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// The kind of this number; none for a number no kind has (0, and
    /// 8 and up).
    pub fn of_number(number: u8) -> Option<Kind> {
        KINDS.get(usize::from(number).checked_sub(1)?).copied()
    }
}

/// What a reader says of a record whose kind is a number no kind has.
pub const NO_SUCH_KIND: &str = "A record of Favor has a kind that is none of Favor's";

/// A history entry, in its unit's smallest steps.
#[cfg(feature = "chain")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Told {
    /// The one other person the entry is about; none for a favor passed
    /// on (it has two: who it reached you from and who it went on to).
    pub peer: Option<AccountNumber>,
    /// The size of the favor the entry is about: what was shown, passed
    /// on, or returned.
    pub amount: u64,
    /// What you kept of a favor you passed on.
    pub earned: u64,
}

/// What an entry of `kind` says, from what its receipt holds: who it
/// reached the owner from (`incoming`) and how much (`received`), who it
/// went on to (`outgoing`) and how much (`sent`).
///
/// THE ONE A FAVOR WAS SHOWN TO (who recorded it, or the newcomer of an
/// invite) has no `incoming` (no tie brought the favor), THE FAVOR'S SIZE
/// as `received`, and as `sent` what was put on their side: the favor
/// and what those on the way keep. So the favor's size is `received`
/// for them as it is for the one who showed it, and what was kept on the
/// way is `sent - received`.
#[cfg(feature = "chain")]
pub fn told(
    kind: Kind,
    incoming: Option<AccountNumber>,
    outgoing: Option<AccountNumber>,
    received: u64,
    sent: u64,
) -> Told {
    let (peer, amount) = match kind {
        // The one a favor was shown to has its size as what reached
        // them, and what was put on their side as what went on.
        Kind::ShownToYou | Kind::InviteShownToYou => (outgoing, received),
        Kind::PassedOn => (None, sent),
        Kind::ShownByYou | Kind::ReturnRecorded | Kind::Returned | Kind::InviteShownByYou => {
            (incoming, received)
        }
    };
    // Only one a favor went by way of keeps a part of it. (The one who
    // recorded it has both figures too, and kept nothing.)
    let earned = match kind {
        Kind::PassedOn if received > 0 && sent > 0 => received.saturating_sub(sent),
        _ => 0,
    };
    Told {
        peer,
        amount,
        earned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_one_number() {
        for (at, kind) in KINDS.into_iter().enumerate() {
            assert_eq!(usize::from(kind.number()), at + 1);
            assert_eq!(Kind::of_number(kind.number()), Some(kind));
        }
        // The numbers are what is stored: they are these, and stay these.
        assert_eq!(
            [
                Kind::ShownToYou.number(),
                Kind::ShownByYou.number(),
                Kind::PassedOn.number(),
                Kind::ReturnRecorded.number(),
                Kind::Returned.number(),
                Kind::InviteShownToYou.number(),
                Kind::InviteShownByYou.number()
            ],
            [1, 2, 3, 4, 5, 6, 7]
        );
    }

    #[test]
    fn a_number_no_kind_has_is_no_kind() {
        for number in [0u8, 8, 200, 255] {
            assert_eq!(Kind::of_number(number), None, "{number}");
        }
        // Every number there is is one of the seven kinds or none.
        assert_eq!(
            (0..=u8::MAX)
                .filter(|number| Kind::of_number(*number).is_some())
                .count(),
            KINDS.len()
        );
    }

    #[test]
    fn an_entry_is_about_the_other_end_and_one_who_passes_on_keeps_the_difference() {
        let (a, b) = (Some(AccountNumber::new(1)), Some(AccountNumber::new(2)));
        // The one who recorded it: the favor's size, though more was put
        // on their side (others kept 3 on the way), and they kept nothing.
        let said = told(Kind::ShownToYou, None, b, 150, 153);
        assert_eq!((said.peer, said.amount, said.earned), (b, 150, 0));
        let said = told(Kind::ShownToYou, None, b, 150, 150);
        assert_eq!((said.peer, said.amount, said.earned), (b, 150, 0));
        let said = told(Kind::InviteShownToYou, None, b, 200, 200);
        assert_eq!((said.peer, said.amount, said.earned), (b, 200, 0));
        let said = told(Kind::InviteShownByYou, a, None, 200, 0);
        assert_eq!((said.peer, said.amount, said.earned), (a, 200, 0));
        let said = told(Kind::ShownByYou, a, None, 150, 0);
        assert_eq!((said.peer, said.amount, said.earned), (a, 150, 0));
        let said = told(Kind::PassedOn, a, b, 101, 100);
        assert_eq!((said.peer, said.amount, said.earned), (None, 100, 1));
        let said = told(Kind::Returned, a, None, 40, 0);
        assert_eq!((said.peer, said.amount, said.earned), (a, 40, 0));
    }
}
