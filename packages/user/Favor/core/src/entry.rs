//! The kinds of a history entry: what a record is to the one whose
//! history it is in, in ONE place.
//!
//! A KIND IS A NUMBER wherever it is stored or given: the service writes
//! it into each receipt, the query service and the client plugin give it
//! as it is, and a view says its words. Nothing tells a kind from text,
//! and nothing tells one from a note.
//!
//! THERE ARE SEVEN, and a number that is none of theirs is NO KIND
//! ([`Kind::of_number`] gives none): whoever reads one fails with words
//! ([`NO_SUCH_KIND`]). Nothing is told as an entry of some other kind.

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
}
