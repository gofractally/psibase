//! The favor vocabulary: what the stored rows mean to the account that
//! asks ("you") about another account (the "peer").
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The rows keep the names they were first written
//! under (`Line`, its two limits and its signed balance); a receipt's
//! `kind` is the number of a `favor_core::entry::Kind`, written by the
//! action that made it. They are told in these words and in no others.
//! Nothing here reads a table, and nothing here reads a note.

use favor::{capacity, Line, Receipt};
use favor_core::entry::{Kind, NO_SUCH_KIND};
use psibase::AccountNumber;

/// A tie between you and a peer in one unit, in the unit's smallest steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figures {
    pub peer: AccountNumber,
    /// Favors they have shown you: the balance, where it is in the peer's
    /// favor. Zero where it is in yours.
    pub shown_to_you: u64,
    /// Favors you have shown them: the balance, where it is in your favor.
    pub shown_by_you: u64,
    /// Good will you extend the peer: how far the balance may stand in
    /// your favor, that is, how much favor you are willing to show them
    /// before any comes back. Your own limit, set by you alone.
    pub you_extend: u64,
    /// Good will the peer extends you: how far the balance may stand in
    /// their favor. Their limit, set by them alone.
    pub they_extend: u64,
    /// How much of what the peer extends you take: yours alone to set.
    /// What is in effect is the smaller of the two, so the peer's good
    /// will counts only as far as you accepted it.
    pub you_accept: u64,
    /// How much of what you extend the peer takes: theirs alone to set.
    pub they_accept: u64,
    /// How much more favor the peer can show you now: what is in effect
    /// of their good will (the smaller of what they extend and what you
    /// accept) and what stands in your favor.
    pub can_flow_to_you: u64,
    /// How much favor can flow back to the peer now: what is in effect of
    /// your good will (the smaller of what you extend and what they
    /// accept) and what stands in their favor.
    pub can_flow_to_them: u64,
    pub your_fee_ppm: u32,
    pub their_fee_ppm: u32,
    pub your_forwarding: bool,
    pub their_forwarding: bool,
}

/// The tie as `you` see it. `you` is one of the line's two accounts.
pub fn figures(line: &Line, you: AccountNumber) -> Figures {
    let low = you == line.low;
    let peer = if low { line.high } else { line.low };
    // In your favor when positive.
    let balance = if low {
        line.balance as i128
    } else {
        -(line.balance as i128)
    };
    fn pick<T>(low: bool, a: T, b: T) -> (T, T) {
        if low {
            (a, b)
        } else {
            (b, a)
        }
    }
    let (you_extend, they_extend) = pick(low, line.low_limit, line.high_limit);
    let (you_accept, they_accept) = pick(low, line.low_accept, line.high_accept);
    let (your_fee_ppm, their_fee_ppm) = pick(low, line.low_fee, line.high_fee);
    let (your_forwarding, their_forwarding) = pick(low, line.low_forward, line.high_forward);
    Figures {
        peer,
        shown_to_you: (-balance).max(0) as u64,
        shown_by_you: balance.max(0) as u64,
        you_extend,
        they_extend,
        you_accept,
        they_accept,
        can_flow_to_you: capacity(line, you),
        can_flow_to_them: capacity(line, peer),
        your_fee_ppm,
        their_fee_ppm,
        your_forwarding,
        their_forwarding,
    }
}

/// A history entry, in its unit's smallest steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub kind: Kind,
    /// The one other person the entry is about; none for a favor passed
    /// on (it has two: `from` and `to`).
    pub peer: Option<AccountNumber>,
    /// The size of the favor the entry is about: what was shown, passed
    /// on, or returned. The same for both whom a favor is about: the one
    /// who recorded it reads the favor's size, not what was put on their
    /// side (that is the receipt's `sent`: the favor and what those on the
    /// way kept).
    pub amount: u64,
    /// What you kept of a favor you passed on.
    pub earned: u64,
}

