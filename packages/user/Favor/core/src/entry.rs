//! What a history entry says to the one whose history it is: its kind,
//! the one other person it is about, the favor's size and what was kept,
//! in ONE place.
//!
//! The query service tells an entry from the stored receipt and the
//! client plugin tells the same entry from the event it was sent; both
//! get these from [`told`], so the two cannot disagree.

#[cfg(feature = "chain")]
use psibase::AccountNumber;

/// The kinds of a history entry. A kind's number ([`Kind::number`]) is
/// what the client plugin's schema gives; its name ([`Kind::name`]) is
/// what the query service gives.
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

    pub fn of_number(number: u8) -> Kind {
        KINDS
            .get(usize::from(number))
            .copied()
            .unwrap_or(Kind::Other)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Kind::Other => "OTHER",
            Kind::ShownToYou => "SHOWN_TO_YOU",
            Kind::ShownByYou => "SHOWN_BY_YOU",
            Kind::PassedOn => "PASSED_ON",
            Kind::ReturnRecorded => "RETURN_RECORDED",
            Kind::Returned => "RETURNED",
            Kind::InviteShownToYou => "INVITE_SHOWN_TO_YOU",
            Kind::InviteShownByYou => "INVITE_SHOWN_BY_YOU",
        }
    }

    pub fn of_name(name: &str) -> Kind {
        KINDS
            .into_iter()
            .find(|kind| kind.name() == name)
            .unwrap_or(Kind::Other)
    }

    /// The kind of an entry, from the kind its receipt is stored under
    /// and whether its note is the one an invite's favor carries (which
    /// `pay` refuses: no other receipt of the kinds "sent" and "received"
    /// can carry it).
    pub fn of_stored(stored: &str, invites_note: bool) -> Kind {
        match (stored, invites_note) {
            ("sent", true) => Kind::InviteShownToYou,
            ("received", true) => Kind::InviteShownByYou,
            ("sent", false) => Kind::ShownToYou,
            ("received", false) => Kind::ShownByYou,
            ("routed", _) => Kind::PassedOn,
            ("repayment-recorded", _) => Kind::ReturnRecorded,
            ("repaid", _) => Kind::Returned,
            _ => Kind::Other,
        }
    }
}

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
#[cfg(feature = "chain")]
pub fn told(
    kind: Kind,
    incoming: Option<AccountNumber>,
    outgoing: Option<AccountNumber>,
    received: u64,
    sent: u64,
) -> Told {
    let (peer, amount) = match kind {
        Kind::ShownToYou | Kind::InviteShownToYou => (outgoing, sent),
        Kind::PassedOn => (None, sent),
        Kind::Other => (incoming.or(outgoing), received.max(sent)),
        _ => (incoming, received),
    };
    let earned = if received > 0 && sent > 0 {
        received.saturating_sub(sent)
    } else {
        0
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
    fn a_kind_is_one_number_and_one_name() {
        for (at, kind) in KINDS.into_iter().enumerate() {
            assert_eq!(usize::from(kind.number()), at);
            assert_eq!(Kind::of_number(kind.number()), kind);
            assert_eq!(Kind::of_name(kind.name()), kind);
        }
        assert_eq!(Kind::of_number(200), Kind::Other);
        assert_eq!(Kind::of_name("LATER"), Kind::Other);
        assert_eq!(Kind::of_stored("sent", false), Kind::ShownToYou);
        assert_eq!(Kind::of_stored("sent", true), Kind::InviteShownToYou);
        assert_eq!(Kind::of_stored("received", true), Kind::InviteShownByYou);
        assert_eq!(Kind::of_stored("routed", true), Kind::PassedOn);
        assert_eq!(Kind::of_stored("later", false), Kind::Other);
    }

    #[test]
    fn an_entry_is_about_the_other_end_and_one_who_passes_on_keeps_the_difference() {
        let (a, b) = (Some(AccountNumber::new(1)), Some(AccountNumber::new(2)));
        let said = told(Kind::ShownToYou, None, b, 0, 150);
        assert_eq!((said.peer, said.amount, said.earned), (b, 150, 0));
        let said = told(Kind::ShownByYou, a, None, 150, 0);
        assert_eq!((said.peer, said.amount, said.earned), (a, 150, 0));
        let said = told(Kind::PassedOn, a, b, 101, 100);
        assert_eq!((said.peer, said.amount, said.earned), (None, 100, 1));
        let said = told(Kind::Returned, a, None, 40, 0);
        assert_eq!((said.peer, said.amount, said.earned), (a, 40, 0));
    }
}
