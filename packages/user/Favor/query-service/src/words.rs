//! The favor vocabulary: what the stored rows mean to the account that
//! asks ("you") about another account (the "peer").
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The rows keep the names they were first written
//! under (`Line`, its two limits and its signed balance; a receipt's
//! `kind`); they are told in these words and in no others. Nothing here
//! reads a table.

use favor::{Line, Receipt, INVITE_MEMO};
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
    /// How much more favor the peer can show you now.
    pub can_flow_to_you: u64,
    /// How much favor can flow back to the peer now.
    pub can_flow_to_them: u64,
    pub your_fee_ppm: u32,
    pub their_fee_ppm: u32,
    pub your_forwarding: bool,
    pub their_forwarding: bool,
}

/// The tie as `you` see it. `you` is one of the line's two accounts.
///
/// The four figures (what each has shown the other, what can flow each
/// way) are `favor_core::tie::seen`'s: the client plugin answers the same
/// tie from what it holds by the same function, so the two cannot
/// disagree. That they are the service's own (`favor::capacity`, which
/// is what a favor is checked against when it is recorded) is held by a
/// test below.
pub fn figures(line: &Line, you: AccountNumber) -> Figures {
    let low = you == line.low;
    let peer = if low { line.high } else { line.low };
    // In your favor when positive. (A stored balance is never the one
    // number that has no negative: it is bounded by the two limits.)
    let standing = if low {
        line.balance
    } else {
        line.balance.saturating_neg()
    };
    fn pick<T>(low: bool, a: T, b: T) -> (T, T) {
        if low {
            (a, b)
        } else {
            (b, a)
        }
    }
    let (you_extend, they_extend) = pick(low, line.low_limit, line.high_limit);
    let (your_fee_ppm, their_fee_ppm) = pick(low, line.low_fee, line.high_fee);
    let (your_forwarding, their_forwarding) = pick(low, line.low_forward, line.high_forward);
    let seen = favor_core::tie::seen(standing, you_extend, they_extend);
    Figures {
        peer,
        shown_to_you: seen.shown_to_you,
        shown_by_you: seen.shown_by_you,
        you_extend,
        they_extend,
        can_flow_to_you: seen.can_flow_to_you,
        can_flow_to_them: seen.can_flow_to_them,
        your_fee_ppm,
        their_fee_ppm,
        your_forwarding,
        their_forwarding,
    }
}

/// The kinds of a history entry, by the names this service gives them
/// (`favor_core::entry::Kind::name`).
pub mod kind {
    use favor_core::entry::Kind;
    /// You recorded a favor somebody showed you.
    pub const SHOWN_TO_YOU: &str = Kind::ShownToYou.name();
    /// Somebody recorded a favor you showed them.
    pub const SHOWN_BY_YOU: &str = Kind::ShownByYou.name();
    /// A favor between two others went by way of you.
    pub const PASSED_ON: &str = Kind::PassedOn.name();
    /// You recorded that the peer returned a favor.
    pub const RETURN_RECORDED: &str = Kind::ReturnRecorded.name();
    /// The peer recorded that you returned a favor.
    pub const RETURNED: &str = Kind::Returned.name();
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    pub const INVITE_SHOWN_TO_YOU: &str = Kind::InviteShownToYou.name();
    /// The favor you showed an account you invited.
    pub const INVITE_SHOWN_BY_YOU: &str = Kind::InviteShownByYou.name();
    /// A row of a kind this code does not know (written by a later service).
    pub const OTHER: &str = Kind::Other.name();
}

/// The kind of a history entry, from what the receipt stores. An invite's
/// favor is told apart by its note, which `pay` refuses: no other receipt
/// of the kinds "sent" and "received" can carry it.
pub fn entry_kind(stored: &str, memo: &str) -> &'static str {
    favor_core::entry::Kind::of_stored(stored, memo == INVITE_MEMO).name()
}

/// A history entry, in its unit's smallest steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub kind: &'static str,
    /// The one other person the entry is about; none for a favor passed
    /// on (it has two: `from` and `to`).
    pub peer: Option<AccountNumber>,
    /// The size of the favor the entry is about: what was shown, passed
    /// on, or returned.
    pub amount: u64,
    /// What you kept of a favor you passed on.
    pub earned: u64,
}