/// What the receipt says to its owner. Its kind is the one stored: the
/// note has no part in it. A stored number that no kind has is an error
/// ([`NO_SUCH_KIND`]): the service writes the seven kinds and no other,
/// so such a row is not told as anything.
pub fn told(receipt: &Receipt) -> Result<Told, &'static str> {
    let kind = Kind::of_number(receipt.kind).ok_or(NO_SUCH_KIND)?;
    let (peer, amount) = match kind {
        // The one a favor was shown to has its size as what reached
        // them, and what was put on their side as what went on.
        Kind::ShownToYou | Kind::InviteShownToYou => (receipt.outgoing, receipt.received),
        Kind::PassedOn => (None, receipt.sent),
        Kind::ShownByYou | Kind::ReturnRecorded | Kind::Returned | Kind::InviteShownByYou => {
            (receipt.incoming, receipt.received)
        }
    };
    // Only one a favor went by way of keeps a part of it. (The one who
    // recorded it has both figures too, and kept nothing.)
    let earned = match kind {
        Kind::PassedOn if receipt.received > 0 && receipt.sent > 0 => {
            receipt.received.saturating_sub(receipt.sent)
        }
        _ => 0,
    };
    Ok(Told {
        kind,
        peer,
        amount,
        earned,
    })
}

/// What is said where a row of Favor names an account the network keeps
/// no spelling of.
pub const NO_SUCH_ACCOUNT: &str = "A record of Favor names an account the network has no name for";

