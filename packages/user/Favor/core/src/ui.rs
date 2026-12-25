//! THE SERVICE'S UI EVENTS: what `favor` says, as it happens, to exactly
//! the accounts it changed something for.
//!
//! Declarations only: the service emits a value of [`FavorUi`] and the
//! client plugin decodes the same value. What the plugin does with one
//! (its fold) is the plugin's own code.
//!
//! WHO IS TOLD WHAT. An account is told only what its own next read of
//! the query service would have shown it, and the query service answers
//! an account about itself alone:
//!
//! | Event | Emitted by | Told to |
//! |---|---|---|
//! | [`FavorUi::Extended`] | `set_line`, `invite_favor` | the two of the tie |
//! | [`FavorUi::Recorded`] | `pay`, once for each account on the way | that account alone |
//! | [`FavorUi::Returned`] | `settle`, once for each of the two of the tie | that account alone |
//! | [`FavorUi::Invited`] | `invite_favor`, once for the newcomer and once for the inviter | that account alone |
//! | [`FavorUi::Receiving`] | `set_receiving` | the sender |
//! | [`FavorUi::Asked`] | `create_request` | the sender |
//! | [`FavorUi::Withdrawn`] | `revoke_request` | the sender |
//! | [`FavorUi::Ready`] | the first `rotate_key` | everybody |
//!
//! A FAVOR BY WAY OF OTHERS stays as private as its history is: one who
//! passes it on is told the neighbour it reached them from, the neighbour
//! it went on to and the two amounts, and not who began it, who it was
//! for, its note or the rest of the way. That is why `pay` emits one
//! event for each account, to that account alone, and not one for each
//! tie to its two ends (which would tell each end the other's leg).
//!
//! AN ENTRY'S NUMBER IS ITS ACCOUNT'S OWN. Each account numbers what is
//! recorded for it for itself: 1, 2, 3, with no gap. So an event that is
//! an entry of a history (`Recorded`, `Returned`, `Invited`) is emitted
//! once FOR EACH ACCOUNT it is an entry for, to that account alone, with
//! that account's own number in `id`. Nobody is told another account's
//! number: it would say how many entries that account has.
//!
//! THE MOST ONE ACTION EMITS. One event; `settle` two; `invite_favor`
//! three (the tie, and the entry of each of the two); `pay` one for each
//! account on the way, which is at most [`MAX_ACCOUNTS_ON_A_WAY`].
//!
//! EVERY AMOUNT is a whole number of its unit's smallest steps, an
//! account is its number, a unit its code, a request's name its 32 bytes,
//! a time seconds since 1970 as the service stores it. The one text is a
//! favor's note, bounded as the action bounds it.
//!
//! WHAT A READER DOES WITH ONE. `Extended` carries the tie WHOLE: a
//! reader replaces what it holds of that tie, or begins to hold it, and
//! applying it twice changes nothing. `Recorded` and `Returned` carry
//! WHAT MOVED: a reader adds it to the tie it holds and drops it for a
//! tie it does not hold. (Of a `Recorded`, what moved is `received` on
//! the tie with `from` and `sent` on the tie with `to`. The one who
//! recorded the favor has no `from`: their `received` is the favor's
//! size, for their history, and moves no tie. Of a `Returned`, what
//! moved is `amount` on the tie of `by` and `to`, told to each of the two
//! in its own event.) `Invited` moves nothing (the `Extended` before it
//! already carries the tie as the invite left it): it is the entry of
//! `account`'s history. No event makes a reader ask the node anything.

use crate::Unit;
use psibase::AccountNumber;
use psio::pssz::BoundedString;

/// The most bytes of a favor's note (the service's `MAX_MEMO`).
pub const MAX_NOTE: usize = 256;
/// A favor's note.
pub type Note = BoundedString<MAX_NOTE>;
/// A request's name: the SHA-256 of its secret.
pub type RequestName = [u8; 32];

/// The most steps of a way (the slots of a sealed envelope, the
/// service's `crypto::SLOTS`): a longer way is refused where it is
/// checked.
pub const MAX_STEPS_OF_A_WAY: usize = 7;
/// The most accounts on a way, both ends counted: so the most events one
/// `pay` emits.
pub const MAX_ACCOUNTS_ON_A_WAY: usize = MAX_STEPS_OF_A_WAY + 1;

