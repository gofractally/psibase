//! What the auth-multi service and its client plugin both say: the
//! service's UI events that CARRY WHAT CHANGED. Declarations only: the
//! service emits a value, the plugin decodes the same value, and what
//! each does with it is its own code.
//!
//! THE SERVICE HAS OLDER EVENTS TOO (`auth-multi`'s `events::Event`,
//! numbers 0 to 6), which name a proposal and who acted and are packed by
//! the service's own writer. Of those a reader that holds the proposal
//! needs nothing more for an approval (1), a send (2), a rejection (3), a
//! withdrawal (4) and an expiry (5): they stay as they are. Two say too
//! little to be applied without asking the node: "proposed" (0: not what
//! was proposed) and "members changed" (6: not the levels, nor the
//! approvals needed). The two events here say those whole; the older two
//! are still emitted beside them, for the readers that know only them.

/// The most members that are accounts one event names (`auth-multi`'s
/// `MAX_DEFINED`: the most a definer's answer is read to; a stored record
/// has at most 32).
pub const MAX_MEMBERS: usize = 128;
/// The most bytes of a proposal's reason (`auth-multi`'s `MAX_REASON_BYTES`).
pub const MAX_REASON_BYTES: usize = 512;
/// The most actions of a proposal (`auth-multi`'s `MAX_ACTIONS`).
pub const MAX_ACTIONS: usize = 16;

/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;
/// The most bytes of the data of a [`ui::AuthMultiUi::RecordChanged`], as
/// its DECLARED type bounds it: the account (8), the three numbers and
/// the flag (1 each), the list's offset (4) and each member (8 + 1).
pub const MAX_RECORD_CHANGED_DATA: usize = 8 + 4 + 4 + MAX_MEMBERS * 9;
/// The most bytes of the data of a [`ui::AuthMultiUi::ProposalMade`]: the
/// id, the account and the proposer (8 each), the expiry (4), the two
/// flags (1 each), the reason at its longest with its offset (4), and
/// the list's offset (4) with each method (8 + 8).
pub const MAX_PROPOSAL_MADE_DATA: usize =
    8 * 3 + 4 + 2 + (4 + MAX_REASON_BYTES) + (4 + MAX_ACTIONS * 16);
const _: () = assert!(MAX_RECORD_CHANGED_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_PROPOSAL_MADE_DATA <= MAX_EVENT_DATA);
/// WHAT THE LARGEST OF EACH REALLY PACKS TO. More than the declared
/// arithmetic above says (which counts a record in a list as the sum of
/// its members): a record in a list is packed with more than that. Both
/// are within the node's limit; a test packs the largest of each and
/// holds it to these.
pub const MAX_RECORD_CHANGED_PACKED: usize = 1552;
pub const MAX_PROPOSAL_MADE_PACKED: usize = 852;
const _: () = assert!(MAX_RECORD_CHANGED_PACKED <= MAX_EVENT_DATA);
const _: () = assert!(MAX_PROPOSAL_MADE_PACKED <= MAX_EVENT_DATA);

/// THE SERVICE'S UI EVENTS that carry what changed.
pub mod ui {
    use crate::{MAX_ACTIONS, MAX_MEMBERS, MAX_REASON_BYTES};
    use psibase::{AccountNumber, MethodNumber};
    use psio::pssz::{BoundedList, BoundedString};

