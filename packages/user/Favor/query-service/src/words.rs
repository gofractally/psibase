//! The favor vocabulary: what the stored rows mean to the account that
//! asks ("you") about another account (the "peer").
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The rows keep the names they were first written
//! under (`Line`, its two limits and its signed balance; a receipt's
//! `kind`); they are told in these words and in no others. Nothing here
//! reads a table.

use favor::{capacity, Line, Receipt, INVITE_MEMO};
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
    let (your_fee_ppm, their_fee_ppm) = pick(low, line.low_fee, line.high_fee);
    let (your_forwarding, their_forwarding) = pick(low, line.low_forward, line.high_forward);
    Figures {
        peer,
        shown_to_you: (-balance).max(0) as u64,
        shown_by_you: balance.max(0) as u64,
        you_extend,
        they_extend,
        can_flow_to_you: capacity(line, you),
        can_flow_to_them: capacity(line, peer),
        your_fee_ppm,
        their_fee_ppm,
        your_forwarding,
        their_forwarding,
    }
}

/// The kinds of a history entry.
pub mod kind {
    /// You recorded a favor somebody showed you.
    pub const SHOWN_TO_YOU: &str = "SHOWN_TO_YOU";
    /// Somebody recorded a favor you showed them.
    pub const SHOWN_BY_YOU: &str = "SHOWN_BY_YOU";
    /// A favor between two others went by way of you.
    pub const PASSED_ON: &str = "PASSED_ON";
    /// You recorded that the peer returned a favor.
    pub const RETURN_RECORDED: &str = "RETURN_RECORDED";
    /// The peer recorded that you returned a favor.
    pub const RETURNED: &str = "RETURNED";
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    pub const INVITE_SHOWN_TO_YOU: &str = "INVITE_SHOWN_TO_YOU";
    /// The favor you showed an account you invited.
    pub const INVITE_SHOWN_BY_YOU: &str = "INVITE_SHOWN_BY_YOU";
    /// A row of a kind this code does not know (written by a later service).
    pub const OTHER: &str = "OTHER";
}

/// The kind of a history entry, from what the receipt stores. An invite's
/// favor is told apart by its note, which `pay` refuses: no other receipt
/// of the kinds "sent" and "received" can carry it.
pub fn entry_kind(stored: &str, memo: &str) -> &'static str {
    match (stored, memo == INVITE_MEMO) {
        ("sent", true) => kind::INVITE_SHOWN_TO_YOU,
        ("received", true) => kind::INVITE_SHOWN_BY_YOU,
        ("sent", false) => kind::SHOWN_TO_YOU,
        ("received", false) => kind::SHOWN_BY_YOU,
        ("routed", _) => kind::PASSED_ON,
        ("repayment-recorded", _) => kind::RETURN_RECORDED,
        ("repaid", _) => kind::RETURNED,
        _ => kind::OTHER,
    }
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

pub fn told(receipt: &Receipt) -> Told {
    let kind = entry_kind(&receipt.kind, &receipt.memo);
    let (peer, amount) = match kind {
        kind::SHOWN_TO_YOU | kind::INVITE_SHOWN_TO_YOU => (receipt.outgoing, receipt.sent),
        kind::PASSED_ON => (None, receipt.sent),
        kind::OTHER => (
            receipt.incoming.or(receipt.outgoing),
            receipt.received.max(receipt.sent),
        ),
        _ => (receipt.incoming, receipt.received),
    };
    let earned = if receipt.received > 0 && receipt.sent > 0 {
        receipt.received.saturating_sub(receipt.sent)
    } else {
        0
    };
    Told {
        kind,
        peer,
        amount,
        earned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::account;

    /// One `PSI` in its smallest steps (8 places).
    const UNIT: u64 = 100_000_000;

    fn line(low_limit: u64, high_limit: u64, balance: i64) -> Line {
        Line {
            id: 1,
            unit: favor::units::PSI,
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
            unit: favor::units::USD,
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