/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;
/// The most bytes of the data of a [`FavorUi::Recorded`], the one event
/// with a text, as its DECLARED type bounds it: the fixed members
/// (account 8, id 8, unit 2, time 8, received 8, sent 8), an offset for
/// each of the five optional members and for the note (4 each), the four
/// optional accounts (8 each), the note at its longest, and the
/// request's name (32). A test holds this number against the schema.
pub const MAX_RECORDED_DATA: usize = (8 + 8 + 2 + 8 + 8 + 8) + 6 * 4 + 4 * 8 + MAX_NOTE + 32;
const _: () = assert!(MAX_RECORDED_DATA <= MAX_EVENT_DATA);

#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FavorUi {
    /// THE TIE OF `by` AND `to` IN `unit`, WHOLE, after `by` set its
    /// side (the good will it extends `to`, what it keeps of a favor it
    /// passes on to `to`, whether it passes favors on), or after an
    /// invite made the tie (`by` the inviter). To `by` and `to`: both
    /// see both sides of their tie.
    ///
    /// `balance` is the tie's standing as it is after the action:
    /// positive, `by` has shown `to` that much; negative, `to` has shown
    /// `by` that much.
    #[bit(0)]
    Extended {
        by: AccountNumber,
        to: AccountNumber,
        unit: Unit,
        by_limit: u64,
        by_fee_ppm: u32,
        by_forwarding: bool,
        to_limit: u64,
        to_fee_ppm: u32,
        to_forwarding: bool,
        balance: i64,
    },
    /// A FAVOR WAS RECORDED, AND THIS IS `account`'s PART OF IT. To
    /// `account` alone; one for each account on the way.
    ///
    /// `from` and `received`: the neighbour it reached `account` from
    /// and how much (`account` showed `from` that much more favor). `to`
    /// and `sent`: the neighbour it went on to and how much (`to` showed
    /// `account` that much more); none and 0 for the one it was for.
    /// What one who passed it on kept is `received - sent`.
    ///
    /// THE ONE WHO RECORDED IT has no `from` (no tie brought the favor
    /// to them) and THE FAVOR'S SIZE as `received`: the amount they
    /// typed themselves, so nobody is told anything new. Their `sent` is
    /// what was put on their side, the favor and what those on the way
    /// keep: `sent - received` was kept on the way. Their `received`
    /// moves no tie; it is what their history entry calls the favor, as
    /// the entry of the one it was for does.
    ///
    /// Only the two ends are told more. The one who recorded it: `payee`
    /// (whom they named) and `note` (theirs). The one it was for:
    /// `payer` (who recorded it), `note`, and `request`, the request of
    /// theirs it used up, if it used one. For one who passed it on all
    /// four are none or empty.
    ///
    /// `id` is the number of `account`'s OWN history entry of it. Each
    /// account numbers its entries for itself (1, 2, 3, with no gap), so
    /// another account's event of the same favor has that account's own
    /// number, which `account` is not told.
    #[bit(1)]
    Recorded {
        account: AccountNumber,
        id: u64,
        unit: Unit,
        time: i64,
        from: Option<AccountNumber>,
        received: u64,
        to: Option<AccountNumber>,
        sent: u64,
        payer: Option<AccountNumber>,
        payee: Option<AccountNumber>,
        note: Note,
        request: Option<RequestName>,
    },
    /// A FAVOR RETURNED, AND THIS IS `account`'s ENTRY OF IT: `to`
    /// recorded that `by` returned `amount` of the favors `to` has shown
    /// it. What `to` has shown `by` is `amount` less. To `account` alone,
    /// which is `to` or `by`; one for each of the two.
    ///
    /// `id` is the number of `account`'s own history entry of it (see
    /// [`FavorUi::Recorded`]): the other's event has the other's number.
    #[bit(2)]
    Returned {
        account: AccountNumber,
        id: u64,
        unit: Unit,
        time: i64,
        by: AccountNumber,
        to: AccountNumber,
        amount: u64,
    },
    /// AN INVITE'S FAVOR was recorded, AND THIS IS `account`'s ENTRY OF
    /// IT: `inviter` showed `newcomer` `amount` (the fuel and the welcome
    /// gift the account began with). To `account` alone, which is
    /// `newcomer` or `inviter`; one for each of the two. It MOVES
    /// NOTHING: the [`FavorUi::Extended`] emitted before it carries the
    /// tie as the invite left it. (The newcomer's entry has `amount` as
    /// the favor's size and as what was put on their side: nobody is on
    /// the way of an invite's favor.)
    ///
    /// `id` is the number of `account`'s own history entry of it (see
    /// [`FavorUi::Recorded`]): for a newcomer that is 1.
    #[bit(3)]
    Invited {
        account: AccountNumber,
        id: u64,
        unit: Unit,
        time: i64,
        newcomer: AccountNumber,
        inviter: AccountNumber,
        amount: u64,
    },
    /// `account` SET WHETHER a favor it showed somebody is recorded only
    /// against a request of its own. To `account`.
    #[bit(4)]
    Receiving {
        account: AccountNumber,
        request_only: bool,
    },
    /// `account` MADE A REQUEST. To `account`. `amount` 0: any amount.
    /// `payer`: the one account it is for; none: whoever holds its
    /// secret.
    #[bit(5)]
    Asked {
        account: AccountNumber,
        request: RequestName,
        unit: Unit,
        amount: u64,
        expires_at: i64,
        payer: Option<AccountNumber>,
    },
    /// `account` WITHDREW A REQUEST of its own. To `account`.
    #[bit(6)]
    Withdrawn {
        account: AccountNumber,
        request: RequestName,
    },
    /// QUOTES CAN BE SEALED from now on: the network provisioned what
    /// they are sealed with. Public, and once in a chain's life: the
    /// first `rotate_key` emits it and no later one does (a later one
    /// changes nothing anybody is shown).
    #[bit(7)]
    Ready {},
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::UiEvents;
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema, SchemaBuilder};

    /// The largest packed size of a value of this type, from its declared
    /// type alone: (fixed bytes, bound on the rest; `None`: it has none).
    /// The arithmetic of `tools/client-state-audit` (`packed`, check S5).
    fn packed(types: &Schema, node: &AnyType, depth: usize) -> (u64, Option<u64>) {
        if depth > 24 {
            return (0, None);
        }
        let of = |node: &AnyType| packed(types, node, depth + 1);
        let record = |members: Vec<&AnyType>, attributes: &[psio::pssz::schema_ir::Attribute]| {
            let (mut fixed, mut rest) = (0, Some(0));
            for member in members {
                let (f, r) = of(member);
                fixed += f;
                rest = rest.zip(r).map(|(a, b)| a + b);
            }
            for attribute in attributes {
                if attribute.name == "maxDynamicData" {
                    rest = attribute.value.as_ref().and_then(|v| v.parse().ok());
                }
            }
            (fixed, rest)
        };
        match &node.value {
            AnyValue::Type(named) => match types.get(&named.r#type) {
                Some(node) => of(node),
                None => (0, None),
            },
            AnyValue::Int(int) => ((int.bits as u64 + 7) / 8, Some(0)),
            AnyValue::Float(_) => (8, Some(0)),
            AnyValue::Custom(custom) => of(&custom.r#type),
            AnyValue::Enum(inner) => of(&inner.r#type),
            AnyValue::Nested(inner) => of(&inner.r#type),
            AnyValue::Array(array) => {
                let (fixed, rest) = of(&array.r#type);
                (fixed * array.len, rest.map(|rest| rest * array.len))
            }
            AnyValue::List(_) => (4, None),
            AnyValue::BoundedList(list) => {
                let (fixed, rest) = of(&list.r#type);
                (4, rest.map(|rest| (fixed + rest) * list.maxCount))
            }
            AnyValue::Option(inner) => {
                let (fixed, rest) = of(&inner.r#type);
                (4, rest.map(|rest| fixed + rest))
            }
            AnyValue::Object(o) => record(
                o.members.iter().map(|m| m.r#type.as_ref()).collect(),
                &o.attributes,
            ),
            AnyValue::Struct(s) => record(
                s.members.iter().map(|m| m.r#type.as_ref()).collect(),
                &s.attributes,
            ),
            AnyValue::Tuple(t) => record(t.members.iter().map(|m| m.as_ref()).collect(), &[]),
            AnyValue::Variant(variant) => {
                let mut largest = 0;
                for member in &variant.members {
                    match of(&member.r#type) {
                        (fixed, Some(rest)) => largest = largest.max(fixed + rest),
                        _ => return (5, None),
                    }
                }
                (5, Some(largest))
            }
            AnyValue::Resource(_) => (0, None),
        }
    }

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    /// The largest `Recorded` there can be: every optional member there,
    /// the note at its longest.
    fn largest_recorded() -> FavorUi {
        FavorUi::Recorded {
            account: account("alice"),
            id: u64::MAX,
            unit: Unit(u16::MAX),
            time: i64::MAX,
            from: Some(account("bob")),
            received: u64::MAX,
            to: Some(account("carol")),
            sent: u64::MAX,
            payer: Some(account("dave")),
            payee: Some(account("erin")),
            note: BoundedString("n".repeat(MAX_NOTE)),
            request: Some([0xff; 32]),
        }
    }

    /// EVERY UI EVENT OF THE SERVICE DECLARES HOW LARGE ITS DATA CAN BE,
    /// and that is within what the node sends: a text without a declared
    /// bound has none, whatever the service refuses when it runs. For
    /// `Recorded`, the one event with a text, it is the number the crate
    /// states, and no value of it packs to more.
    #[test]
    fn every_event_declares_a_bound_within_the_nodes_limit() {
        let mut builder = SchemaBuilder::new();
        let events = FavorUi::ui_schema(&mut builder);
        let types = builder.finish();
        assert_eq!(
            events
                .iter()
                .map(|e| (e.bit, e.name.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, "Extended"),
                (1, "Recorded"),
                (2, "Returned"),
                (3, "Invited"),
                (4, "Receiving"),
                (5, "Asked"),
                (6, "Withdrawn"),
                (7, "Ready"),
            ],
            "an event's number is never changed or used again"
        );
        for event in &events {
            let (fixed, rest) = packed(&types, &event.r#type, 0);
            let Some(rest) = rest else {
                panic!("{}: a member is declared without a bound", event.name);
            };
            assert!(
                fixed + rest <= MAX_EVENT_DATA as u64,
                "{}: up to {} bytes",
                event.name,
                fixed + rest
            );
            if event.name == "Recorded" {
                assert_eq!(fixed + rest, MAX_RECORDED_DATA as u64);
            }
        }
        let data = largest_recorded().into_data();
        assert!(
            data.len() <= MAX_RECORDED_DATA,
            "the largest Recorded packs to {} bytes",
            data.len()
        );
    }

    /// What the service emits is what the plugin decodes: each event,
    /// from its bit and its data, is the same value again; and data that
    /// is not the event's record, or a bit that is no event's, is none.
    #[test]
    fn an_event_is_read_back_as_it_was_emitted() {
        let (a, b) = (account("alice"), account("bob"));
        let all = [
            FavorUi::Extended {
                by: a,
                to: b,
                unit: crate::USD,
                by_limit: 500,
                by_fee_ppm: 2_000,
                by_forwarding: true,
                to_limit: 0,
                to_fee_ppm: 0,
                to_forwarding: false,
                balance: -7,
            },
            largest_recorded(),
            FavorUi::Recorded {
                account: a,
                id: 3,
                unit: crate::HOUR,
                time: 1_800_000_000,
                from: Some(b),
                received: 103,
                to: None,
                sent: 0,
                payer: None,
                payee: None,
                note: BoundedString(String::new()),
                request: None,
            },
            FavorUi::Returned {
                account: a,
                id: 4,
                unit: crate::XAU,
                time: 1,
                by: b,
                to: a,
                amount: 5,
            },
            FavorUi::Invited {
                account: a,
                id: 5,
                unit: crate::PSI,
                time: 2,
                newcomer: b,
                inviter: a,
                amount: 2_000_000,
            },
            FavorUi::Receiving {
                account: a,
                request_only: true,
            },
            FavorUi::Asked {
                account: a,
                request: [7; 32],
                unit: crate::BTC,
                amount: 0,
                expires_at: 9,
                payer: Some(b),
            },
            FavorUi::Withdrawn {
                account: a,
                request: [7; 32],
            },
            FavorUi::Ready {},
        ];
        for (bit, event) in all.iter().enumerate() {
            // (The largest `Recorded` stands beside an ordinary one.)
            let bit = if bit > 1 { bit - 1 } else { bit } as u8;
            assert_eq!(event.ui_event_bit(), bit, "{event:?}");
            let data = event.clone().into_data();
            assert_eq!(
                FavorUi::decode(1 << bit, &data).as_ref(),
                Some(event),
                "{event:?}"
            );
        }
        assert_eq!(FavorUi::MASK, 0xff);
        assert_eq!(FavorUi::decode(1 << 8, &[]), None);
        assert_eq!(FavorUi::decode(1 << 1, &[1, 2, 3]), None);
    }
}