    /// A member that is an account, and its level (1 view, 2 propose,
    /// 3 approve).
    #[derive(
        Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema,
    )]
    pub struct MemberLevel {
        pub account: AccountNumber,
        pub level: u8,
    }

    /// One action of a proposal: whose it is and which.
    #[derive(
        Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema,
    )]
    pub struct Method {
        pub service: AccountNumber,
        pub method: MethodNumber,
    }

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum AuthMultiUi {
        /// WHO MAY ACT AS `account`, AS IT IS NOW, whole: every member
        /// that is an account, each once with its level, in the record's
        /// order; how many members are keys; the approvals a send needs
        /// and those a change of control needs. Emitted whenever the
        /// account's members are told again (`setRecord`, `setDefiner`,
        /// `refresh`), whether or not anything differs. Sent to the
        /// members before and after, and to the account.
        ///
        /// A reader that is among `members` replaces what it holds of the
        /// account with this, and takes out of the account's open
        /// proposals the approvals and rejections of whoever is no
        /// longer at level 3 (the service did the same). A reader that
        /// is not among them holds nothing of the account any more.
        #[bit(7)]
        RecordChanged {
            account: AccountNumber,
            members: BoundedList<MemberLevel, MAX_MEMBERS>,
            /// How many members are keys (each an approver).
            keys: u8,
            needed: u8,
            control: u8,
            public: bool,
        },
        /// A PROPOSAL OF `account` WAS MADE, whole as its members are
        /// shown it: who proposed it and why, when it can no longer be
        /// approved (block time, seconds), whether it needs the control
        /// rule, whether it carries the proposer's own approval (the
        /// proposer is at level 3), and what it would send. Sent to the
        /// account's members, the proposer and the account.
        #[bit(8)]
        ProposalMade {
            id: u64,
            account: AccountNumber,
            proposer: AccountNumber,
            reason: BoundedString<MAX_REASON_BYTES>,
            expires: u32,
            control: bool,
            approved: bool,
            methods: BoundedList<Method, MAX_ACTIONS>,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::ui::{AuthMultiUi, MemberLevel, Method};
    use super::{
        MAX_EVENT_DATA, MAX_PROPOSAL_MADE_DATA, MAX_PROPOSAL_MADE_PACKED, MAX_RECORD_CHANGED_DATA,
        MAX_RECORD_CHANGED_PACKED,
    };
    use psibase::{AccountNumber, MethodNumber, UiEvents};
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema, SchemaBuilder};
    use psio::pssz::{BoundedList, BoundedString};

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

    /// EVERY UI EVENT DECLARED HERE DECLARES HOW LARGE ITS DATA CAN BE,
    /// and that is within what the node sends: for each it is the number
    /// the crate states.
    #[test]
    fn every_event_declares_a_bound_within_the_nodes_limit() {
        let mut builder = SchemaBuilder::new();
        let events = AuthMultiUi::ui_schema(&mut builder);
        let types = builder.finish();
        assert_eq!(
            events.iter().map(|e| (e.bit, e.name.as_str())).collect::<Vec<_>>(),
            [(7, "RecordChanged"), (8, "ProposalMade")]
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
            let stated = match event.name.as_str() {
                "RecordChanged" => MAX_RECORD_CHANGED_DATA,
                _ => MAX_PROPOSAL_MADE_DATA,
            };
            assert_eq!(fixed + rest, stated as u64, "{}", event.name);
        }
    }

    /// The largest value of each packs to no more than its declared bound,
    /// and what was packed is what is decoded.
    #[test]
    fn the_largest_of_each_is_within_its_bound_and_reads_back() {
        let record = AuthMultiUi::RecordChanged {
            account: account("larimerllc"),
            members: BoundedList(
                (0..super::MAX_MEMBERS)
                    .map(|i| MemberLevel {
                        account: AccountNumber::new(1000 + i as u64),
                        level: 3,
                    })
                    .collect(),
            ),
            keys: 255,
            needed: 255,
            control: 255,
            public: true,
        };
        let data = record.clone().into_data();
        assert_eq!(data.len(), MAX_RECORD_CHANGED_PACKED);
        assert_eq!(AuthMultiUi::decode(1 << 7, &data), Some(record));

        let made = AuthMultiUi::ProposalMade {
            id: u64::MAX,
            account: account("larimerllc"),
            proposer: account("alice"),
            reason: BoundedString("r".repeat(super::MAX_REASON_BYTES)),
            expires: u32::MAX,
            control: true,
            approved: true,
            methods: BoundedList(
                (0..super::MAX_ACTIONS)
                    .map(|_| Method {
                        service: account("tokens"),
                        method: MethodNumber::from("credit"),
                    })
                    .collect(),
            ),
        };
        let data = made.clone().into_data();
        assert_eq!(data.len(), MAX_PROPOSAL_MADE_PACKED);
        assert_eq!(AuthMultiUi::decode(1 << 8, &data), Some(made));
        // (Each is its own number: one's data is not the other's event.)
        assert_eq!(AuthMultiUi::decode(1 << 6, &data), None);
    }
}
