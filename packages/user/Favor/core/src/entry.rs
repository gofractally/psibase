//! The kinds of a history entry: what a record is to the one whose
//! history it is in, in ONE place.
//!
//! A KIND IS A NUMBER wherever it is stored or given: the service writes
//! it into each receipt, the query service and the client plugin give it
//! as it is, and a view says its words. Nothing tells a kind from text,
//! and nothing tells one from a note.

/// The kinds of a history entry, each with its number ([`Kind::number`]).
/// A number is never given to another kind and never changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A row of a kind this code does not know (written by a later service).
    Other = 0,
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

/// Every kind, in the order of its number.
pub const KINDS: [Kind; 8] = [
    Kind::Other,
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

    /// The kind of this number; [`Kind::Other`] for a number no kind has.
    pub fn of_number(number: u8) -> Kind {
        KINDS
            .get(usize::from(number))
            .copied()
            .unwrap_or(Kind::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_one_number() {
        for (at, kind) in KINDS.into_iter().enumerate() {
            assert_eq!(usize::from(kind.number()), at);
            assert_eq!(Kind::of_number(kind.number()), kind);
        }
        // The numbers are what is stored: they are these, and stay these.
        assert_eq!(
            [
                Kind::Other.number(),
                Kind::ShownToYou.number(),
                Kind::ShownByYou.number(),
                Kind::PassedOn.number(),
                Kind::ReturnRecorded.number(),
                Kind::Returned.number(),
                Kind::InviteShownToYou.number(),
                Kind::InviteShownByYou.number()
            ],
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        assert_eq!(Kind::of_number(8), Kind::Other);
        assert_eq!(Kind::of_number(200), Kind::Other);
    }
}