/// An account's name as people write it. A number that spells its own
/// name says it. One that does not (a name too long for a number: the
/// number is a hash of it) is spelled by its row in Accounts, which
/// `kept` reads; it is asked for no other number.
///
/// Every account a row of Favor names was an account when the row was
/// written (the actions check it), and Accounts removes none. So a hashed
/// number with no row, or with a row that spells nothing, is a record
/// that is not as the service writes them: it is an error
/// ([`NO_SUCH_ACCOUNT`]), and no empty name is answered for it.
pub fn spelled(
    id: AccountNumber,
    kept: impl FnOnce(AccountNumber) -> Option<String>,
) -> Result<String, &'static str> {
    if !id.is_hashed() {
        return Ok(id.to_string());
    }
    kept(id)
        .filter(|name| !name.is_empty())
        .ok_or(NO_SUCH_ACCOUNT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::account;

    /// One `PSI` in its smallest steps (4 places).
    const UNIT: u64 = 10_000;

    fn line(low_limit: u64, high_limit: u64, balance: i64) -> Line {
        Line {
            id: 1,
            unit: favor_core::PSI,
            low: account!("alice"),
            high: account!("bob"),
            low_limit,
            high_limit,
            // Each takes whatever the other extends, where a test does
            // not say otherwise.
            low_accept: favor::routing::MAX_AMOUNT,
            high_accept: favor::routing::MAX_AMOUNT,
            balance,
            low_fee: 100,
            high_fee: 2_000,
            low_forward: true,
            high_forward: false,
            low_class: favor::class::OWN,
            high_class: favor::class::OWN,
            room_into_low: 0,
            room_into_high: 0,
            revision: 1,
        }
    }

    #[test]
    fn the_names_sort_as_the_line_keeps_them() {
        assert!(account!("alice").value < account!("bob").value);
    }

    /// An invite of 200: the inviter (alice, the lower name) extended 200,
    /// the newcomer accepted it by taking the invite, and all of it stands
    /// in her favor. The row is as `invite_favor` writes it: the inviter
    /// has accepted nothing, there being nothing extended to her.
    #[test]
    fn an_invites_tie_as_each_of_the_two_sees_it() {
        let mut invited = line(200 * UNIT, 0, 200 * UNIT as i64);
        invited.low_accept = 0;
        invited.high_accept = 200 * UNIT;
        let inviter = figures(&invited, account!("alice"));
        assert_eq!((inviter.you_accept, inviter.they_accept), (0, 200 * UNIT));
        assert_eq!(inviter.peer, account!("bob"));
        assert_eq!(
            (inviter.shown_by_you, inviter.shown_to_you),
            (200 * UNIT, 0)
        );
        assert_eq!((inviter.you_extend, inviter.they_extend), (200 * UNIT, 0));
        // The newcomer can show her 200 in return (the favor flows back),
        // and she can show the newcomer no more until then.
        assert_eq!(
            (inviter.can_flow_to_you, inviter.can_flow_to_them),
            (200 * UNIT, 0)
        );
        assert_eq!((inviter.your_fee_ppm, inviter.their_fee_ppm), (100, 2_000));
        assert_eq!(
            (inviter.your_forwarding, inviter.their_forwarding),
            (true, false)
        );

        let newcomer = figures(&invited, account!("bob"));
        assert_eq!(newcomer.peer, account!("alice"));
        assert_eq!(
            (newcomer.shown_to_you, newcomer.shown_by_you),
            (200 * UNIT, 0)
        );
        assert_eq!((newcomer.you_extend, newcomer.they_extend), (0, 200 * UNIT));
        assert_eq!((newcomer.you_accept, newcomer.they_accept), (200 * UNIT, 0));
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 200 * UNIT)
        );
        assert_eq!(
            (newcomer.your_fee_ppm, newcomer.their_fee_ppm),
            (2_000, 100)
        );
        assert_eq!(
            (newcomer.your_forwarding, newcomer.their_forwarding),
            (false, true)
        );

        // The newcomer extends the same good will back. Until the inviter
        // accepts it, it is an offer: no more can flow back than before.
        // (Before the acceptance there was, this read 400 at once: what
        // one extended counted without the other's word.)
        let mut both = line(200 * UNIT, 200 * UNIT, 200 * UNIT as i64);
        both.low_accept = 0;
        both.high_accept = 200 * UNIT;
        let newcomer = figures(&both, account!("bob"));
        assert_eq!(
            (newcomer.you_extend, newcomer.they_extend),
            (200 * UNIT, 200 * UNIT)
        );
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 200 * UNIT)
        );
        // She accepts half of it: that half is added.
        both.low_accept = 100 * UNIT;
        let newcomer = figures(&both, account!("bob"));
        assert_eq!(
            (newcomer.you_accept, newcomer.they_accept),
            (200 * UNIT, 100 * UNIT)
        );
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 300 * UNIT)
        );
        // She accepts all of it: twice as much can flow back.
        both.low_accept = 200 * UNIT;
        let newcomer = figures(&both, account!("bob"));
        assert_eq!(
            (newcomer.can_flow_to_you, newcomer.can_flow_to_them),
            (0, 400 * UNIT)
        );
        let inviter = figures(&both, account!("alice"));
        assert_eq!(
            (inviter.can_flow_to_you, inviter.can_flow_to_them),
            (400 * UNIT, 0)
        );
    }

    #[test]
    fn only_one_side_of_the_balance_is_ever_shown() {
        for balance in [-7, 0, 7] {
            for you in [account!("alice"), account!("bob")] {
                let seen = figures(&line(10, 10, balance), you);
                assert!(seen.shown_to_you == 0 || seen.shown_by_you == 0);
                assert_eq!(
                    seen.shown_to_you + seen.shown_by_you,
                    balance.unsigned_abs()
                );
                // What can flow either way is the two extents, moved by the balance.
                assert_eq!(seen.can_flow_to_you + seen.can_flow_to_them, 20);
            }
        }
        // A balance beyond a limit that was lowered since: nothing can
        // flow further that way, and nothing goes below zero.
        let seen = figures(&line(1, 0, 5), account!("bob"));
        assert_eq!((seen.can_flow_to_you, seen.can_flow_to_them), (0, 5));
        // The extreme balance does not overflow.
        let seen = figures(&line(0, 0, i64::MIN), account!("alice"));
        assert_eq!((seen.shown_to_you, seen.shown_by_you), (1 << 63, 0));
    }

    fn receipt(
        kind: Kind,
        incoming: Option<&str>,
        outgoing: Option<&str>,
        received: u64,
        sent: u64,
        memo: &str,
    ) -> Receipt {
        let name = |name: Option<&str>| name.map(|name| AccountNumber::from_exact(name).unwrap());
        Receipt {
            owner: account!("me"),
            id: 1,
            kind: kind.number(),
            unit: favor_core::USD,
            incoming: name(incoming),
            outgoing: name(outgoing),
            received,
            sent,
            memo: memo.into(),
            time: 0,
        }
    }

    #[test]
    fn an_entry_names_the_other_person_and_the_favors_size() {
        let bob = Some(account!("bob"));
        // Each of these is of one of the seven kinds: it is told.
        let told = |receipt: &Receipt| super::told(receipt).expect("a kind");
        // As `pay` writes them: the one who records, the one shown to, one in between.
        // The one who records has the favor's size as what reached them
        // and, as what went on, what was put on their side: the favor and
        // what those on the way kept. The favor's size is the favor's, for
        // both whom the record is about; nothing was kept BY the recorder.
        assert_eq!(
            told(&receipt(
                Kind::ShownToYou,
                None,
                Some("bob"),
                100,
                103,
                "lunch"
            )),
            Told {
                kind: Kind::ShownToYou,
                peer: bob,
                amount: 100,
                earned: 0
            }
        );
        // Nobody on the way kept anything: the two are the same.
        assert_eq!(
            told(&receipt(
                Kind::ShownToYou,
                None,
                Some("bob"),
                100,
                100,
                "lunch"
            ))
            .amount,
            100
        );
        assert_eq!(
            told(&receipt(
                Kind::ShownByYou,
                Some("bob"),
                None,
                100,
                0,
                "lunch"
            )),
            Told {
                kind: Kind::ShownByYou,
                peer: bob,
                amount: 100,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt(
                Kind::PassedOn,
                Some("alice"),
                Some("carol"),
                103,
                101,
                ""
            )),
            Told {
                kind: Kind::PassedOn,
                peer: None,
                amount: 101,
                earned: 2
            }
        );
        // As `settle` writes them: both have the other as `incoming`.
        assert_eq!(
            told(&receipt(Kind::ReturnRecorded, Some("bob"), None, 5, 0, "")),
            Told {
                kind: Kind::ReturnRecorded,
                peer: bob,
                amount: 5,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt(Kind::Returned, Some("bob"), None, 5, 0, "")),
            Told {
                kind: Kind::Returned,
                peer: bob,
                amount: 5,
                earned: 0
            }
        );
        // As `invite_favor` writes them: kinds of their own, and no note.
        assert_eq!(
            told(&receipt(
                Kind::InviteShownToYou,
                None,
                Some("bob"),
                200,
                200,
                ""
            )),
            Told {
                kind: Kind::InviteShownToYou,
                peer: bob,
                amount: 200,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt(
                Kind::InviteShownByYou,
                Some("bob"),
                None,
                200,
                0,
                ""
            )),
            Told {
                kind: Kind::InviteShownByYou,
                peer: bob,
                amount: 200,
                earned: 0
            }
        );
    }

    /// A receipt whose kind is a number no kind has is an error, in
    /// words: it is not told as an entry of some other kind.
    #[test]
    fn an_account_is_named_by_its_spelling_or_not_at_all() {
        // A short name is its own number: nothing is looked up.
        assert_eq!(
            spelled(account!("alice"), |_| panic!("not asked")),
            Ok("alice".to_string())
        );
        // A long one is a hash, and is spelled by the row Accounts keeps.
        let long: psibase::AccountName = "abcdefghijklmnopqrstuvwx".parse().unwrap();
        assert!(long.number().is_hashed());
        assert_eq!(
            spelled(long.number(), |id| {
                assert_eq!(id, long.number());
                Some("abcdefghijklmnopqrstuvwx".to_string())
            }),
            Ok("abcdefghijklmnopqrstuvwx".to_string())
        );
        // With no row, or a row that spells nothing, there is no name to
        // give: that is said, and no empty name is answered.
        assert_eq!(spelled(long.number(), |_| None), Err(NO_SUCH_ACCOUNT));
        assert_eq!(
            spelled(long.number(), |_| Some(String::new())),
            Err(NO_SUCH_ACCOUNT)
        );
    }

    #[test]
    fn a_receipt_of_no_kind_is_an_error_and_not_an_entry() {
        let mut odd = receipt(Kind::ShownToYou, Some("bob"), None, 9, 0, "");
        for number in [0, 8, 200, 255] {
            odd.kind = number;
            assert_eq!(told(&odd), Err(NO_SUCH_KIND), "{number}");
        }
        // Each of the seven is told.
        for kind in favor_core::entry::KINDS {
            odd.kind = kind.number();
            assert_eq!(told(&odd).map(|said| said.kind), Ok(kind));
        }
    }

    #[test]
    fn a_kind_is_the_stored_number_and_no_note_changes_it() {
        // The words an invite's favor once carried as its note are an
        // ordinary note: on a favor that `pay` recorded they make no
        // invite's entry, on either side.
        let words = "Invite: fuel and welcome gift";
        assert_eq!(
            told(&receipt(Kind::ShownToYou, None, Some("bob"), 7, 7, words))
                .unwrap()
                .kind,
            Kind::ShownToYou
        );
        assert_eq!(
            told(&receipt(Kind::ShownByYou, Some("bob"), None, 7, 0, words))
                .unwrap()
                .kind,
            Kind::ShownByYou
        );
    }
}