/// What the receipt says to its owner. The kind, the peer, the size and
/// what was kept are `favor_core::entry`'s: the client plugin tells the
/// same entry from the event it was sent by the same function.
pub fn told(receipt: &Receipt) -> Told {
    let kind = favor_core::entry::Kind::of_stored(&receipt.kind, receipt.memo == INVITE_MEMO);
    let said = favor_core::entry::told(
        kind,
        receipt.incoming,
        receipt.outgoing,
        receipt.received,
        receipt.sent,
    );
    Told {
        kind: kind.name(),
        peer: said.peer,
        amount: said.amount,
        earned: said.earned,
    }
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
            balance,
            low_fee: 100,
            high_fee: 2_000,
            low_forward: true,
            high_forward: false,
            revision: 1,
        }
    }

    #[test]
    fn the_names_sort_as_the_line_keeps_them() {
        assert!(account!("alice").value < account!("bob").value);
    }

    /// An invite of 200: the inviter (alice, the lower name) extended 200
    /// and all of it stands in her favor.
    #[test]
    fn an_invites_tie_as_each_of_the_two_sees_it() {
        let invited = line(200 * UNIT, 0, 200 * UNIT as i64);
        let inviter = figures(&invited, account!("alice"));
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

        // The newcomer extends the same good will back: twice as much can flow back.
        let both = line(200 * UNIT, 200 * UNIT, 200 * UNIT as i64);
        let newcomer = figures(&both, account!("bob"));
        assert_eq!(
            (newcomer.you_extend, newcomer.they_extend),
            (200 * UNIT, 200 * UNIT)
        );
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

    /// WHAT CAN FLOW, AS A VIEW IS TOLD IT, IS WHAT THE SERVICE ALLOWS:
    /// the figures of `favor_core::tie::seen` are `favor::capacity`'s,
    /// which a favor is checked against when it is recorded, for both of
    /// a tie's two and over every standing and limit of a grid (zero, the
    /// smallest step, an ordinary amount, the most an amount may be; a
    /// standing within the limits and beyond one that was lowered).
    #[test]
    fn what_can_flow_is_what_the_service_allows() {
        let max = favor::routing::MAX_AMOUNT;
        let amounts = [0, 1, 7, 10, 500, max - 1, max];
        let mut checked = 0;
        for &low_limit in &amounts {
            for &high_limit in &amounts {
                for &size in &amounts {
                    for balance in [size as i64, -(size as i64)] {
                        let line = line(low_limit, high_limit, balance);
                        for (you, peer) in [
                            (account!("alice"), account!("bob")),
                            (account!("bob"), account!("alice")),
                        ] {
                            let seen = figures(&line, you);
                            assert_eq!(seen.peer, peer);
                            assert_eq!(
                                (seen.can_flow_to_you, seen.can_flow_to_them),
                                (favor::capacity(&line, you), favor::capacity(&line, peer)),
                                "limits {low_limit} and {high_limit}, balance {balance}, as {you}"
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 7 * 7 * 7 * 2 * 2);
    }

    #[test]
    fn every_stored_kind_has_its_word() {
        assert_eq!(entry_kind("sent", "lunch"), kind::SHOWN_TO_YOU);
        assert_eq!(entry_kind("received", ""), kind::SHOWN_BY_YOU);
        assert_eq!(entry_kind("routed", ""), kind::PASSED_ON);
        assert_eq!(entry_kind("repayment-recorded", ""), kind::RETURN_RECORDED);
        assert_eq!(entry_kind("repaid", ""), kind::RETURNED);
        assert_eq!(entry_kind("sent", INVITE_MEMO), kind::INVITE_SHOWN_TO_YOU);
        assert_eq!(
            entry_kind("received", INVITE_MEMO),
            kind::INVITE_SHOWN_BY_YOU
        );
        // The note makes an invite's entry of nothing but the two kinds it is written with.
        assert_eq!(entry_kind("routed", INVITE_MEMO), kind::PASSED_ON);
        assert_eq!(entry_kind("repaid", INVITE_MEMO), kind::RETURNED);
        assert_eq!(entry_kind("something-new", ""), kind::OTHER);
    }

    fn receipt(
        kind: &str,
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
            kind: kind.into(),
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
        // As `pay` writes them: the one who records, the one shown to, one in between.
        assert_eq!(
            told(&receipt("sent", None, Some("bob"), 0, 103, "lunch")),
            Told {
                kind: kind::SHOWN_TO_YOU,
                peer: bob,
                amount: 103,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt("received", Some("bob"), None, 100, 0, "lunch")),
            Told {
                kind: kind::SHOWN_BY_YOU,
                peer: bob,
                amount: 100,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt(
                "routed",
                Some("alice"),
                Some("carol"),
                103,
                101,
                ""
            )),
            Told {
                kind: kind::PASSED_ON,
                peer: None,
                amount: 101,
                earned: 2
            }
        );
        // As `settle` writes them: both have the other as `incoming`.
        assert_eq!(
            told(&receipt("repayment-recorded", Some("bob"), None, 5, 0, "")),
            Told {
                kind: kind::RETURN_RECORDED,
                peer: bob,
                amount: 5,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt("repaid", Some("bob"), None, 5, 0, "")),
            Told {
                kind: kind::RETURNED,
                peer: bob,
                amount: 5,
                earned: 0
            }
        );
        // As `invite_favor` writes them.
        assert_eq!(
            told(&receipt("sent", None, Some("bob"), 0, 200, INVITE_MEMO)),
            Told {
                kind: kind::INVITE_SHOWN_TO_YOU,
                peer: bob,
                amount: 200,
                earned: 0
            }
        );
        assert_eq!(
            told(&receipt("received", Some("bob"), None, 200, 0, INVITE_MEMO)),
            Told {
                kind: kind::INVITE_SHOWN_BY_YOU,
                peer: bob,
                amount: 200,
                earned: 0
            }
        );
    }
}
